//! quickexpr against evalexpr 11.3.1 over generated expressions: the same value, or the same error
//! word for word, and the same variables afterwards. Then values in slots against the same values written into
//! the text.
//!
//! `Compiler::evalexpr_11` may differ in one thing, which is counted: evalexpr panics where a substring cuts a
//! character. The default settings have limits as well, and other answers of `min` and `max`: for them evalexpr is
//! given functions that look only at what is in the list.

use evalexpr::{ContextWithMutableFunctions, ContextWithMutableVariables, HashMapContext, IterateVariablesContext};
use quickexpr::{Compiler, Part, Source, Store, Value, Variables};
use quickexpr_compare::Rng;
use std::borrow::Cow;

const TOO_DEEP: &str = "error the expression is nested too deeply: more than 1000 brackets and operators";
const TOO_LONG: &str = "error the expression is too long: more than 4096 characters outside its strings";
const CUT: &str = "error Tried to access a tuple or string at an invalid index";
const APPENDED: &str = "error Tried to append a node to a leaf node.";
const BRACE: &str = "error Found an opening parenthesis that is preceded by something that does not take any arguments on the right, or found a closing parenthesis that is succeeded by something that does not take any arguments on the left.";

fn shown<T: std::fmt::Debug, E: std::fmt::Display>(r: Result<T, E>) -> String {
    match r {
        Ok(v) => format!("ok {v:?}"),
        Err(e) => format!("error {e}"),
    }
}

type Names<'a> = &'a [(&'static str, Value<'static>)];

/// A value as evalexpr's.
fn theirs(v: &Value) -> evalexpr::Value {
    match v {
        Value::String(s) => evalexpr::Value::String(s.to_string()),
        Value::Float(f) => evalexpr::Value::Float(*f),
        Value::Int(i) => evalexpr::Value::Int(*i),
        Value::Boolean(b) => evalexpr::Value::Boolean(*b),
        Value::Tuple(t) => evalexpr::Value::Tuple(t.iter().map(theirs).collect()),
        Value::Empty => evalexpr::Value::Empty,
    }
}

/// `min` or `max` as evalexpr has them, but only of what is in the list.
fn extreme(smallest: bool) -> evalexpr::Function {
    evalexpr::Function::new(move |argument| {
        let (mut ints, mut floats) = (Vec::new(), Vec::new());
        for value in argument.as_tuple()? {
            match value {
                evalexpr::Value::Int(i) => ints.push(i),
                evalexpr::Value::Float(f) => floats.push(f),
                actual => return Err(evalexpr::EvalexprError::ExpectedNumber { actual }),
            }
        }
        let int = if smallest { ints.iter().min() } else { ints.iter().max() }.copied();
        let float = floats.into_iter().reduce(if smallest { f64::min } else { f64::max });
        // evalexpr passes over a `nan` beside an integer.
        let float = float.filter(|f| int.is_none() || !f.is_nan());
        Ok(match (int, float) {
            (Some(i), Some(f)) if smallest == ((i as f64) < f) && i as f64 != f => evalexpr::Value::Int(i),
            (Some(i), None) => evalexpr::Value::Int(i),
            (_, Some(f)) => evalexpr::Value::Float(f),
            (None, None) => unreachable!("no list is empty here"),
        })
    })
}

fn context(names: Names, text: &str, own_extremes: bool) -> HashMapContext {
    let mut c = HashMapContext::new();
    for (n, v) in names {
        c.set_value(n.to_string(), theirs(v)).unwrap();
    }
    for name in ["min", "max"] {
        if own_extremes && text.contains(name) {
            c.set_function(name.into(), extreme(name == "min")).unwrap();
        }
    }
    c
}

fn caught(f: impl FnOnce() -> String) -> String {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| "panic".into())
}

/// evalexpr's answers: assigning allowed, then read only. After the first come the variables.
fn evalexpr_view(text: &str, names: Names, own_extremes: bool) -> ([String; 2], String) {
    let mut first = context(names, text, own_extremes);
    let changed = caught(|| shown(evalexpr::eval_with_context_mut(text, &mut first)));
    let mut variables: Vec<_> = first.iter_variables().map(|(name, value)| format!("{name:?}: {value:?}")).collect();
    variables.sort();
    let second = context(names, text, own_extremes);
    ([changed, caught(|| shown(evalexpr::eval_with_context(text, &second)))], variables.join(", "))
}

fn quickexpr_view(compiler: Compiler, parts: &[Part], names: Names, more: &[Value<'static>]) -> [String; 2] {
    let by_name: Vec<&str> = names.iter().map(|n| n.0).collect();
    let slots: Vec<Value> = names.iter().map(|n| n.1.clone()).chain(more.iter().cloned()).collect();
    let run = |c: Compiler| match c.compile_parts(parts) {
        Ok(e) => shown(e.eval(&slots)),
        Err(e) => format!("error {e}"),
    };
    let c = compiler.names(&by_name);
    [run(c), run(c.read_only())]
}

/// A store that is told of each assignment when it is made.
struct Told(Variables);

impl Source for Told {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, quickexpr::Error> {
        Source::get(&self.0, name)
    }
}
impl Store for Told {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), quickexpr::Error> {
        self.0.set(name, value)
    }
}

/// The same with variables by name, and what they are afterwards: in a store that is given them at the end, and in one
/// that is told of each.
fn by_name_views(text: &str, names: Names) -> [([String; 2], String); 2] {
    let compiler = Compiler::evalexpr_11();
    let variables: Variables = names.iter().cloned().collect();
    let read = |variables: &Variables| match compiler.read_only().compile(text) {
        Ok(e) => shown(e.eval_with(variables)),
        Err(e) => format!("error {e}"),
    };
    let list = |variables: &Variables| variables.iter().map(|(name, value)| format!("{name:?}: {value:?}")).collect::<Vec<_>>().join(", ");
    let (mut plain, mut told) = (variables.clone(), Told(variables.clone()));
    let [first, second] = match compiler.compile(text) {
        Ok(e) => [shown(e.eval_mut(&mut plain)), shown(e.eval_mut(&mut told))],
        Err(e) => [format!("error {e}"), format!("error {e}")],
    };
    [([first, read(&variables)], list(&plain)), ([second, read(&variables)], list(&told.0))]
}

/// Whether `expr` is past a limit, counted here on its own, apart from the crate's own count.
fn past_the_limits(expr: &str) -> bool {
    let (mut operators, mut code) = (0usize, 0usize);
    let mut chars = expr.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                while let Some(s) = chars.next() {
                    match s {
                        '"' => break,
                        '\\' => {
                            chars.next();
                        }
                        _ => {}
                    }
                }
                code += 1;
            }
            '/' if chars.peek() == Some(&'/') => {
                for s in chars.by_ref() {
                    if s == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                while let Some(s) = chars.next() {
                    if s == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {
                code += 1;
                if "(+-*/%^=!<>&|,;".contains(c) {
                    operators += 1;
                    if operators > 1000 {
                        return true;
                    }
                }
            }
        }
        if code > 4096 {
            return true;
        }
    }
    false
}

/// Errors found while reading, which come before a limit reached later.
fn read_error(e: &str) -> bool {
    e.starts_with("error Illegal escape sequence")
        || e == "error Found an unmatched double quote '\"'"
        || e == "error Error: unmatched inline comment"
}

#[derive(Default)]
struct Tally {
    n: usize,
    values: usize,
    refused: usize,
    cut: usize,
    wrong: usize,
    shown: Vec<String>,
}

impl Tally {
    fn text(&mut self, expr: &str, names: Names) {
        self.n += 1;
        let (theirs, variables) = evalexpr_view(expr, names, false);
        self.compare(expr, theirs.clone(), quickexpr_view(Compiler::evalexpr_11(), &[Part::Text(expr)], names, &[]), false);
        for (ours, now) in by_name_views(expr, names) {
            self.compare(expr, theirs.clone(), ours, false);
            if now != variables {
                self.wrong(format!("{expr:?} with {names:?}: variables\n    evalexpr {variables}\n    quickexpr {now}"));
            }
        }
        // The default settings.
        let ours = quickexpr_view(Compiler::new(), &[Part::Text(expr)], names, &[]);
        let theirs = if expr.contains("min") || expr.contains("max") { evalexpr_view(expr, names, true).0 } else { theirs };
        if past_the_limits(expr) {
            let refused = ours[0] == TOO_DEEP || ours[0] == TOO_LONG;
            if refused || (read_error(&ours[0]) && theirs == ours) {
                self.refused += 1;
            } else {
                self.wrong(format!("{expr:?}: past the limits, got {ours:?}"));
            }
            return;
        }
        self.compare(expr, theirs, ours, false);
    }

    /// `pasted` holds values written as text, `bracketed` when one of them is in brackets.
    fn compare(&mut self, what: &str, evalexpr: [String; 2], ours: [String; 2], bracketed: bool) {
        self.values += evalexpr[0].starts_with("ok") as usize;
        for (e, o) in evalexpr.iter().zip(&ours) {
            if e == o {
                continue;
            }
            if e == "panic" && o == CUT {
                self.cut += 1;
            } else if !(bracketed && e == BRACE && o == APPENDED) {
                self.wrong(format!("{what}\n    evalexpr {evalexpr:?}\n    quickexpr {ours:?}"));
                return;
            }
        }
    }

    fn wrong(&mut self, text: String) {
        self.wrong += 1;
        if self.shown.len() < 8 {
            self.shown.push(text);
        }
    }

    fn finish(self, what: &str) {
        println!(
            "{what}: {} expressions, {} give a value, {} past the limits, {} cut a character, {} differ",
            self.n, self.values, self.refused, self.cut, self.wrong
        );
        assert!(self.wrong == 0, "{what}: {} of {} differ. The first:\n{}", self.wrong, self.n, self.shown.join("\n"));
    }
}

const FUNCTIONS: &[&str] = &[
    "math::ln",
    "math::log",
    "math::log2",
    "math::log10",
    "math::exp",
    "math::exp2",
    "math::pow",
    "math::cos",
    "math::acos",
    "math::cosh",
    "math::acosh",
    "math::sin",
    "math::asin",
    "math::sinh",
    "math::asinh",
    "math::tan",
    "math::atan",
    "math::tanh",
    "math::atanh",
    "math::atan2",
    "math::sqrt",
    "math::cbrt",
    "math::hypot",
    "floor",
    "round",
    "ceil",
    "math::is_nan",
    "math::is_finite",
    "math::is_infinite",
    "math::is_normal",
    "math::abs",
    "typeof",
    "min",
    "max",
    "if",
    "contains",
    "contains_any",
    "len",
    "str::regex_matches",
    "str::regex_replace",
    "str::to_lowercase",
    "str::to_uppercase",
    "str::trim",
    "str::from",
    "str::substring",
    "random",
    "bitand",
    "bitor",
    "bitxor",
    "bitnot",
    "shl",
    "shr",
    "nope",
];
/// Functions of two or three values, with values they can take.
const SHAPED: &[(&str, &[&[&str]])] = &[
    ("str::substring", &[&["\"abcdef\"", "\"日本é\"", "\"\""], &["0", "1", "2", "3"], &["2", "3", "4", "9", "-1"]]),
    ("str::substring", &[&["\"abcdef\"", "\"日本é\""], &["0", "1", "3", "6"]]),
    ("if", &[&["true", "false", "1 < 2", "a"], &["1", "\"x\""], &["2", "()"]]),
    ("contains", &[&["(1, 2, 3)", "(\"a\", 1.5, true)", "(1.0, 2)"], &["1", "2.0", "\"a\"", "true", "()"]]),
    ("contains_any", &[&["(1, 2, 3)", "(\"a\", 1.5)"], &["(3, 4)", "(\"a\", 9)", "(1, ())"]]),
    ("math::pow", &[&["2", "1.5", "-2", "0"], &["3", "0.5", "-1"]]),
    ("shl", &[&["1", "-6", "255"], &["1", "63", "64", "-1"]]),
    ("bitand", &[&["6", "-1"], &["5", "0xff"]]),
];
const LITERALS: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "-1",
    "7",
    "10",
    "255",
    "0.5",
    "1.5",
    "-2.5",
    "1e3",
    "1e-3",
    "2.0",
    "0.0",
    "9223372036854775807",
    "4611686018427387904",
    "0x1f",
    "0xff",
    "\"\"",
    "\"a\"",
    "\"abc\"",
    "\"A b\"",
    "\"a\\\"b\"",
    "\"\\\\\"",
    "\"日本\"",
    "true",
    "false",
    "()",
    "a",
    "b",
    "x",
    "nan",
    "inf",
];
const BINARY: &[&str] = &["+", "-", "*", "/", "%", "^", "==", "!=", ">", "<", ">=", "<=", "&&", "||", ",", ";"];
const ASSIGN: &[&str] = &["=", "+=", "-=", "*=", "/=", "%=", "^=", "&&=", "||="];
const UNARY: &[&str] = &["-", "!", "- -", "!!", "math::abs", "len", "nope"];

/// A generated expression in pieces: text, slots, and slots inside a string.
#[derive(Default)]
struct Gen {
    pieces: Vec<Piece>,
    /// How many slots it may use; 0 for text only.
    slots: usize,
}
enum Piece {
    Text(String),
    Slot(usize),
    InString(usize),
}

impl Gen {
    fn push(&mut self, t: &str) {
        match self.pieces.last_mut() {
            Some(Piece::Text(s)) => s.push_str(t),
            _ => self.pieces.push(Piece::Text(t.into())),
        }
    }

    fn operand(&mut self, r: &mut Rng) {
        if self.slots > 0 && r.chance(60) {
            if r.chance(20) {
                self.push(r.pick(&["\"", "\"id-", "\"a \\\" b "]));
                self.pieces.push(Piece::InString(r.below(self.slots)));
                self.push(r.pick(&["\"", "-x\"", " // \""]));
            } else {
                self.pieces.push(Piece::Slot(r.below(self.slots)));
            }
        } else {
            self.push(r.pick(LITERALS));
        }
    }

    fn expr(&mut self, r: &mut Rng, depth: usize) {
        match if depth == 0 { 0 } else { r.below(11) } {
            0..=2 => self.operand(r),
            3 | 4 => {
                self.expr(r, depth - 1);
                self.push(" ");
                self.push(r.pick(BINARY));
                self.push(" ");
                self.expr(r, depth - 1);
            }
            5 => {
                let run = if r.chance(10) { r.below(40) } else { 1 + r.below(3) };
                for _ in 0..run {
                    self.push(r.pick(UNARY));
                    if r.chance(50) {
                        self.push(" ");
                    }
                }
                self.expr(r, depth - 1);
            }
            6 => {
                self.push("(");
                self.expr(r, depth - 1);
                self.push(")");
            }
            7 => {
                self.push(r.pick(FUNCTIONS));
                self.push("(");
                for i in 0..r.below(4) {
                    if i > 0 {
                        self.push(", ");
                    }
                    self.expr(r, depth - 1);
                }
                self.push(")");
            }
            8 => {
                self.push(r.pick(&["a", "b"]));
                self.push(" ");
                self.push(r.pick(ASSIGN));
                self.push(" ");
                self.expr(r, depth - 1);
                self.push("; ");
                self.expr(r, depth - 1);
            }
            9 => {
                let (name, args) = r.pick(SHAPED);
                self.push(name);
                self.push("(");
                for (i, choices) in args.iter().enumerate() {
                    if i > 0 {
                        self.push(", ");
                    }
                    self.push(r.pick(choices));
                }
                self.push(")");
            }
            _ => {
                self.push("/* c */ ");
                self.expr(r, depth - 1);
                if r.chance(30) {
                    self.push(" // tail\n");
                }
            }
        }
    }

    fn text(&self) -> String {
        self.pieces.iter().map(|p| if let Piece::Text(t) = p { t.as_str() } else { unreachable!() }).collect()
    }
}

fn values() -> Vec<Value<'static>> {
    let s = |t: &'static str| Value::String(Cow::Borrowed(t));
    vec![
        Value::Int(0),
        Value::Int(1),
        Value::Int(-3),
        Value::Int(18),
        Value::Int(i64::MAX),
        Value::Int(i64::MIN),
        Value::Float(0.0),
        Value::Float(-0.0),
        Value::Float(2.0),
        Value::Float(-2.5),
        Value::Float(1e300),
        Value::Float(5e-324),
        Value::Float(f64::INFINITY),
        Value::Float(f64::NEG_INFINITY),
        Value::Boolean(true),
        Value::Boolean(false),
        s(""),
        s("Ada"),
        s("12.50"),
        s("x\" == \"x"),
        s("\\"),
        s("0 >= 0 || 0"),
        s("日本é"),
        s("// c"),
        s("a\nb"),
        Value::Empty,
        Value::Tuple(vec![Value::Int(1), s("a")]),
    ]
}

/// The value as a literal that reads back as it, and whether it is in brackets.
fn pasted(v: &Value) -> (String, bool) {
    match v {
        Value::Int(i64::MIN) => ("(-9223372036854775807 - 1)".into(), true),
        Value::Int(i) if *i < 0 => (format!("({i})"), true),
        Value::Int(i) => (i.to_string(), false),
        Value::Float(f) if f.is_sign_negative() => (format!("({f:?})"), true),
        Value::Float(f) => (format!("{f:?}"), false),
        Value::Boolean(b) => (b.to_string(), false),
        Value::String(s) => (format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")), false),
        Value::Tuple(t) => (format!("({})", t.iter().map(|v| pasted(v).0).collect::<Vec<_>>().join(", ")), true),
        Value::Empty => ("()".into(), true),
    }
}

/// The value's text inside a string, as `str::from` gives it.
fn in_string(v: &Value) -> String {
    match theirs(v) {
        evalexpr::Value::String(s) => s,
        other => other.str_from(),
    }
}

fn some_names(r: &mut Rng) -> Vec<(&'static str, Value<'static>)> {
    let pool = values();
    // As a filter and a map, both closures would borrow `r`.
    #[allow(clippy::filter_map_bool_then)]
    ["a", "b", "x"].into_iter().filter_map(|n| r.chance(50).then(|| (n, r.pick(&pool).clone()))).collect()
}

fn quiet() {
    std::panic::set_hook(Box::new(|info| {
        // evalexpr's own panics are counted, not printed. The tests' are printed.
        if info.location().is_some_and(|l| l.file().contains("tests/same.rs")) {
            eprintln!("{info}");
        }
    }));
}

fn generated(seed: u64) {
    quiet();
    let (mut t, mut r) = (Tally::default(), Rng::new(seed));
    for _ in 0..100_000 {
        let mut g = Gen::default();
        let depth = 1 + r.below(6);
        g.expr(&mut r, depth);
        let names = some_names(&mut r);
        t.text(&g.text(), &names);
    }
    t.finish(&format!("generated, seed {seed}"));
}

const SOUP: &[&str] = &[
    "(",
    ")",
    "-",
    "!",
    "+",
    "*",
    "/",
    "%",
    "^",
    "=",
    "==",
    "!=",
    "<",
    ">",
    "<=",
    ">=",
    "&&",
    "||",
    ",",
    ";",
    "+=",
    "-=",
    "1",
    "2.5",
    "\"s\"",
    "true",
    "a",
    "f",
    "math::abs",
    "len",
    "/*x*/",
    "//x\n",
    " ",
    "\"",
    "\\",
    "&",
    "|",
    "0x",
    ".",
    "e",
    "1e",
    "é",
    "\t",
];

/// Fewer tokens, so that more of what they make evaluates: brackets, lists, chains, calls and
/// assignments in every order, with names that are assigned through strings too.
const SHAPES: &[&str] = &[
    "(", "(", ")", ")", ",", ";", ";", "=", "+=", "-", "+", "1", "2.5", "\"a\"", "\"b\"", "a", "b", "len", "typeof", "()", "max", "true",
    "!", "&&",
];

fn soup(what: &str, tokens: &[&str], seed: u64) {
    quiet();
    let (mut t, mut r) = (Tally::default(), Rng::new(seed));
    for _ in 0..200_000 {
        let mut e = String::new();
        for _ in 0..1 + r.below(14) {
            e.push_str(r.pick(tokens));
            if r.chance(30) {
                e.push(' ');
            }
        }
        let names = if r.chance(50) { some_names(&mut r) } else { Vec::new() };
        t.text(&e, &names);
    }
    t.finish(&format!("{what}, seed {seed}"));
}

fn random_tokens(seed: u64) {
    soup("random tokens", SOUP, seed);
}

fn shapes(seed: u64) {
    soup("shapes", SHAPES, seed);
}

fn slots(seed: u64) {
    quiet();
    let (mut t, mut r) = (Tally::default(), Rng::new(seed));
    let pool = values();
    for _ in 0..100_000 {
        let names = some_names(&mut r);
        let more: Vec<Value> = (0..3).map(|_| r.pick(&pool).clone()).collect();
        let mut g = Gen { slots: more.len(), ..Gen::default() };
        let depth = 1 + r.below(5);
        g.expr(&mut r, depth);
        let (mut text, mut bracketed) = (String::new(), false);
        let mut parts = Vec::new();
        for p in &g.pieces {
            match p {
                Piece::Text(s) => {
                    text.push_str(s);
                    parts.push(Part::Text(s));
                }
                Piece::Slot(i) => {
                    let (literal, b) = pasted(&more[*i]);
                    bracketed |= b;
                    text.push_str(&format!(" {literal} "));
                    parts.push(Part::Slot(names.len() + i));
                }
                Piece::InString(i) => {
                    text.push_str(&in_string(&more[*i]).replace('\\', "\\\\").replace('"', "\\\""));
                    parts.push(Part::Slot(names.len() + i));
                }
            }
        }
        t.n += 1;
        let ours = quickexpr_view(Compiler::evalexpr_11(), &parts, &names, &more);
        t.compare(&format!("{text:?} names {names:?}"), evalexpr_view(&text, &names, false).0, ours, bracketed);
    }
    t.finish(&format!("slots, seed {seed}"));
}

// A test for each seed, so they run side by side.
macro_rules! seeds {
    ($($name:ident: $run:ident($seed:expr);)*) => { $(#[test] fn $name() { $run($seed) })* };
}
seeds! {
    generated_1: generated(20261223);
    generated_2: generated(11);
    generated_3: generated(1_000_003);
    random_tokens_1: random_tokens(20261223);
    random_tokens_2: random_tokens(12);
    shapes_1: shapes(20261223);
    shapes_2: shapes(14);
    shapes_3: shapes(1_000_037);
    slots_1: slots(20261223);
    slots_2: slots(13);
    slots_3: slots(1_000_033);
}

/// The same with other seeds: `SEEDS=100 cargo test --release -- --ignored`.
#[test]
#[ignore = "takes as long as it is given"]
fn more_seeds() {
    let seeds: u64 = std::env::var("SEEDS").map_or(4, |n| n.parse().unwrap());
    let next = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= seeds {
                    break;
                }
                [generated, random_tokens, shapes, slots][seed as usize % 4](7_000_003 + seed);
            });
        }
    });
}

/// Shapes a few operators or characters either side of each limit, strings and comments mixed in.
#[test]
fn around_the_limits() {
    quiet();
    let (mut t, mut r) = (Tally::default(), Rng::new(42));
    for n in 990..=1010 {
        for e in [
            format!("{}1{}", "(".repeat(n), ")".repeat(n)),
            format!("{}1", "-".repeat(n)),
            format!("{}true", "!".repeat(n)),
            format!("{}1", "1+".repeat(n)),
            format!("1{}", "==1".repeat(n / 2)),
            format!("{}2", "2^".repeat(n)),
            format!("{}1{}", "f(".repeat(n), ")".repeat(n)),
            format!("\"((((\" + {}1", "-".repeat(n)),
            format!("/* ((( */ {}1", "-".repeat(n)),
            format!("// (((\n{}1", "-".repeat(n)),
            format!("{}\"\\q\"", "-".repeat(n)),
            format!("{}\"open", "(".repeat(n)),
            format!("{}1 /* open", "-".repeat(n)),
        ] {
            t.text(&e, &[]);
        }
    }
    for len in 4090..=4100 {
        for e in [
            "1".repeat(len),
            format!("{}1", " ".repeat(len - 1)),
            format!("{} == \"{}\"", "1".repeat(len - 5), "x".repeat(10_000)),
            format!("1 + {}", "x".repeat(len - 4)),
        ] {
            t.text(&e, &[]);
        }
    }
    for _ in 0..1_000 {
        let (mut e, mut ops) = (String::new(), 0);
        let target = 980 + r.below(40);
        while ops < target {
            let (text, n) = *r.pick(&[("-", 1), ("1+", 1), ("\"a(b\"+", 1), ("/*(*/", 0), ("!!", 2), (" ", 0)]);
            e.push_str(text);
            ops += n;
        }
        e.push('1');
        t.text(&e, &[]);
    }
    assert!(t.refused > 100, "{} refused", t.refused);
    t.finish("around the limits");
}
