//! The parts of the language evalexpr's own tests leave open: number forms, precedence, evaluation
//! order, calls without brackets, and what each malformed expression says. `compare/` checks every
//! case but `NOT_AS_EVALEXPR` and `LARGEST` against evalexpr 11.3.1.

use super::common::{err, ok, Case, Group, Lit::*};

const BRACE: &str = "Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left.";

pub const NUMBERS: &[Case] = &[
    ok("9223372036854775807", Int(i64::MAX)),
    // One past the largest integer is a float, and so is the smallest: `-` applies to a float.
    ok("9223372036854775808", Float(9223372036854775808.0)),
    ok("-9223372036854775808", Float(-9223372036854775808.0)),
    ok("-9223372036854775807 - 1", Int(i64::MIN)),
    ok("0x7fffffffffffffff", Int(i64::MAX)),
    err("0x8000000000000000", "Variable identifier is not bound to anything by context: \"0x8000000000000000\"."),
    err("0X1f", "Variable identifier is not bound to anything by context: \"0X1f\"."),
    ok("007", Int(7)),
    ok(".5", Float(0.5)),
    ok("5.", Float(5.0)),
    ok("1e400", Float(f64::INFINITY)),
    ok("inf", Float(f64::INFINITY)),
    ok("infinity", Float(f64::INFINITY)),
    ok("math::is_nan(nan)", Bool(true)),
    ok("NaN == NaN", Bool(false)),
    err("1_000", "Variable identifier is not bound to anything by context: \"1_000\"."),
    err("1.2.3", "Variable identifier is not bound to anything by context: \"1.2.3\"."),
    // A sign joins an exponent only when nothing separates the three.
    ok("2e-3", Float(0.002)),
    err("2e -3", "Variable identifier is not bound to anything by context: \"2e\"."),
    err("+5", "An operator expected 2 arguments, but got 1."),
];

pub const ARITHMETIC: &[Case] = &[
    ok("7 / 2", Int(3)),
    ok("-7 / 2", Int(-3)),
    ok("-7 % 3", Int(-1)),
    ok("7 / 2.0", Float(3.5)),
    ok("7.5 % 2", Float(1.5)),
    ok("0.1 + 0.2", Float(0.30000000000000004)),
    ok("1.0 / 0", Float(f64::INFINITY)),
    ok("3 ^ 2", Float(9.0)),
    ok("2 ^ 3 ^ 2", Float(64.0)),
    ok("-3 ^ 2", Float(-9.0)),
    ok("(-3) ^ 2", Float(9.0)),
    ok("2 ^ -1", Float(0.5)),
    ok("2 * -3 + 1", Int(-5)),
    ok("- - 5", Int(5)),
    err("(-9223372036854775807 - 1) / -1", "Error dividing -9223372036854775808 / -1"),
    err("(-9223372036854775807 - 1) % -1", "Error modulating -9223372036854775808 % -1"),
    err("\"5\" * 2", "Expected a Value::Float or Value::Int, but got String(\"5\")."),
    err("() + 1", "Expected a Value::Number or a Value::String, but got Empty."),
    err("\"a\" + 1.5", "The operator Add was called with a wrong combination of types: [String, Float]"),
];

pub const COMPARISON: &[Case] = &[
    ok("1 == 1.0", Bool(false)),
    ok("1 != 1.0", Bool(true)),
    ok("1 < 1.5", Bool(true)),
    ok("1 >= 1.0", Bool(true)),
    ok("9007199254740993 > 9007199254740992", Bool(true)),
    ok("9007199254740993 > 9007199254740992.0", Bool(false)),
    ok("\"10\" == 10", Bool(false)),
    ok("\"10\" < \"9\"", Bool(true)),
    ok("\"Z\" < \"a\"", Bool(true)),
    ok("true == true", Bool(true)),
    ok("() == ()", Bool(true)),
    ok("(1, 2) == (1, 2)", Bool(true)),
    ok("(1, 2) == (1, 2.0)", Bool(false)),
    ok("1 < 2 == true", Bool(true)),
    err("1 < 2 < 3", "Expected a Value::Number or a Value::String, but got Boolean(true)."),
    err("\"a\" > 1", "Expected a Value::Float or Value::Int, but got String(\"a\")."),
    err("true > false", "Expected a Value::Number or a Value::String, but got Boolean(true)."),
];

/// Both sides are always evaluated, and so is every argument of `if`.
pub const LOGIC: &[Case] = &[
    ok("true || false && false", Bool(true)),
    ok("(true || false) && false", Bool(false)),
    ok("!true == false", Bool(true)),
    ok("!!true", Bool(true)),
    err("false && x", "Variable identifier is not bound to anything by context: \"x\"."),
    err("true || 1 / 0 == 0", "Error dividing 1 / 0"),
    err("if(true, 1, 1 / 0)", "Error dividing 1 / 0"),
    err("1 && true", "Expected a Value::Boolean, but got Int(1)."),
    err("true && \"yes\"", "Expected a Value::Boolean, but got String(\"yes\")."),
    err("false && 1", "Expected a Value::Boolean, but got Int(1)."),
    err("true || 1", "Expected a Value::Boolean, but got Int(1)."),
    err("!0", "Expected a Value::Boolean, but got Int(0)."),
    // The first operand that fails is the one reported, before either type is looked at.
    err("x && (1 / 0)", "Variable identifier is not bound to anything by context: \"x\"."),
    err("true & false", "Found a partial token '&' that should not be followed by ' '."),
    err("true &", "Found a partial token '&' that should be followed by another partial token."),
    err("true |x", "Found a partial token '|' that should not be followed by 'x'."),
];

/// A name followed by a value or an opening bracket is a call.
pub const CALLS: &[Case] = &[
    ok("len \"abc\"", Int(3)),
    ok("len \"abc\" + 1", Int(4)),
    // Not a call: `-` does not start a value, so this is a subtraction from a variable.
    ok("math::abs -5", Int(-4)).with(&[("math::abs", Int(1))]),
    ok("math::abs (-5)", Int(5)),
    ok("math::abs len(\"abc\")", Int(3)),
    ok("math::abs(min(3, 6))", Int(3)),
    ok("floor 2.5 ^ 2", Float(4.0)),
    ok("len(\"日本\")", Int(6)),
    ok("len((1, 2, 3))", Int(3)),
    ok("max(1, 2.5, -3)", Float(2.5)),
    ok("round(-2.5)", Float(-3.0)),
    ok("floor(7)", Float(7.0)),
    err("len", "Variable identifier is not bound to anything by context: \"len\"."),
    err("len()", "Expected one of [String, Tuple], but got Empty."),
    err("f 1", "Function identifier is not bound to anything by context: \"f\"."),
    err("Len(\"a\")", "Function identifier is not bound to anything by context: \"Len\"."),
    err("nope(1 / 0)", "Error dividing 1 / 0"),
    err("min(1)", "Expected a Value::Tuple, but got Int(1)."),
    err("min(1,)", "Expected a Value::Float or Value::Int, but got Empty."),
    err("max((1, 2), 3)", "Expected a Value::Float or Value::Int, but got Tuple([Int(1), Int(2)])."),
    err(
        "str::substring(\"abc\", 1, 2, 3)",
        "Expected a Value::Tuple of length 2 to 3, but got Tuple([String(\"abc\"), Int(1), Int(2), Int(3)]).",
    ),
    // An integer and a float that are equal give the float.
    ok("max(2, 2.0)", Float(2.0)),
    ok("min(2.0, 2)", Float(2.0)),
    // Every value is looked at, found or not.
    err("contains_any((1, 2), (1, ()))", "Expected one of [String, Int, Float, Boolean], but got Empty."),
    err("math::pow(2)", "Expected a Value::Tuple, but got Int(2)."),
    // `contains` compares as `==` does, so an integer is not in a list of floats.
    ok("contains((1.0, 2.0), 1)", Bool(false)),
    err("contains_any((1, 2), ())", "Expected a Value::Tuple, but got Empty."),
    ok("str::trim(\"\")", Str("")),
    ok("str::to_uppercase(\"straße\")", Str("STRASSE")),
    ok("str::from(1e21)", Str("1000000000000000000000")),
    ok("str::from(1.0 / 0)", Str("inf")),
    ok("str::from(\"a\", 1.0)", Str("(\"a\", 1)")),
];

/// evalexpr panics on these in a debug build and wraps in a release build. Here they wrap in both.
pub const WRAPPING: &[Case] = &[
    ok("shl(1, 70)", Int(64)),
    ok("shl(1, 64)", Int(1)),
    ok("shl(1, -1)", Int(i64::MIN)),
    ok("shr(1, 64)", Int(1)),
    ok("shr(-8, 1)", Int(-4)),
    ok("math::abs(-9223372036854775807 - 1)", Int(i64::MIN)),
];

pub const SEQUENCES: &[Case] = &[
    ok("", Empty),
    ok("   ", Empty),
    ok("// nothing", Empty),
    ok("true;", Empty),
    ok(";", Empty),
    ok("1;;2", Int(2)),
    ok("1; 2, 3", Tuple(&[Int(2), Int(3)])),
    ok(",", Tuple(&[Empty, Empty])),
    ok("1,", Tuple(&[Int(1), Empty])),
    ok("((1, 2), 3)", Tuple(&[Tuple(&[Int(1), Int(2)]), Int(3)])),
    // Of a chain in brackets only the last value is left.
    ok("(a + 1; a + 2) * a", Int(24)).with(&[("a", Int(4))]),
    ok("(a + 1, (a + 1; a + 2; a), a + 3)", Tuple(&[Int(5), Int(4), Int(7)])).with(&[("a", Int(4))]),
    ok("a = 1; b = a + 1; (a, b)", Tuple(&[Int(1), Int(2)])),
    // A list can end a chain but not stand before a `;`.
    err("1, 2; 3", "Found an unmatched closing parenthesis ')'."),
    ok("(1, 2); 3", Int(3)),
    ok("a = (b = 2); b", Int(2)),
    ok("\"x\" = 2", Empty),
    err("1 = 2", "Expected a Value::String, but got Int(1)."),
    err("a = 5; a = 5.0", "Expected a Value::Int, but got Float(5.0)."),
    err("a += 1", "Variable identifier is not bound to anything by context: \"a\"."),
    ok("a = b = 1; b", Int(1)),
    err("a = a = 1", "Expected a Value::Int, but got Empty."),
    // Whatever text is on the left names the variable.
    ok("(\"a\" + \"b\") = 2; ab", Int(2)),
    ok("(\"a\" + \"b\") = 2; (\"a\" + \"b\") += 3; ab", Int(5)),
    err("(\"a\" + \"b\") = 2; (\"ab\") = 2.5", "Expected a Value::Int, but got Float(2.5)."),
    err("(\"q\" + \"ty\") = \"x\"", "Expected a Value::Int, but got String(\"x\").").with(&[("qty", Int(3))]),
    // A `;` after a list inside a chain adds to the list.
    ok("1; 2, 3; 4", Tuple(&[Int(2), Int(3), Int(4)])),
    ok("1; (2 (3, 4; 5", Int(2)),
    ok("1 + 2 ()", Int(3)),
];

pub const MALFORMED: &[Case] = &[
    err("5 >", "An operator expected 2 arguments, but got 1."),
    err("+", "An operator expected 2 arguments, but got 0."),
    err("-", "An operator expected 1 arguments, but got 0."),
    err("* 5", "An operator expected 2 arguments, but got 1."),
    err("1 2", "Tried to append a node to a leaf node."),
    err("\"a\" 5", "Tried to append a node to a leaf node."),
    err("1 !true", "Tried to append a node to a leaf node."),
    err("(1", "Found an unmatched opening parenthesis '('."),
    err("1)", "Found an unmatched closing parenthesis ')'."),
    err(")(", "Found an unmatched closing parenthesis ')'."),
    err("(1)(2)", BRACE),
    err("5 (1)", BRACE),
    err("\"open", "Found an unmatched double quote '\"'"),
    err("\"\\n\"", "Illegal escape sequence: \\n"),
    err("\"\\", "Illegal escape sequence: \\"),
    err("1 /* open", "Error: unmatched inline comment"),
    err("'a' == 'a'", "Variable identifier is not bound to anything by context: \"'a'\"."),
    // A comment separates nothing, but a space does.
    ok("1/**/2", Int(12)),
    err("1 /**/2", "Tried to append a node to a leaf node."),
];

/// Functions of a feature that is off are functions that do not exist, as in evalexpr.
#[allow(dead_code)]
pub const WITHOUT_FEATURES: &[Case] = &[
    err("random()", "Function identifier is not bound to anything by context: \"random\"."),
    err("str::regex_matches(\"a\", \"a\")", "Function identifier is not bound to anything by context: \"str::regex_matches\"."),
    err("str::regex_replace(\"a\", \"a\", \"b\")", "Function identifier is not bound to anything by context: \"str::regex_replace\"."),
];

/// Where evalexpr panics, which takes the thread down, this is an error.
pub const NOT_AS_EVALEXPR: &[Case] = &[
    err("str::substring(\"日本\", 1)", "Tried to access a tuple or string at an invalid index"),
    err("str::substring(\"é\", 0, 1)", "Tried to access a tuple or string at an invalid index"),
    err("str::substring(\"a😀\", 2, 5)", "Tried to access a tuple or string at an invalid index"),
];

/// `min` and `max` of floats past the integers, where evalexpr gives the integer it started from: the
/// largest for `min`, the smallest for `max`.
pub const LARGEST: &[Case] = &[
    ok("min(1e19, 2e19)", Float(1e19)),
    ok("max(-1e19, -2e19)", Float(-1e19)),
    ok("min(inf, 1e300)", Float(1e300)),
    ok("max(-inf, -1e300, -1e200)", Float(-1e200)),
    ok("min(1.0 / 0, inf)", Float(f64::INFINITY)),
];

pub const GROUPS: &[Group] = &[
    ("numbers", NUMBERS),
    ("arithmetic", ARITHMETIC),
    ("comparison", COMPARISON),
    ("logic", LOGIC),
    ("calls", CALLS),
    ("wrapping", WRAPPING),
    ("sequences", SEQUENCES),
    ("malformed", MALFORMED),
];

/// Assignments in an expression compiled read only fail when they are reached, after their right
/// side is evaluated.
pub const READ_ONLY: &[Case] = &[
    ok("1 + 2", Int(3)),
    err("a = 5", "Cannot manipulate context"),
    err("a += 5", "Cannot manipulate context").with(&[("a", Int(1))]),
    err("a = 5; a", "Cannot manipulate context"),
    err("a = 1 / 0", "Error dividing 1 / 0"),
    err("1; b = 2; 3", "Cannot manipulate context"),
    err("a = true + \"4\"", "Expected a Value::Number or a Value::String, but got Boolean(true)."),
];
