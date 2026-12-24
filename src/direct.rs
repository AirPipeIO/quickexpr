//! From tokens straight to steps.
//!
//! Most expressions are values with operators between them, brackets, lists, and calls with their arguments in
//! brackets. For those the steps can be made while the tokens are read, with no more than a list of the operators
//! that wait for their right side. Whatever else there is in an expression, and every mistake in one, is for the
//! tree: [`Lower::direct`] gives up there, and [`parse`](crate::tree::parse) starts from the beginning.

use crate::builtin::Builtin;
use crate::cell::Cell;
use crate::compile::Lower;
use crate::program::Code;
use crate::stack::Stack;
use crate::token::{Binary, Lexer, Token};
use crate::tree::{Kind, Unary};

/// What waits for a value after it.
#[derive(Clone, Copy)]
struct Wait<'c> {
    what: What<'c>,
    /// How tightly it holds that value, or if that is more, how tightly what waits before it in the same bracket does:
    /// in `a ^ -b ^ c` the last operator takes all of `a ^ -b`. For a bracket nothing is as loose.
    holds: u16,
    /// How many commas there were in the bracket so far.
    commas: u32,
}

#[derive(Clone, Copy)]
enum What<'c> {
    Binary(Binary),
    Unary(Unary),
    Bracket,
    /// The bracket of a call: of the language's function, of the caller's at this place in the compiler's list, or of
    /// one that is looked up by its name at each evaluation.
    Builtin(Builtin),
    Custom(usize),
    Late(&'c str),
}

type Waits<'c> = Stack<Wait<'c>, 4>;

/// Registers up to this are for the variables, whose number is only known at the end.
const VARIABLES: u32 = 1 << 20;

impl<'c> Lower<'c> {
    /// Make the steps of the whole expression, and give the register of its value. `None` if there is something in
    /// it that needs a tree. This and the lexer are of no use then.
    pub(crate) fn direct(&mut self, lexer: &mut Lexer<'c>) -> Option<u32> {
        let mut waits: Waits<'c> = Stack::new(Wait { what: What::Bracket, holds: 0, commas: 0 });
        (self.first, self.registers) = (VARIABLES, VARIABLES);
        let mut token = lexer.next().ok()??;
        loop {
            // Here a value has to come, or what may stand before one.
            let mut next = None;
            match token {
                Token::Int(int) => self.push_cell(Cell::int(int)),
                Token::Float(float) => self.push_cell(Cell::float(float)),
                Token::Boolean(boolean) => self.push_cell(Cell::boolean(boolean)),
                Token::Text(text) => self.push_text(text),
                Token::Slot(slot) => self.slot(slot),
                Token::Template(text, first) => self.template(text, first).ok()?,
                Token::Minus | Token::Not => {
                    let operator = if matches!(token, Token::Not) { Unary::Not } else { Unary::Neg };
                    let before = waits.last().map_or(0, |wait| wait.holds);
                    waits.push(Wait { what: What::Unary(operator), holds: before.max(Kind::Unary(operator).precedence()), commas: 0 });
                    token = lexer.next().ok()??;
                    continue;
                }
                Token::Open => {
                    waits.push(Wait { what: What::Bracket, holds: 0, commas: 0 });
                    token = lexer.next().ok()??;
                    continue;
                }
                Token::Word(name) => {
                    let name = lexer.plain_name(name)?;
                    let after = lexer.next().ok()?;
                    match after {
                        Some(Token::Open) => {
                            waits.push(Wait { what: self.called(name)?, holds: 0, commas: 0 });
                            token = lexer.next().ok()??;
                            if !matches!(token, Token::Close) {
                                continue;
                            }
                            // `f()` calls it with the empty value.
                            self.push_cell(Cell::EMPTY);
                            next = Some(token);
                        }
                        Some(after) if after.starts_value() => return None,
                        None => {
                            self.read(name)?;
                            return self.finish(&mut waits);
                        }
                        after => {
                            self.read(name)?;
                            next = after;
                        }
                    }
                }
                _ => return None,
            }
            // Here a value has ended.
            let mut is_list = false;
            loop {
                let after = match next.take() {
                    Some(after) => after,
                    None => match lexer.next().ok()? {
                        Some(after) => after,
                        None => return self.finish(&mut waits),
                    },
                };
                let operator = match after {
                    Token::Binary(operator) => operator,
                    Token::Minus => Binary::Sub,
                    Token::Comma => {
                        self.apply(&mut waits, 1)?;
                        waits.last_mut()?.commas += 1;
                        break;
                    }
                    Token::Close => {
                        self.apply(&mut waits, 1)?;
                        let Wait { what, commas, .. } = waits.pop()?;
                        is_list = self.close(what, commas, is_list)?;
                        continue;
                    }
                    _ => return None,
                };
                let holds = Kind::Binary(operator).precedence();
                self.apply(&mut waits, holds)?;
                waits.push(Wait { what: What::Binary(self.compiler.operator(operator)), holds, commas: 0 });
                break;
            }
            token = lexer.next().ok()??;
        }
    }

    /// Make the steps of the operators that hold their values at least as tightly as this.
    #[inline]
    fn apply(&mut self, waits: &mut Waits<'c>, holds: u16) -> Option<()> {
        while let Some(wait) = waits.last().filter(|wait| wait.holds >= holds) {
            match wait.what {
                // Of these a part may be skipped.
                What::Binary(Binary::AndThen | Binary::OrElse) => return None,
                What::Binary(operator) => self.work(operator.into(), Builtin::If, 2).ok()?,
                What::Unary(Unary::Neg) => self.work(Code::Neg, Builtin::If, 1).ok()?,
                What::Unary(Unary::Not) => self.work(Code::Not, Builtin::If, 1).ok()?,
                _ => return None,
            }
            waits.pop();
        }
        Some(())
    }

    /// Make what is in a pair of brackets a value, and say whether that is a list.
    fn close(&mut self, what: What<'c>, commas: u32, is_list: bool) -> Option<bool> {
        let values = commas as usize + 1;
        match what {
            What::Bracket if commas == 0 => return Some(is_list),
            What::Bracket => {
                self.list(values).ok()?;
                return Some(true);
            }
            // A list is the arguments themselves, and is not made then.
            What::Builtin(_) if is_list && commas == 0 => return None,
            What::Builtin(function) => self.call(function, values, commas > 0).ok()?,
            What::Custom(function) => {
                if commas > 0 {
                    self.list(values).ok()?;
                }
                self.call_custom(function);
            }
            What::Late(name) => {
                if commas > 0 {
                    self.list(values).ok()?;
                }
                self.call_late(name);
            }
            What::Binary(_) | What::Unary(_) => return None,
        }
        Some(false)
    }

    fn finish(&mut self, waits: &mut Waits<'c>) -> Option<u32> {
        self.apply(waits, 1)?;
        waits.is_empty().then(|| self.operand())
    }

    /// What a call of this name calls.
    fn called(&self, name: &'c str) -> Option<What<'c>> {
        let compiler = self.compiler;
        if let Some(function) = compiler.functions.iter().rposition(|function| function.name() == name) {
            return Some(What::Custom(function));
        }
        match compiler.builtin(name) {
            // Of this too.
            Some(Builtin::If) if compiler.short_circuit => None,
            Some(function) => Some(What::Builtin(function)),
            None if compiler.strict && !compiler.late_names.contains(&name) => None,
            None => Some(What::Late(name)),
        }
    }

    /// Read a name: a slot, or a variable of the evaluation's caller.
    #[inline]
    fn read(&mut self, name: &'c str) -> Option<()> {
        let variable = match self.known(name) {
            Some(variable) => variable,
            None => match self.slot_of(name) {
                Some(slot) => {
                    self.slot(slot);
                    return Some(());
                }
                None if !self.compiler.constants.is_empty() && self.constant_of(name).is_some() => {
                    self.push_known(self.constant_of(name)?);
                    return Some(());
                }
                None if self.compiler.strict && !self.compiler.late_names.contains(&name) => return None,
                None => self.variable(name, false),
            },
        };
        if variable >= VARIABLES {
            return None;
        }
        self.read_variable(variable).ok()
    }
}
