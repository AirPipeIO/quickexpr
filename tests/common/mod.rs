//! A test case as data: an expression, the values it reads, and the exact answer. Nothing here
//! names a crate, so `compare/` can put the same cases to evalexpr.
#![allow(dead_code)]

/// An expected value.
#[derive(Clone, Copy, Debug)]
pub enum Lit {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(&'static str),
    Tuple(&'static [Lit]),
    Empty,
}

/// The type the caller asks the result to be. `Number` takes an integer as a float.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Any,
    String,
    Int,
    Float,
    Number,
    Bool,
    Tuple,
    Empty,
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub expr: &'static str,
    pub names: &'static [(&'static str, Lit)],
    pub kind: Kind,
    /// The value, or the text of the error.
    pub want: Result<Lit, &'static str>,
}

impl Case {
    /// The values the expression can read by name.
    pub const fn with(self, names: &'static [(&'static str, Lit)]) -> Self {
        Self { names, ..self }
    }
}

pub const fn ok(expr: &'static str, want: Lit) -> Case {
    ok_as(Kind::Any, expr, want)
}
pub const fn ok_as(kind: Kind, expr: &'static str, want: Lit) -> Case {
    Case { expr, names: &[], kind, want: Ok(want) }
}
pub const fn err(expr: &'static str, text: &'static str) -> Case {
    err_as(Kind::Any, expr, text)
}
pub const fn err_as(kind: Kind, expr: &'static str, text: &'static str) -> Case {
    Case { expr, names: &[], kind, want: Err(text) }
}

/// A named list of cases.
pub type Group = (&'static str, &'static [Case]);
