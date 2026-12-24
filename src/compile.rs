//! A tree to the steps that evaluate it.

use crate::builtin::Builtin;
use crate::error::{Error, Span};
use crate::run::{fold, End, Extra, Late, Many, Operand, Program, Setup, Slots, Step, Variable, Work};
use crate::settings::unknown;
use crate::token::{Binary, Lexer, Name, Piece, Source};
use crate::tree::{parse, Kind, Tree, Unary};
use crate::value::Value;
use crate::{Compiler, Part};
use std::collections::HashMap;

/// Where the value of a finished part of the tree is.
#[derive(Clone, Copy)]
enum Item {
    Constant(u32),
    Slot(u32),
    Register,
}

/// A step's work, before it is known where its operands are.
#[derive(Clone, Copy)]
enum Shape {
    Unary(Unary),
    Binary(Binary),
    Call(Builtin),
    CallMany(Builtin),
    Custom(u32),
    /// A call of a function that only the evaluation knows.
    Late(u32),
    Tuple,
    Join,
    /// This many indexes, one into what the one before it gives.
    Index,
}

/// A part of the tree that is not always evaluated.
struct Branch {
    /// How long the path to the node that decides is.
    depth: usize,
    /// The step that skips the part.
    skip: usize,
    /// The items and registers when the part starts.
    items: usize,
    in_use: u32,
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
}

/// Names and a number for each. A few are compared one by one, and more are looked up.
#[derive(Default)]
struct Table<'t> {
    few: Vec<(&'t str, u32)>,
    many: Option<HashMap<&'t str, u32>>,
}

impl<'t> Table<'t> {
    const FEW: usize = 16;

    /// The number of a name. Of two with one name, that of the first.
    fn get(&self, name: &str) -> Option<u32> {
        let few = self.few.iter().find(|(known, _)| *known == name).map(|(_, number)| *number);
        few.or_else(|| self.many.as_ref()?.get(name).copied())
    }

    fn add(&mut self, name: &'t str, number: u32) {
        match self.few.len() < Self::FEW {
            true => self.few.push((name, number)),
            false => drop(self.many.get_or_insert_with(HashMap::new).entry(name).or_insert(number)),
        }
    }
}

struct Lower<'c> {
    compiler: &'c Compiler<'c>,
    lexer: &'c Lexer<'c>,
    setup: Setup,
    extra: Extra,
    /// The names the expression assigns to.
    assigned: Table<'c>,
    /// Whether it also assigns to names that only an evaluation knows.
    any_assigned: bool,
    /// The slots of the compiler's names, made when there are many names and they are looked for often.
    names: Table<'c>,
    looked: usize,
    /// What the steps so far leave for later ones, in order. Registers are used in this order
    /// too, so the number in use says which is next.
    items: Vec<Item>,
    in_use: u32,
    registers: u32,
    steps: Vec<Step>,
    /// The constants of the steps, and those that wait in `items`.
    constants: Vec<Value<'static>>,
    operands: Vec<Operand>,
    variables: Vec<Variable>,
    /// Where each variable is in `variables`.
    places: Table<'c>,
    slots: Slots,
    branches: Vec<Branch>,
    /// Where the steps of the last branch end, which is where a step goes on that skips them.
    joined: usize,
    /// Where the node is that steps are made of, if errors are to say it.
    at: Span,
    /// Lists that the expression writes.
    lists: usize,
    #[cfg(feature = "regex")]
    patterns: crate::pattern::Patterns,
}

pub(crate) fn compile(compiler: &Compiler<'_>, parts: &[Part<'_>]) -> Result<Program, Error> {
    let (mut text, mut slots) = (String::new(), Vec::new());
    let mut lexer = Lexer::new(compiler, Source::new(parts, &mut text, &mut slots)?);
    let (mut tree, root) = parse(compiler, &mut lexer)?;
    compiler.apply(&mut tree, &lexer);
    let lexer = &lexer;
    let mut lower = Lower {
        compiler,
        lexer,
        setup: Setup {
            max_built: compiler.max_built_bytes,
            max_held: compiler.max_held_bytes,
            max_nesting: compiler.max_nesting,
            untyped: compiler.untyped_variables,
            deep: false,
            extra: None,
        },
        extra: Extra::default(),
        assigned: Table::default(),
        any_assigned: false,
        names: Table::default(),
        looked: 0,
        items: Vec::with_capacity(8),
        in_use: 0,
        registers: 0,
        steps: Vec::new(),
        constants: Vec::new(),
        operands: Vec::new(),
        variables: Vec::new(),
        places: Table::default(),
        slots: Slots::default(),
        branches: Vec::new(),
        joined: usize::MAX,
        at: Span::NONE,
        lists: 0,
        #[cfg(feature = "regex")]
        patterns: Default::default(),
    };
    lower.find_assigned(&tree);
    if compiler.strict {
        lower.check(&tree)?;
    }
    // A part that always fails ends the program: what comes after it is never reached.
    let end = match lower.tree(&tree, root) {
        Ok(()) => lower.end(),
        Err(error) if compiler.strict => return Err(error),
        Err(error) => {
            lower.fail(error);
            End::Value(Operand::Constant(0))
        }
    };
    if compiler.locate_errors {
        lower.extra.spans.push(tree.span(root));
    }
    #[cfg(feature = "regex")]
    {
        lower.extra.patterns = lower.patterns.all;
    }
    if !lower.extra.is_empty() {
        lower.setup.extra = Some(Box::new(lower.extra));
    }
    Ok(Program {
        steps: lower.steps.into(),
        end,
        constants: lower.constants.into(),
        operands: lower.operands.into(),
        variables: lower.variables.into(),
        needs: lower.slots.as_slice().iter().max().map_or(0, |slot| *slot as usize + 1),
        slots: lower.slots,
        registers: lower.registers as usize,
        setup: lower.setup,
    })
}

impl<'c> Lower<'c> {
    /// The mistakes that a strict compiler refuses.
    fn check(&mut self, tree: &Tree) -> Result<(), Error> {
        let known = |name: &str| {
            let slot = || self.compiler.names.contains(&name);
            self.compiler.late_names || self.any_assigned || self.assigned.get(name).is_some() || slot()
        };
        self.compiler.check(tree, self.lexer, known)
    }

    /// Make the steps of the whole tree.
    fn tree(&mut self, tree: &Tree, root: u32) -> Result<(), Error> {
        let mut path = Vec::with_capacity(16);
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
            self.in_use = branch.in_use;
            self.fail(error);
            // For the steps that would follow, which are never reached.
            self.push(Item::Register);
        }
        Ok(())
    }

    /// Walk the tree in the order it is evaluated.
    fn walk(&mut self, tree: &Tree, path: &mut Vec<Visit>) -> Result<(), Error> {
        while let Some(&Visit { node: at, done, next }) = path.last() {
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
                            path.push(visit(tree, kid));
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
            // A call reads the list that is its argument member by member, and a member of a member is
            // read in one go.
            let part = match node.kind {
                Kind::Tuple => is_argument(tree, path),
                Kind::Index => matches!(path.last(), Some(outer) if outer.done == 1 && matches!(tree[outer.node].kind, Kind::Index)),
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
                    let chosen = if self.constants[*test as usize].as_bool()? { yes } else { no };
                    self.pop();
                    return Ok(Next::Only(chosen));
                }
                if self.is_ready(tree, yes) && self.is_ready(tree, no) {
                    return Ok(Next::Operand);
                }
                let test = self.operand();
                self.begin(depth, Step::Unless { test, skip: 0 });
            }
            (Kind::If, 2) if inside => {
                self.settle();
                let skip = self.steps.len();
                self.step(Step::Jump(0));
                self.join(false);
                if let Some(branch) = self.branches.last_mut() {
                    branch.skip = skip;
                }
            }
            (Kind::If, 3) if inside => {
                self.settle();
                self.join(true);
                self.push(Item::Register);
                return Ok(Next::Done);
            }
            (Kind::Binary(operator), 1) => {
                let decides = operator == Binary::OrElse;
                let (test, to) = match self.items.last() {
                    Some(Item::Constant(left)) if self.constants[*left as usize].as_bool()? == decides => return Ok(Next::Done),
                    Some(Item::Slot(slot)) => (Operand::Slot(*slot), self.in_use),
                    Some(Item::Register) => (Operand::Register(self.in_use - 1), self.in_use - 1),
                    _ => return Ok(Next::Operand),
                };
                if !kids.next().is_some_and(|right| self.is_ready(tree, right)) {
                    self.begin(depth, Step::Decide { when: decides, test, to, skip: 0 });
                }
            }
            (Kind::Binary(operator), 2) if inside => {
                self.work(Shape::Binary(operator), 2)?;
                self.join(true);
                return Ok(Next::Done);
            }
            _ => {}
        }
        Ok(Next::Operand)
    }

    /// Start a part that this step can skip.
    fn begin(&mut self, depth: usize, step: Step) {
        let skip = self.steps.len();
        self.step(step);
        self.branches.push(Branch { depth, skip, items: self.items.len(), in_use: self.in_use });
    }

    /// Let the step that skips the last part go on here, and say whether that was the last of its node.
    fn join(&mut self, last: bool) {
        let here = self.steps.len();
        let Some(branch) = self.branches.last() else { return };
        if let Step::Unless { skip, .. } | Step::Decide { skip, .. } | Step::Jump(skip) = &mut self.steps[branch.skip] {
            *skip = here as u32;
        }
        if last {
            self.branches.pop();
            self.joined = here;
        }
    }

    /// Take the last item and put it in the register that is next, where all branches leave their value.
    fn settle(&mut self) {
        let operand = self.operand();
        if !matches!(operand, Operand::Register(_)) {
            self.step(Step::Work(Work::Copy(operand), self.in_use));
        }
    }

    /// Whether a part needs no steps and cannot fail, so that skipping it would gain nothing.
    fn is_ready(&mut self, tree: &Tree, mut at: u32) -> bool {
        loop {
            match (tree[at].kind, tree.only(at)) {
                (Kind::Group, Some(only)) => at = only,
                (Kind::Group, None) => return tree[at].count == 0,
                (Kind::Int(_) | Kind::Float(_) | Kind::Boolean(_) | Kind::Text(_) | Kind::Slot(_), _) => return true,
                (Kind::Read(name), _) => {
                    let name = self.lexer.name(name);
                    return !self.is_assigned(name) && self.slot_of(name).is_some();
                }
                (Kind::Unary(Unary::Neg), Some(only)) => {
                    return matches!(tree[only].kind, Kind::Int(_) | Kind::Float(_));
                }
                _ => return false,
            }
        }
    }

    fn find_assigned(&mut self, tree: &Tree) {
        if self.compiler.read_only {
            return;
        }
        for (at, node) in tree.nodes.iter().enumerate() {
            if let (Kind::Assign(_), Some(target)) = (node.kind, tree.first(at as u32)) {
                match self.target(tree[target].kind) {
                    Some(name) => self.assigned.add(name, 0),
                    None => self.any_assigned = true,
                }
            }
        }
        if self.any_assigned {
            for name in self.compiler.names {
                self.variable(name);
            }
        }
    }

    /// The name that an assignment to this is to, if it is known before the evaluation.
    fn target(&self, target: Kind) -> Option<&'c str> {
        match target {
            Kind::Write(name) => Some(self.lexer.name(name)),
            Kind::Text(text) if !text.escaped => self.lexer.source.text.get(text.start as usize..text.end as usize),
            _ => None,
        }
    }

    /// Whether the expression may assign to this name.
    fn is_assigned(&self, name: &str) -> bool {
        self.any_assigned || self.assigned.get(name).is_some()
    }

    /// The variable of this name, which starts from its slot if it was given one.
    fn variable(&mut self, name: &'c str) -> u32 {
        if let Some(place) = self.places.get(name) {
            return place;
        }
        let slot = self.slot_of(name);
        if let Some(slot) = slot {
            self.slots.push(slot);
        }
        let place = self.variables.len() as u32;
        let given = slot.is_some() || self.any_assigned || self.compiler.late_names;
        self.variables.push(Variable { name: name.into(), slot, given });
        self.places.add(name, place);
        place
    }

    fn slot_of(&mut self, name: &str) -> Option<u32> {
        // Of two slots with one name, the later one, as setting a variable twice would leave it.
        let names = self.compiler.names;
        if self.looked < 64 || names.len() < 64 {
            self.looked += 1;
            return names.iter().rposition(|n| *n == name).map(|slot| slot as u32);
        }
        if self.names.few.is_empty() {
            for (slot, name) in names.iter().enumerate().rev() {
                self.names.add(name, slot as u32);
            }
        }
        self.names.get(name)
    }

    #[inline]
    fn push(&mut self, item: Item) {
        if let Item::Register = item {
            self.in_use += 1;
            self.registers = self.registers.max(self.in_use);
        }
        self.items.push(item);
    }

    fn push_constant(&mut self, value: Value<'static>) {
        self.constants.push(value);
        self.items.push(Item::Constant(self.constants.len() as u32 - 1));
    }

    fn pop(&mut self) -> Option<Item> {
        let item = self.items.pop();
        match item {
            Some(Item::Register) => self.in_use -= 1,
            Some(Item::Constant(at)) => drop(self.take_constant(at)),
            _ => {}
        }
        item
    }

    /// Take a constant that no step uses.
    fn take_constant(&mut self, at: u32) -> Value<'static> {
        match at as usize + 1 == self.constants.len() {
            true => self.constants.pop().unwrap_or(Value::Empty),
            false => std::mem::replace(&mut self.constants[at as usize], Value::Empty),
        }
    }

    /// Take the last item as an operand. The last register in use is the last item that has one.
    #[inline]
    fn operand(&mut self) -> Operand {
        match self.items.pop() {
            Some(Item::Constant(at)) => Operand::Constant(at),
            Some(Item::Slot(slot)) => Operand::Slot(slot),
            Some(Item::Register) | None => {
                self.in_use -= 1;
                Operand::Register(self.in_use)
            }
        }
    }

    /// Take the last `n` items as operands.
    fn many(&mut self, n: usize) -> Many {
        let start = self.operands.len();
        for _ in 0..n {
            let operand = self.operand();
            self.operands.push(operand);
        }
        self.operands[start..].reverse();
        Many { start: start as u32, len: n as u32 }
    }

    /// Add a step that works on the last `n` items, or do the work now if they are constants.
    #[inline]
    fn work(&mut self, shape: Shape, n: usize) -> Result<(), Error> {
        let from = self.items.len() - n;
        let folds = match shape {
            Shape::Call(function) | Shape::CallMany(function) => function.folds(),
            Shape::Custom(_) | Shape::Late(_) => false,
            _ => true,
        };
        if folds && self.items[from..].iter().all(|item| matches!(item, Item::Constant(_))) {
            let value = self.fold(shape, n)?;
            self.push_constant(value);
            return Ok(());
        }
        let work = match shape {
            #[cfg(feature = "regex")]
            Shape::CallMany(function) if self.pattern(function, n).is_some() => {
                Work::Pattern(self.patterns.all.len() as u32 - 1, self.many(n))
            }
            Shape::Unary(operator) => Work::Unary(operator, self.operand()),
            Shape::Call(function) => Work::Call(function, self.operand()),
            Shape::Binary(operator) => {
                let right = self.operand();
                Work::Binary(operator, self.operand(), right)
            }
            Shape::CallMany(function) => Work::CallMany(function, self.many(n)),
            Shape::Custom(function) => Work::Custom(function, self.operand()),
            Shape::Late(function) => Work::Late(function, self.operand()),
            Shape::Tuple => Work::Tuple(self.many(n)),
            Shape::Join => Work::Join(self.many(n)),
            Shape::Index => Work::Index(self.many(n)),
        };
        self.result(work);
        Ok(())
    }

    /// Compile the pattern of a call whose arguments are the last `n` items, if it is a constant.
    #[cfg(feature = "regex")]
    fn pattern(&mut self, function: Builtin, n: usize) -> Option<u32> {
        let Some(Item::Constant(pattern)) = self.items[self.items.len() - n..].get(1) else { return None };
        match (function, n, &self.constants[*pattern as usize]) {
            (Builtin::RegexMatches, 2, Value::String(pattern)) | (Builtin::RegexReplace, 3, Value::String(pattern)) => {
                self.patterns.add(pattern)
            }
            _ => None,
        }
    }

    /// Take the last `n` items, which are constants, and work on them.
    fn fold(&mut self, shape: Shape, n: usize) -> Result<Value<'static>, Error> {
        let mut constant = || match self.items.pop() {
            Some(Item::Constant(at)) => self.take_constant(at),
            _ => Value::Empty,
        };
        let (first, second) = (Operand::Register(0), Operand::Register(1));
        let one = match shape {
            Shape::Unary(operator) => Work::Unary(operator, first),
            Shape::Call(function) => Work::Call(function, first),
            Shape::Binary(operator) => {
                let right = constant();
                return fold(Work::Binary(operator, first, second), &[], &mut [constant(), right], &self.setup);
            }
            _ => {
                let mut values: Vec<_> = (0..n).map(|_| constant()).collect();
                values.reverse();
                let operands: Vec<_> = (0..n as u32).map(Operand::Register).collect();
                let many = Many { start: 0, len: n as u32 };
                let work = match shape {
                    Shape::CallMany(function) => Work::CallMany(function, many),
                    Shape::Index => Work::Index(many),
                    Shape::Join => Work::Join(many),
                    _ => Work::Tuple(many),
                };
                return fold(work, &operands, &mut values, &self.setup);
            }
        };
        fold(one, &[], &mut [constant()], &self.setup)
    }

    /// Add a step whose result goes to the next register.
    #[inline]
    fn result(&mut self, work: Work) {
        self.step(Step::Work(work, self.in_use));
        self.push(Item::Register);
    }

    #[inline]
    fn step(&mut self, step: Step) {
        self.steps.push(step);
        if self.compiler.locate_errors {
            self.extra.spans.push(self.at);
        }
    }

    /// Add a step that always fails.
    fn fail(&mut self, error: Error) {
        self.extra.failures.push(error);
        self.step(Step::Fail(self.extra.failures.len() as u32 - 1));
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
            Kind::Group if given == 0 => self.push_constant(Value::Empty),
            Kind::Group | Kind::Chain => {}
            Kind::Int(int) => self.push_constant(Value::Int(int)),
            Kind::Float(float) => self.push_constant(Value::Float(float)),
            Kind::Boolean(boolean) => self.push_constant(Value::Boolean(boolean)),
            Kind::Text(text) => self.push_constant(self.lexer.source.unescaped(text).into()),
            Kind::Write(name) => self.push_constant(self.lexer.name(name).to_string().into()),
            Kind::Slot(slot) => self.slot(slot),
            Kind::Read(name) => self.read(name)?,
            Kind::Template(text, first) => {
                let source = self.lexer.source;
                let mut pieces = 0;
                source.pieces(text, first, |piece| {
                    pieces += 1;
                    match piece {
                        Piece::Text(text) => self.push_constant(source.unescaped(text).into()),
                        Piece::Slot(slot) => self.slot(slot),
                    }
                });
                self.work(Shape::Join, pieces)?;
            }
            Kind::Tuple => {
                self.lists += 1;
                self.setup.deep |= self.lists > self.compiler.max_nesting;
                self.work(Shape::Tuple, given as usize)?;
            }
            Kind::Unary(operator) => {
                takes(1)?;
                self.work(Shape::Unary(operator), 1)?;
            }
            Kind::Binary(operator) => {
                takes(2)?;
                self.work(Shape::Binary(operator), 2)?;
            }
            Kind::Call(name) => {
                takes(1)?;
                let list = tree.argument_list(at).map(|list| tree[list].count as usize);
                match (self.compiler.builtin(self.lexer.name(name)), list) {
                    (Some(function), Some(arguments)) => self.work(Shape::CallMany(function), arguments)?,
                    (Some(function), None) => self.work(Shape::Call(function), 1)?,
                    (None, list) => {
                        if let Some(arguments) = list {
                            self.work(Shape::Tuple, arguments)?;
                        }
                        self.setup.deep = true;
                        let late = self.late(name);
                        self.work(Shape::Late(late), 1)?;
                    }
                }
            }
            Kind::Custom(function) => {
                takes(1)?;
                self.setup.deep = true;
                self.extra.functions.push(self.compiler.functions[function as usize].clone());
                self.work(Shape::Custom(self.extra.functions.len() as u32 - 1), 1)?;
            }
            // Both values are there, or were as good as there.
            Kind::If => self.work(Shape::CallMany(Builtin::If), 3)?,
            Kind::Index => {
                takes(2)?;
                let (mut list, mut indexes) = (at, 0);
                while let (Kind::Index, Some(inner)) = (tree[list].kind, tree.first(list)) {
                    (list, indexes) = (inner, indexes + 1);
                }
                self.work(Shape::Index, indexes + 1)?;
            }
            Kind::Assign(_) if self.compiler.read_only => return Err(Error::ReadOnly),
            Kind::Assign(operator) => self.assign(tree, at, operator, takes(2))?,
        }
        Ok(())
    }

    fn read(&mut self, name: Name) -> Result<(), Error> {
        let name = self.lexer.name(name);
        if self.is_assigned(name) {
            let variable = self.variable(name);
            self.check_given(variable)?;
            self.result(Work::Load(variable));
        } else if let Some(slot) = self.slot_of(name) {
            self.slot(slot);
        } else {
            self.setup.deep = true;
            self.extra.late.push(Late { name: name.into() });
            self.result(Work::Read(self.extra.late.len() as u32 - 1));
        }
        Ok(())
    }

    fn late(&mut self, name: Name) -> u32 {
        self.extra.late.push(Late { name: self.lexer.name(name).into() });
        self.extra.late.len() as u32 - 1
    }

    fn assign(&mut self, tree: &Tree, at: u32, operator: Option<Binary>, takes: Result<(), Error>) -> Result<(), Error> {
        takes?;
        let name = tree.first(at).and_then(|target| self.target(tree[target].kind));
        let variable = name.map(|name| self.variable(name));
        if let (Some(variable), Some(_)) = (variable, operator) {
            self.check_given(variable)?;
        }
        let value = self.operand();
        let step = match variable {
            Some(variable) => {
                self.pop();
                self.variables[variable as usize].given = true;
                Step::Assign(operator, variable, value)
            }
            None => Step::AssignNamed(operator, self.operand(), value),
        };
        self.step(step);
        self.push_constant(Value::Empty);
        Ok(())
    }

    /// Whether anything can have given a variable a value by now. There are no loops, so what comes later
    /// cannot have.
    fn check_given(&self, variable: u32) -> Result<(), Error> {
        let variable = &self.variables[variable as usize];
        match variable.given || !self.compiler.strict {
            true => Ok(()),
            false => Err(unknown(&variable.name)),
        }
    }

    fn slot(&mut self, slot: u32) {
        self.slots.push(slot);
        self.push(Item::Slot(slot));
    }

    fn end(&mut self) -> End {
        let result = self.operand();
        match (result, self.steps.last()) {
            (Operand::Register(result), Some(Step::Work(work, to))) if *to == result && self.joined != self.steps.len() => {
                let work = *work;
                self.steps.pop();
                // The place of the step stays, as that of the end.
                End::Last(work)
            }
            _ => End::Value(result),
        }
    }
}

#[inline]
fn visit(tree: &Tree, node: u32) -> Visit {
    Visit { node, done: 0, next: tree.first(node) }
}

/// Whether the node below this path is the list [`Tree::argument_list`] finds for a call.
fn is_argument(tree: &Tree, path: &[Visit]) -> bool {
    for Visit { node, .. } in path.iter().rev() {
        match tree[*node].kind {
            Kind::Group if tree[*node].count == 1 => {}
            Kind::Call(_) => return true,
            _ => return false,
        }
    }
    false
}
