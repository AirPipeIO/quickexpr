//! What a compiler's settings change in the tree of an expression. The steps that are made of it then
//! need no settings.

use crate::builtin::Builtin;
use crate::compiler::Compiler;
use crate::error::Error;
use crate::token::{Binary, Lexer};
use crate::tree::{Kind, Tree};

impl Compiler<'_> {
    /// Put what the settings ask for into the tree.
    pub(crate) fn apply(&self, tree: &mut Tree, lexer: &Lexer<'_>) {
        if self.functions.is_empty() && !self.float_division && !self.short_circuit && !self.decimal {
            return;
        }
        for at in 0..tree.nodes.len() as u32 {
            let node = tree[at];
            tree[at].kind = match node.kind {
                Kind::Binary(operator) if node.count == 2 => Kind::Binary(self.operator(operator)),
                Kind::Assign(Some(operator)) => match (self.operator(operator), tree.first(at)) {
                    // `a &&= b` is `a = a && b`.
                    (lazy @ (Binary::AndThen | Binary::OrElse), Some(target)) if node.count == 2 => {
                        let (Kind::Write(name), Some(value)) = (tree[target].kind, tree.next(target)) else { continue };
                        let read = tree.add_at(target, Kind::Read(name));
                        let both = tree.add_at(at, Kind::Binary(lazy));
                        tree.set_kids(both, &[read, value]);
                        tree.set_kids(at, &[target, both]);
                        Kind::Assign(None)
                    }
                    (operator, _) => Kind::Assign(Some(operator)),
                },
                Kind::Call(name) => match self.functions.iter().rposition(|f| f.name() == lexer.name(name)) {
                    Some(function) => Kind::Custom(function as u32),
                    None if self.short_circuit && lexer.name(name) == "if" && self.has("if") => match tree.argument_list(at) {
                        Some(list) if tree[list].count == 3 => {
                            tree.take_kids(at, list);
                            Kind::If
                        }
                        _ => continue,
                    },
                    None => continue,
                },
                _ => continue,
            };
        }
    }

    #[inline]
    pub(crate) fn operator(&self, operator: Binary) -> Binary {
        let operator = match operator {
            Binary::Div if self.float_division => Binary::FloatDiv,
            Binary::And if self.short_circuit => Binary::AndThen,
            Binary::Or if self.short_circuit => Binary::OrElse,
            operator => operator,
        };
        if self.decimal {
            operator.decimal()
        } else {
            operator
        }
    }

    /// Whether the language's function of this name can be called.
    fn has(&self, name: &str) -> bool {
        self.builtins.map_or(true, |names| names.contains(&name))
    }

    /// The language's function of this name, as the settings want it.
    pub(crate) fn builtin(&self, name: &str) -> Option<Builtin> {
        let function = match Builtin::by_name(name) {
            Some(function) => Some(function).filter(|_| self.has(name)),
            None if self.short_names => ["math::", "str::"].iter().find_map(|module| {
                let long = format!("{module}{name}");
                Builtin::by_name(&long).filter(|_| self.has(name) || self.has(&long))
            }),
            None => None,
        }?;
        Some(match function {
            Builtin::Min if self.integer_min_max => Builtin::IntegerMin,
            Builtin::Max if self.integer_min_max => Builtin::IntegerMax,
            Builtin::Len if self.characters => Builtin::LenOfCharacters,
            Builtin::Substring if self.characters => Builtin::SubstringOfCharacters,
            function => function,
        })
    }

    /// The first mistake that no evaluation can get past, whether it would reach it or not. `known` says
    /// whether a name can have a value.
    pub(crate) fn mistakes(&self, tree: &Tree, lexer: &Lexer<'_>, known: impl Fn(&str) -> bool) -> Result<(), Error> {
        for (at, node) in tree.nodes.iter().enumerate() {
            let takes = |expected: u32| match node.count == expected {
                true => Ok(()),
                false => Err(Error::MissingOperand { expected: expected as usize, actual: node.count as usize }),
            };
            let checked = match node.kind {
                Kind::Read(name) if !known(lexer.name(name)) => Err(unknown(lexer.name(name))),
                Kind::Call(name) if self.builtin(lexer.name(name)).is_none() && !self.late_names.contains(&lexer.name(name)) => {
                    Err(Error::UnknownFunction(lexer.name(name).into()))
                }
                Kind::Assign(_) if self.read_only => Err(Error::ReadOnly),
                Kind::Unary(_) | Kind::Call(_) | Kind::Custom(_) => takes(1),
                Kind::Binary(_) | Kind::Assign(_) | Kind::Index => takes(2),
                _ => Ok(()),
            };
            checked.map_err(|e| tree.span(at as u32).locate(e))?;
        }
        Ok(())
    }
}

/// Whether a word starts as a number does, and so was meant as one if nothing has that name.
pub(crate) fn is_like_a_number(word: &str) -> bool {
    word.trim_start_matches('.').starts_with(|c: char| c.is_ascii_digit())
}

/// The error for a word that is no name.
pub(crate) fn unknown(word: &str) -> Error {
    match is_like_a_number(word) {
        true => Error::InvalidNumber(word.into()),
        false => Error::UnknownVariable(word.into()),
    }
}

impl Tree {
    /// The list that is the whole argument of a call: `f(1, 2)`, `f((1, 2))`.
    pub(crate) fn argument_list(&self, call: u32) -> Option<u32> {
        let mut at = call;
        while let Some(only) = self.only(at) {
            at = only;
            match self[at].kind {
                Kind::Group => {}
                Kind::Tuple => return Some(at),
                _ => return None,
            }
        }
        None
    }
}
