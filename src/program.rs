//! What a compiled expression is: a list of steps in the order they are evaluated.
//!
//! Every value that a step reads or writes is in a register, so that a step finds its operands without
//! asking what they are, nothing is copied to be compared or calculated with, and nothing recurses. The
//! registers are, in this order: the variables, what steps leave for later steps, the slots that are read,
//! and the constants. The last two are filled before the first step.

use crate::builtin::Builtin;
use crate::cell::{Cell, Few, Registers, Tag};
use crate::compiler::Compiler;
use crate::error::{Error, Span};
use crate::floats::Floats;
use crate::function::Function;
use crate::identifier::{identifiers, Identifier};
use crate::members::Members;
use crate::syntax::Syntax;
use crate::token::{Binary, Source};
use crate::value::Value;
use crate::MAX_NESTING;
use std::sync::OnceLock;

/// What a step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    /// Work on `a` and `b`. The operators are those of [`Binary`].
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    And,
    Or,
    FloatDiv,
    AndThen,
    OrElse,
    DecimalAdd,
    DecimalSub,
    DecimalMul,
    DecimalDiv,
    DecimalRem,
    DecimalPow,
    DecimalFloatDiv,
    /// Work on `a`.
    Neg,
    Not,
    Copy,
    /// Call a function with `a`.
    Call,
    /// Call a function whose argument is written as a list, which is then never built. The members are `a`
    /// and `b`,
    CallTwo,
    /// or the `b` operands from place `a` in [`Program::operands`].
    CallMany,
    /// Whether the list `a` has the member `b`.
    Contains,
    /// Whether what the function makes of `a`, which is the same in lower or in upper case, is `b`. It is not
    /// made for that.
    CaseIs,
    CaseIsNot,
    /// Whether the regular expression that was compiled with the expression as number `b` matches `a`.
    #[cfg_attr(not(feature = "regex"), allow(dead_code))]
    Matches,
    /// The value of slot `b`, or constant `b`, for a step that may be skipped.
    Slot,
    Constant,
    /// Make sure that the variable `to` has a value.
    Load,
    /// The member of the first operand at the index that the second is, the member of that at the index
    /// that the third is, and so on.
    Index,
    /// Give the variable `to` the value `a`.
    Assign,
    /// Go on at `b` unless `a` is true.
    Unless,
    /// Go on at `b` with this as the result if `a` is it. The first is `&&`, which stops at a false left,
    /// and the second is `||`.
    IfFalse,
    IfTrue,
    /// Go on at `b`.
    Jump,
    /// Call a function with `a` that makes a string. This and what follows is always work for a
    /// [`Frame`](crate::frame::Frame).
    Make,
    /// Replace what number `b` matches. There are three operands from place `a`.
    #[cfg_attr(not(feature = "regex"), allow(dead_code))]
    Replace,
    /// A call with `a` of the caller's function at place `b` in [`Extra::functions`].
    Custom,
    /// A call with `a` of a function that the evaluation's caller may have, by its name in [`Extra::late`].
    Late,
    /// A list of many operands.
    Tuple,
    /// The text of many operands, one after the other.
    Join,
    /// An assignment to a name that is only known now: the one at `b` in [`Extra::named`].
    AssignNamed,
    /// Ask the evaluation's caller for the variable `to`, whether it has a value or not. Only [`Program::asking`] has it.
    LoadAgain,
    /// The error at `b` in [`Extra::failures`]. An expression that is wrong is one when it is evaluated,
    /// where the mistake is, unless its compiler is strict.
    Fail,
}

/// The operators, in the order of the codes.
const OPERATORS: [(Code, Binary); 24] = [
    (Code::Add, Binary::Add),
    (Code::Sub, Binary::Sub),
    (Code::Mul, Binary::Mul),
    (Code::Div, Binary::Div),
    (Code::Rem, Binary::Rem),
    (Code::Pow, Binary::Pow),
    (Code::Eq, Binary::Eq),
    (Code::Ne, Binary::Ne),
    (Code::Gt, Binary::Gt),
    (Code::Lt, Binary::Lt),
    (Code::Ge, Binary::Ge),
    (Code::Le, Binary::Le),
    (Code::And, Binary::And),
    (Code::Or, Binary::Or),
    (Code::FloatDiv, Binary::FloatDiv),
    (Code::AndThen, Binary::AndThen),
    (Code::OrElse, Binary::OrElse),
    (Code::DecimalAdd, Binary::DecimalAdd),
    (Code::DecimalSub, Binary::DecimalSub),
    (Code::DecimalMul, Binary::DecimalMul),
    (Code::DecimalDiv, Binary::DecimalDiv),
    (Code::DecimalRem, Binary::DecimalRem),
    (Code::DecimalPow, Binary::DecimalPow),
    (Code::DecimalFloatDiv, Binary::DecimalFloatDiv),
];

const _: () = {
    let mut at = 0;
    while at < OPERATORS.len() {
        assert!(OPERATORS[at].0 as usize == at && OPERATORS[at].1 as usize == at);
        at += 1;
    }
};

impl From<Binary> for Code {
    fn from(operator: Binary) -> Self {
        OPERATORS[operator as usize].0
    }
}

/// The operator of a code by its number.
pub(crate) fn operator(code: u16) -> Option<Binary> {
    OPERATORS.get(code as usize).map(|(_, operator)| *operator)
}

impl Code {
    pub(crate) fn operator(self) -> Option<Binary> {
        operator(self as u16)
    }

    /// Whether it always makes a string or a list, or asks the host.
    #[inline(always)]
    pub(crate) fn makes(self) -> bool {
        self as u8 >= Code::Make as u8
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub code: Code,
    pub function: Builtin,
    pub to: u32,
    pub a: u32,
    pub b: u32,
}

/// Four of them fit into a line of the processor's cache.
const _: () = assert!(std::mem::size_of::<Step>() == 16);

/// An assignment to a name that the expression makes: `("a" + "b") += 1`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Named {
    pub operator: Option<Binary>,
    /// The registers of both.
    pub name: u32,
    pub value: u32,
}

/// What few expressions have.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extra {
    /// The caller's functions, one for each call.
    pub functions: Vec<Function>,
    /// The names that are looked up at each evaluation, one for each time that they are.
    pub late: Vec<Box<str>>,
    pub named: Vec<Named>,
    /// Names that nothing can be assigned to, for [`Code::AssignNamed`].
    pub fixed: Vec<Box<str>>,
    pub failures: Vec<Error>,
    /// Where each step is in the text and then the end, if errors are to say it.
    pub spans: Vec<Span>,
    /// How to find the members of the long lists in [`Program::texts`], for those that are searched, by their numbers there.
    pub members: Vec<(usize, Members)>,
    /// The regular expressions that are part of the expression.
    #[cfg(feature = "regex")]
    pub patterns: Vec<regex::Regex>,
}

impl Extra {
    pub(crate) fn is_empty(&self) -> bool {
        #[cfg(feature = "regex")]
        if !self.patterns.is_empty() {
            return false;
        }
        let Self { functions, late, named, fixed, failures, spans, members, .. } = self;
        let names = late.is_empty() && named.is_empty() && fixed.is_empty();
        names && functions.is_empty() && failures.is_empty() && spans.is_empty() && members.is_empty()
    }
}

/// What an evaluation has to know beside its steps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Setup {
    /// The most bytes of strings and lists that it may build in all.
    pub max_built: usize,
    /// The most of them that there may be at one time, beside what the values given take.
    pub max_held: usize,
    /// The most lists inside each other.
    pub max_nesting: usize,
    /// Whether an assignment may change the type of a variable.
    pub untyped: bool,
    /// Whether `+` joins a string with any other value.
    pub joins: bool,
    /// Whether the expression has enough lists, or gets values from others that may have them, to put more
    /// than `max_nesting` inside each other.
    pub deep: bool,
}

/// A variable that the expression assigns to, or whose value comes from the caller of the evaluation. Its register
/// is the one of its own number.
#[derive(Clone, Debug)]
pub(crate) struct Variable {
    pub name: Box<str>,
    /// The slot it starts from, if the compiler was given its name.
    pub slot: Option<u32>,
    /// Whether the expression may assign to it.
    pub assigned: bool,
    /// How often the expression reads it.
    pub reads: u32,
}

/// A slot that is read before the first step, and the register for its value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Input {
    pub slot: u32,
    pub to: u32,
}

/// A variable that the caller of the evaluation has is read again after something was assigned. A [`Store`] with rules
/// of its own may give another value then.
///
/// [`Store`]: crate::Store
#[derive(Clone, Copy, Debug)]
pub(crate) struct Again {
    /// The step before which that is, the variable, and its place in the text.
    pub step: u32,
    pub variable: u32,
    pub span: Span,
}

/// Programs that need no more registers than this are ready to run: see [`Constants::Few`].
pub(crate) const FEW: usize = 16;

/// The numbers and booleans that an expression writes, and where in [`Program::texts`] its strings and lists
/// are.
#[derive(Clone, Debug)]
pub(crate) enum Constants {
    /// The registers of an evaluation as it starts, but for the slots.
    Few(Few<FEW>),
    /// All of them, and how many of the first have registers, the last there are.
    Many(Box<[Cell]>, usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Program {
    /// What it was compiled from: the text, where the slots are in it, whether square brackets are more than parts of
    /// names, and whether `1_000` is a number.
    pub text: Box<str>,
    pub slots: Box<[(u32, u32)]>,
    pub square: bool,
    pub rust_numbers: bool,
    pub steps: Box<[Step]>,
    /// The register of the result.
    pub end: u32,
    pub inputs: Box<[Input]>,
    pub constants: Constants,
    /// The strings and lists that the expression writes.
    pub texts: Box<[Value<'static>]>,
    pub operands: Box<[u32]>,
    pub variables: Box<[Variable]>,
    /// How many slots an evaluation must give.
    pub needs: usize,
    /// The registers that steps write, and all of them.
    pub written: usize,
    pub registers: usize,
    pub setup: Setup,
    pub extra: Option<Box<Extra>>,
    /// The same for slots that are all floats, made when it is first needed. `None` if there is something
    /// in it that floats cannot do.
    pub floats: OnceLock<Option<Box<Floats>>>,
    pub again: Box<[Again]>,
    /// The program with a step for each of `again`, made when it is first needed.
    pub asking: OnceLock<Box<Program>>,
}

impl Setup {
    pub(crate) fn too_deep(&self) -> Error {
        match self.max_nesting {
            MAX_NESTING => Error::TooDeep,
            most => Error::TooNested(most),
        }
    }
}

impl Program {
    pub(crate) fn extra(&self) -> &Extra {
        self.extra.as_deref().expect("a step that needs them was made with them")
    }

    /// The operands of a step that takes any number.
    pub(crate) fn many(&self, step: Step) -> &[u32] {
        let n = if step.code == Code::Replace { 3 } else { step.b as usize };
        &self.operands[step.a as usize..][..n]
    }

    /// The constants that have registers, and those.
    pub(crate) fn loaded(&self) -> impl Iterator<Item = (usize, Cell)> + '_ {
        let (few, many) = match &self.constants {
            Constants::Few(few) => (Some(few), &[][..]),
            Constants::Many(all, loaded) => (None, &all[..*loaded]),
        };
        let few = few.into_iter().flat_map(|few| (self.written..self.registers).map(|at| (at, few.get(at as u32))));
        few.chain((self.registers - many.len()..).zip(many.iter().copied()))
    }

    /// The slots that are read, in the order they are.
    pub(crate) fn reads(&self) -> impl Iterator<Item = usize> + '_ {
        let later = self.steps.iter().filter(|step| step.code == Code::Slot).map(|step| step.b);
        self.inputs.iter().map(|input| input.slot).chain(later).map(|slot| slot as usize)
    }

    /// A compiler that reads the text as the one that compiled it, and the text.
    fn again(&self) -> (Compiler<'static>, Source<'_>) {
        let compiler = Compiler {
            max_operators: usize::MAX,
            max_code_len: usize::MAX,
            square_brackets: self.square,
            rust_numbers: self.rust_numbers,
            ..Compiler::new()
        };
        (compiler, Source { text: &self.text, slots: &self.slots })
    }

    pub(crate) fn identifiers(&self) -> Vec<Identifier> {
        let (compiler, source) = self.again();
        // The text was compiled, so there is no mistake in it.
        identifiers(&compiler, source).unwrap_or_default()
    }

    pub(crate) fn syntax(&self) -> Syntax {
        let (compiler, source) = self.again();
        Syntax::new(&compiler.locate_errors(), source)
    }

    /// The program for a store with rules of its own.
    pub(crate) fn asking(&self) -> &Program {
        if self.again.is_empty() {
            return self;
        }
        self.asking.get_or_init(|| {
            let mut program = Program { again: Box::default(), floats: OnceLock::new(), asking: OnceLock::new(), ..self.clone() };
            let mut steps = Vec::with_capacity(self.steps.len() + self.again.len());
            let mut spans = Vec::new();
            // Where each step is now. A jump to a step goes to what is put before it.
            let mut places = Vec::with_capacity(self.steps.len() + 1);
            let mut again = self.again.iter().peekable();
            let old = self.extra.as_ref().map_or(&[][..], |extra| &extra.spans);
            for at in 0..=self.steps.len() {
                places.push(steps.len() as u32);
                while let Some(Again { variable, span, .. }) = again.next_if(|again| again.step as usize == at) {
                    steps.push(Step { code: Code::LoadAgain, function: Builtin::If, to: *variable, a: 0, b: 0 });
                    spans.push(*span);
                }
                steps.extend(self.steps.get(at));
                spans.extend(old.get(at));
            }
            for step in &mut steps {
                if matches!(step.code, Code::Jump | Code::Unless | Code::IfFalse | Code::IfTrue) {
                    step.b = places[step.b as usize];
                }
            }
            program.steps = steps.into();
            if let (Some(extra), false) = (&mut program.extra, old.is_empty()) {
                extra.spans = spans;
            }
            Box::new(program)
        })
    }

    /// Whether an evaluation may assign to anything.
    pub(crate) fn assigns(&self) -> bool {
        self.steps.iter().any(|step| matches!(step.code, Code::Assign | Code::AssignNamed))
    }

    /// The list that a cell stands for and how to find its members, if it is a long one that the expression writes.
    pub(crate) fn members(&self, list: Cell) -> Option<(&[Value<'static>], &Members)> {
        if list.tag != Tag::Constant {
            return None;
        }
        let all = &self.extra.as_deref()?.members;
        let (at, members) = &all[all.binary_search_by_key(&(list.bits as usize), |(at, _)| *at).ok()?];
        match &self.texts[*at] {
            Value::Tuple(list) => Some((list, members)),
            _ => None,
        }
    }

    /// Whether a register is that of a variable.
    pub(crate) fn is_variable(&self, register: u32) -> bool {
        (register as usize) < self.variables.len()
    }
}
