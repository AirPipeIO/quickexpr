//! The names in an expression.

use crate::compiler::Compiler;
use crate::error::Error;
use crate::token::{Lexer, Source, Token};
use std::ops::Range;

/// A name in an expression, from [`Expr::identifiers`](crate::Expr::identifiers).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Identifier {
    /// The name.
    pub name: String,
    /// What the expression does with it.
    pub role: Role,
    /// The bytes of the text where it is.
    pub position: Range<usize>,
}

/// What an expression does with a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// It reads the variable.
    Read,
    /// It assigns to the variable: `a = 1`, or `a += 1`, which reads it as well.
    Assign,
    /// It calls the function, one of the language or another.
    Call,
}

/// The names in a text, in order, up to the first mistake.
pub(crate) fn identifiers(compiler: &Compiler<'_>, source: Source<'_>) -> Result<Vec<Identifier>, Error> {
    let mut lexer = Lexer::new(compiler, source);
    let mut all = Vec::new();
    // A name whose role depends on what follows it.
    let mut open: Option<Identifier> = None;
    loop {
        let token = lexer.next()?;
        if let Some(mut identifier) = open.take() {
            identifier.role = match token {
                Some(Token::Assign(_)) => Role::Assign,
                Some(token) if token.starts_value() => Role::Call,
                _ => Role::Read,
            };
            all.push(identifier);
        }
        match token {
            None => return Ok(all),
            Some(Token::Word(name)) => {
                open = Some(Identifier { name: lexer.name(name).into(), role: Role::Read, position: lexer.start..lexer.end });
            }
            Some(_) => {}
        }
    }
}

impl Compiler<'_> {
    /// The same expression with other names: `rename` gives a new one for each that is to change.
    ///
    /// The text between the names stays as it is. A new name that is none, such as `a b` or `1`, is an
    /// [`Error::InvalidName`].
    ///
    /// ```
    /// use quickexpr::{Compiler, Role};
    ///
    /// let text = "price * qty /* as sold */ + min(fee, 5)";
    /// let renamed = Compiler::new().rename(text, |identifier| match identifier.role {
    ///     Role::Call => None,
    ///     _ => Some(format!("order.{}", identifier.name)),
    /// })?;
    /// assert_eq!(renamed, "order.price * order.qty /* as sold */ + min(order.fee, 5)");
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn rename(&self, text: &str, mut rename: impl FnMut(&Identifier) -> Option<String>) -> Result<String, Error> {
        let mut renamed = String::with_capacity(text.len());
        let mut end = 0;
        for identifier in identifiers(self, Source::plain(text)?)? {
            let Some(name) = rename(&identifier) else { continue };
            if !self.is_name(&name) {
                return Err(Error::InvalidName(name.into()));
            }
            renamed.push_str(&text[end..identifier.position.start]);
            renamed.push_str(&name);
            end = identifier.position.end;
        }
        renamed.push_str(&text[end..]);
        Ok(renamed)
    }

    /// Whether an expression can use this text as a name.
    fn is_name(&self, name: &str) -> bool {
        let Ok(source) = Source::plain(name) else { return false };
        let compiler = Compiler { max_code_len: usize::MAX, ..*self };
        let mut lexer = Lexer::new(&compiler, source);
        matches!(lexer.next(), Ok(Some(Token::Word(_)))) && lexer.start == 0 && lexer.end == name.len() && !name.contains("/*")
    }
}
