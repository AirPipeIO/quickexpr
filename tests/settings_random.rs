//! Generated expressions for the settings. What the answer must be comes from an interpreter written
//! here, or from the same expression written without the setting, and not from the crate's own code.

use quickexpr::{Compiler, Error, Expr, Function, Value};
use std::ops::Range;

/// xorshift64*, so a failure names a seed that gives it again.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize % n
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// How many cases of each kind, for each of four threads: `CASES=1000000 cargo test --release`.
fn cases() -> usize {
    std::env::var("CASES").map_or(if cfg!(debug_assertions) { 4_000 } else { 60_000 }, |n| n.parse().unwrap())
}

fn on_threads(run: impl Fn(&mut Rng) + Sync) {
    std::thread::scope(|threads| {
        for seed in 1..=4 {
            let run = &run;
            threads.spawn(move || {
                let mut rng = Rng::new(seed);
                (0..cases()).for_each(|_| run(&mut rng));
            });
        }
    });
}

fn owned(result: Result<Value<'_>, Error>) -> Result<Value<'static>, Error> {
    result.map(Value::into_owned)
}

// What is evaluated, and in which order. -----------------------------------------------------------

/// An expression over two variables that it assigns to, `v0` and `v1`, and two it only reads.
#[derive(Debug)]
enum Node {
    Bool(bool),
    Int(i64),
    Var(usize),
    Slot(usize),
    /// `1 / 0`
    Fails,
    Unknown,
    /// `(v0 = x) == ()`, which is true.
    Set(usize, Box<Node>),
    /// `(v0 &&= x) == ()`, or with `||=`.
    Update(usize, bool, Box<Node>),
    /// `&&` or `||`
    Logic(bool, Box<Node>, Box<Node>),
    If(Box<[Node; 3]>),
    Add(Box<Node>, Box<Node>),
    Not(Box<Node>),
    Greater(Box<Node>, Box<Node>),
}
use Node::*;

fn node(rng: &mut Rng, depth: usize) -> Node {
    let kid = |rng: &mut Rng| Box::new(node(rng, depth - 1));
    match if depth == 0 { rng.below(9) } else { rng.below(24) } {
        0 | 1 => Bool(rng.below(2) == 0),
        2 => Int(rng.below(5) as i64 - 2),
        3 | 4 => Var(rng.below(2)),
        5 | 6 => Slot(rng.below(2)),
        7 => Fails,
        8 => [Unknown, Bool(true), Slot(0)].into_iter().nth(rng.below(3)).unwrap(),
        9 | 10 => Set(rng.below(2), kid(rng)),
        11 => Update(rng.below(2), rng.below(2) == 0, kid(rng)),
        12..=17 => Logic(rng.below(2) == 0, kid(rng), kid(rng)),
        18..=20 => If(Box::new([node(rng, depth - 1), node(rng, depth - 1), node(rng, depth - 1)])),
        21 => Add(kid(rng), kid(rng)),
        22 => Not(kid(rng)),
        _ => Greater(kid(rng), kid(rng)),
    }
}

fn text(node: &Node, out: &mut String) {
    let mut join = |parts: &[&str], kids: &[&Node]| {
        for (i, part) in parts.iter().enumerate() {
            out.push_str(part);
            if let Some(kid) = kids.get(i) {
                text(kid, out);
            }
        }
    };
    match node {
        Bool(b) => out.push_str(&b.to_string()),
        Int(i) => out.push_str(&format!("({i})")),
        Var(v) => out.push_str(&format!("v{v}")),
        Slot(s) => out.push_str(&format!("s{s}")),
        Fails => out.push_str("(1 / 0)"),
        Unknown => out.push_str("zz"),
        Set(v, x) => join(&[&format!("((v{v} = "), ") == ())"], &[x]),
        Update(v, and, x) => join(&[&format!("((v{v} {} ", if *and { "&&=" } else { "||=" }), ") == ())"], &[x]),
        Logic(and, l, r) => join(&["(", if *and { " && " } else { " || " }, ")"], &[l, r]),
        If(kids) => join(&["if(", ", ", ", ", ")"], &[&kids[0], &kids[1], &kids[2]]),
        Add(l, r) => join(&["(", " + ", ")"], &[l, r]),
        Not(x) => join(&["(!", ")"], &[x]),
        Greater(l, r) => join(&["(", " > ", ")"], &[l, r]),
    }
}

type Known = Value<'static>;

/// The rules, as LANGUAGE.md has them, on a tree. `lazy` is `short_circuit`.
struct Interpreter {
    lazy: bool,
    vars: [Known; 2],
    slots: [Known; 2],
}

impl Interpreter {
    fn logic(&mut self, and: bool, left: Known, right: &Node) -> Result<Known, String> {
        if self.lazy {
            let left = left.as_bool().map_err(|e| e.to_string())?;
            if left != and {
                return Ok(Value::Boolean(left));
            }
            return self.eval(right)?.as_bool().map(Value::Boolean).map_err(|e| e.to_string());
        }
        let right = self.eval(right)?;
        self.both(and, left, right)
    }

    fn both(&self, and: bool, left: Known, right: Known) -> Result<Known, String> {
        let left = left.as_bool().map_err(|e| e.to_string())?;
        let right = right.as_bool().map_err(|e| e.to_string())?;
        Ok(Value::Boolean(if and { left && right } else { left || right }))
    }

    fn set(&mut self, var: usize, value: Known) -> Result<Known, String> {
        let kind = |v: &Known| if let Value::Int(_) = v { "Int" } else { "Boolean" };
        if kind(&self.vars[var]) != kind(&value) {
            return Err(format!("Expected a Value::{}, but got {value:?}.", kind(&self.vars[var])));
        }
        self.vars[var] = value;
        Ok(Value::Boolean(true))
    }

    fn eval(&mut self, node: &Node) -> Result<Known, String> {
        let number = |v: &Known| matches!(v, Value::Int(_));
        let neither = |v: &Known| format!("Expected a Value::Number or a Value::String, but got {v:?}.");
        Ok(match node {
            Bool(b) => Value::Boolean(*b),
            Int(i) => Value::Int(*i),
            Var(v) => self.vars[*v].clone(),
            Slot(s) => self.slots[*s].clone(),
            Fails => return Err("Error dividing 1 / 0".into()),
            Unknown => return Err("Variable identifier is not bound to anything by context: \"zz\".".into()),
            Set(var, value) => {
                let value = self.eval(value)?;
                self.set(*var, value)?
            }
            Update(var, and, value) if self.lazy => {
                let new = self.logic(*and, self.vars[*var].clone(), value)?;
                self.set(*var, new)?
            }
            Update(var, and, value) => {
                let value = self.eval(value)?;
                let new = self.both(*and, self.vars[*var].clone(), value)?;
                self.set(*var, new)?
            }
            Logic(and, l, r) => {
                let l = self.eval(l)?;
                self.logic(*and, l, r)?
            }
            If(kids) if self.lazy => {
                let yes = self.eval(&kids[0])?.as_bool().map_err(|e| e.to_string())?;
                self.eval(&kids[if yes { 1 } else { 2 }])?
            }
            If(kids) => {
                let [test, yes, no] = [self.eval(&kids[0])?, self.eval(&kids[1])?, self.eval(&kids[2])?];
                if test.as_bool().map_err(|e| e.to_string())? {
                    yes
                } else {
                    no
                }
            }
            Not(x) => Value::Boolean(!self.eval(x)?.as_bool().map_err(|e| e.to_string())?),
            Add(l, r) | Greater(l, r) => {
                let (l, r) = (self.eval(l)?, self.eval(r)?);
                match (&l, &r, node) {
                    (Value::Int(l), Value::Int(r), Add(..)) => Value::Int(l + r),
                    (Value::Int(l), Value::Int(r), _) => Value::Boolean(l > r),
                    _ => return Err(neither(if number(&l) { &r } else { &l })),
                }
            }
        })
    }
}

#[test]
fn what_is_evaluated() {
    on_threads(|rng| {
        let depth = 1 + rng.below(5);
        let root = node(rng, depth);
        let mut expression = String::from("r = ");
        text(&root, &mut expression);
        expression.push_str("; (r, v0, v1)");
        let value = |rng: &mut Rng| if rng.below(4) == 0 { Value::Int(rng.below(3) as i64) } else { Value::Boolean(rng.below(2) == 0) };
        let values: [Known; 4] = [value(rng), value(rng), value(rng), value(rng)];
        let [v0, v1, s0, s1] = values.clone();
        let plain = Compiler::new().names(&["v0", "v1", "s0", "s1"]);
        for lazy in [false, true] {
            let mut by_hand = Interpreter { lazy, vars: [v0.clone(), v1.clone()], slots: [s0.clone(), s1.clone()] };
            let result = by_hand.eval(&root);
            let [v0, v1] = by_hand.vars;
            let want = result.map(|r| Value::Tuple(vec![r, v0, v1]));
            let compiler = if lazy { plain.short_circuit() } else { plain };
            let got = owned(compiler.compile(&expression).unwrap().eval(&values));
            assert_eq!(got.clone().map_err(|e| e.to_string()), want, "lazy {lazy}: {expression} with {values:?}");

            // With places, the same result, and the place is where the error is.
            let located = compiler.locate_errors().compile(&expression).unwrap();
            assert_eq!(owned(located.eval(&values)).map_err(Error::without_position), got, "{expression}");

            // A strict compiler refuses nothing that can work.
            match compiler.strict().compile(&expression) {
                Ok(e) => assert_eq!(owned(e.eval(&values)), got, "{expression}"),
                Err(e) => assert!(got.is_err() || expression.contains("zz"), "{expression}: {e}"),
            }
        }
    });
}

// Square brackets. ---------------------------------------------------------------------------------

/// What an expression is made of, which says where it needs brackets around it.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Tight {
    Loose,
    Sum,
    Product,
    Unary,
    /// A call without brackets around what it takes.
    Call,
    /// What an index can follow.
    Value,
}

/// An expression with square brackets, and the same one with calls of `get`, `one` and `none` and
/// brackets around everything.
struct Twice {
    square: String,
    round: String,
    tight: Tight,
}

fn twice(rng: &mut Rng, depth: usize) -> Twice {
    use Tight::*;
    let make = |square: String, round: String, tight| Twice { square, round, tight };
    // The part, in brackets if it would not hold together otherwise.
    let part = |rng: &mut Rng, least: Tight| {
        let t = twice(rng, depth - 1);
        (if t.tight < least || rng.below(12) == 0 { format!("({})", t.square) } else { t.square }, t.round)
    };
    match if depth == 0 { rng.below(5) } else { rng.below(17) } {
        0..=2 => {
            let leaf = *rng.pick(&["0", "1", "2", "a", "b", "rows", "\"x\"", "true"]);
            make(leaf.into(), leaf.into(), Value)
        }
        3 | 4 => {
            let n = rng.below(2);
            let (square, round) = [("[]", "none()"), ("rows[1]", "get(rows, 1)")][n];
            make(square.into(), round.into(), Value)
        }
        5..=9 => {
            let ((list, list_round), (at, at_round)) = (part(rng, Value), part(rng, Loose));
            let space = if rng.below(5) == 0 { " " } else { "" };
            make(format!("{list}{space}[{at}]"), format!("get({list_round}, {at_round})"), Value)
        }
        10 | 11 => {
            let kids: Vec<_> = (0..1 + rng.below(3)).map(|_| part(rng, Sum)).collect();
            let join = |parts: Vec<&str>| parts.join(", ");
            let comma = if rng.below(4) == 0 { "," } else { "" };
            let square = format!("[{}{comma}]", join(kids.iter().map(|k| k.0.as_str()).collect()));
            let round = join(kids.iter().map(|k| k.1.as_str()).collect());
            make(square, if kids.len() == 1 { format!("one({round})") } else { format!("({round})") }, Value)
        }
        12 => {
            let (x, round) = part(rng, Unary);
            make(format!("-{x}"), format!("(-{round})"), Unary)
        }
        13 => {
            let ((l, l_round), (r, r_round)) = (part(rng, Sum), part(rng, Product));
            make(format!("{l} + {r}"), format!("({l_round} + {r_round})"), Sum)
        }
        14 => {
            let ((l, l_round), (r, r_round)) = (part(rng, Product), part(rng, Unary));
            make(format!("{l} * {r}"), format!("({l_round} * {r_round})"), Product)
        }
        15 => {
            let (x, round) = part(rng, Loose);
            make(format!("wrap({x})"), format!("wrap({round})"), Value)
        }
        _ => {
            let (x, round) = part(rng, Call);
            // A name before a square bracket is a list, so what it calls has to be told apart.
            let square = if x.starts_with(['(', '[', '-']) { format!("wrap({x})") } else { format!("wrap {x}") };
            let tight = if square.starts_with("wrap(") { Value } else { Call };
            make(square, format!("wrap({round})"), tight)
        }
    }
}

#[test]
fn square_brackets() {
    let functions = [
        Function::new("get", |argument| {
            let [list, at] = argument.as_array()?;
            let at = at.as_int()?;
            let member = usize::try_from(at).ok().and_then(|at| list.as_tuple().ok()?.get(at));
            member.cloned().map(Value::into_owned).ok_or(Error::OutOfBounds)
        }),
        Function::new("one", |value| Ok(Value::Tuple(vec![value.clone().into_owned()]))),
        Function::new("none", |_| Ok(Value::Tuple(vec![]))),
        Function::new("wrap", |value| Ok(Value::Tuple(vec![value.clone().into_owned(), 1.into()]))),
    ];
    let plain = Compiler::new().functions(&functions).names(&["a", "b", "rows"]);
    let numbers = |numbers: &[i64]| Value::Tuple(numbers.iter().map(|n| Value::Int(*n)).collect());
    let slots = [numbers(&[1, 0, 2]), 1.into(), Value::Tuple(vec![numbers(&[2, 1]), numbers(&[0, 1, 2]), "y".into()])];
    let values = std::sync::atomic::AtomicUsize::new(0);
    on_threads(|rng| {
        let depth = 1 + rng.below(5);
        let Twice { square, round, .. } = twice(rng, depth);
        let got = plain.square_brackets().compile(&square).and_then(|e| owned(e.eval(&slots)));
        let want = plain.compile(&round).and_then(|e| owned(e.eval(&slots)));
        assert_eq!(got.clone().ok(), want.clone().ok(), "{square}\n{round}\n{got:?}\n{want:?}");
        values.fetch_add(got.is_ok() as usize, std::sync::atomic::Ordering::Relaxed);
    });
    let values = values.into_inner();
    assert!(values > cases() / 2, "only {values} gave a value");
}

// Division, and places. ----------------------------------------------------------------------------

/// An arithmetic expression, and the same one with `div(a, b)` for `a / b`.
fn divisions(rng: &mut Rng, depth: usize) -> (String, String) {
    if depth == 0 || rng.below(5) == 0 {
        let leaf = *rng.pick(&["0", "1", "3", "7", "2.5", "a", "b", "\"x\""]);
        return (leaf.into(), leaf.into());
    }
    let ((l, l_div), (r, r_div)) = (divisions(rng, depth - 1), divisions(rng, depth - 1));
    let operator = *rng.pick(&["/", "/", "+", "-", "*", "%"]);
    let round = if operator == "/" { format!("div({l_div}, {r_div})") } else { format!("({l_div} {operator} {r_div})") };
    (format!("({l} {operator} {r})"), round)
}

/// The part of the text that an error is about, put to a compiler by itself.
fn part_alone(compiler: Compiler<'_>, text: &str, place: Range<usize>, slots: &[Value<'_>]) -> Result<Value<'static>, Error> {
    let part = text.get(place).expect("a place is between characters");
    compiler.compile(part).and_then(|e| owned(e.eval(slots)))
}

#[test]
fn division_and_the_place_of_an_error() {
    let functions = [Function::new("div", |argument| {
        let [a, b] = argument.as_array()?;
        Ok(Value::Float(a.as_number()? / b.as_number()?))
    })];
    let plain = Compiler::new().functions(&functions).names(&["a", "b"]);
    let slots = [Value::Int(5), Value::Float(0.5)];
    on_threads(|rng| {
        let depth = 1 + rng.below(5);
        let (text, by_call) = divisions(rng, depth);
        let shown = |e: Result<Value, Error>| e.map_or_else(|e| e.to_string(), |v| format!("{v:?}"));
        let float = plain.float_division().compile(&text).unwrap();
        assert_eq!(shown(float.eval(&slots)), shown(plain.compile(&by_call).unwrap().eval(&slots)), "{text}");
        for compiler in [plain, plain.float_division(), plain.short_circuit()] {
            let Err(error) = owned(compiler.locate_errors().compile(&text).unwrap().eval(&slots)) else { continue };
            let place = error.position().expect("each of these errors has a place");
            assert_eq!(part_alone(compiler, &text, place, &slots), Err(error.without_position()), "{text}");
        }
    });
}

// Any text at all. ---------------------------------------------------------------------------------

const TOKENS: &[&str] = &[
    "(", "(", ")", ")", "[", "[", "]", "]", ",", ",", ";", ";", "=", "+=", "&&=", "||=", "/=", "-", "+", "/", "*", "^", "!", "&&", "&&",
    "||", "||", "==", "<", "1", "0", "2.5", "\"a\"", "\"b\"", "a", "a", "b", "é", "len", "if", "if(", "mine", "typeof", "max", "contains",
    "true", "false", "()", "/*x*/", "//x\n", " ", "\"", "\\", "&", "|", "0x", ".", "1_0",
];

/// No text makes any settings panic, and a setting that only reports more changes no result.
#[test]
fn any_text_with_any_settings() {
    let functions = [Function::new("mine", |v| Ok(v.clone().into_owned()))];
    let slots = [Value::Tuple(vec![1.into(), "a".into(), Value::Tuple(vec![true.into()])]), Value::Boolean(true)];
    on_threads(|rng| {
        let text: String = (0..1 + rng.below(14)).map(|_| *rng.pick(TOKENS)).collect();
        let mut compiler = Compiler::new().names(&["a", "b"]);
        let (all, on) = (rng.below(4) == 0, rng.below(64));
        for (bit, with) in
            [Compiler::float_division, Compiler::short_circuit, Compiler::square_brackets, Compiler::untyped_variables, Compiler::read_only]
                .into_iter()
                .enumerate()
        {
            if all || on & (1 << bit) != 0 {
                compiler = with(compiler);
            }
        }
        if on & 32 != 0 {
            compiler = compiler.functions(&functions);
        }
        let eval = |e: Result<Expr, Error>| e.and_then(|e| owned(e.eval(&slots)));
        let shown = |r: &Result<Value, Error>| format!("{r:?}");
        let plain = eval(compiler.compile(&text));
        let located = eval(compiler.locate_errors().compile(&text));
        if let Err(error) = &located {
            let place = error.position().unwrap_or_else(|| panic!("no place: {text:?}: {error}"));
            assert!(text.get(place.clone()).is_some(), "{text:?}: {error}");
        }
        assert_eq!(shown(&located.map_err(Error::without_position)), shown(&plain), "{text:?}");
        match compiler.strict().compile(&text) {
            Ok(e) => assert_eq!(shown(&owned(e.eval(&slots))), shown(&plain), "{text:?}"),
            // With `short_circuit`, a name that is not reached is a mistake all the same.
            Err(e) => assert!(plain.is_err() || on & 2 != 0 || all, "{text:?}: {e}"),
        }
    });
}
