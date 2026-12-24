//! The language tests of evalexpr 11.3.1 (`tests/integration.rs`), as data.
//!
//! evalexpr is copyright (c) 2019 Sebastian Schmidt, MIT licence: see `LICENSE` in this directory.
//! README.md says how its assertions map to these cases. Each expected answer is what evalexpr
//! 11.3.1 gives, word for word for an error; `compare/` checks that against the published crate.

use super::common::{err, err_as, ok, ok_as, Case, Group, Kind, Lit::*};

pub const UNARY_EXAMPLES: &[Case] = &[
    ok("3", Int(3)),
    ok("3.3", Float(3.3)),
    ok("true", Bool(true)),
    ok("false", Bool(false)),
    err("blub", "Variable identifier is not bound to anything by context: \"blub\"."),
    ok("-3", Int(-3)),
    ok("-3.6", Float(-3.6)),
    ok("----3", Int(3)),
    ok("1e0", Float(1.0)),
    ok("1e-0", Float(1.0)),
    ok("10e3", Float(10000.0)),
    ok("10e+3", Float(10000.0)),
    ok("10e-3", Float(0.01)),
];

pub const BINARY_EXAMPLES: &[Case] = &[
    ok("1+3", Int(4)),
    ok("3+1", Int(4)),
    ok("3-5", Int(-2)),
    ok("5-3", Int(2)),
    ok("5 / 4", Int(1)),
    ok("5 *3", Int(15)),
    ok("1.0+3", Float(4.0)),
    ok("3.0+1", Float(4.0)),
    ok("3-5.0", Float(-2.0)),
    ok("5-3.0", Float(2.0)),
    ok("5 / 4.0", Float(1.25)),
    ok("5.0 *3", Float(15.0)),
    ok("5.0 *-3", Float(-15.0)),
    ok("5.0 *- 3", Float(-15.0)),
    ok("5.0 * -3", Float(-15.0)),
    ok("5.0 * - 3", Float(-15.0)),
    ok("-5.0 *-3", Float(15.0)),
    ok("3+-1", Int(2)),
    ok("-3-5", Int(-8)),
    ok("-5--3", Int(-2)),
    ok("5e2--3", Float(503.0)),
    ok("-5e-2--3", Float(2.95)),
];

pub const ARITHMETIC_PRECEDENCE_EXAMPLES: &[Case] = &[
    ok("1+3-2", Int(2)),
    ok("3+1*5", Int(8)),
    ok("2*3-5", Int(1)),
    ok("5-3/3", Int(4)),
    ok("5 / 4*2", Int(2)),
    ok("1-5 *3/15", Int(0)),
    ok("15/7/2.0", Float(1.0)),
    ok("15.0/7/2", Float(1.0714285714285714)),
    ok("15.0/-7/2", Float(-1.0714285714285714)),
    ok("-15.0/7/2", Float(-1.0714285714285714)),
    ok("-15.0/7/-2", Float(1.0714285714285714)),
];

pub const BRACED_EXAMPLES: &[Case] = &[
    ok("(1)", Int(1)),
    ok("( 1.0 )", Float(1.0)),
    ok("( true)", Bool(true)),
    ok("( -1 )", Int(-1)),
    ok("-(1)", Int(-1)),
    ok("-(1 + 3) * 7", Int(-28)),
    ok("(1 * 1) - 3", Int(-2)),
    ok("4 / (2 * 2)", Int(1)),
    ok("7/(7/(7/(7/(7/(7)))))", Int(1)),
];

pub const MOD_EXAMPLES: &[Case] = &[ok("1 % 4", Int(1)), ok("6 % 4", Int(2)), ok("1 % 4 + 2", Int(3))];

pub const POW_EXAMPLES: &[Case] =
    &[ok("1 ^ 4", Float(1.0)), ok("6 ^ 4", Float(1296.0)), ok("1 ^ 4 + 2", Float(3.0)), ok("2 ^ (4 + 2)", Float(64.0))];

pub const BOOLEAN_EXAMPLES: &[Case] = &[
    ok("true && false", Bool(false)),
    ok("true && false || true && true", Bool(true)),
    ok("5 > 4 && 1 <= 1", Bool(true)),
    ok("5.0 <= 4.9 || !(4 > 3.5)", Bool(false)),
];

pub const WITH_CONTEXT: &[Case] = &[
    ok("tr", Bool(true)).with(&[
        ("tr", Bool(true)),
        ("fa", Bool(false)),
        ("five", Int(5)),
        ("six", Int(6)),
        ("half", Float(0.5)),
        ("zero", Int(0)),
    ]),
    ok("fa", Bool(false)).with(&[
        ("tr", Bool(true)),
        ("fa", Bool(false)),
        ("five", Int(5)),
        ("six", Int(6)),
        ("half", Float(0.5)),
        ("zero", Int(0)),
    ]),
    ok("tr && false", Bool(false)).with(&[
        ("tr", Bool(true)),
        ("fa", Bool(false)),
        ("five", Int(5)),
        ("six", Int(6)),
        ("half", Float(0.5)),
        ("zero", Int(0)),
    ]),
    ok("five + six", Int(11)).with(&[
        ("tr", Bool(true)),
        ("fa", Bool(false)),
        ("five", Int(5)),
        ("six", Int(6)),
        ("half", Float(0.5)),
        ("zero", Int(0)),
    ]),
    ok("five * half", Float(2.5)).with(&[
        ("tr", Bool(true)),
        ("fa", Bool(false)),
        ("five", Int(5)),
        ("six", Int(6)),
        ("half", Float(0.5)),
        ("zero", Int(0)),
    ]),
    ok("five < six && true", Bool(true)).with(&[
        ("tr", Bool(true)),
        ("fa", Bool(false)),
        ("five", Int(5)),
        ("six", Int(6)),
        ("half", Float(0.5)),
        ("zero", Int(0)),
    ]),
];

pub const BUILTIN_FUNCTIONS: &[Case] = &[
    ok("math::ln(2.718281828459045)", Float(1.0)),
    ok("math::log(9, 9)", Float(1.0)),
    ok("math::log2(2)", Float(1.0)),
    ok("math::log10(10)", Float(1.0)),
    ok("math::cos(0)", Float(1.0)),
    ok("math::acos(1)", Float(0.0)),
    ok("math::cosh(0)", Float(1.0)),
    ok("math::acosh(1)", Float(0.0)),
    ok("math::sin(0)", Float(0.0)),
    ok("math::asin(0)", Float(0.0)),
    ok("math::sinh(0)", Float(0.0)),
    ok("math::asinh(0)", Float(0.0)),
    ok("math::tan(0)", Float(0.0)),
    ok("math::atan(0)", Float(0.0)),
    ok("math::tanh(0)", Float(0.0)),
    ok("math::atanh(0)", Float(0.0)),
    ok("math::sqrt(25)", Float(5.0)),
    ok("math::cbrt(8)", Float(2.0)),
    ok("floor(1.1)", Float(1.0)),
    ok("floor(1.9)", Float(1.0)),
    ok("round(1.1)", Float(1.0)),
    ok("round(1.5)", Float(2.0)),
    ok("round(2.5)", Float(3.0)),
    ok("round(1.9)", Float(2.0)),
    ok("ceil(1.1)", Float(2.0)),
    ok("ceil(1.9)", Float(2.0)),
    ok("math::is_nan(1.0/0.0)", Bool(false)),
    ok("math::is_nan(0.0/0.0)", Bool(true)),
    ok("math::is_finite(1.0/0.0)", Bool(false)),
    ok("math::is_finite(0.0/0.0)", Bool(false)),
    ok("math::is_finite(0.0)", Bool(true)),
    ok("math::is_infinite(0.0/0.0)", Bool(false)),
    ok("math::is_infinite(1.0/0.0)", Bool(true)),
    ok("math::is_normal(1.0/0.0)", Bool(false)),
    ok("math::is_normal(0)", Bool(false)),
    ok("math::abs(15.4)", Float(15.4)),
    ok("math::abs(-15.4)", Float(15.4)),
    ok("math::abs(15)", Int(15)),
    ok("math::abs(-15)", Int(15)),
    ok("typeof(4.0, 3)", Str("tuple")),
    ok("typeof(4.0)", Str("float")),
    ok("typeof(4)", Str("int")),
    ok("typeof(\"\")", Str("string")),
    ok("typeof(true)", Str("boolean")),
    ok("typeof()", Str("empty")),
    ok("min(4.0, 3)", Int(3)),
    ok("max(4.0, 3)", Float(4.0)),
    ok("len(\"foobar\")", Int(6)),
    ok("len(\"a\", \"b\")", Int(2)),
    err("contains(1, 2, 3)", "Expected a Value::Tuple of length 2, but got Tuple([Int(1), Int(2), Int(3)])."),
    ok("contains((\"foo\", \"bar\"), \"bar\")", Bool(true)),
    ok("contains((\"foo\", \"bar\"), \"buzz\")", Bool(false)),
    err("contains(\"foo\", \"bar\")", "Expected a Value::Tuple, but got String(\"foo\")."),
    ok("contains((\"foo\", \"bar\", 123), 123)", Bool(true)),
    err(
        "contains((\"foo\", \"bar\"), (\"buzz\", \"bazz\"))",
        "Expected one of [String, Int, Float, Boolean], but got Tuple([String(\"buzz\"), String(\"bazz\")]).",
    ),
    err("contains_any(1, 2, 3)", "Expected a Value::Tuple of length 2, but got Tuple([Int(1), Int(2), Int(3)])."),
    ok("contains_any((\"foo\", \"bar\"), (\"bar\", \"buzz\"))", Bool(true)),
    ok("contains_any((\"foo\", \"bar\"), (\"buzz\", \"bazz\"))", Bool(false)),
    ok("contains_any((1,2,3), (3,4,5))", Bool(true)),
    ok("contains_any((1,2,3), (4,5,6))", Bool(false)),
    ok("contains_any((true, false, true, true), (false, false, false))", Bool(true)),
    err("contains_any(\"foo\", \"bar\")", "Expected a Value::Tuple, but got String(\"foo\")."),
    err("contains_any((\"foo\", \"bar\"), \"buzz\")", "Expected a Value::Tuple, but got String(\"buzz\")."),
    err(
        "contains_any((\"foo\", \"bar\"), (\"buzz\", (1, 2, 3)))",
        "Expected one of [String, Int, Float, Boolean], but got Tuple([Int(1), Int(2), Int(3)]).",
    ),
    ok("str::to_lowercase(\"FOOBAR\")", Str("foobar")),
    ok("str::to_uppercase(\"foobar\")", Str("FOOBAR")),
    ok("str::trim(\"  foo  bar \")", Str("foo  bar")),
    ok("str::from(\"a\")", Str("a")),
    ok("str::from(1.0)", Str("1")),
    ok("str::from(4.2)", Str("4.2")),
    ok("str::from(1)", Str("1")),
    ok("str::from(true)", Str("true")),
    ok(r#"str::from((1, "foo", , false))"#, Str("(1, \"foo\", (), false)")),
    ok("str::from(1, 2, 3)", Str("(1, 2, 3)")),
    ok("str::from()", Str("()")),
    ok("str::substring(\"foobar\", 3)", Str("bar")),
    ok("str::substring(\"foobar\", 3, 3)", Str("")),
    ok("str::substring(\"foobar\", 3, 4)", Str("b")),
    err("str::substring()", "Expected a Value::Tuple, but got Empty."),
    err("str::substring(\"foobar\")", "Expected a Value::Tuple, but got String(\"foobar\")."),
    err("str::substring(\"foobar\", 2, 1)", "Tried to access a tuple or string at an invalid index"),
    err("str::substring(\"foobar\", 99999)", "Tried to access a tuple or string at an invalid index"),
    err("str::substring(\"foobar\", -1)", "Tried to access a tuple or string at an invalid index"),
    err("str::substring(\"foobar\", 0, -1)", "Tried to access a tuple or string at an invalid index"),
    err(
        "str::substring(\"foobar\", 0, 1, 1)",
        "Expected a Value::Tuple of length 2 to 3, but got Tuple([String(\"foobar\"), Int(0), Int(1), Int(1)]).",
    ),
    ok("bitand(5, -1)", Int(5)),
    ok("bitand(6, 5)", Int(4)),
    ok("bitor(5, -1)", Int(-1)),
    ok("bitor(6, 5)", Int(7)),
    ok("bitxor(5, -1)", Int(-6)),
    ok("bitxor(6, 5)", Int(3)),
    ok("bitnot(5)", Int(-6)),
    ok("bitnot(-1)", Int(0)),
    ok("shl(5, 1)", Int(10)),
    ok("shl(-6, 5)", Int(-192)),
    ok("shr(5, 1)", Int(2)),
    ok("shr(-6, 5)", Int(-1)),
    ok("if(true, -6, 5)", Int(-6)),
    ok("if(false, -6, 5)", Int(5)),
    ok("if(2-1==1, \"good\", 0)", Str("good")),
];

pub const ERRORS: &[Case] = &[
    err("-true", "Expected a Value::Float or Value::Int, but got Boolean(true)."),
    err("1-true", "Expected a Value::Float or Value::Int, but got Boolean(true)."),
    err("true-", "An operator expected 2 arguments, but got 1."),
    err("!(()true)", "Tried to append a node to a leaf node."),
    err("math::is_nan(\"xxx\")", "Expected a Value::Float or Value::Int, but got String(\"xxx\")."),
];

pub const NO_PANIC: &[Case] = &[
    err("if", "Variable identifier is not bound to anything by context: \"if\"."),
    err("if()", "Expected a Value::Tuple, but got Empty."),
    err("if(true, 1)", "Expected a Value::Tuple of length 3, but got Tuple([Boolean(true), Int(1)])."),
    err("if(false, 2)", "Expected a Value::Tuple of length 3, but got Tuple([Boolean(false), Int(2)])."),
    err("if(1,1,1)", "Expected a Value::Boolean, but got Int(1)."),
    err("if(true,1,1,1)", "Expected a Value::Tuple of length 3, but got Tuple([Boolean(true), Int(1), Int(1), Int(1)])."),
];

pub const SHORTCUT_FUNCTIONS: &[Case] = &[
    ok_as(Kind::String, "\"3.3\"", Str("3.3")),
    err_as(Kind::String, "3.3", "Expected a Value::String, but got Float(3.3)."),
    err_as(Kind::String, "3..3", "Variable identifier is not bound to anything by context: \"3..3\"."),
    ok_as(Kind::String, "string", Str("a string")).with(&[("string", Str("a string"))]),
    ok_as(Kind::Float, "3.3", Float(3.3)),
    err_as(Kind::Float, "33", "Expected a Value::Float, but got Int(33)."),
    err_as(Kind::Float, "asd()", "Function identifier is not bound to anything by context: \"asd\"."),
    err_as(Kind::Float, "asd)", "Found an unmatched closing parenthesis ')'."),
    err_as(Kind::Float, "asd(", "Found an unmatched opening parenthesis '('."),
    ok_as(Kind::Int, "3", Int(3)),
    err_as(Kind::Int, "3.3", "Expected a Value::Int, but got Float(3.3)."),
    err_as(Kind::Int, "(,);.", "Variable identifier is not bound to anything by context: \".\"."),
    ok_as(Kind::Number, "3", Float(3.0)),
    err_as(Kind::Number, "true", "Expected a Value::Float or Value::Int, but got Boolean(true)."),
    err_as(Kind::Number, "abc", "Variable identifier is not bound to anything by context: \"abc\"."),
    ok_as(Kind::Number, "3.5", Float(3.5)),
    ok_as(Kind::Bool, "true", Bool(true)),
    err_as(Kind::Bool, "4", "Expected a Value::Boolean, but got Int(4)."),
    err_as(Kind::Bool, "trueee", "Variable identifier is not bound to anything by context: \"trueee\"."),
    ok_as(Kind::Tuple, "3,3", Tuple(&[Int(3), Int(3)])),
    err_as(Kind::Tuple, "33", "Expected a Value::Tuple, but got Int(33)."),
    err_as(Kind::Tuple, "3a3", "Variable identifier is not bound to anything by context: \"3a3\"."),
    ok_as(Kind::Empty, "", Empty),
    ok_as(Kind::Empty, "()", Empty),
    err_as(Kind::Empty, "(,)", "Expected a Value::Empty, but got Tuple([Empty, Empty])."),
    err_as(Kind::Empty, "xaq", "Variable identifier is not bound to anything by context: \"xaq\"."),
    err_as(Kind::Float, "asd", "Variable identifier is not bound to anything by context: \"asd\"."),
];

pub const WHITESPACE: &[Case] = &[err_as(Kind::Bool, "2 < = 3", "An operator expected 2 arguments, but got 1.")];

pub const STRINGS: &[Case] = &[
    ok("\"string\"", Str("string")),
    ok("\"a\" + \"b\"", Str("ab")),
    ok("\"a\" > \"b\"", Bool(false)),
    ok("\"a\" < \"b\"", Bool(true)),
    ok("\"a\" >= \"b\"", Bool(false)),
    ok("\"a\" <= \"b\"", Bool(true)),
    ok("\"a\" >= \"a\"", Bool(true)),
    ok("\"a\" <= \"a\"", Bool(true)),
    ok("\"xa\" > \"xb\"", Bool(false)),
    ok("\"xa\" < \"xb\"", Bool(true)),
    ok("\"{}\" != \"{}\"", Bool(false)),
    ok("\"{}\" == \"{}\"", Bool(true)),
];

pub const STRING_ESCAPING: &[Case] = &[ok("\"\\\"str\\\\ing\\\"\"", Str("\"str\\ing\""))];

pub const TUPLE_DEFINITIONS: &[Case] = &[
    ok_as(Kind::Empty, "()", Empty),
    ok_as(Kind::Int, "(3)", Int(3)),
    ok_as(Kind::Tuple, "(3, 4)", Tuple(&[Int(3), Int(4)])),
    ok_as(Kind::Tuple, "2, (5, 6)", Tuple(&[Int(2), Tuple(&[Int(5), Int(6)])])),
    ok_as(Kind::Tuple, "1, 2", Tuple(&[Int(1), Int(2)])),
    ok_as(Kind::Tuple, "1, 2, 3, 4", Tuple(&[Int(1), Int(2), Int(3), Int(4)])),
    ok_as(
        Kind::Tuple,
        "(1, 2, 3), 5, 6, (true, false, 0)",
        Tuple(&[Tuple(&[Int(1), Int(2), Int(3)]), Int(5), Int(6), Tuple(&[Bool(true), Bool(false), Int(0)])]),
    ),
    ok_as(Kind::Tuple, "1, (2)", Tuple(&[Int(1), Int(2)])),
    ok_as(Kind::Tuple, "1, ()", Tuple(&[Int(1), Empty])),
    ok_as(Kind::Tuple, "1, ((2))", Tuple(&[Int(1), Int(2)])),
];

pub const IMPLICIT_CONTEXT: &[Case] = &[
    ok("a = 2 + 4 * 2; b = -5 + 3 * 5; a == b", Bool(true)),
    ok_as(Kind::Bool, "a = 2 + 4 * 2; b = -5 + 3 * 5; a == b", Bool(true)),
    ok_as(Kind::Int, "a = 2 + 4 * 2; b = -5 + 3 * 5; a - b", Int(0)),
    ok_as(Kind::Float, "a = 2 + 4 * 2; b = -5 + 3 * 5; a - b + 0.5", Float(0.5)),
    ok_as(Kind::Number, "a = 2 + 4 * 2; b = -5 + 3 * 5; a - b", Float(0.0)),
    ok_as(Kind::Empty, "a = 2 + 4 * 2; b = -5 + 3 * 5;", Empty),
    ok_as(Kind::Tuple, "a = 2 + 4 * 2; b = -5 + 3 * 5; a, b + 0.5", Tuple(&[Int(10), Float(10.5)])),
    ok_as(Kind::String, "a = \"xyz\"; b = \"abc\"; c = a + b; c", Str("xyzabc")),
];

pub const TYPE_ERRORS_IN_BINARY_OPERATORS: &[Case] = &[
    err("4 + \"abc\"", "The operator Add was called with a wrong combination of types: [Int, String]"),
    err("\"abc\" + 4", "The operator Add was called with a wrong combination of types: [String, Int]"),
];

pub const ERROR_CONSTRUCTORS: &[Case] = &[
    err("a = true + \"4\"", "Expected a Value::Number or a Value::String, but got Boolean(true)."),
    err("a = true && \"4\"", "Expected a Value::Boolean, but got String(\"4\")."),
    err_as(Kind::Tuple, "4", "Expected a Value::Tuple, but got Int(4)."),
    err_as(Kind::Empty, "4", "Expected a Value::Empty, but got Int(4)."),
    err("&", "Found a partial token '&' that should be followed by another partial token."),
];

pub const SAME_OPERATOR_CHAINS: &[Case] =
    &[ok("3.0 / 3.0 / 3.0 / 3.0", Float(0.1111111111111111)), ok("3.0 - 3.0 - 3.0 - 3.0", Float(-6.0))];

pub const PARENTHESE_COMBINATIONS: &[Case] = &[
    err("123(1*2)", "Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left."),
    err("1()", "Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left."),
    err("1()()()()", "Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left."),
    err("1()()()(9)()()", "Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left."),
    ok_as(Kind::Int, "(((1+2)*(3+4)+(5-(6)))/((7-8)))", Int(-20)),
    ok_as(Kind::Int, "(((((5)))))", Int(5)),
];

pub const NEGATIVE_POWER: &[Case] = &[
    ok("3^-2", Float(0.1111111111111111)),
    ok("3^(-2)", Float(0.1111111111111111)),
    ok("-3^2", Float(-9.0)),
    ok("-(3)^2", Float(-9.0)),
    ok("(-3)^-2", Float(0.1111111111111111)),
    ok("-(3^-2)", Float(-0.1111111111111111)),
];

pub const HEX: &[Case] = &[
    ok("0x3", Int(3)),
    ok("0xFF", Int(255)),
    ok("-0xFF", Int(-255)),
    err("0x", "Variable identifier is not bound to anything by context: \"0x\"."),
];

pub const BROKEN_STRING: &[Case] = &[err(r#""abc" == "broken string"#, "Found an unmatched double quote '\"'")];

pub const COMMENTS: &[Case] = &[
    ok(
        "
            // input
            a = 1;  // assignment
            // output
            a + 2  // add",
        Int(3),
    ),
    err("0 /*", "Error: unmatched inline comment"),
    ok("1 % 4 + /*inline comment*/ 6 /*END*/", Int(7)),
    ok("/* begin */ 10 /* middle */ + 5 /* end */ + 6 // DONE", Int(21)),
];

// The rest of upstream's tests kept a context between assertions, or built the expression or the
// expected value in code. Each is written as one expression, or reads its starting values by name.

/// `test_no_panic`, the ones built with `format!`.
pub const NO_PANIC_LIMITS: &[Case] = &[
    err("9223372036854775807 + 9223372036854775807", "Error adding 9223372036854775807 + 9223372036854775807"),
    err("-9223372036854775807 - 9223372036854775807", "Error subtracting -9223372036854775807 - 9223372036854775807"),
    err("-(-9223372036854775807 - 1)", "Error negating --9223372036854775808"),
    err("9223372036854775807 * 9223372036854775807", "Error multiplying 9223372036854775807 * 9223372036854775807"),
    err("9223372036854775807 / 0", "Error dividing 9223372036854775807 / 0"),
    err("9223372036854775807 % 0", "Error modulating 9223372036854775807 % 0"),
    ok("9223372036854775807 ^ 9223372036854775807", Float(f64::INFINITY)),
];

/// `test_assignment`, `test_expression_chaining`, and the assignment in `test_strings`.
pub const ASSIGNMENT: &[Case] = &[
    ok("int = 3", Empty),
    ok("float = 2.0", Empty),
    ok("tuple = (1,1)", Empty),
    ok("empty = ()", Empty),
    ok("boolean = false", Empty),
    ok_as(Kind::Int, "int = 3; int", Int(3)),
    ok_as(Kind::Float, "float = 2.0; float", Float(2.0)),
    ok_as(Kind::Tuple, "tuple = (1,1); tuple", Tuple(&[Int(1), Int(1)])),
    ok_as(Kind::Empty, "empty = (); empty", Empty),
    ok_as(Kind::Bool, "boolean = false; boolean", Bool(false)),
    ok("b = a = 5", Empty),
    ok_as(Kind::Empty, "b = a = 5; b", Empty),
    ok_as(Kind::Int, "a = 5; a = a + 2; a", Int(7)),
    ok("a = \"a string\"", Empty),
    ok_as(Kind::Bool, "a == \"a string\"", Bool(true)).with(&[("a", Str("a string"))]),
];

/// `test_operator_assignments`.
pub const OPERATOR_ASSIGNMENTS: &[Case] = &[
    ok("a = 5", Empty),
    ok("a += 5", Empty).with(&[("a", Int(5))]),
    ok("a -= 5", Empty).with(&[("a", Int(10))]),
    ok("a *= 5", Empty).with(&[("a", Int(5))]),
    ok("b = 5.0", Empty),
    ok("b /= 5", Empty).with(&[("b", Float(5.0))]),
    ok("b %= 5", Empty).with(&[("b", Float(1.0))]),
    ok("b ^= 5", Empty).with(&[("b", Float(1.0))]),
    ok("c = true", Empty),
    ok("c &&= false", Empty).with(&[("c", Bool(true))]),
    ok("c ||= true", Empty).with(&[("c", Bool(false))]),
    ok_as(Kind::Int, "a = 5; a", Int(5)),
    ok_as(Kind::Int, "a += 3; a", Int(8)).with(&[("a", Int(5))]),
    ok_as(Kind::Int, "a -= 5; a", Int(3)).with(&[("a", Int(8))]),
    ok_as(Kind::Int, "a *= 5; a", Int(15)).with(&[("a", Int(3))]),
    ok_as(Kind::Float, "b = 5.0; b", Float(5.0)),
    ok_as(Kind::Float, "b /= 2; b", Float(2.5)).with(&[("b", Float(5.0))]),
    ok_as(Kind::Float, "b %= 2; b", Float(0.5)).with(&[("b", Float(2.5))]),
    ok_as(Kind::Float, "b ^= 2; b", Float(0.25)).with(&[("b", Float(0.5))]),
    ok_as(Kind::Bool, "c = true; c", Bool(true)),
    ok_as(Kind::Bool, "c &&= false; c", Bool(false)).with(&[("c", Bool(true))]),
    ok_as(Kind::Bool, "c ||= true; c", Bool(true)).with(&[("c", Bool(false))]),
];

/// `test_hashmap_context_type_safety`: a variable keeps the type it was first given.
pub const TYPE_SAFETY: &[Case] = &[
    ok("a = 4", Empty).with(&[("a", Int(5))]),
    err("a = 4.0", "Expected a Value::Int, but got Float(4.0).").with(&[("a", Int(4))]),
    err("a += 4.0", "Expected a Value::Int, but got Float(8.0).").with(&[("a", Int(4))]),
    err("a -= 4.0", "Expected a Value::Int, but got Float(0.0).").with(&[("a", Int(4))]),
    err("a *= 4.0", "Expected a Value::Int, but got Float(16.0).").with(&[("a", Int(4))]),
    err("a /= 4.0", "Expected a Value::Int, but got Float(1.0).").with(&[("a", Int(4))]),
    err("a %= 4.0", "Expected a Value::Int, but got Float(0.0).").with(&[("a", Int(4))]),
    err("a ^= 4.0", "Expected a Value::Int, but got Float(256.0).").with(&[("a", Int(4))]),
    ok("b = 4.0", Empty).with(&[("b", Float(5.0))]),
    err("b = 4", "Expected a Value::Float, but got Int(4).").with(&[("b", Float(4.0))]),
    ok("b += 4", Empty).with(&[("b", Float(4.0))]),
    ok("b -= 4", Empty).with(&[("b", Float(8.0))]),
    ok("b *= 4", Empty).with(&[("b", Float(4.0))]),
    ok("b /= 4", Empty).with(&[("b", Float(16.0))]),
    ok("b %= 4", Empty).with(&[("b", Float(4.0))]),
    ok("b ^= 4", Empty).with(&[("b", Float(0.0))]),
];

/// The one case of `test_parenthese_combinations` that reads a variable, and the built-in call of
/// `test_empty_context_with_builtin_functions` and `test_builtin_functions_context`.
pub const OTHER_CONTEXTS: &[Case] = &[
    err("a+100(a*2)", "Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left.").with(&[("a", Int(4))]),
    ok("max(1,3)", Int(3)),
];

/// From `test_builtin_functions`: results that come from the platform's maths library. `black_box` keeps the Rust compiler
/// from working them out with the library of the machine that it runs on.
pub fn platform_floats() -> Vec<(&'static str, f64)> {
    use std::hint::black_box as at_run_time;
    vec![
        ("math::exp(2)", at_run_time(2.0f64).exp()),
        ("math::exp2(2)", at_run_time(2.0f64).exp2()),
        ("math::pow(1.5, 1.3)", at_run_time(1.5f64).powf(1.3)),
        ("math::atan2(1.2, -5.5)", at_run_time(1.2f64).atan2(-5.5)),
        ("math::hypot(8.2, 1.1)", at_run_time(8.2f64).hypot(1.1)),
    ]
}

/// `test_long_expression_i89`, with `x` = 0.0, `y` = 3.0 and `z` = 4.0, and what it comes to.
pub const LONG_EXPRESSION: &str = "x*0.2*5/4+x*2*4*1*1*1*1*1*1*1+7*math::sin(y)-z/math::sin(3.0/2.0/(1-x*4*1*1*1*1))";
pub const LONG_EXPRESSION_NAMES: &[(&str, super::common::Lit)] = &[("x", Float(0.0)), ("y", Float(3.0)), ("z", Float(4.0))];
pub fn long_expression_result() -> f64 {
    use std::hint::black_box as at_run_time;
    7.0 * at_run_time(3.0f64).sin() - 4.0 / at_run_time(1.5f64).sin()
}

pub const GROUPS: &[Group] = &[
    ("unary_examples", UNARY_EXAMPLES),
    ("binary_examples", BINARY_EXAMPLES),
    ("arithmetic_precedence_examples", ARITHMETIC_PRECEDENCE_EXAMPLES),
    ("braced_examples", BRACED_EXAMPLES),
    ("mod_examples", MOD_EXAMPLES),
    ("pow_examples", POW_EXAMPLES),
    ("boolean_examples", BOOLEAN_EXAMPLES),
    ("with_context", WITH_CONTEXT),
    ("builtin_functions", BUILTIN_FUNCTIONS),
    ("errors", ERRORS),
    ("no_panic", NO_PANIC),
    ("shortcut_functions", SHORTCUT_FUNCTIONS),
    ("whitespace", WHITESPACE),
    ("strings", STRINGS),
    ("string_escaping", STRING_ESCAPING),
    ("tuple_definitions", TUPLE_DEFINITIONS),
    ("implicit_context", IMPLICIT_CONTEXT),
    ("type_errors_in_binary_operators", TYPE_ERRORS_IN_BINARY_OPERATORS),
    ("error_constructors", ERROR_CONSTRUCTORS),
    ("same_operator_chains", SAME_OPERATOR_CHAINS),
    ("parenthese_combinations", PARENTHESE_COMBINATIONS),
    ("negative_power", NEGATIVE_POWER),
    ("hex", HEX),
    ("broken_string", BROKEN_STRING),
    ("comments", COMMENTS),
    ("no_panic_limits", NO_PANIC_LIMITS),
    ("assignment", ASSIGNMENT),
    ("operator_assignments", OPERATOR_ASSIGNMENTS),
    ("type_safety", TYPE_SAFETY),
    ("other_contexts", OTHER_CONTEXTS),
];
