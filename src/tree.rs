//! Tokens to a tree, with evalexpr 11.3.1's precedences and its handling of everything irregular,
//! so an expression means what it means there. The rules are evalexpr's: each token is put into
//! the tree built so far, at the place its precedence gives it, and unfinished brackets and lists
//! wait on a stack. evalexpr is copyright (c) 2019 Sebastian Schmidt, under the MIT licence (see
//! `tests/evalexpr_11_3_1/LICENSE`).
//!
//! evalexpr looks for that place from the top of the tree each time, down its right-hand edge. Here the
//! edge is kept as a list, which is looked at from its end: what an operator passes on its way up is no
//! longer on the edge afterwards, so all of them together take time in proportion to the text.
//!
//! The nodes are in one list and refer to each other by index, so nothing here recurses.

use crate::error::{Error, Span};
use crate::stack::Stack;
use crate::token::{Binary, Lexer, Name, Text, Token};
use crate::Compiler;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unary {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug)]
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
    Call(Name),
    /// A call of the caller's function at this place in the compiler's list.
    Custom(u32),
    /// `if` with three operands, of which it evaluates two.
    If,
    /// `a[0]`: the list, and which member.
    Index,
    Int(i64),
    Float(f64),
    Boolean(bool),
    Text(Text),
    /// A string literal with slots in it, and the first of them.
    Template(Text, u32),
    Slot(u32),
    /// The variable of this number, in the place of a name that is read.
    Variable(u32),
    Read(Name),
    /// The constant at this place in the compiler's list, in the place of its name.
    Constant(u32),
    /// The name before an assignment. As a value it is the name itself.
    Write(Name),
}

/// No node.
const NONE: u32 = u32::MAX;

/// A node, and those next to it. A node's operands are a list from its first to its last.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub kind: Kind,
    /// How many operands it has.
    pub count: u32,
    first: u32,
    last: u32,
    next: u32,
    before: u32,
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

/// How tightly a name, a value or a pair of brackets holds. Nothing goes below it.
const VALUE: u16 = 400;
/// A call with its argument in brackets, which is a value only to `[0]` after it.
const CALLED: u16 = 395;

impl Kind {
    /// How tightly it holds what is below it.
    #[inline]
    pub(crate) fn precedence(self) -> u16 {
        match self {
            Kind::Index => 390,
            Kind::Call(_) => 380,
            Kind::Binary(Binary::Pow) => 240,
            Kind::Unary(_) => 220,
            Kind::Binary(Binary::Mul | Binary::Div | Binary::Rem) => 200,
            Kind::Binary(Binary::Add | Binary::Sub) => 190,
            Kind::Binary(Binary::And) => 150,
            Kind::Binary(Binary::Or) => 140,
            Kind::Binary(_) => 160,
            Kind::Assign(Some(_)) => 100,
            // `a = b = 1` is `a = (b = 1)`, so a little less than what `loosest` says for it. Everything
            // else of one precedence goes from left to right.
            Kind::Assign(None) => 99,
            Kind::Tuple => 80,
            Kind::Chain => 0,
            _ => VALUE,
        }
    }

    /// What holds at least this tightly becomes its operand. The rest gets it as an operand.
    #[inline]
    fn loosest(self) -> u16 {
        match self {
            // They come before their operand, and so below everything.
            Kind::Unary(_) | Kind::Call(_) => u16::MAX,
            Kind::Assign(None) => 100,
            Kind::Assign(Some(_)) => 99,
            kind => kind.precedence(),
        }
    }

    /// How many operands it takes; `None` for any number.
    #[inline]
    fn arity(self) -> Option<u32> {
        match self {
            Kind::Binary(_) | Kind::Assign(_) | Kind::Index => Some(2),
            Kind::Unary(_) | Kind::Call(_) | Kind::Group => Some(1),
            Kind::Tuple | Kind::Chain => None,
            _ => Some(0),
        }
    }

    fn is_sequence(self) -> bool {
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

/// A node on the right-hand edge of what is in a bracket.
#[derive(Clone, Copy)]
struct Edge {
    node: u32,
    /// How tightly it holds, or one above it if that holds more tightly.
    tightest: u16,
}

/// An open bracket, or the expression.
#[derive(Clone, Copy)]
struct Level {
    /// Where its part of the edge starts: with the bracket itself, or the last member of its list.
    start: usize,
    /// The first value on its edge. Past it are the insides of brackets that are closed.
    value: usize,
}

/// What is needed only while a tree is built.
struct Builder {
    tree: Tree,
    /// The open brackets, and the lists and chains in each. There is a level for each bracket.
    open: Stack<u32, 8>,
    levels: Stack<Level, 8>,
    edge: Vec<Edge>,
}

impl std::ops::Index<u32> for Tree {
    type Output = Node;
    #[inline]
    fn index(&self, at: u32) -> &Node {
        &self.nodes[at as usize]
    }
}

impl std::ops::IndexMut<u32> for Tree {
    #[inline]
    fn index_mut(&mut self, at: u32) -> &mut Node {
        &mut self.nodes[at as usize]
    }
}

impl Tree {
    /// Add a node, whose token is the one that is being put into the tree.
    #[inline]
    pub(crate) fn add(&mut self, kind: Kind) -> u32 {
        if self.locate {
            self.spans.push(self.at);
        }
        self.nodes.push(Node { kind, count: 0, first: NONE, last: NONE, next: NONE, before: NONE });
        self.nodes.len() as u32 - 1
    }

    /// Add a node that takes the place of another.
    pub(crate) fn add_at(&mut self, node: u32, kind: Kind) -> u32 {
        self.at = self.span(node);
        self.add(kind)
    }

    /// Where a node and all below it are.
    pub(crate) fn span(&self, node: u32) -> Span {
        self.spans.get(node as usize).copied().unwrap_or(Span::NONE)
    }

    pub(crate) fn first(&self, node: u32) -> Option<u32> {
        Some(self[node].first).filter(|kid| *kid != NONE)
    }

    /// The operand after this one.
    pub(crate) fn next(&self, kid: u32) -> Option<u32> {
        Some(self[kid].next).filter(|kid| *kid != NONE)
    }

    pub(crate) fn kids(&self, node: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(self.first(node), |kid| self.next(*kid))
    }

    /// The operand, if there is only one.
    pub(crate) fn only(&self, node: u32) -> Option<u32> {
        self.first(node).filter(|_| self[node].count == 1)
    }

    #[inline]
    fn push(&mut self, node: u32, kid: u32) {
        let before = self[node].last;
        match before {
            NONE => self[node].first = kid,
            before => self[before].next = kid,
        }
        self[kid].before = before;
        self[node].last = kid;
        self[node].count += 1;
    }

    #[inline]
    fn pop(&mut self, node: u32) -> Option<u32> {
        let last = Some(self[node].last).filter(|last| *last != NONE)?;
        let before = std::mem::replace(&mut self[last].before, NONE);
        match before {
            NONE => self[node].first = NONE,
            before => self[before].next = NONE,
        }
        self[node].last = before;
        self[node].count -= 1;
        Some(last)
    }

    /// Give a node these operands, which leave what they were in.
    pub(crate) fn set_kids(&mut self, node: u32, kids: &[u32]) {
        (self[node].first, self[node].last, self[node].count) = (NONE, NONE, 0);
        for kid in kids {
            (self[*kid].next, self[*kid].before) = (NONE, NONE);
            self.push(node, *kid);
        }
    }

    /// Give a node the operands of another, which is not used any more.
    pub(crate) fn take_kids(&mut self, node: u32, from: u32) {
        (self[node].first, self[node].last, self[node].count) = (self[from].first, self[from].last, self[from].count);
    }

    fn is_group(&self, node: u32) -> bool {
        matches!(self[node].kind, Kind::Group)
    }

    /// Make each node's span cover those below it.
    fn widen(&mut self, root: u32) {
        if !self.locate {
            return;
        }
        let mut below = vec![(root, root)];
        let mut done = 0;
        while let Some(&(node, _)) = below.get(done) {
            below.extend(self.kids(node).map(|kid| (kid, node)));
            done += 1;
        }
        for (node, above) in below.into_iter().rev() {
            self.spans[above as usize] = self.spans[above as usize].join(self.spans[node as usize]);
        }
    }
}

/// The tree of an expression, and its root. An error has its place if errors are to have one.
pub(crate) fn parse(compiler: &Compiler<'_>, lexer: &mut Lexer<'_>) -> Result<(Tree, u32), Error> {
    let size = lexer.source.text.len().min(1 << 12);
    let tree = Tree { nodes: Vec::with_capacity(size / 3 + 4), spans: Vec::new(), locate: compiler.locate_errors, at: Span::NONE };
    let mut builder = Builder {
        tree,
        open: Stack::new(0),
        levels: Stack::new(Level { start: 0, value: 0 }),
        edge: Vec::with_capacity(16),
    };
    match builder.put(lexer, compiler.square_brackets) {
        Ok(root) => {
            builder.tree.widen(root);
            Ok((builder.tree, root))
        }
        Err(found) => {
            let (error, span) = match found {
                Found::Lexing(error @ Error::PartialOperator { .. }) => lexer.earliest(error),
                Found::Lexing(error) => (error, lexer.span()),
                Found::Building(error) => {
                    lexer.set_span(builder.tree.at);
                    lexer.earliest(error)
                }
            };
            Err(compiler.at(span, error))
        }
    }
}

/// An error, and which of the two found it.
enum Found {
    Lexing(Error),
    Building(Error),
}

/// Most errors are of the tree.
impl From<Error> for Found {
    fn from(error: Error) -> Self {
        Found::Building(error)
    }
}

impl Builder {
    /// Put the tokens into the tree one by one.
    fn put(&mut self, lexer: &mut Lexer<'_>, square: bool) -> Result<u32, Found> {
        let root = self.group();
        self.open(root);
        // What closes the open brackets, followed only when there is more than one kind.
        let mut brackets = Vec::new();
        let mut after_value = false;
        // The token after a name says what the name is.
        let mut ahead = None;
        loop {
            let token = match ahead.take() {
                Some(ahead) => ahead,
                None => next(lexer)?,
            };
            let Some((token, span)) = token else { break };
            self.tree.at = span;
            let kind = match token {
                Token::Open | Token::OpenSquare => {
                    let bracket = match token {
                        Token::Open => Bracket::Round,
                        _ if after_value => {
                            // `a[1]` is an operator between `a` and what is in the brackets.
                            self.place(Kind::Index)?;
                            Bracket::Index
                        }
                        _ => Bracket::List,
                    };
                    if square {
                        brackets.push(bracket);
                    }
                    let group = self.tree.add(Kind::Group);
                    self.open(group);
                    after_value = false;
                    continue;
                }
                Token::Close | Token::CloseSquare => {
                    match token {
                        Token::Close if self.open.len() == 1 || square && brackets.pop() != Some(Bracket::Round) => {
                            return Err(Error::UnmatchedClosing.into());
                        }
                        Token::Close => self.close(false)?,
                        _ => match brackets.pop() {
                            None | Some(Bracket::Round) => return Err(Error::UnmatchedSquareBracket.into()),
                            Some(bracket) => self.close(bracket == Bracket::List)?,
                        },
                    }
                    after_value = true;
                    continue;
                }
                Token::Minus if after_value => Kind::Binary(Binary::Sub),
                Token::Minus => Kind::Unary(Unary::Neg),
                Token::Not => Kind::Unary(Unary::Not),
                Token::Binary(operator) => Kind::Binary(operator),
                Token::Assign(operator) => Kind::Assign(operator),
                Token::Comma => Kind::Tuple,
                Token::Semicolon => Kind::Chain,
                Token::Int(int) => Kind::Int(int),
                Token::Float(float) => Kind::Float(float),
                Token::Boolean(boolean) => Kind::Boolean(boolean),
                Token::Text(text) => Kind::Text(text),
                Token::Template(text, first) => Kind::Template(text, first),
                Token::Slot(slot) => Kind::Slot(slot),
                Token::Word(name) => {
                    let next = next(lexer)?;
                    let kind = match &next {
                        Some((Token::Assign(_), _)) => Kind::Write(name),
                        Some((next, _)) if next.starts_value() => Kind::Call(name),
                        _ => Kind::Read(name),
                    };
                    ahead = Some(next);
                    kind
                }
            };
            after_value = token.ends_value();
            self.place(kind)?;
        }
        self.close_sequences()?;
        match *self.open {
            [root] => Ok(root),
            _ => {
                if let Some(bracket) = self.open.last().and_then(|group| self.tree.spans.get(*group as usize)) {
                    self.tree.at = *bracket;
                }
                Err(Found::Building(match brackets.last() {
                    Some(Bracket::List | Bracket::Index) => Error::UnmatchedSquareBracket,
                    _ => Error::UnmatchedOpening,
                }))
            }
        }
    }

    /// Start a bracket, or the expression.
    fn open(&mut self, group: u32) {
        self.open.push(group);
        self.levels.push(Level { start: self.edge.len(), value: usize::MAX });
        self.edge.push(Edge { node: group, tightest: 0 });
    }

    /// A group that no brackets are written for.
    fn group(&mut self) -> u32 {
        let at = std::mem::replace(&mut self.tree.at, Span::NONE);
        let group = self.tree.add(Kind::Group);
        self.tree.at = at;
        group
    }

    fn level(&self) -> Result<Level, Error> {
        self.levels.last().copied().ok_or(Error::UnmatchedClosing)
    }

    /// Say where the first value on the edge of the innermost bracket is.
    fn set_value(&mut self, value: usize) {
        if let Some(level) = self.levels.last_mut() {
            level.value = value;
        }
    }

    /// Add what a token stands for after what is there.
    #[inline]
    fn place(&mut self, kind: Kind) -> Result<(), Error> {
        let node = self.tree.add(kind);
        match kind.is_sequence() {
            true => self.sequence(node, kind),
            false => self.insert(node, kind),
        }
    }

    /// Put a node that has no operands yet where it belongs on the edge of the innermost bracket.
    #[inline]
    fn insert(&mut self, node: u32, kind: Kind) -> Result<(), Error> {
        let Level { start, value } = self.level()?;
        let loosest = kind.loosest();
        // The first on the edge that holds as tightly as this or more. What is before that never does,
        // and neither does what is inside a closed bracket matter.
        let mut place = self.edge.len();
        if loosest != u16::MAX {
            place = place.min(value);
            while place > start + 1 && self.edge[place - 1].tightest >= loosest {
                place -= 1;
            }
        }
        if place == self.edge.len() {
            return self.append(node, kind, value);
        }
        let (above, last) = (self.edge[place - 1].node, self.edge[place].node);
        let is_group = matches!(kind, Kind::Group);
        if kind.arity() == Some(0) {
            return Err(Error::MisplacedValue);
        }
        // Brackets take the place of a value only when they are empty.
        if is_group && (self.tree.is_group(above) || self.tree.is_group(last)) {
            return Err(Error::MissingOperator);
        }
        if matches!(self.tree[last].kind, Kind::Index) && matches!(kind, Kind::Assign(_)) {
            return Err(Error::NotAssignable);
        }
        self.tree.pop(above);
        self.tree.push(above, node);
        self.tree.push(node, last);
        let entry = Edge { node, tightest: self.edge[place - 1].tightest.max(kind.precedence()) };
        if is_group {
            // They are full now, and what is in them stays on the edge.
            self.edge.insert(place, entry);
            self.set_value(place);
            self.mark_call(place - 1);
        } else {
            self.edge.truncate(place);
            self.edge.push(entry);
            if value >= place {
                self.set_value(usize::MAX);
            }
        }
        Ok(())
    }

    /// Put a node at the end of the edge.
    #[inline]
    fn append(&mut self, node: u32, kind: Kind, value: usize) -> Result<(), Error> {
        let end = self.edge.len();
        let last = self.edge[end - 1];
        let arity = self.tree[last.node].kind.arity();
        if arity == Some(0) {
            return Err(Error::MisplacedValue);
        }
        self.tree.push(last.node, node);
        // A node takes everything until it is full, and a list always does.
        if arity != Some(self.tree[last.node].count) {
            return Ok(());
        }
        let precedence = kind.precedence();
        self.edge.push(Edge { node, tightest: last.tightest.max(precedence) });
        if precedence == VALUE {
            self.set_value(value.min(end));
            if let Kind::Group = kind {
                self.mark_call(end - 1);
            }
        }
        Ok(())
    }

    /// `f(x)[0]` is a member of what `f` gives, and `f x[0]` gives `f` a member of `x`.
    fn mark_call(&mut self, place: usize) {
        let entry = &mut self.edge[place];
        if let Kind::Call(_) = self.tree[entry.node].kind {
            entry.tightest = entry.tightest.max(CALLED);
        }
    }

    /// Close the innermost bracket and put it in the one around it. With `list` what is in it becomes a
    /// list, also when it is one value or none.
    fn close(&mut self, list: bool) -> Result<(), Error> {
        self.close_sequences()?;
        let start = self.level()?.start;
        self.levels.pop();
        let group = self.open.pop().ok_or(Error::UnmatchedClosing)?;
        if self.tree.locate {
            self.tree.at = self.tree.spans[group as usize].join(self.tree.at);
            self.tree.spans[group as usize] = self.tree.at;
        }
        if list {
            self.make_list(group, start);
        }
        if self.tree[group].count == 0 {
            self.edge.truncate(start);
            return self.insert(group, Kind::Group);
        }
        if self.level()?.value != usize::MAX {
            return Err(Error::MissingOperator);
        }
        let above = self.edge[start - 1].node;
        self.tree.push(above, group);
        if self.tree[above].kind.arity() != Some(self.tree[above].count) {
            self.edge.truncate(start);
            return Ok(());
        }
        // What is in it is on the edge already.
        self.edge[start].tightest = VALUE;
        self.set_value(start);
        self.mark_call(start - 1);
        Ok(())
    }

    fn make_list(&mut self, group: u32, start: usize) {
        let list = match self.tree.only(group) {
            Some(list) if matches!(self.tree[list].kind, Kind::Tuple) => {
                // What follows the last comma may be nothing.
                let last = self.tree[list].last;
                if last != NONE && self.tree.is_group(last) && self.tree[last].count == 0 {
                    self.tree.pop(list);
                }
                // The brackets are part of how it is written.
                if self.tree.locate {
                    self.tree.spans[list as usize] = self.tree.at;
                }
                list
            }
            _ => {
                let list = self.tree.add(Kind::Tuple);
                self.tree.take_kids(list, group);
                self.tree.set_kids(group, &[list]);
                list
            }
        };
        self.edge.truncate(start + 1);
        self.edge.push(Edge { node: list, tightest: 0 });
    }

    /// Start or continue a list or a chain.
    fn sequence(&mut self, node: u32, kind: Kind) -> Result<(), Error> {
        let last = self.open.pop().ok_or(Error::UnmatchedClosing)?;
        let mut member = match (self.tree[last].kind, kind) {
            (Kind::Tuple, Kind::Tuple) | (Kind::Chain, Kind::Chain) => {
                let next = self.group();
                self.tree.push(last, next);
                self.open.push(last);
                next
            }
            (Kind::Group, _) => {
                let outer = self.group();
                // The brackets are around the whole list, not around its first member.
                if self.tree.locate {
                    self.tree.spans.swap(outer as usize, last as usize);
                }
                let next = self.group();
                self.tree.push(node, last);
                self.tree.push(node, next);
                self.open.extend([outer, node]);
                next
            }
            // A list inside a chain starts with the chain's last member.
            (Kind::Chain, _) => {
                let member = self.tree.pop(last);
                let next = self.group();
                self.tree.set_kids(node, member.as_slice());
                self.tree.push(node, next);
                self.open.extend([last, node]);
                next
            }
            // A `;` after a list closes everything down to the chain the list is in.
            _ => {
                let mut closed = last;
                loop {
                    let outer = self.open.pop().ok_or(Error::UnmatchedClosing)?;
                    match self.tree[outer].kind {
                        Kind::Chain => {
                            self.open.push(outer);
                            break;
                        }
                        Kind::Group => drop(self.levels.pop()),
                        _ => {}
                    }
                    self.tree.push(outer, closed);
                    closed = outer;
                }
                self.tree.push(node, closed);
                self.open.push(node);
                closed
            }
        };
        // The last comma belongs to the list also when nothing follows it.
        if let (true, Some(list)) = (self.tree.locate, self.open.last()) {
            self.tree.spans[*list as usize] = self.tree.spans[*list as usize].join(self.tree.at);
        }
        // What comes next goes into the last member.
        let start = self.level()?.start;
        self.set_value(usize::MAX);
        self.edge.truncate(start);
        let mut tightest = 0;
        loop {
            self.edge.push(Edge { node: member, tightest });
            let Node { kind, count, last, .. } = self.tree[member];
            if count == 0 || kind.arity() != Some(count) {
                return Ok(());
            }
            member = last;
            tightest = tightest.max(self.tree[member].kind.precedence());
            if tightest == VALUE && self.level()?.value == usize::MAX {
                self.set_value(self.edge.len());
            }
        }
    }

    /// Close the lists and chains of the innermost bracket.
    fn close_sequences(&mut self) -> Result<(), Error> {
        let sequence = self.open.pop().ok_or(Error::UnmatchedClosing)?;
        let mut closed = sequence;
        while !self.tree.is_group(closed) {
            let outer = self.open.pop().ok_or(Error::UnmatchedClosing)?;
            self.tree.push(outer, closed);
            closed = outer;
        }
        if self.tree[closed].count > 1 {
            return Err(Error::MissingOperator);
        }
        self.open.push(closed);
        if closed != sequence {
            let start = self.level()?.start;
            self.edge.truncate(start);
            let list = self.tree[closed].last;
            self.edge.extend([Edge { node: closed, tightest: 0 }, Edge { node: list, tightest: 0 }]);
        }
        Ok(())
    }
}

#[inline]
fn next(lexer: &mut Lexer<'_>) -> Result<Option<(Token, Span)>, Found> {
    match lexer.next() {
        Ok(Some(token)) => Ok(Some((token, lexer.span()))),
        Ok(None) => Ok(None),
        Err(error) => Err(Found::Lexing(error)),
    }
}
