//! What an expression is made of, for a program that wants more of it than its value.

use crate::compiler::Compiler;
use crate::token::{Binary, Lexer, Piece, Source};
use crate::tree::{parse, Kind, Tree, Unary};
use crate::value::Value;
use std::fmt;
use std::ops::Range;

/// An expression as a tree, from [`Expr::syntax`](crate::Expr::syntax): to translate it, to explain it, or to refuse
/// some of what the language has.
///
/// ```
/// use quickexpr::{Expr, Term, TermKind, Value};
///
/// /// The same condition for a database.
/// fn sql(term: Term<'_>) -> Result<String, String> {
///     let operands = term.operands().map(sql).collect::<Result<Vec<_>, _>>()?;
///     Ok(match (term.kind(), &*operands) {
///         (TermKind::Value(Value::String(text)), _) => format!("'{}'", text.replace('\'', "''")),
///         (TermKind::Value(value), _) => value.to_string(),
///         (TermKind::Name(name), _) => format!("\"{name}\""),
///         (TermKind::Binary("&&"), [a, b]) => format!("({a} AND {b})"),
///         (TermKind::Binary("=="), [a, b]) => format!("{a} = {b}"),
///         (TermKind::Binary(operator @ ("<" | ">" | "<=" | ">=")), [a, b]) => format!("{a} {operator} {b}"),
///         (TermKind::Call("contains"), [list, value]) => format!("{value} IN {list}"),
///         (TermKind::List, values) => format!("({})", values.join(", ")),
///         _ => return Err(format!("not in a database: {}", term.text())),
///     })
/// }
///
/// let rule = Expr::new("age >= 18 && contains((\"free\", \"pro\"), plan)")?;
/// assert_eq!(sql(rule.syntax().root()).unwrap(), "(\"age\" >= 18 AND \"plan\" IN ('free', 'pro'))");
///
/// let rule = Expr::new("age > 18 && len(name) > 3")?;
/// assert_eq!(sql(rule.syntax().root()), Err("not in a database: len(name)".into()));
/// # Ok::<(), quickexpr::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Syntax {
    text: Box<str>,
    /// The operands of each stand next to each other, somewhere after it.
    parts: Vec<Part>,
}

#[derive(Clone, Debug)]
struct Part {
    what: What,
    position: Range<usize>,
    operands: Range<usize>,
}

/// [`TermKind`] with what it borrows.
#[derive(Clone, Debug)]
enum What {
    Value(Value<'static>),
    Slot(usize),
    Template,
    Name(Box<str>),
    Target(Box<str>),
    Unary(&'static str),
    Binary(&'static str),
    Assign(&'static str),
    Call(Box<str>),
    List,
    Index,
    Chain,
    Unclosed,
}

/// A part of an expression: a value, a name, or something with operands, which are terms too. Round brackets are none:
/// they only say what is an operand of what.
#[derive(Clone, Copy)]
pub struct Term<'s> {
    syntax: &'s Syntax,
    at: usize,
}

/// What a [`Term`] is.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum TermKind<'s> {
    /// A number, a boolean or a string that is written in the expression, or `()`.
    Value(&'s Value<'static>),
    /// The value of a slot that is a [`Part::Slot`](crate::Part::Slot).
    Slot(usize),
    /// A string with slots in it. Its operands are the pieces, strings and slots, in order.
    Template,
    /// The variable of this name.
    Name(&'s str),
    /// The name before an assignment.
    Target(&'s str),
    /// `-` or `!`, and one operand.
    Unary(&'static str),
    /// Any other operator, as it is written, and two operands.
    Binary(&'static str),
    /// `=`, or `+=` and its like as they are written. The operands are a [`Target`](Self::Target), or what else gives
    /// the name as a string, and the value.
    Assign(&'static str),
    /// A call of a function. The operands are its arguments: two in `f(a, b)`, which means the same as `f((a, b))`, and
    /// none in `f()`. Neither has one whose argument went to another operator, as in `&& f x`, which is always an error.
    Call(&'s str),
    /// `(a, b)`, or `[a, b]` with any number of members, which are the operands.
    List,
    /// A member of a list, `list[0]`: the list and the index.
    Index,
    /// Expressions with `;` between them.
    Chain,
    /// More than one operand between a bracket that is never closed and a `;`, which the language allows, as in
    /// `1; (len(a, 2; 3`. All are evaluated, and the value is that of the first.
    Unclosed,
}

impl Syntax {
    /// The whole expression.
    pub fn root(&self) -> Term<'_> {
        Term { syntax: self, at: 0 }
    }

    /// The parts of a text that has been compiled with these settings, so that there is no mistake in it.
    pub(crate) fn new(compiler: &Compiler<'_>, source: Source<'_>) -> Self {
        let mut syntax = Self { text: source.text.into(), parts: Vec::new() };
        let mut lexer = Lexer::new(compiler, source);
        if let Ok((tree, root)) = parse(compiler, &mut lexer) {
            syntax.fill(&tree, root, &lexer);
        }
        if syntax.parts.is_empty() {
            syntax.parts.push(Part { what: What::Value(Value::Empty), position: 0..0, operands: 0..0 });
        }
        syntax
    }

    /// Add the nodes from the root on, one level after the other.
    fn fill(&mut self, tree: &Tree, root: u32, lexer: &Lexer<'_>) {
        // The node of each part, but for the pieces of a string, which have none.
        let mut nodes = vec![Some(inside(tree, root))];
        self.parts.push(self.part(tree, inside(tree, root), lexer));
        let mut at = 0;
        while let Some(node) = nodes.get(at) {
            let start = self.parts.len();
            if let Some(node) = *node {
                let mut from = node;
                if let (Kind::Call(_), Some(list)) = (tree[node].kind, tree.argument_list(node)) {
                    // `f([1])` is another call than `f(1)`, and `f([])` than `f()`.
                    if tree[list].count > 1 {
                        from = list;
                    }
                }
                for kid in tree.kids(from).map(|kid| inside(tree, kid)) {
                    // Nothing in the brackets of a call is no argument.
                    if matches!(tree[from].kind, Kind::Call(_)) && is_nothing(tree, kid) {
                        continue;
                    }
                    nodes.push(Some(kid));
                    self.parts.push(self.part(tree, kid, lexer));
                }
                if let Kind::Template(text, first) = tree[node].kind {
                    let position = self.parts[at].position.clone();
                    lexer.source.pieces(text, first, |piece| {
                        let (what, position) = match piece {
                            Piece::Text(text) => (What::Value(lexer.source.unescaped(text).into()), text.start as usize..text.end as usize),
                            Piece::Slot(slot) => (What::Slot(slot as usize), position.clone()),
                        };
                        nodes.push(None);
                        self.parts.push(Part { what, position, operands: 0..0 });
                    });
                }
            }
            self.parts[at].operands = start..self.parts.len();
            at += 1;
        }
    }

    fn part(&self, tree: &Tree, node: u32, lexer: &Lexer<'_>) -> Part {
        let what = match tree[node].kind {
            // One that has one thing in it is not here.
            Kind::Group if tree[node].count == 0 => What::Value(Value::Empty),
            Kind::Group => What::Unclosed,
            Kind::Unary(Unary::Neg) => What::Unary("-"),
            Kind::Unary(Unary::Not) => What::Unary("!"),
            Kind::Binary(operator) => What::Binary(written(operator, false)),
            Kind::Assign(None) => What::Assign("="),
            Kind::Assign(Some(operator)) => What::Assign(written(operator, true)),
            Kind::Tuple => What::List,
            Kind::Chain => What::Chain,
            Kind::Call(name) => What::Call(lexer.name(name).into()),
            Kind::Index => What::Index,
            Kind::Int(int) => What::Value(Value::Int(int)),
            Kind::Float(float) => What::Value(Value::Float(float)),
            Kind::Boolean(boolean) => What::Value(Value::Boolean(boolean)),
            Kind::Text(text) => What::Value(lexer.source.unescaped(text).into()),
            Kind::Template(..) => What::Template,
            Kind::Slot(slot) => What::Slot(slot as usize),
            Kind::Read(name) => What::Name(lexer.name(name).into()),
            Kind::Write(name) => What::Target(lexer.name(name).into()),
            // The compiler puts these into a tree, and none did here.
            Kind::Custom(_) | Kind::If | Kind::Variable(_) | Kind::Constant(_) => What::Value(Value::Empty),
        };
        let span = tree.span(node);
        let position = if span.is_none() { 0..0 } else { span.start..span.end };
        Part { what, position, operands: 0..0 }
    }
}

impl<'s> Term<'s> {
    fn part(self) -> &'s Part {
        &self.syntax.parts[self.at]
    }

    /// What it is.
    pub fn kind(self) -> TermKind<'s> {
        match &self.part().what {
            What::Value(value) => TermKind::Value(value),
            What::Slot(slot) => TermKind::Slot(*slot),
            What::Template => TermKind::Template,
            What::Name(name) => TermKind::Name(name),
            What::Target(name) => TermKind::Target(name),
            What::Unary(operator) => TermKind::Unary(operator),
            What::Binary(operator) => TermKind::Binary(operator),
            What::Assign(operator) => TermKind::Assign(operator),
            What::Call(name) => TermKind::Call(name),
            What::List => TermKind::List,
            What::Index => TermKind::Index,
            What::Chain => TermKind::Chain,
            What::Unclosed => TermKind::Unclosed,
        }
    }

    /// Its operands, from left to right. An expression that compiles can have an operator with too few or too many: that
    /// is an error of the evaluation, unless the compiler is [`strict`](crate::Compiler::strict).
    pub fn operands(self) -> impl ExactSizeIterator<Item = Term<'s>> + DoubleEndedIterator {
        let syntax = self.syntax;
        self.part().operands.clone().map(move |at| Term { syntax, at })
    }

    /// This term and all those in it, each before its operands.
    pub fn iter(self) -> impl Iterator<Item = Term<'s>> {
        let mut left = vec![self];
        std::iter::from_fn(move || {
            let term = left.pop()?;
            left.extend(term.operands().rev());
            Some(term)
        })
    }

    /// The bytes of the text that it takes, without round brackets around it.
    pub fn position(self) -> Range<usize> {
        self.part().position.clone()
    }

    /// That part of the text.
    pub fn text(self) -> &'s str {
        self.syntax.text.get(self.position()).unwrap_or_default()
    }
}

impl fmt::Debug for Term<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Term").field("kind", &self.kind()).field("text", &self.text()).finish()
    }
}

/// What is in some brackets, through any number of them.
fn inside(tree: &Tree, mut node: u32) -> u32 {
    while let (Kind::Group, Some(only)) = (tree[node].kind, tree.only(node)) {
        node = only;
    }
    node
}

fn is_nothing(tree: &Tree, node: u32) -> bool {
    matches!(tree[node].kind, Kind::Group) && tree[node].count == 0
}

/// An operator as it is written, alone or before the `=` of an assignment.
fn written(operator: Binary, assigns: bool) -> &'static str {
    let [alone, with] = match operator.plain() {
        Binary::Add => ["+", "+="],
        Binary::Sub => ["-", "-="],
        Binary::Mul => ["*", "*="],
        Binary::Div | Binary::FloatDiv => ["/", "/="],
        Binary::Rem => ["%", "%="],
        Binary::Pow => ["^", "^="],
        Binary::And | Binary::AndThen => ["&&", "&&="],
        Binary::Or | Binary::OrElse => ["||", "||="],
        Binary::Eq => ["==", "=="],
        Binary::Ne => ["!=", "!="],
        Binary::Gt => [">", ">"],
        Binary::Lt => ["<", "<"],
        Binary::Ge => [">=", ">="],
        Binary::Le => ["<=", "<="],
        // `plain` gives none of the others.
        _ => ["", ""],
    };
    if assigns {
        with
    } else {
        alone
    }
}
