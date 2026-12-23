//! A tree to the steps that evaluate it.

use crate::builtin::Builtin;
use crate::error::{Error, Span};
use crate::run::{fold, End, Extra, Many, Operand, Program, Setup, Step, Variable, Work, MAX_NESTING};
use crate::settings::unknown;
use crate::token::{tokens, Binary, Piece};
use crate::tree::{Kind, Tree, Unary};
use crate::value::Value;
use crate::{Compiler, Part};

/// Where the value of a finished part of the tree is.
enum Item {
    Constant(Value<'static>),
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
    Only(usize),
    /// The node's value is there.
    Done,
}

struct Lower<'c> {
    compiler: &'c Compiler<'c>,
    setup: Setup,
    /// The names the expression assigns to.
    assigned: Vec<String>,
    /// Whether it also assigns to names that only an evaluation knows.
    any_assigned: bool,
    /// What the steps so far leave for later ones, in order. Registers are used in this order
    /// too, so the number in use says which is next.
    items: Vec<Item>,
    in_use: u32,
    registers: u32,
    steps: Vec<Step>,
    constants: Vec<Value<'static>>,
    operands: Vec<Operand>,
    variables: Vec<Variable>,
    slots: Vec<u32>,
    branches: Vec<Branch>,
    /// Where the steps of the last branch end, which is where a step goes on that skips them.
    joined: usize,
    extra: Extra,
    /// Where the node is that steps are made of, if errors are to say it.
    at: Span,
    /// Lists that the expression writes.
    lists: usize,
    #[cfg(feature = "regex")]
    patterns: crate::pattern::Patterns,
}

pub(crate) fn compile(compiler: &Compiler<'_>, parts: &[Part<'_>]) -> Result<Program, Error> {
    let (tokens, spans) = tokens(compiler, parts)?;
    let (mut tree, root) = Tree::build(tokens, spans, compiler.square_brackets)?;
    compiler.apply(&mut tree);
    let mut lower = Lower {
        compiler,
        setup: Setup {
            max_built: compiler.max_built_bytes,
            untyped: compiler.untyped_variables,
            deep: false,
            extra: None,
            #[cfg(feature = "regex")]
            patterns: Box::default(),
        },
        assigned: Vec::new(),
        any_assigned: false,
        items: Vec::new(),
        in_use: 0,
        registers: 0,
        steps: Vec::new(),
        constants: Vec::new(),
        operands: Vec::new(),
        variables: Vec::new(),
        slots: Vec::new(),
        branches: Vec::new(),
        joined: usize::MAX,
        extra: Extra::default(),
        at: Span::NONE,
        lists: 0,
        #[cfg(feature = "regex")]
        patterns: Default::default(),
    };
    lower.find_assigned(&tree);
    if compiler.strict {
        compiler.check(&tree, |name| lower.is_assigned(name) || lower.slot_of(name).is_some())?;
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
    let extra = &lower.extra;
    if !(extra.functions.is_empty() && extra.failures.is_empty() && extra.spans.is_empty()) {
        lower.setup.extra = Some(Box::new(lower.extra));
    }
    Ok(Program {
        needs: lower.slots.iter().max().map_or(0, |slot| *slot as usize + 1),
        steps: lower.steps.into(),
        end,
        constants: lower.constants.into(),
        operands: lower.operands.into(),
        variables: lower.variables.into(),
        slots: lower.slots.into(),
        registers: lower.registers as usize,
        setup: Setup {
            #[cfg(feature = "regex")]
            patterns: lower.patterns.all.into(),
            ..lower.setup
        },
    })
}

impl Lower<'_> {
    /// Make the steps of the whole tree.
    fn tree(&mut self, tree: &Tree, root: usize) -> Result<(), Error> {
        let mut path = vec![(root, 0)];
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
    fn walk(&mut self, tree: &Tree, path: &mut Vec<(usize, usize)>) -> Result<(), Error> {
        while let Some((at, done)) = path.last_mut() {
            let node = &tree[*at];
            // Of a chain only the last value is kept, of a bracket only the first.
            let dropped = match node.kind {
                Kind::Chain => (1..node.kids().len()).contains(done),
                Kind::Group => *done > 1,
                _ => false,
            };
            if dropped {
                self.pop();
            }
            if let (Kind::If | Kind::Binary(Binary::AndThen | Binary::OrElse), 1..) = (&node.kind, *done) {
                let (at, done) = (*at, *done);
                self.at = tree.span(at);
                match self.branch(tree, at, done, path.len())? {
                    Next::Operand => {}
                    Next::Only(kid) => {
                        path.pop();
                        path.push((kid, 0));
                        continue;
                    }
                    Next::Done => {
                        path.pop();
                        continue;
                    }
                }
            }
            let Some((at, done)) = path.last_mut() else { break };
            if let Some(kid) = tree[*at].kids().get(*done) {
                *done += 1;
                path.push((*kid, 0));
                continue;
            }
            let at = *at;
            path.pop();
            // A call reads the list that is its argument member by member, and a member of a member is
            // read in one go.
            let part = match tree[at].kind {
                Kind::Tuple => is_argument(tree, path),
                Kind::Index => matches!(path.last(), Some((outer, 1)) if matches!(tree[*outer].kind, Kind::Index)),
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
    fn branch(&mut self, tree: &Tree, at: usize, done: usize, depth: usize) -> Result<Next, Error> {
        let kids = tree[at].kids();
        let inside = self.branches.last().is_some_and(|branch| branch.depth == depth);
        match (&tree[at].kind, done) {
            (Kind::If, 1) => {
                if let Some(Item::Constant(test)) = self.items.last() {
                    let chosen = if test.as_bool()? { 1 } else { 2 };
                    self.pop();
                    return Ok(Next::Only(kids[chosen]));
                }
                if self.is_ready(tree, kids[1]) && self.is_ready(tree, kids[2]) {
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
                let decides = *operator == Binary::OrElse;
                let (test, to) = match self.items.last() {
                    Some(Item::Constant(left)) if left.as_bool()? == decides => return Ok(Next::Done),
                    Some(Item::Slot(slot)) => (Operand::Slot(*slot), self.in_use),
                    Some(Item::Register) => (Operand::Register(self.in_use - 1), self.in_use - 1),
                    _ => return Ok(Next::Operand),
                };
                if !self.is_ready(tree, kids[1]) {
                    self.begin(depth, Step::Decide { when: decides, test, to, skip: 0 });
                }
            }
            (Kind::Binary(operator), 2) if inside => {
                self.work(Shape::Binary(*operator), 2)?;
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
    fn is_ready(&self, tree: &Tree, mut at: usize) -> bool {
        loop {
            match (&tree[at].kind, tree[at].kids()) {
                (Kind::Group, [only]) => at = *only,
                (Kind::Group, []) | (Kind::Value(_) | Kind::Slot(_), _) => return true,
                (Kind::Read(name), _) => return !self.is_assigned(name) && self.slot_of(name).is_some(),
                (Kind::Unary(Unary::Neg), [only]) => {
                    return matches!(tree[*only].kind, Kind::Value(Value::Int(_) | Value::Float(_)));
                }
                _ => return false,
            }
        }
    }

    fn find_assigned(&mut self, tree: &Tree) {
        if self.compiler.read_only {
            return;
        }
        for node in &tree.nodes {
            if let (Kind::Assign(_), Some(target)) = (&node.kind, node.kids().first()) {
                match &tree[*target].kind {
                    Kind::Write(name) => self.assigned.push(name.clone()),
                    Kind::Value(Value::String(name)) => self.assigned.push(name.to_string()),
                    _ => self.any_assigned = true,
                }
            }
        }
        if self.any_assigned {
            for name in self.compiler.names {
                self.variable(name);
            }
        }
    }

    /// Whether the expression may assign to this name.
    fn is_assigned(&self, name: &str) -> bool {
        self.any_assigned || self.assigned.iter().any(|assigned| assigned == name)
    }

    /// The variable of this name, which starts from its slot if it was given one.
    fn variable(&mut self, name: &str) -> u32 {
        if let Some(at) = self.variables.iter().position(|v| *v.name == *name) {
            return at as u32;
        }
        let slot = self.slot_of(name);
        self.slots.extend(slot);
        self.variables.push(Variable { name: name.into(), slot, given: slot.is_some() || self.any_assigned });
        self.variables.len() as u32 - 1
    }

    fn slot_of(&self, name: &str) -> Option<u32> {
        // Of two slots with one name, the later one, as setting a variable twice would leave it.
        self.compiler.names.iter().rposition(|n| *n == name).map(|slot| slot as u32)
    }

    fn push(&mut self, item: Item) {
        if let Item::Register = item {
            self.in_use += 1;
            self.registers = self.registers.max(self.in_use);
        }
        self.items.push(item);
    }

    fn pop(&mut self) -> Option<Item> {
        let item = self.items.pop();
        if let Some(Item::Register) = item {
            self.in_use -= 1;
        }
        item
    }

    /// Take the last item as an operand. The last register in use is the last item that has one.
    fn operand(&mut self) -> Operand {
        match self.pop().expect("a finished part of the tree leaves an item") {
            Item::Constant(value) => {
                self.constants.push(value);
                Operand::Constant(self.constants.len() as u32 - 1)
            }
            Item::Slot(slot) => Operand::Slot(slot),
            Item::Register => Operand::Register(self.in_use),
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
    fn work(&mut self, shape: Shape, n: usize) -> Result<(), Error> {
        let from = self.items.len() - n;
        let folds = match shape {
            Shape::Call(function) | Shape::CallMany(function) => function.folds(),
            Shape::Custom(_) => false,
            _ => true,
        };
        if folds && self.items[from..].iter().all(|item| matches!(item, Item::Constant(_))) {
            let value = self.fold(shape, n)?;
            self.push(Item::Constant(value));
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
        match (function, n, self.items[self.items.len() - n..].get(1)) {
            (Builtin::RegexMatches, 2, Some(Item::Constant(Value::String(pattern))))
            | (Builtin::RegexReplace, 3, Some(Item::Constant(Value::String(pattern)))) => self.patterns.add(pattern),
            _ => None,
        }
    }

    /// Take the last `n` items, which are constants, and work on them.
    fn fold(&mut self, shape: Shape, n: usize) -> Result<Value<'static>, Error> {
        let mut constant = || match self.items.pop() {
            Some(Item::Constant(value)) => value,
            _ => Value::Empty,
        };
        let (first, second) = (Operand::Register(0), Operand::Register(1));
        let one = match shape {
            Shape::Unary(operator) => Work::Unary(operator, first),
            Shape::Call(function) => Work::Call(function, first),
            Shape::Custom(function) => Work::Custom(function, first),
            Shape::Binary(operator) => {
                let right = constant();
                return fold(Work::Binary(operator, first, second), &[], &mut [constant(), right], &self.setup);
            }
            Shape::CallMany(_) | Shape::Tuple | Shape::Join | Shape::Index => {
                let mut values: Vec<_> = (0..n).map(|_| constant()).collect();
                values.reverse();
                let operands: Vec<_> = (0..n as u32).map(Operand::Register).collect();
                let many = Many { start: 0, len: n as u32 };
                let work = match shape {
                    Shape::CallMany(function) => Work::CallMany(function, many),
                    Shape::Tuple => Work::Tuple(many),
                    Shape::Index => Work::Index(many),
                    _ => Work::Join(many),
                };
                return fold(work, &operands, &mut values, &self.setup);
            }
        };
        fold(one, &[], &mut [constant()], &self.setup)
    }

    /// Add a step whose result goes to the next register.
    fn result(&mut self, work: Work) {
        self.step(Step::Work(work, self.in_use));
        self.push(Item::Register);
    }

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

    fn node(&mut self, tree: &Tree, at: usize) -> Result<(), Error> {
        let node = &tree[at];
        let given = node.kids().len();
        let takes = |expected: usize| match given == expected {
            true => Ok(()),
            false => Err(Error::MissingOperand { expected, actual: given }),
        };
        match &node.kind {
            Kind::Group if given == 0 => self.push(Item::Constant(Value::Empty)),
            Kind::Group | Kind::Chain => {}
            Kind::Value(value) => self.push(Item::Constant(value.clone())),
            Kind::Write(name) => self.push(Item::Constant(name.clone().into())),
            Kind::Slot(slot) => self.slot(*slot),
            Kind::Read(name) => {
                if self.is_assigned(name) {
                    let variable = self.variable(name);
                    self.check_given(variable)?;
                    self.result(Work::Load(variable));
                } else {
                    let slot = self.slot_of(name).ok_or_else(|| Error::UnknownVariable(name.as_str().into()))?;
                    self.slot(slot);
                }
            }
            Kind::Template(pieces) => {
                for piece in pieces {
                    match piece {
                        Piece::Text(text) => self.push(Item::Constant(text.clone().into())),
                        Piece::Slot(slot) => self.slot(*slot),
                    }
                }
                self.work(Shape::Join, pieces.len())?;
            }
            Kind::Tuple => {
                self.lists += 1;
                self.setup.deep |= self.lists > MAX_NESTING;
                self.work(Shape::Tuple, given)?;
            }
            Kind::Unary(operator) => {
                takes(1)?;
                self.work(Shape::Unary(*operator), 1)?;
            }
            Kind::Binary(operator) => {
                takes(2)?;
                self.work(Shape::Binary(*operator), 2)?;
            }
            Kind::Call(name) => {
                takes(1)?;
                let function = Builtin::by_name(name).ok_or_else(|| Error::UnknownFunction(name.as_str().into()))?;
                match tree.argument_list(at) {
                    Some(list) => self.work(Shape::CallMany(function), tree[list].kids().len())?,
                    None => self.work(Shape::Call(function), 1)?,
                }
            }
            Kind::Custom(function) => {
                takes(1)?;
                self.setup.deep = true;
                self.extra.functions.push(self.compiler.functions[*function as usize].clone());
                self.work(Shape::Custom(self.extra.functions.len() as u32 - 1), 1)?;
            }
            // Both values are there, or were as good as there.
            Kind::If => self.work(Shape::CallMany(Builtin::If), 3)?,
            Kind::Index => {
                takes(2)?;
                let (mut list, mut indexes) = (at, 0);
                while let (Kind::Index, [inner, _]) = (&tree[list].kind, tree[list].kids()) {
                    (list, indexes) = (*inner, indexes + 1);
                }
                self.work(Shape::Index, indexes + 1)?;
            }
            Kind::Assign(_) if self.compiler.read_only => return Err(Error::ReadOnly),
            Kind::Assign(operator) => {
                takes(2)?;
                let name = match &self.items[self.items.len() - 2] {
                    Item::Constant(Value::String(name)) => Some(name.to_string()),
                    _ => None,
                };
                let variable = name.map(|name| self.variable(&name));
                if let (Some(variable), Some(_)) = (variable, operator) {
                    self.check_given(variable)?;
                }
                let value = self.operand();
                let step = match variable {
                    Some(variable) => {
                        self.pop();
                        self.variables[variable as usize].given = true;
                        Step::Assign(*operator, variable, value)
                    }
                    None => Step::AssignNamed(*operator, self.operand(), value),
                };
                self.step(step);
                self.push(Item::Constant(Value::Empty));
            }
        }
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

/// Whether the node below this path is the list [`Tree::argument_list`] finds for a call.
fn is_argument(tree: &Tree, path: &[(usize, usize)]) -> bool {
    for (at, _) in path.iter().rev() {
        match tree[*at].kind {
            Kind::Group if tree[*at].kids().len() == 1 => {}
            Kind::Call(_) => return true,
            _ => return false,
        }
    }
    false
}
