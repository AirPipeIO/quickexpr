//! What the targets share: any value, and a compiler with any settings.

use arbitrary::Arbitrary;
use quickexpr::{Compiler, Error, Function, Value};
use std::sync::OnceLock;

/// The names that have slots, and with them those that the texts in `corpus/` use.
pub const NAMES: [&str; 4] = ["a", "b", "text", "list"];

const CONSTANTS: [(&str, Value<'static>); 2] = [("pi", Value::Float(std::f64::consts::PI)), ("b", Value::Int(7))];

fn functions() -> &'static [Function] {
    static FUNCTIONS: OnceLock<Vec<Function>> = OnceLock::new();
    FUNCTIONS.get_or_init(|| {
        vec![
            Function::new("same", |v| Ok(v.clone().into_owned())),
            Function::typed("join", |left: &str, right: String| format!("{left}{right}")),
            Function::typed("half", |x: f64| if x < 0.0 { Err("no half of that") } else { Ok(x / 2.0) }),
        ]
    })
}

/// A compiler with the settings that these bits stand for, and limits that keep an evaluation short.
pub fn compiler(bits: u32) -> Compiler<'static> {
    let mut compiler = if bits & 1 == 0 { Compiler::new() } else { Compiler::evalexpr_11() }.max_held_bytes(1 << 22);
    let mut on = |bit: u32, set: fn(Compiler<'static>) -> Compiler<'static>| {
        if bits >> bit & 1 == 1 {
            compiler = set(compiler);
        }
    };
    on(1, Compiler::float_division);
    on(2, Compiler::short_circuit);
    on(3, Compiler::square_brackets);
    on(4, Compiler::decimal);
    on(5, Compiler::join_values);
    on(6, Compiler::characters);
    on(7, Compiler::rust_numbers);
    on(8, Compiler::untyped_variables);
    on(9, Compiler::strict);
    on(10, Compiler::locate_errors);
    on(11, Compiler::short_names);
    on(12, Compiler::read_only);
    on(13, |c| c.names(&NAMES));
    on(14, |c| c.functions(functions()));
    on(15, |c| c.constants(&CONSTANTS));
    on(16, |c| c.builtins(&["len", "min", "str::from", "math::sqrt"]));
    on(17, |c| c.late_names(&["list", "late"]));
    on(18, |c| c.max_nesting(3));
    on(19, |c| c.max_built_bytes(1000));
    compiler
}

/// Any value, with few lists inside each other.
#[derive(Arbitrary, Clone, Debug)]
pub enum Any {
    Int(i64),
    Small(i8),
    Float(f64),
    Tenths(i16),
    Boolean(bool),
    Text(String),
    List(Vec<Any>),
    Empty,
}

impl Any {
    pub fn value(&self) -> Value<'_> {
        match self {
            Any::Int(int) => Value::Int(*int),
            Any::Small(int) => Value::Int((*int).into()),
            Any::Float(float) => Value::Float(*float),
            Any::Tenths(tenths) => Value::Float(f64::from(*tenths) / 10.0),
            Any::Boolean(boolean) => Value::Boolean(*boolean),
            Any::Text(text) => Value::from(text.as_str()),
            Any::List(list) => Value::Tuple(list.iter().map(Any::value).collect()),
            Any::Empty => Value::Empty,
        }
    }
}

/// What must be so for an error of an expression with this text.
pub fn check_error(error: &Error, text: &str) {
    if let Some(position) = error.position() {
        assert!(text.get(position).is_some(), "{error:?}");
    }
    let shown = error.show(text).to_string();
    assert!(shown.starts_with(&error.clone().without_position().to_string()));
}

/// Two results that are the same, also when they have `nan` in them.
pub fn check_same(left: &Result<Value<'_>, Error>, right: &Result<Value<'_>, Error>) {
    assert_eq!(format!("{left:?}"), format!("{right:?}"));
}
