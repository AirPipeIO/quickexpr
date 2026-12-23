//! What a compiler's settings change in the tree of an expression. The steps that are made of it then
//! need no settings.

use crate::builtin::Builtin;
use crate::compiler::Compiler;
use crate::error::Error;
use crate::token::Binary;
use crate::tree::{Kind, Tree};

impl Compiler<'_> {
    /// Put what the settings ask for into the tree.
    pub(crate) fn apply(&self, tree: &mut Tree) {
        if self.functions.is_empty() && !self.float_division && !self.short_circuit {
            return;
        }
        for at in 0..tree.nodes.len() {
            let kids = tree[at].kids();
            let kind = match &tree[at].kind {
                Kind::Binary(operator) if kids.len() == 2 => Kind::Binary(self.operator(*operator)),
                Kind::Assign(Some(operator)) => match (self.operator(*operator), kids) {
                    // `a &&= b` is `a = a && b`.
                    (lazy @ (Binary::AndThen | Binary::OrElse), &[target, value]) => {
                        let Kind::Write(name) = &tree[target].kind else { continue };
                        let read = Kind::Read(name.clone());
                        let read = tree.add_at(target, read, tree[target].kids.clone());
                        let both = tree.add_at(at, Kind::Binary(lazy), [read, value].into());
                        tree.nodes[at].kids = [target, both].into();
                        Kind::Assign(None)
                    }
                    (Binary::FloatDiv, _) => Kind::Assign(Some(Binary::FloatDiv)),
                    _ => continue,
                },
                Kind::Call(name) => match self.functions.iter().rposition(|f| f.name() == name) {
                    Some(function) => Kind::Custom(function as u32),
                    None if self.short_circuit && name == "if" => match tree.argument_list(at) {
                        Some(list) if tree[list].kids().len() == 3 => {
                            tree.nodes[at].kids = tree[list].kids.clone();
                            Kind::If
                        }
                        _ => continue,
                    },
                    None => continue,
                },
                _ => continue,
            };
            tree.nodes[at].kind = kind;
        }
    }

    fn operator(&self, operator: Binary) -> Binary {
        match operator {
            Binary::Div if self.float_division => Binary::FloatDiv,
            Binary::And if self.short_circuit => Binary::AndThen,
            Binary::Or if self.short_circuit => Binary::OrElse,
            operator => operator,
        }
    }

    /// The first mistake that no evaluation can get past, whether it would reach it or not. `known` says
    /// whether a name can have a value.
    pub(crate) fn check(&self, tree: &Tree, known: impl Fn(&str) -> bool) -> Result<(), Error> {
        for (at, node) in tree.nodes.iter().enumerate() {
            let given = node.kids().len();
            let takes = |expected: usize| match given == expected {
                true => Ok(()),
                false => Err(Error::MissingOperand { expected, actual: given }),
            };
            let checked = match &node.kind {
                Kind::Read(name) if !known(name) => Err(unknown(name)),
                Kind::Call(name) if Builtin::by_name(name).is_none() => Err(Error::UnknownFunction(name.as_str().into())),
                Kind::Assign(_) if self.read_only => Err(Error::ReadOnly),
                Kind::Unary(_) | Kind::Call(_) | Kind::Custom(_) => takes(1),
                Kind::Binary(_) | Kind::Assign(_) | Kind::Index => takes(2),
                _ => Ok(()),
            };
            checked.map_err(|e| tree.span(at).locate(e))?;
        }
        Ok(())
    }
}

/// The error for a word that is no name: one that starts as a number does was meant as one.
pub(crate) fn unknown(word: &str) -> Error {
    match word.trim_start_matches('.').starts_with(|c: char| c.is_ascii_digit()) {
        true => Error::InvalidNumber(word.into()),
        false => Error::UnknownVariable(word.into()),
    }
}

impl Tree {
    /// The list that is the whole argument of a call: `f(1, 2)`, `f((1, 2))`.
    pub(crate) fn argument_list(&self, call: usize) -> Option<usize> {
        let mut at = call;
        while let [only] = self[at].kids() {
            at = *only;
            match self[at].kind {
                Kind::Group => {}
                Kind::Tuple => return Some(at),
                _ => return None,
            }
        }
        None
    }
}
