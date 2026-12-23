//! Tokens to a tree, with evalexpr 11.3.1's precedences and its handling of everything irregular,
//! so an expression means what it means there. The method is evalexpr's: each token is put into
//! the tree built so far, at the place its precedence gives it, and unfinished brackets and lists
//! wait on a stack. evalexpr is copyright (c) 2019 Sebastian Schmidt, under the MIT licence (see
//! `tests/evalexpr_11_3_1/LICENSE`).
//!
//! The nodes are in one list and refer to each other by index, so nothing here recurses.

use crate::error::{Error, Span};
use crate::token::{Binary, Piece, Token};
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unary {
    Neg,
    Not,
}

#[derive(Debug)]
pub(crate) enum Kind {
    /// The whole expression, or what is in a pair of brackets.
    Group,
    Unary(Unary),
    Binary(Binary),
    Assign(Option<Binary>),
    /// `1, 2`
    Tuple,
    /// `1; 2`
    Chain,
    Call(String),
    /// A call of the caller's function at this place in the compiler's list.
    Custom(u32),
    /// `if` with three operands, of which it evaluates two.
    If,
    /// `a[0]`: the list, and which member.
    Index,
    Value(Value<'static>),
    Slot(u32),
    Template(Vec<Piece>),
    Read(String),
    /// The name before an assignment. As a value it is the name itself.
    Write(String),
}

#[derive(Debug)]
pub(crate) struct Node {
    pub kind: Kind,
    pub kids: Kids,
}

/// A node's operands. Most have one or two, which are kept here and not in a list of their own.
#[derive(Clone, Debug)]
pub(crate) enum Kids {
    Few([usize; 2], u8),
    Many(Vec<usize>),
}

impl Node {
    pub(crate) fn kids(&self) -> &[usize] {
        match &self.kids {
            Kids::Few(kids, n) => &kids[..*n as usize],
            Kids::Many(kids) => kids,
        }
    }

    fn push(&mut self, kid: usize) {
        match &mut self.kids {
            Kids::Few(kids, n) if *n < 2 => {
                kids[*n as usize] = kid;
                *n += 1;
            }
            Kids::Few([a, b], _) => self.kids = Kids::Many(vec![*a, *b, kid]),
            Kids::Many(kids) => kids.push(kid),
        }
    }

    fn pop(&mut self) -> Option<usize> {
        match &mut self.kids {
            Kids::Few(_, 0) => None,
            Kids::Few(kids, n) => {
                *n -= 1;
                Some(kids[*n as usize])
            }
            Kids::Many(kids) => kids.pop(),
        }
    }
}

impl From<[usize; 2]> for Kids {
    fn from(kids: [usize; 2]) -> Self {
        Kids::Few(kids, 2)
    }
}

/// Which brackets a group is in.
#[derive(Clone, Copy, PartialEq)]
enum Bracket {
    Round,
    /// `[1, 2]`
    List,
    /// `a[1]`
    Index,
}

/// How tightly a name or a value holds. Nothing goes below it.
const VALUE: u8 = 200;

impl Kind {
    fn precedence(&self) -> u8 {
        match self {
            Kind::Index => 195,
            Kind::Call(_) => 190,
            Kind::Binary(Binary::Pow) => 120,
            Kind::Unary(_) => 110,
            Kind::Binary(Binary::Mul | Binary::Div | Binary::Rem) => 100,
            Kind::Binary(Binary::Add | Binary::Sub) => 95,
            Kind::Binary(Binary::And) => 75,
            Kind::Binary(Binary::Or) => 70,
            Kind::Binary(_) => 80,
            Kind::Assign(_) => 50,
            Kind::Tuple => 40,
            Kind::Chain => 0,
            _ => VALUE,
        }
    }

    /// How many operands it takes; `None` for any number.
    fn arity(&self) -> Option<usize> {
        match self {
            Kind::Binary(_) | Kind::Assign(_) | Kind::Index => Some(2),
            Kind::Unary(_) | Kind::Call(_) | Kind::Group => Some(1),
            Kind::Tuple | Kind::Chain => None,
            _ => Some(0),
        }
    }

    fn is_sequence(&self) -> bool {
        matches!(self, Kind::Tuple | Kind::Chain)
    }
}

pub(crate) struct Tree {
    pub nodes: Vec<Node>,
    /// Where each node's own token is, if errors are to say it, and then where all of it is.
    spans: Vec<Span>,
    locate: bool,
    /// Where the token is that is being put into the tree.
    at: Span,
}

impl std::ops::Index<usize> for Tree {
    type Output = Node;
    fn index(&self, at: usize) -> &Node {
        &self.nodes[at]
    }
}

impl Tree {
    /// The tree of an expression, and its root. `spans` says where the tokens are, or nothing.
    pub(crate) fn build(tokens: Vec<Token>, spans: Vec<Span>, square: bool) -> Result<(Self, usize), Error> {
        let mut tree = Tree { nodes: Vec::new(), spans: Vec::new(), locate: !spans.is_empty(), at: Span::NONE };
        match tree.put(tokens, &spans, square) {
            Ok(root) => {
                tree.widen(root);
                Ok((tree, root))
            }
            Err(e) => Err(tree.at.locate(e)),
        }
    }

    /// Put the tokens into the tree one by one. After an error, `at` is where it is.
    fn put(&mut self, tokens: Vec<Token>, spans: &[Span], square: bool) -> Result<usize, Error> {
        let tree = self;
        // One for each token and one for the whole. Lists and chains add a few more.
        tree.nodes.reserve(tokens.len() + 1);
        let mut open = vec![tree.group()];
        // What closes the open brackets, followed only when there is more than one kind.
        let mut brackets = Vec::new();
        let mut after_value = false;
        let count = tokens.len();
        let mut tokens = tokens.into_iter();
        while let Some(token) = tokens.next() {
            if tree.locate {
                tree.at = spans[count - tokens.len() - 1];
            }
            let ends_value = token.ends_value();
            let node = match token {
                Token::Open => {
                    if square {
                        brackets.push(Bracket::Round);
                    }
                    open.push(tree.open());
                    after_value = ends_value;
                    continue;
                }
                Token::OpenSquare => {
                    if after_value {
                        // `a[1]` is an operator between `a` and what is in the brackets.
                        let index = tree.add(Kind::Index);
                        tree.place(&mut open, index)?;
                    }
                    brackets.push(if after_value { Bracket::Index } else { Bracket::List });
                    open.push(tree.open());
                    after_value = ends_value;
                    continue;
                }
                Token::Close => {
                    if open.len() == 1 || square && brackets.pop() != Some(Bracket::Round) {
                        return Err(Error::UnmatchedClosing);
                    }
                    tree.close(&mut open)?
                }
                Token::CloseSquare => {
                    let bracket = brackets.pop().filter(|bracket| *bracket != Bracket::Round);
                    let bracket = bracket.ok_or(Error::UnmatchedSquareBracket)?;
                    let group = tree.close(&mut open)?;
                    if bracket == Bracket::List {
                        tree.make_list(group);
                    }
                    group
                }
                Token::Minus if after_value => tree.add(Kind::Binary(Binary::Sub)),
                Token::Minus => tree.add(Kind::Unary(Unary::Neg)),
                Token::Not => tree.add(Kind::Unary(Unary::Not)),
                Token::Binary(operator) => tree.add(Kind::Binary(operator)),
                Token::Assign(operator) => tree.add(Kind::Assign(operator)),
                Token::Comma => tree.add(Kind::Tuple),
                Token::Semicolon => tree.add(Kind::Chain),
                Token::Value(value) => tree.add(Kind::Value(value)),
                Token::Slot(slot) => tree.add(Kind::Slot(slot)),
                Token::Template(pieces) => tree.add(Kind::Template(pieces)),
                Token::Word(name) => tree.add(match tokens.as_slice().first() {
                    Some(Token::Assign(_)) => Kind::Write(name),
                    Some(next) if next.starts_value() => Kind::Call(name),
                    _ => Kind::Read(name),
                }),
            };
            after_value = ends_value;
            tree.place(&mut open, node)?;
        }
        tree.close_sequences(&mut open)?;
        match open.as_slice() {
            [root] => Ok(*root),
            _ => {
                if let Some(bracket) = open.last().and_then(|group| tree.spans.get(*group)) {
                    tree.at = *bracket;
                }
                Err(match brackets.last() {
                    Some(Bracket::List | Bracket::Index) => Error::UnmatchedSquareBracket,
                    _ => Error::UnmatchedOpening,
                })
            }
        }
    }

    /// Put a finished node or an operator after what is there.
    #[inline]
    fn place(&mut self, open: &mut Vec<usize>, node: usize) -> Result<(), Error> {
        let last = open.pop().ok_or(Error::UnmatchedClosing)?;
        if self[node].kind.is_sequence() {
            return self.sequence(open, last, node);
        }
        // Into the last member of a list, or into the bracket itself.
        let into = match self[last].kind.is_sequence() {
            true => *self[last].kids().last().expect("a sequence is made with a member"),
            false => last,
        };
        self.insert(into, node)?;
        open.push(last);
        Ok(())
    }

    /// Add a node, whose token is the one that is being put into the tree.
    pub(crate) fn add(&mut self, kind: Kind) -> usize {
        if self.locate {
            self.spans.push(self.at);
        }
        self.nodes.push(Node { kind, kids: Kids::Few([0; 2], 0) });
        self.nodes.len() - 1
    }

    /// Add a node that takes the place of another.
    pub(crate) fn add_at(&mut self, node: usize, kind: Kind, kids: Kids) -> usize {
        self.at = self.span(node);
        let new = self.add(kind);
        self.nodes[new].kids = kids;
        new
    }

    /// A group that no brackets are written for.
    fn group(&mut self) -> usize {
        let group = self.add(Kind::Group);
        if self.locate {
            self.spans[group] = Span::NONE;
        }
        group
    }

    /// The group of the bracket that is being put into the tree.
    fn open(&mut self) -> usize {
        self.add(Kind::Group)
    }

    /// The group of the bracket that is closed here.
    fn close(&mut self, open: &mut Vec<usize>) -> Result<usize, Error> {
        self.close_sequences(open)?;
        let group = open.pop().ok_or(Error::UnmatchedClosing)?;
        if self.locate {
            self.at = self.spans[group].join(self.at);
            self.spans[group] = self.at;
        }
        Ok(group)
    }

    /// Make the content of square brackets a list, also when it is one value or none.
    fn make_list(&mut self, group: usize) {
        match self[group].kids() {
            [list] if matches!(self[*list].kind, Kind::Tuple) => {
                // What follows the last comma may be nothing.
                let list = *list;
                if self[list].kids().last().is_some_and(|last| self.is_group(*last) && self[*last].kids().is_empty()) {
                    self.nodes[list].pop();
                }
            }
            _ => {
                let list = self.add(Kind::Tuple);
                self.nodes[list].kids = std::mem::replace(&mut self.nodes[group].kids, Kids::Few([list, 0], 1));
            }
        }
    }

    /// Where a node and all below it are.
    pub(crate) fn span(&self, node: usize) -> Span {
        self.spans.get(node).copied().unwrap_or(Span::NONE)
    }

    /// Make each node's span cover those below it.
    fn widen(&mut self, root: usize) {
        if !self.locate {
            return;
        }
        let mut path = vec![(root, 0)];
        while let Some((at, done)) = path.last_mut() {
            if let Some(kid) = self.nodes[*at].kids().get(*done) {
                *done += 1;
                path.push((*kid, 0));
                continue;
            }
            let span = self.spans[*at];
            path.pop();
            if let Some((parent, _)) = path.last() {
                self.spans[*parent] = self.spans[*parent].join(span);
            }
        }
    }

    fn is_group(&self, at: usize) -> bool {
        matches!(self[at].kind, Kind::Group)
    }

    /// Whether `node` goes below `last`, the last operand of a complete operator, and not above.
    fn goes_below(&self, last: usize, node: usize) -> bool {
        let (operand, last, node) = (last, &self[last].kind, &self[node].kind);
        match node {
            Kind::Unary(_) | Kind::Call(_) => true,
            // `a = b = 1` is `a = (b = 1)`. Everything else of one precedence goes left to right.
            Kind::Assign(None) if matches!(last, Kind::Assign(None)) => true,
            // `f(x)[0]` is a member of what `f` gives, and `f x[0]` gives `f` a member of `x`.
            Kind::Index if matches!(last, Kind::Call(_)) => !matches!(self[operand].kids(), [only] if self.is_group(*only)),
            _ => last.precedence() < node.precedence(),
        }
    }

    /// Put a node where it belongs on the right-hand edge of the tree under `at`.
    fn insert(&mut self, mut at: usize, node: usize) -> Result<(), Error> {
        loop {
            match (self[at].kind.arity(), self[at].kids().last()) {
                (Some(0), _) => return Err(Error::MisplacedValue),
                (Some(arity), Some(&last)) if arity == self[at].kids().len() => {
                    if self.goes_below(last, node) {
                        at = last;
                        continue;
                    }
                    if self[node].kind.arity() == Some(0) {
                        return Err(Error::MisplacedValue);
                    }
                    // Brackets take the place of a value only when they are empty.
                    let full = !self[node].kids().is_empty();
                    if self.is_group(node) && (self.is_group(at) || self.is_group(last) || full) {
                        return Err(Error::MissingOperator);
                    }
                    if matches!(self[last].kind, Kind::Index) && matches!(self[node].kind, Kind::Assign(_)) {
                        return Err(Error::NotAssignable);
                    }
                    self.nodes[at].pop();
                    self.nodes[at].push(node);
                    self.nodes[node].push(last);
                    return Ok(());
                }
                _ => {
                    self.nodes[at].push(node);
                    return Ok(());
                }
            }
        }
    }

    /// Start or continue a list or a chain at `last`, which was taken off the end of `open`.
    fn sequence(&mut self, open: &mut Vec<usize>, last: usize, node: usize) -> Result<(), Error> {
        match (&self[last].kind, &self[node].kind) {
            (Kind::Tuple, Kind::Tuple) | (Kind::Chain, Kind::Chain) => {
                let next = self.group();
                self.nodes[last].push(next);
                open.push(last);
            }
            (Kind::Group, _) => {
                let outer = self.group();
                // The brackets are around the whole list, not around its first member.
                if self.locate {
                    self.spans.swap(outer, last);
                }
                let next = self.group();
                self.nodes[node].push(last);
                self.nodes[node].push(next);
                open.push(outer);
                open.push(node);
            }
            // A list inside a chain starts with the chain's last member.
            (Kind::Chain, _) => {
                let member = self.nodes[last].pop().expect("a sequence is made with a member");
                let next = self.group();
                self.nodes[node].push(member);
                self.nodes[node].push(next);
                open.extend([last, node]);
            }
            // A `;` after a list closes everything down to the chain the list is in.
            _ => {
                let mut closed = last;
                loop {
                    match open.pop() {
                        Some(outer) if matches!(self[outer].kind, Kind::Chain) => {
                            open.push(outer);
                            break;
                        }
                        Some(outer) => {
                            self.nodes[outer].push(closed);
                            closed = outer;
                        }
                        None => return Err(Error::UnmatchedClosing),
                    }
                }
                self.nodes[node].push(closed);
                open.push(node);
            }
        }
        Ok(())
    }

    /// Close the lists and chains at the end of `open`, down to the bracket they are in.
    fn close_sequences(&mut self, open: &mut Vec<usize>) -> Result<(), Error> {
        let mut closed = open.pop().ok_or(Error::UnmatchedClosing)?;
        while !self.is_group(closed) {
            let outer = open.pop().ok_or(Error::UnmatchedClosing)?;
            self.nodes[outer].push(closed);
            closed = outer;
        }
        if self[closed].kids().len() > 1 {
            return Err(Error::MissingOperator);
        }
        open.push(closed);
        Ok(())
    }
}
