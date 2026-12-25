//! A tree to the steps that evaluate it.

use crate::builtin::Builtin;
use crate::cell::{self, Cell, Tag};
use crate::error::{Error, Span};
use crate::frame::fold;
use crate::function::Function;
use crate::members::Members;
use crate::program::{
    Again, Asking, Code, Input, More, Named, Program, Rare, Reading, Setup, Sizes, Step, Variable, Whose, Words, MOST_REGISTERS,
};
use crate::settings::unknown;
use crate::stack::Stack;
use crate::token::{Binary, Lexer, Name, Piece, Source, Text, MAX_TEXT};
use crate::tree::{parse, Kind, Tree, Unary};
use crate::value::Value;
use crate::values::{spare, Values};
use crate::{Compiler, Part};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The registers of slots and constants come after those that the steps write, whose number is known at the
/// end. Until then they are numbers from these on. There are fewer steps than that: a tree has one node for
/// each byte of the text at most, and that has less than `u32::MAX / 4` bytes.
const INPUT: u32 = 1 << 30;
const CONSTANT: u32 = 1 << 31;

/// This many slots, and constants, are always loaded before the first step. Where a part of an expression
/// may be skipped, more than these are loaded by a step of their own, so that skipping it saves that too.
const LOADED: usize = 8;

/// Where the value of a finished part of the tree is.
#[derive(Clone, Copy)]
enum Item {
    Constant(u32),
    /// In the register of one of the slots that are loaded.
    Slot(u32),
    /// In the variable of this number. One that waits here when the variable gets another value is copied
    /// to its register first.
    Variable(u32),
    /// In the register that belongs to the item's own place.
    Register,
}

/// A part of the tree that is not always evaluated.
struct Branch {
    /// How long the path to the node that decides is.
    depth: usize,
    /// The step that skips the part.
    skip: usize,
    /// The items when the part starts, and the variables that were certain to have a value.
    items: usize,
    certain: usize,
}

/// What to do at a node that decides which of its operands are evaluated.
enum Next {
    /// Evaluate the next one.
    Operand,
    /// The node's value is that of this one.
    Only(u32),
    /// The node's value is there.
    Done,
}

/// A node on the way to the one that is worked on, how many of its operands are done, and the next.
#[derive(Clone, Copy)]
struct Visit {
    node: u32,
    done: u32,
    next: Option<u32>,
    /// Whether it took the place of an `if` whose test is known. It is one value for what it is in, however it is
    /// written: the tree still has the `if` there.
    chosen: bool,
}

/// How many variables are compared one by one. More are looked up.
const FEW: usize = 16;

/// A variable, and what is known about it at a step.
#[derive(Clone, Copy, Default)]
struct Known<'c> {
    name: &'c str,
    /// Where the name is, as in [`Variable`].
    start: u32,
    /// The slot it starts from, if the compiler was given its name.
    slot: Option<u32>,
    /// Whether the expression may assign to it.
    assigned: bool,
    /// How often the expression reads it.
    reads: u32,
    /// Something may have given it a value, so that reading it is no mistake.
    given: bool,
    /// It has a value, whatever was skipped before.
    certain: bool,
    /// It was read, and how many assignments that a store can see there were then.
    seen: Option<u32>,
    /// Its slot is among those that are read.
    read: bool,
    /// The number, from one, of the last in [`Lower::waits`] that is of this variable.
    waits: u32,
}

pub(crate) struct Lower<'c> {
    pub compiler: &'c Compiler<'c>,
    source: Source<'c>,
    /// The lexer that the names of a tree are in.
    lexer: Option<&'c Lexer<'c>>,
    setup: Setup,
    functions: Vec<Function>,
    late: Vec<Box<str>>,
    named: Vec<Named>,
    fixed: Vec<Box<str>>,
    failures: Vec<Error>,
    again: Vec<Again>,
    /// The place of each step and then that of the end, if errors are to say it.
    spans: Vec<Span>,
    /// Whether it also assigns to names that only an evaluation knows.
    any_assigned: bool,
    /// The slots of the compiler's names, made when there are many names and they are looked for often.
    names: HashMap<&'c str, u32>,
    looked: usize,
    /// What the steps so far leave for later ones, in order.
    items: Stack<Item, 8>,
    /// The register that belongs to the first of them. The variables have those before it.
    pub first: u32,
    /// The registers that steps write, from number 0.
    pub registers: u32,
    steps: Stack<Step, 8>,
    /// The constants of the steps, and those that wait in `items`.
    constants: Stack<Cell, 8>,
    texts: Vec<Value<'static>>,
    /// How many of them are loaded before the first step.
    loaded: usize,
    operands: Vec<u32>,
    variables: Stack<Known<'c>, 4>,
    /// Where each is in `variables`, for all but the first [`FEW`], which are compared one by one.
    many: Option<HashMap<&'c str, u32>>,
    /// The names that are not in the text, as in [`Rare::names`].
    apart: String,
    /// Where in `items` a variable was put that may be assigned to, and the number of the one before of the same
    /// variable, as in [`Known::waits`].
    waits: Vec<(u32, u32)>,
    /// How many of the first items are no variables that may change.
    settled: usize,
    /// Whether anything is assigned that a store can see, and how many times it was so far. After each of them a store
    /// may have other values for any name.
    tells: bool,
    told: u32,
    /// The variables that are certain to have a value by now, in the order they became it.
    certain: Stack<u32, 4>,
    /// The slots that are loaded before the first step, and how many of them are for no variable.
    inputs: Stack<Input, 8>,
    slots: u32,
    needs: u32,
    /// Whether any part so far may be skipped.
    branched: bool,
    branches: Vec<Branch>,
    /// Where the steps of the last branch end, which is where a step goes on that skips them.
    joined: usize,
    /// The same for the last `&&` or `||`, whose value is a boolean.
    decided: usize,
    /// Where the node is that steps are made of, if errors are to say it.
    at: Span,
    /// Lists that the expression writes.
    lists: usize,
    /// Whether any constant is searched for a member.
    searches: bool,
    /// Whether any constant is a text that was made of others.
    grown: bool,
    #[cfg(feature = "regex")]
    patterns: crate::pattern::Patterns,
}

#[inline(always)]
pub(crate) fn compile(compiler: &Compiler<'_>, parts: &[Part<'_>]) -> Result<Program, Error> {
    let (mut text, mut slots) = (String::new(), Vec::new());
    let source = Source::new(parts, &mut text, &mut slots)?;
    // Only the tree knows where in the text each part is, and what an expression assigns to, as those of more than one
    // part usually do.
    if !compiler.locate_errors && !source.text.as_bytes().contains(&b';') {
        if let Some(program) = straight(compiler, source) {
            return Ok(program);
        }
    }
    by_tree(compiler, source)
}

/// Compile without a tree, if that is possible.
#[inline(always)]
fn straight(compiler: &Compiler<'_>, source: Source<'_>) -> Option<Program> {
    let mut lower = Lower::new(compiler, source, None);
    let end = lower.direct(&mut Lexer::new(compiler, source)).filter(|_| lower.fits())?;
    Some(lower.program(end))
}

#[inline(never)]
fn by_tree(compiler: &Compiler<'_>, source: Source<'_>) -> Result<Program, Error> {
    let mut lexer = Lexer::new(compiler, source);
    let (mut tree, root) = parse(compiler, &mut lexer)?;
    compiler.apply(&mut tree, &lexer);
    let mut lower = Lower::new(compiler, source, Some(&lexer));
    lower.find_assigned(&tree);
    if compiler.strict {
        lower.check(&tree)?;
    }
    lower.find_read(&mut tree);
    // A part that always fails ends the program: what comes after it is never reached.
    let end = match lower.tree(&tree, root) {
        Ok(()) => lower.operand(),
        Err(error) if compiler.strict => return Err(error),
        Err(error) => {
            lower.fail(error);
            0
        }
    };
    if compiler.locate_errors {
        lower.spans.push(tree.span(root));
    }
    match lower.fits() {
        true => Ok(lower.program(end)),
        false => Err(Error::TooLong(compiler.max_code_len)),
    }
}

impl<'c> Lower<'c> {
    #[inline(always)]
    fn new(compiler: &'c Compiler<'c>, source: Source<'c>, lexer: Option<&'c Lexer<'c>>) -> Self {
        Lower {
            compiler,
            source,
            lexer,
            setup: Setup {
                max_built: compiler.max_built_bytes,
                max_held: compiler.max_held_bytes,
                max_nesting: compiler.max_nesting.min(u32::MAX as usize) as u32,
                untyped: compiler.untyped_variables,
                joins: compiler.join_values,
                deep: false,
                reading: Reading { square: compiler.square_brackets, rust_numbers: compiler.rust_numbers, located: compiler.locate_errors },
            },
            functions: Vec::new(),
            late: Vec::new(),
            named: Vec::new(),
            fixed: Vec::new(),
            failures: Vec::new(),
            again: Vec::new(),
            spans: Vec::new(),
            any_assigned: false,
            names: HashMap::new(),
            looked: 0,
            items: Stack::new(Item::Register),
            first: 0,
            registers: 0,
            steps: Stack::new(Step { code: Code::Jump, function: Builtin::If, to: 0, a: 0, b: 0 }),
            constants: Stack::new(Cell::EMPTY),
            texts: Vec::new(),
            loaded: 0,
            operands: Vec::new(),
            variables: Stack::new(Known::default()),
            many: None,
            apart: String::new(),
            waits: Vec::new(),
            settled: 0,
            tells: false,
            told: 0,
            certain: Stack::new(0),
            inputs: Stack::new(Input { slot: 0, to: 0 }),
            slots: 0,
            needs: 0,
            branched: false,
            branches: Vec::new(),
            joined: usize::MAX,
            decided: usize::MAX,
            at: Span::NONE,
            lists: 0,
            searches: false,
            grown: false,
            #[cfg(feature = "regex")]
            patterns: Default::default(),
        }
    }

    /// Whether a program can have as many registers and places as this needs. A text of gigabytes may need more.
    fn fits(&self) -> bool {
        if self.source.text.len() + self.apart.len() > MAX_TEXT {
            return false;
        }
        let written = (self.registers - self.first) as usize + self.variables.len();
        written + self.slots as usize + self.constants.len() + self.source.slots.len() < MOST_REGISTERS as usize
    }

    /// What was compiled, which is taken out of this.
    #[inline(always)]
    fn program(&mut self, end: u32) -> Program {
        // Now all registers have their numbers: first the variables, and what comes after them moves up.
        let gap = self.first - self.variables.len() as u32;
        let written = (self.registers - gap).max(1);
        let constant = written + self.slots;
        let first = self.first;
        let register = |at: u32| match at {
            CONSTANT.. => at - CONSTANT + constant,
            INPUT.. => at - INPUT + written,
            at if at >= first => at - gap,
            at => at,
        };
        for step in self.steps.iter_mut() {
            (step.to, step.a, step.b) = (register(step.to), register(step.a), register(step.b));
        }
        self.operands.iter_mut().for_each(|operand| *operand = register(*operand));
        for named in &mut self.named {
            (named.name, named.value) = (register(named.name), register(named.value));
        }
        if self.grown {
            for text in &mut self.texts {
                if let Value::String(Cow::Owned(text)) = text {
                    text.shrink_to_fit();
                }
            }
        }
        let Source { text, slots } = self.source;
        let texts = std::mem::take(&mut self.texts).into_boxed_slice();
        let named = if self.variables.is_empty() { 0 } else { 2 * self.variables.len() + 1 };
        let last = self.operands.len() + 2 * self.spans.len() + self.setup.len() + named;
        let first = 2 * self.inputs.len() + 3 * (self.constants.len() + slots.len());
        let mut words = Words::new(first + if last > 0 { last + 1 } else { 0 });
        self.inputs.iter().for_each(|input| words.input(Input { to: register(input.to), ..*input }));
        for (at, cell) in self.constants.iter().enumerate() {
            words.constant(*cell, (at < self.loaded).then_some(constant + at as u32));
        }
        slots.iter().for_each(|(at, slot)| words.place(*at, *slot));
        words.operands(&self.operands, &mut self.steps);
        if self.compiler.locate_errors {
            words.spans(&self.spans);
        }
        let sizes = Sizes {
            inputs: self.inputs.len() as u32,
            registers: constant + self.loaded as u32,
            end: register(end),
            needs: self.needs,
            deep: self.setup.deep,
        };
        words.setup(&self.setup);
        words.variables(self.variables.iter().map(|variable| Variable {
            start: variable.start,
            end: variable.start + variable.name.len() as u32,
            kind: match variable {
                Known { slot: Some(_), .. } => Whose::Slot,
                Known { assigned: true, .. } => Whose::Assigned,
                Known { reads: 1, .. } => Whose::AskedOnce,
                _ => Whose::Asked,
            },
        }));
        let more = self.more(&texts);
        Program::new(text.into(), (*self.steps).into(), words, texts, sizes, more)
    }

    /// What most expressions do not have.
    #[inline]
    fn more(&mut self, texts: &[Value<'static>]) -> More {
        let no_names = self.late.is_empty() && self.apart.is_empty() && self.named.is_empty() && self.fixed.is_empty();
        let is_rare = !no_names || !self.again.is_empty() || self.searches || !self.functions.is_empty() || !self.failures.is_empty();
        More {
            #[cfg(feature = "regex")]
            patterns: std::mem::take(&mut self.patterns.all).into(),
            floats: OnceLock::new(),
            rare: if is_rare { self.rare(texts) } else { None },
        }
    }

    #[cold]
    fn rare(&mut self, texts: &[Value<'static>]) -> Option<Box<Rare>> {
        let find = |(at, value): (usize, &Value<'_>)| Some((at, Members::of(value.as_tuple().ok()?)?));
        let members = texts.iter().enumerate().filter(|_| self.searches).filter_map(find).collect();
        let again = std::mem::take(&mut self.again).into_boxed_slice();
        let rare = Rare {
            functions: std::mem::take(&mut self.functions).into(),
            late: std::mem::take(&mut self.late).into(),
            names: std::mem::take(&mut self.apart).into(),
            named: std::mem::take(&mut self.named).into(),
            fixed: std::mem::take(&mut self.fixed).into(),
            failures: std::mem::take(&mut self.failures).into(),
            members,
            asking: if again.is_empty() { None } else { Some(Box::new(Asking { again, program: OnceLock::new() })) },
        };
        if rare.is_empty() {
            None
        } else {
            Some(Box::new(rare))
        }
    }

    /// A name in the tree.
    fn name(&self, name: Name) -> &'c str {
        self.lexer.map_or("", |lexer| lexer.name(name))
    }

    /// The mistakes that a strict compiler refuses.
    fn check(&mut self, tree: &Tree) -> Result<(), Error> {
        let known = |name: &str| {
            let slot = || self.compiler.names.contains(&name) || self.constant_of(name).is_some();
            self.known(name).is_some() || slot() || self.compiler.late_names.contains(&name)
        };
        match self.lexer {
            Some(lexer) => self.compiler.mistakes(tree, lexer, known),
            None => Ok(()),
        }
    }

    /// Make the steps of the whole tree.
    fn tree(&mut self, tree: &Tree, root: u32) -> Result<(), Error> {
        let mut path = Stack::new(Visit { node: 0, done: 0, next: None, chosen: false });
        path.push(visit(tree, root));
        while let Err(error) = self.walk(tree, &mut path) {
            // What fails in a branch fails only when the evaluation gets there. A name that nothing can
            // have given a value is a mistake wherever it is.
            let mistake = self.compiler.strict && matches!(error, Error::UnknownVariable(_) | Error::InvalidNumber(_));
            let error = self.at.locate(error);
            let branch = match self.branches.last() {
                Some(branch) if !mistake => branch,
                _ => return Err(error),
            };
            path.truncate(branch.depth);
            self.items.truncate(branch.items);
            self.fail(error);
            // For the steps that would follow, which are never reached.
            self.push_register();
        }
        Ok(())
    }

    /// Walk the tree in the order it is evaluated.
    fn walk(&mut self, tree: &Tree, path: &mut Stack<Visit, 16>) -> Result<(), Error> {
        while let Some(&Visit { node: at, done, next, chosen }) = path.last() {
            let node = &tree[at];
            if done > 0 {
                // Of a chain only the last value is kept, of a bracket only the first.
                let dropped = match node.kind {
                    Kind::Chain => next.is_some(),
                    Kind::Group => done > 1,
                    _ => false,
                };
                if dropped {
                    self.pop();
                }
                if let Kind::If | Kind::Binary(Binary::AndThen | Binary::OrElse) = node.kind {
                    self.at = tree.span(at);
                    match self.branch(tree, at, done, path.len())? {
                        Next::Operand => {}
                        Next::Only(kid) => {
                            path.pop();
                            path.push(Visit { chosen: true, ..visit(tree, kid) });
                            continue;
                        }
                        Next::Done => {
                            path.pop();
                            continue;
                        }
                    }
                }
            }
            if let Some(kid) = next {
                if let Some(visit) = path.last_mut() {
                    (visit.done, visit.next) = (done + 1, tree.next(kid));
                }
                path.push(visit(tree, kid));
                continue;
            }
            path.pop();
            // An assignment knows its name.
            if let (Some(&Visit { node: outer, done: 1, .. }), false) = (path.last(), chosen) {
                if matches!(tree[outer].kind, Kind::Assign(_)) && self.target(node.kind).is_some() {
                    self.push_cell(Cell::EMPTY);
                    continue;
                }
            }
            // A call reads the list that is its argument member by member, and a member of a member is
            // read in one go.
            let part = match node.kind {
                _ if chosen => false,
                Kind::Tuple => is_argument(tree, path),
                Kind::Index if node.count == 2 => {
                    matches!(path.last(), Some(outer) if outer.done == 1 && matches!(tree[outer.node].kind, Kind::Index))
                }
                _ => false,
            };
            if !part {
                self.at = tree.span(at);
                self.node(tree, at)?;
            }
        }
        Ok(())
    }

    /// Before the second operand of `&&`, `||` or `if`, and after each one that follows.
    fn branch(&mut self, tree: &Tree, at: u32, done: u32, depth: usize) -> Result<Next, Error> {
        let mut kids = tree.kids(at).skip(1);
        let inside = self.branches.last().is_some_and(|branch| branch.depth == depth);
        match (tree[at].kind, done) {
            (Kind::If, 1) => {
                let (Some(yes), Some(no)) = (kids.next(), kids.next()) else { return Ok(Next::Operand) };
                if let Some(Item::Constant(test)) = self.items.last() {
                    let chosen = if self.boolean(*test)? { yes } else { no };
                    self.pop();
                    return Ok(Next::Only(chosen));
                }
                if self.is_ready(tree, yes) && self.is_ready(tree, no) {
                    return Ok(Next::Operand);
                }
                self.begin(depth, Code::Unless);
            }
            (Kind::If, 2) if inside => {
                self.settle();
                let skip = self.steps.len();
                self.step(Code::Jump, 0, None, None);
                self.join(false);
                if let Some(branch) = self.branches.last_mut() {
                    branch.skip = skip;
                }
            }
            (Kind::If, 3) if inside => {
                self.settle();
                self.join(true);
                self.push_register();
                return Ok(Next::Done);
            }
            (Kind::Binary(operator), 1) => {
                let decides = operator == Binary::OrElse;
                if let Some(Item::Constant(left)) = self.items.last() {
                    let decided = self.boolean(*left)? == decides;
                    return Ok(if decided { Next::Done } else { Next::Operand });
                }
                if !kids.next().is_some_and(|right| self.is_ready(tree, right)) {
                    self.begin(depth, if decides { Code::IfTrue } else { Code::IfFalse });
                }
            }
            (Kind::Binary(_), 2) if inside => {
                if !self.is_boolean() {
                    // This gives the value back, or the error of one that is no boolean.
                    let right = self.operand();
                    self.step(Code::And, self.next(), Some(right), Some(right));
                    self.push_register();
                }
                self.join(true);
                self.decided = self.steps.len();
                return Ok(Next::Done);
            }
            _ => {}
        }
        Ok(Next::Operand)
    }

    /// The boolean that a constant is.
    fn boolean(&self, constant: u32) -> Result<bool, Error> {
        let values = Values { slots: &[], texts: &self.texts, kept: None };
        values.get(self.constants[constant as usize], &mut spare()).as_bool()
    }

    /// Start a part that is skipped after a look at the last item.
    fn begin(&mut self, depth: usize, code: Code) {
        self.keep_all(1);
        let test = self.operand();
        let skip = self.steps.len();
        self.step(code, self.next(), Some(test), None);
        self.registers = self.registers.max(self.next() + 1);
        self.branched = true;
        self.branches.push(Branch { depth, skip, items: self.items.len(), certain: self.certain.len() });
    }

    /// Let the step that skips the last part go on here, and say whether that was the last of its node.
    fn join(&mut self, last: bool) {
        let here = self.steps.len();
        let Some(branch) = self.branches.last() else { return };
        self.steps[branch.skip].b = here as u32;
        // What was assigned to in the part may not have been.
        for variable in &self.certain[branch.certain..] {
            self.variables[*variable as usize].certain = false;
        }
        self.certain.truncate(branch.certain);
        if last {
            self.branches.pop();
        }
        self.joined = here;
        // The last part was, the others may not have been.
        self.decided = usize::MAX;
    }

    /// Take the last item and put it in the register that is next, where all branches leave their value.
    fn settle(&mut self) {
        let operand = self.operand();
        if operand != self.next() {
            self.step(Code::Copy, self.next(), Some(operand), None);
            self.registers = self.registers.max(self.next() + 1);
        }
    }

    /// Whether the last item is certain to be a boolean, in its register.
    fn is_boolean(&self) -> bool {
        use Code::*;
        let here = self.steps.len();
        match (self.items.last(), self.steps.last()) {
            (Some(Item::Register), _) if self.decided == here => true,
            (Some(Item::Register), Some(step)) if self.joined != here && step.to == self.next() - 1 => {
                matches!(step.code, Not | Eq | Ne | Gt | Lt | Ge | Le | And | Or | AndThen | OrElse)
            }
            _ => false,
        }
    }

    /// Whether a part needs no steps and cannot fail, so that skipping it would gain nothing.
    fn is_ready(&self, tree: &Tree, mut at: u32) -> bool {
        loop {
            match (tree[at].kind, tree.only(at)) {
                (Kind::Group, Some(only)) => at = only,
                (Kind::Group, None) => return tree[at].count == 0,
                (Kind::Int(_) | Kind::Float(_) | Kind::Boolean(_) | Kind::Text(_) | Kind::Slot(_) | Kind::Constant(_), _) => return true,
                (Kind::Unary(Unary::Neg), Some(only)) => {
                    return matches!(tree[only].kind, Kind::Int(_) | Kind::Float(_));
                }
                _ => return false,
            }
        }
    }

    /// Find the variables that are assigned to.
    fn find_assigned(&mut self, tree: &Tree) {
        if self.compiler.read_only {
            return;
        }
        for (at, node) in tree.nodes.iter().enumerate() {
            if let (Kind::Assign(_), Some(target)) = (node.kind, tree.first(at as u32)) {
                match self.target(tree[target].kind) {
                    // That is a mistake.
                    Some(name) if self.constant_of(name).is_some() => {}
                    Some(name) => {
                        let variable = self.variable(name, true);
                        self.tells |= self.variables[variable as usize].slot.is_none();
                    }
                    None => self.any_assigned = true,
                }
            }
        }
        self.tells |= self.any_assigned;
        if self.any_assigned {
            for name in self.compiler.names {
                self.variable(name, true);
            }
            for node in &tree.nodes {
                if let Kind::Read(name) = node.kind {
                    if self.constant_of(self.name(name)).is_none() {
                        self.variable(self.name(name), true);
                    }
                }
            }
            self.fixed = self
                .compiler
                .constants
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| self.constant_of(name).is_some())
                .map(Into::into)
                .collect();
            for variable in 0..self.variables.len() as u32 {
                self.read_slot(variable);
            }
        }
    }

    /// Give each name that is read its slot or its variable. The variables have the first registers.
    fn find_read(&mut self, tree: &mut Tree) {
        for node in &mut tree.nodes {
            let Kind::Read(name) = node.kind else { continue };
            let name = self.name(name);
            let variable = match self.known(name) {
                Some(variable) => variable,
                None => match self.slot_of(name) {
                    Some(slot) => {
                        node.kind = Kind::Slot(slot);
                        continue;
                    }
                    None => match self.constant_of(name) {
                        Some(constant) => {
                            node.kind = Kind::Constant(constant);
                            continue;
                        }
                        None => self.variable(name, false),
                    },
                },
            };
            node.kind = Kind::Variable(variable);
        }
        self.first = self.variables.len() as u32;
        self.registers = self.first;
    }

    /// The number of the variable of this name, which starts from its slot if it was given one.
    pub(crate) fn variable(&mut self, name: &'c str, assigned: bool) -> u32 {
        if let Some(variable) = self.known(name) {
            return variable;
        }
        let slot = self.slot_of(name);
        // What a caller has for it can be a list of any depth.
        self.setup.deep |= slot.is_none();
        let variable = self.variables.len() as u32;
        if variable as usize >= FEW {
            self.many.get_or_insert_with(HashMap::new).insert(name, variable);
        }
        let start = self.start_of(name);
        let given = slot.is_some() || self.any_assigned || self.compiler.late_names.contains(&name);
        self.variables.push(Known { name, start, slot, assigned, given, certain: slot.is_some(), ..Known::default() });
        variable
    }

    /// Where a name is in the text, or behind it if it is not in there, as one with a comment in it is not. If this is
    /// too large, [`Lower::fits`] says so.
    fn start_of(&mut self, name: &str) -> u32 {
        let text = self.source.text;
        // Most names are a part of the text, and so is the memory they are in.
        let start = (name.as_ptr() as usize).wrapping_sub(text.as_ptr() as usize);
        if text.get(start..start.saturating_add(name.len())) == Some(name) {
            return start as u32;
        }
        self.apart.push_str(name);
        (text.len() + self.apart.len() - name.len()) as u32
    }

    /// The first time that a variable is needed, so is the slot it starts from.
    fn read_slot(&mut self, variable: u32) {
        let known = &mut self.variables[variable as usize];
        if let (Some(slot), false) = (known.slot, known.read) {
            known.read = true;
            self.inputs.push(Input { slot, to: variable });
            self.needs = self.needs.max(slot + 1);
        }
    }

    /// From here on, up to the end of the branch, a variable has a value.
    fn set_certain(&mut self, variable: u32) {
        let known = &mut self.variables[variable as usize];
        known.given = true;
        if !known.certain {
            known.certain = true;
            self.certain.push(variable);
        }
    }

    /// Emit what makes sure that a variable has a value, unless that is certain.
    fn load(&mut self, variable: u32) -> Result<(), Error> {
        self.read_slot(variable);
        if !self.variables[variable as usize].given && self.compiler.strict {
            return Err(unknown(self.variables[variable as usize].name));
        }
        if !self.variables[variable as usize].certain {
            self.step(Code::Load, variable, None, None);
            // Something can have given it a value only if this step does not fail.
            let given = self.variables[variable as usize].given;
            self.set_certain(variable);
            self.variables[variable as usize].given = given;
        }
        self.see(variable);
        Ok(())
    }

    /// Whether the value of a variable may change, by the expression or by a store.
    fn changes(&self, variable: u32) -> bool {
        let Known { assigned, slot, .. } = self.variables[variable as usize];
        assigned || self.tells && slot.is_none()
    }

    /// Note that a variable is read, and whether that is again after something was assigned.
    fn see(&mut self, variable: u32) {
        if !self.tells || self.variables[variable as usize].slot.is_some() {
            return;
        }
        let stale = self.is_stale(variable);
        if stale {
            self.keep_waiting(variable, 0);
            self.again.push(Again { step: self.steps.len() as u32, variable, span: self.at });
        }
        // What is only read in a branch may still have to be when the branch is skipped.
        if !stale || self.branches.is_empty() {
            self.variables[variable as usize].seen = Some(self.told);
        }
    }

    fn is_stale(&self, variable: u32) -> bool {
        self.variables[variable as usize].seen.is_some_and(|seen| seen != self.told)
    }

    /// Something was assigned: to this variable, or to one that only an evaluation knows.
    fn tell(&mut self, variable: Option<u32>) {
        if variable.is_some_and(|variable| self.variables[variable as usize].slot.is_some()) {
            return;
        }
        self.told += 1;
        if let Some(variable) = variable {
            // A store is asked for it at once.
            let was = self.variables[variable as usize].seen;
            if self.branches.is_empty() || was.map_or(true, |was| was == self.told - 1) {
                self.variables[variable as usize].seen = Some(self.told);
            }
        }
    }

    /// Copy a variable to a register for each time that it waits to be read, but for the last `but` items.
    fn keep_waiting(&mut self, variable: u32, but: usize) {
        let mut waits = std::mem::take(&mut self.variables[variable as usize].waits);
        while let Some((at, before)) = waits.checked_sub(1).map(|waits| self.waits[waits as usize]) {
            if (at as usize) < self.items.len() - but && matches!(self.items[at as usize], Item::Variable(there) if there == variable) {
                self.keep_one(at as usize, variable);
            }
            waits = before;
        }
    }

    /// Copy the variables that wait to be read to registers, but for the last `but` items. Those that never change can
    /// wait.
    fn keep_all(&mut self, but: usize) {
        if self.variables.is_empty() {
            return;
        }
        let end = self.items.len().saturating_sub(but);
        for at in self.settled..end {
            if let Item::Variable(variable) = self.items[at] {
                if self.changes(variable) {
                    self.keep_one(at, variable);
                }
            }
        }
        self.settled = self.settled.max(end);
    }

    fn keep_one(&mut self, at: usize, variable: u32) {
        let to = self.first + at as u32;
        self.step(Code::Copy, to, Some(variable), None);
        self.registers = self.registers.max(to + 1);
        self.items[at] = Item::Register;
    }

    /// The name that an assignment to this is to, if it is known before the evaluation.
    fn target(&self, target: Kind) -> Option<&'c str> {
        match target {
            Kind::Write(name) => Some(self.name(name)),
            Kind::Text(text) if !text.escaped => self.source.text.get(text.start as usize..text.end as usize),
            _ => None,
        }
    }

    /// The place of a name in the compiler's constants, if it is one of them and no slot.
    pub(crate) fn constant_of(&self, name: &str) -> Option<u32> {
        let at = self.compiler.constants.iter().rposition(|(constant, _)| *constant == name)?;
        (!self.compiler.names.contains(&name)).then_some(at as u32)
    }

    pub(crate) fn push_known(&mut self, constant: u32) {
        self.push_constant(self.compiler.constants[constant as usize].1.clone().into_owned());
    }

    #[inline]
    pub(crate) fn slot_of(&mut self, name: &str) -> Option<u32> {
        // Of two slots with one name, the later one, as setting a variable twice would leave it.
        let names = self.compiler.names;
        if self.looked < 64 || names.len() < 64 {
            self.looked += 1;
            return names.iter().rposition(|n| *n == name).map(|slot| slot as u32);
        }
        if self.names.is_empty() {
            self.names = names.iter().zip(0..).map(|(name, slot)| (*name, slot)).collect();
        }
        self.names.get(name).copied()
    }

    /// The register that belongs to the next item.
    #[inline]
    fn next(&self) -> u32 {
        self.first + self.items.len() as u32
    }

    /// Leave the result of a step, which is in the register that belongs to it.
    #[inline]
    fn push_register(&mut self) {
        self.items.push(Item::Register);
        self.registers = self.registers.max(self.next());
    }

    fn push_constant(&mut self, value: Value<'static>) {
        let cell = Cell::of(&value, Tag::Constant, self.texts.len());
        if cell.tag == Tag::Constant {
            self.texts.push(value);
        }
        self.push_cell(cell);
    }

    /// The same for a number or a boolean.
    #[inline]
    pub(crate) fn push_cell(&mut self, cell: Cell) {
        self.constants.push(cell);
        self.items.push(Item::Constant(self.constants.len() as u32 - 1));
    }

    /// Drop the last item. If it is a constant, no step uses that, and this gives it.
    fn pop(&mut self) -> Option<Value<'static>> {
        match self.items.pop() {
            Some(Item::Constant(at)) => Some(self.take_constant(at)),
            _ => None,
        }
    }

    /// Take a constant that no step uses.
    fn take_constant(&mut self, at: u32) -> Value<'static> {
        let cell = match at as usize + 1 == self.constants.len() {
            true => self.constants.pop().unwrap_or(Cell::EMPTY),
            false => std::mem::replace(&mut self.constants[at as usize], Cell::EMPTY),
        };
        match cell.scalar() {
            Some(value) => value,
            None if cell.bits as usize + 1 == self.texts.len() => self.texts.pop().unwrap_or(Value::Empty),
            None => std::mem::replace(&mut self.texts[cell.bits as usize], Value::Empty),
        }
    }

    /// Take the last item, and give the register that it is in.
    #[inline]
    pub(crate) fn operand(&mut self) -> u32 {
        match self.items.pop() {
            Some(Item::Constant(at)) if self.branched && at as usize >= LOADED => {
                let to = self.next();
                self.step_with(Code::Constant, to, None, at);
                self.registers = self.registers.max(to + 1);
                to
            }
            Some(Item::Constant(at)) => {
                self.loaded = self.loaded.max(at as usize + 1);
                CONSTANT + at
            }
            Some(Item::Slot(at)) => INPUT + at,
            Some(Item::Variable(at)) => at,
            Some(Item::Register) | None => self.next(),
        }
    }

    /// Take the last `n` items as the operands of a step that takes any number, and give the place of the
    /// first.
    fn many(&mut self, n: usize) -> u32 {
        let start = self.operands.len();
        for _ in 0..n {
            let operand = self.operand();
            self.operands.push(operand);
        }
        self.operands[start..].reverse();
        start as u32
    }

    /// Add a step that works on the last one or two items, or do the work now if they are constants.
    #[inline]
    pub(crate) fn work(&mut self, code: Code, function: Builtin, n: usize) -> Result<(), Error> {
        if self.are_constants(n) {
            if let Some(value) = self.fold_scalars(code, n) {
                (0..n).for_each(|_| drop(self.pop()));
                self.push_cell(value);
                return Ok(());
            }
            if !matches!(code, Code::Call | Code::Make | Code::CallTwo) || function.folds() {
                return self.fold(Step { code, function, to: 0, a: 1, b: 2 }, n);
            }
        }
        let b = if n == 2 { Some(self.operand()) } else { None };
        if matches!((code, function), (Code::Contains, _) | (Code::CallTwo, Builtin::ContainsAny)) {
            self.searches |= matches!(self.items.last(), Some(Item::Constant(_)));
        }
        let a = self.operand();
        if let (Code::Eq | Code::Ne, Some(b)) = (code, b) {
            if self.is_case(code, a, b) {
                return Ok(());
            }
        }
        self.step(code, self.next(), Some(a), b);
        if let Some(step) = self.steps.last_mut() {
            step.function = function;
        }
        self.push_register();
        Ok(())
    }

    /// Let the last step compare, if it is the one that puts a text into lower or upper case for it.
    fn is_case(&mut self, code: Code, a: u32, b: u32) -> bool {
        let (here, to) = (self.steps.len(), self.next());
        // An error of that step has another place than one of this.
        // Nothing may come between them.
        let between = self.joined == here || self.again.last().is_some_and(|again| again.step as usize == here);
        let Some(last) = self.steps.last_mut().filter(|_| !between && !self.compiler.locate_errors) else { return false };
        let other = if last.to == a { b } else { a };
        let is_case = last.code == Code::Make && matches!(last.function, Builtin::Lowercase | Builtin::Uppercase);
        if !is_case || (last.to != a && last.to != b) || other == last.to {
            return false;
        }
        (last.code, last.b) = (if code == Code::Eq { Code::CaseIs } else { Code::CaseIsNot }, other);
        last.to = to;
        self.push_register();
        true
    }

    /// The same for one that works on any number of them.
    fn work_many(&mut self, code: Code, function: Builtin, n: usize) -> Result<(), Error> {
        let mut step = Step { code, function, to: 0, a: 0, b: n as u32 };
        let folds = code != Code::CallMany || function.folds();
        if folds && self.are_constants(n) {
            return self.fold(step, n);
        }
        #[cfg(feature = "regex")]
        if code == Code::CallMany {
            if let Some(pattern) = self.pattern(function, n) {
                if n == 2 {
                    // The pattern itself is the second.
                    self.pop();
                    let text = self.operand();
                    self.step_with(Code::Matches, self.next(), Some(text), pattern);
                    self.push_register();
                    return Ok(());
                }
                (step.code, step.b) = (Code::Replace, pattern);
            }
        }
        if n == 2 && code == Code::CallMany && function.takes_two() {
            let code = if function == Builtin::Contains { Code::Contains } else { Code::CallTwo };
            return self.work(code, function, 2);
        }
        step.a = self.many(n);
        step.to = self.next();
        self.add(step);
        self.push_register();
        Ok(())
    }

    #[inline]
    fn are_constants(&self, n: usize) -> bool {
        self.items[self.items.len() - n..].iter().all(|item| matches!(item, Item::Constant(_)))
    }

    /// What an operator gives for the last items, if they are constant numbers or booleans.
    fn fold_scalars(&self, code: Code, n: usize) -> Option<Cell> {
        let cell = |item: &Item| match item {
            Item::Constant(at) => Some(self.constants[*at as usize]),
            _ => None,
        };
        let done = match (code, &self.items[self.items.len() - n..]) {
            (_, [a, b]) => cell::binary(code.operator()?, cell(a)?, cell(b)?),
            (Code::Neg, [a]) => cell::unary(Unary::Neg, cell(a)?),
            (Code::Not, [a]) => cell::unary(Unary::Not, cell(a)?),
            _ => None,
        };
        done.filter(|cell| cell.is_scalar())
    }

    /// Do a step now, and leave its value in the place of the last `n` items, which are its operands.
    fn fold(&mut self, step: Step, n: usize) -> Result<(), Error> {
        let mut values: Vec<_> = (0..n).map(|_| self.pop().unwrap_or(Value::Empty)).collect();
        values.reverse();
        let size = n.saturating_mul(std::mem::size_of::<Value>());
        let most = self.setup.max_built.min(self.setup.max_held);
        let value = if step.code == Code::Tuple && !self.setup.deep && size <= most {
            Value::Tuple(values)
        } else if step.code == Code::Add && join(&mut values, most) {
            self.grown = true;
            values.swap_remove(0)
        } else {
            let (constants, texts) = split(values);
            let mut words = Words::new(4 * n + 1);
            constants.iter().zip(1..).for_each(|(cell, to)| words.constant(*cell, Some(to)));
            let mut step = step;
            if step.code.takes_any() {
                step.a = 0;
                words.operands(&(1..=n as u32).collect::<Vec<_>>(), std::slice::from_mut(&mut step));
            }
            let sizes = Sizes { inputs: 0, registers: 1 + n as u32, end: 0, needs: 0, deep: self.setup.deep };
            // There are no places of steps in this one.
            words.setup(&Setup { reading: Reading::default(), ..self.setup });
            fold(step, &Program::new(Box::default(), Box::default(), words, texts, sizes, More::default()))?
        };
        self.push_constant(value);
        Ok(())
    }

    /// Compile the pattern of a call whose arguments are the last `n` items, if it is a constant.
    #[cfg(feature = "regex")]
    fn pattern(&mut self, function: Builtin, n: usize) -> Option<u32> {
        let Some(Item::Constant(pattern)) = self.items[self.items.len() - n..].get(1) else { return None };
        let cell = self.constants[*pattern as usize];
        let pattern = self.texts.get(cell.bits as usize).filter(|_| cell.tag == Tag::Constant)?;
        match (function, n, pattern) {
            (Builtin::RegexMatches, 2, Value::String(pattern)) | (Builtin::RegexReplace, 3, Value::String(pattern)) => {
                self.patterns.add(pattern)
            }
            _ => None,
        }
    }

    #[inline]
    fn step(&mut self, code: Code, to: u32, a: Option<u32>, b: Option<u32>) {
        self.add(Step { code, function: Builtin::If, to, a: a.unwrap_or(0), b: b.unwrap_or(0) });
    }

    #[inline]
    fn add(&mut self, step: Step) {
        self.steps.push(step);
        if self.compiler.locate_errors {
            self.spans.push(self.at);
        }
    }

    /// Add a step with this in the place of its second operand.
    fn step_with(&mut self, code: Code, to: u32, a: Option<u32>, b: u32) {
        self.step(code, to, a, None);
        if let Some(step) = self.steps.last_mut() {
            step.b = b;
        }
    }

    /// Add a step that always fails.
    fn fail(&mut self, error: Error) {
        self.failures.push(error);
        self.step_with(Code::Fail, 0, None, self.failures.len() as u32 - 1);
    }

    #[inline]
    fn node(&mut self, tree: &Tree, at: u32) -> Result<(), Error> {
        let node = &tree[at];
        let given = node.count;
        let takes = |expected: u32| match given == expected {
            true => Ok(()),
            false => Err(Error::MissingOperand { expected: expected as usize, actual: given as usize }),
        };
        match node.kind {
            Kind::Group if given == 0 => self.push_cell(Cell::EMPTY),
            Kind::Group | Kind::Chain => {}
            Kind::Int(int) => self.push_cell(Cell::int(int)),
            Kind::Float(float) => self.push_cell(Cell::float(float)),
            Kind::Boolean(boolean) => self.push_cell(Cell::boolean(boolean)),
            Kind::Text(text) => self.push_text(text),
            // An assignment to more than a name: the name is a string then.
            Kind::Write(name) => self.push_constant(self.name(name).to_string().into()),
            Kind::Slot(slot) => self.slot(slot),
            Kind::Constant(constant) => self.push_known(constant),
            Kind::Variable(variable) => self.read_variable(variable)?,
            // Every name that is read has become one of the two above.
            Kind::Read(_) => {}
            Kind::Template(text, first) => self.template(text, first)?,
            Kind::Tuple => self.list(given as usize)?,
            Kind::Unary(operator) => {
                takes(1)?;
                let code = if operator == Unary::Neg { Code::Neg } else { Code::Not };
                self.work(code, Builtin::If, 1)?;
            }
            Kind::Binary(operator) => {
                takes(2)?;
                self.work(operator.into(), Builtin::If, 2)?;
            }
            Kind::Call(name) => {
                takes(1)?;
                let list = tree.argument_list(at).map(|list| tree[list].count as usize);
                match (self.compiler.builtin(self.name(name)), list) {
                    (Some(function), list) => self.call(function, list.unwrap_or(1), list.is_some())?,
                    (None, list) => {
                        if let Some(arguments) = list {
                            self.list(arguments)?;
                        }
                        self.call_late(self.name(name));
                    }
                }
            }
            Kind::Custom(function) => {
                takes(1)?;
                self.call_custom(function as usize);
            }
            // Both values are there, or were as good as there.
            Kind::If => self.work_many(Code::CallMany, Builtin::If, 3)?,
            Kind::Index => {
                takes(2)?;
                let (mut list, mut indexes) = (at, 0);
                while let (Kind::Index, Some(inner)) = (tree[list].kind, tree.first(list)) {
                    (list, indexes) = (inner, indexes + 1);
                }
                self.work_many(Code::Index, Builtin::If, indexes + 1)?;
            }
            Kind::Assign(_) if self.compiler.read_only => return Err(Error::ReadOnly),
            Kind::Assign(operator) => self.assign(tree, at, operator, takes(2))?,
        }
        Ok(())
    }

    /// Leave the value of a variable for a step, which has it from its own register.
    pub(crate) fn read_variable(&mut self, variable: u32) -> Result<(), Error> {
        let known = &mut self.variables[variable as usize];
        known.reads += 1;
        // Most have a value by now that nothing changes.
        if known.certain && known.slot.is_none() && !known.assigned && !self.tells {
            self.items.push(Item::Variable(variable));
            return Ok(());
        }
        self.load(variable)?;
        if self.changes(variable) {
            self.settled = self.settled.min(self.items.len());
            let known = &mut self.variables[variable as usize];
            self.waits.push((self.items.len() as u32, std::mem::replace(&mut known.waits, self.waits.len() as u32 + 1)));
        }
        self.items.push(Item::Variable(variable));
        Ok(())
    }

    /// The number of a variable that there is.
    #[inline]
    pub(crate) fn known(&self, name: &str) -> Option<u32> {
        if self.variables.is_empty() {
            return None;
        }
        let few = self.variables.iter().take(FEW).position(|known| known.name == name);
        few.map(|at| at as u32).or_else(|| self.many.as_ref()?.get(name).copied())
    }

    pub(crate) fn push_text(&mut self, text: Text) {
        self.push_constant(self.source.unescaped(text).into());
    }

    /// A string with slots in it.
    pub(crate) fn template(&mut self, text: Text, first: u32) -> Result<(), Error> {
        let source = self.source;
        let mut pieces = 0;
        source.pieces(text, first, |piece| {
            pieces += 1;
            match piece {
                Piece::Text(text) => self.push_text(text),
                Piece::Slot(slot) => self.slot(slot),
            }
        });
        self.work_many(Code::Join, Builtin::Text, pieces)
    }

    /// Make a list of the last values.
    pub(crate) fn list(&mut self, values: usize) -> Result<(), Error> {
        self.lists += 1;
        self.setup.deep |= self.lists > self.compiler.max_nesting;
        self.work_many(Code::Tuple, Builtin::If, values)
    }

    /// Call a function of the language with one value, or with a list of them that is written there.
    pub(crate) fn call(&mut self, function: Builtin, values: usize, is_list: bool) -> Result<(), Error> {
        match is_list {
            true => self.work_many(Code::CallMany, function, values),
            false => self.work(if function.makes() { Code::Make } else { Code::Call }, function, 1),
        }
    }

    /// Call the caller's function at this place in the compiler's list.
    pub(crate) fn call_custom(&mut self, function: usize) {
        self.functions.push(self.compiler.functions[function].clone());
        self.call_other(Code::Custom, self.functions.len());
    }

    /// Call a function that is looked up at each evaluation.
    pub(crate) fn call_late(&mut self, name: &str) {
        self.late.push(name.into());
        self.call_other(Code::Late, self.late.len());
    }

    /// Call a function that is not the language's: number `count` of its kind, from one.
    fn call_other(&mut self, code: Code, count: usize) {
        self.setup.deep = true;
        let argument = self.operand();
        self.step_with(code, self.next(), Some(argument), count as u32 - 1);
        self.push_register();
    }

    fn assign(&mut self, tree: &Tree, at: u32, operator: Option<Binary>, takes: Result<(), Error>) -> Result<(), Error> {
        takes?;
        // The last two items are the name and the value. What waits below them was read before this.
        let name = tree.first(at).and_then(|target| self.target(tree[target].kind));
        if name.is_some_and(|name| self.constant_of(name).is_some()) {
            return Err(Error::ReadOnly);
        }
        let Some(variable) = name.and_then(|name| self.known(name)) else {
            self.keep_all(2);
            let (value, name) = (self.many(1), self.many(1));
            let [value, name] = [value, name].map(|at| self.operands[at as usize]);
            self.operands.truncate(self.operands.len() - 2);
            self.named.push(Named { operator, name, value });
            self.step_with(Code::AssignNamed, self.next(), None, self.named.len() as u32 - 1);
            self.registers = self.registers.max(self.next() + 1);
            self.tell(None);
            self.push_cell(Cell::EMPTY);
            return Ok(());
        };
        self.keep_waiting(variable, 2);
        self.read_slot(variable);
        if operator.is_some() {
            self.load(variable)?;
        }
        let mut value = self.operand();
        if let Some(operator) = operator {
            self.step(operator.into(), self.next(), Some(variable), Some(value));
            self.registers = self.registers.max(self.next() + 1);
            value = self.next();
        }
        self.pop();
        self.step(Code::Assign, variable, Some(value), None);
        self.set_certain(variable);
        self.tell(Some(variable));
        self.push_cell(Cell::EMPTY);
        Ok(())
    }

    pub(crate) fn slot(&mut self, slot: u32) {
        self.needs = self.needs.max(slot + 1);
        // One that is read often is loaded once.
        let known = self.inputs.iter().take(2 * LOADED).find(|input| input.slot == slot && input.to >= INPUT);
        if let Some(input) = known {
            self.items.push(Item::Slot(input.to - INPUT));
        } else if self.branched && self.slots as usize >= LOADED {
            self.step_with(Code::Slot, self.next(), None, slot);
            self.push_register();
        } else {
            self.inputs.push(Input { slot, to: INPUT + self.slots });
            self.items.push(Item::Slot(self.slots));
            self.slots += 1;
        }
    }
}

/// The cells of some constants, and those of them that are strings and lists.
fn split(values: Vec<Value<'static>>) -> (Vec<Cell>, Box<[Value<'static>]>) {
    let mut texts = Vec::new();
    let cells = values.into_iter().map(|value| {
        let cell = Cell::of(&value, Tag::Constant, texts.len());
        if cell.tag == Tag::Constant {
            texts.push(value);
        }
        cell
    });
    (cells.collect(), texts.into())
}

#[inline]
fn visit(tree: &Tree, node: u32) -> Visit {
    Visit { node, done: 0, next: tree.first(node), chosen: false }
}

/// Whether the node below this path is the list [`Tree::argument_list`] finds for a call.
fn is_argument(tree: &Tree, path: &[Visit]) -> bool {
    for Visit { node, chosen, .. } in path.iter().rev() {
        match tree[*node].kind {
            Kind::Group if tree[*node].count == 1 && !chosen => {}
            Kind::Call(_) => return true,
            _ => return false,
        }
    }
    false
}

/// Add the second of two texts to the first, unless they come to more bytes than this. A text in many pieces grows in
/// place, as copying it for each would take longer and longer.
fn join(values: &mut [Value<'static>], most: usize) -> bool {
    match values {
        [Value::String(text), Value::String(more)] if text.len().saturating_add(more.len()) <= most => {
            text.to_mut().push_str(more);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Function;

    /// The same program without a tree as with one. `None` if it needs the tree.
    fn check(compiler: &Compiler<'_>, parts: &[Part<'_>]) -> Option<Program> {
        let (mut text, mut slots) = (String::new(), Vec::new());
        let source = Source::new(parts, &mut text, &mut slots).unwrap();
        let program = straight(compiler, source)?;
        match by_tree(compiler, source) {
            Ok(by_tree) => {
                let shown = [&program, &by_tree].map(|program| format!("{program:?}"));
                assert!(shown[0] == shown[1], "{parts:?} with {compiler:?}\n{}\n{}", shown[0], shown[1]);
            }
            Err(error) => panic!("{parts:?} compiles without a tree, and with it is {error:?}"),
        }
        Some(program)
    }

    #[test]
    fn a_tree_is_not_needed_for_most() {
        let functions = [Function::new("tax", |v| Ok(v.clone().into_owned()))];
        let compiler = Compiler::new().names(&["a", "b", "order.price"]).functions(&functions);
        for text in [
            "a + b * 2",
            "(a + b) * 2 - -a",
            "!(a > 1) && b == \"x\" || a <= b",
            "2 ^ 3 ^ 2",
            "-a ^ 2",
            "2 ^ -a",
            "- - 1",
            "!!true",
            "order.price * 1.1",
            "unknown + a",
            "min(a, b, 3)",
            "contains((1, 2, 3), a)",
            "len(\"abc\") > a",
            "tax(a)",
            "tax(1, 2)",
            "tax((1, 2))",
            "late(a) + late(a, b)",
            "if(a > 1, \"x\", b)",
            "round(a * (b + 1)) / 2",
            "(1, (2, a), \"x\\\"\")",
            "((((a))))",
            "a ^ -b ^ 2",
            "a ^ -b * 2",
            "2 * -a ^ b",
            "str::to_lowercase(a) == \"x\"",
            "/* a */ a // b",
            "a // b",
            "1e-3 + a",
        ] {
            assert!(check(&compiler, &[Part::Text(text)]).is_some(), "{text}");
        }
        for text in [
            "",
            "()",
            "a = 1",
            "a = 1 + a",
            "1; 2",
            "1, 2",
            "len a",
            "len()",
            "min((1, 2))",
            "a b",
            "(a",
            "a)",
            "a +",
            "+ a",
            "(1,)",
            "f(a) b",
            "\"a\" * 2 == a",
            "a/**/b + 1",
            "\"\\q\"",
            "a & b",
            "1 / 0",
        ] {
            assert!(check(&compiler, &[Part::Text(text)]).is_none(), "{text}");
        }
        let quick = compiler.short_circuit();
        for (text, straight) in [("a > 1 && b", false), ("if(a, 1, 2)", false), ("a > 1", true), ("tax(a)", true)] {
            assert_eq!(check(&quick, &[Part::Text(text)]).is_some(), straight, "{text}");
        }
    }

    #[test]
    fn the_same_as_with_a_tree() {
        const PIECES: [&str; 61] = [
            "a",
            "b",
            "c",
            "d.e",
            "x",
            "y",
            "min",
            "len",
            "f",
            "g",
            "late",
            "if",
            "1",
            "2",
            "0.5",
            "1e",
            "3",
            "true",
            "false",
            "\"s\"",
            "\"\"",
            "\"\\\\\"",
            "(",
            "(",
            "(",
            "(",
            ")",
            ")",
            ")",
            ")",
            ")",
            ",",
            ",",
            "+",
            "-",
            "-",
            "*",
            "/",
            "%",
            "^",
            "^",
            "==",
            "!=",
            "<",
            ">=",
            "&&",
            "||",
            "!",
            " ",
            " ",
            "min(",
            "max(",
            "f(",
            "late(",
            "contains((",
            "str::from(",
            "/**/",
            ";",
            "=",
            "[",
            "]",
        ];
        const OPERATORS: [&str; 14] = ["+", "-", "*", "/", "%", "^", "==", "!=", "<", ">", "<=", ">=", "&&", "||"];
        let functions = [Function::new("f", |v| Ok(v.clone().into_owned())), Function::new("len", |_| Ok(Value::Empty))];
        let plain = Compiler::new().names(&["a", "b", "d.e", "a"]);
        let constants = [("x", Value::Int(5)), ("a", Value::Int(6)), ("y", "text".into())];
        let compilers = [
            plain,
            plain.strict(),
            plain.strict().late_names(&["x", "y", "late"]),
            plain.functions(&functions),
            plain.short_circuit(),
            plain.decimal().float_division(),
            plain.square_brackets().join_values(),
            Compiler::evalexpr_11(),
            Compiler::new().max_nesting(1).max_operators(12).max_code_len(40),
            plain.builtins(&["max"]).characters().read_only(),
            plain.constants(&constants).strict(),
        ];
        let mut random = 88_172_645_463_325_252u64;
        let mut below = |n: usize| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            (random % n as u64) as usize
        };
        let mut straight = 0;
        let times = crate::times::times(40_000, 1_000_000);
        for turn in 0..times {
            let mut parts = Vec::new();
            if turn % 3 == 0 {
                for _ in 0..1 + below(14) {
                    parts.push(PIECES[below(PIECES.len())]);
                }
            } else {
                // A value, an operator, and so on, with brackets that mostly match.
                let mut open = Vec::new();
                for at in 0..1 + below(9) {
                    if at > 0 {
                        parts.push(if below(8) == 0 && !open.is_empty() { "," } else { OPERATORS[below(14)] });
                    }
                    while below(4) == 0 {
                        let bracket = ["(", "-", "!", "min(", "f(", "late(", "len(", "contains((1,2),", "if(true,1,", " - ("][below(10)];
                        parts.push(bracket);
                        if bracket.contains('(') {
                            open.push(());
                        }
                    }
                    parts.push(PIECES[below(22)]);
                    while !open.is_empty() && below(3) == 0 {
                        parts.push(")");
                        open.pop();
                    }
                }
                parts.extend(open.iter().map(|()| ")"));
            }
            let mut parts: Vec<_> = parts.into_iter().map(Part::Text).collect();
            if below(4) == 0 {
                let at = below(parts.len() + 1);
                parts.insert(at, Part::Slot(below(6)));
            }
            for compiler in &compilers {
                straight += usize::from(check(compiler, &parts).is_some());
            }
        }
        assert!(straight > times, "only {straight} were compiled without a tree");
    }
}
