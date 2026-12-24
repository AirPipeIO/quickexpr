//! What a compiled expression is: a list of steps in the order they are evaluated.
//!
//! Every value that a step reads or writes is in a register, so that a step finds its operands without
//! asking what they are, nothing is copied to be compared or calculated with, and nothing recurses. The
//! registers are, in this order: the variables, what steps leave for later steps, the slots that are read,
//! and the constants. The last two are filled before the first step.

use crate::builtin::Builtin;
use crate::cell::{Cell, Tag};
use crate::compiler::Compiler;
use crate::error::{Error, Span};
use crate::floats::Floats;
use crate::function::Function;
use crate::identifier::{identifiers, Identifier};
use crate::members::Members;
use crate::syntax::Syntax;
use crate::token::{Binary, Source};
use crate::value::Value;
use crate::{MAX_BUILT_BYTES, MAX_NESTING};
use std::sync::OnceLock;

/// What a step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    /// Work on `a` and `b`. The operators are those of [`Binary`].
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    And,
    Or,
    FloatDiv,
    AndThen,
    OrElse,
    DecimalAdd,
    DecimalSub,
    DecimalMul,
    DecimalDiv,
    DecimalRem,
    DecimalPow,
    DecimalFloatDiv,
    /// Work on `a`.
    Neg,
    Not,
    Copy,
    /// Call a function with `a`.
    Call,
    /// Call a function whose argument is written as a list, which is then never built. The members are `a`
    /// and `b`,
    CallTwo,
    /// or the `b` operands from place `a` in [`Program::words`].
    CallMany,
    /// Whether the list `a` has the member `b`.
    Contains,
    /// Whether what the function makes of `a`, which is the same in lower or in upper case, is `b`. It is not
    /// made for that.
    CaseIs,
    CaseIsNot,
    /// Whether the regular expression that was compiled with the expression as number `b` matches `a`.
    #[cfg_attr(not(feature = "regex"), allow(dead_code))]
    Matches,
    /// The value of slot `b`, or constant `b`, for a step that may be skipped.
    Slot,
    Constant,
    /// Make sure that the variable `to` has a value.
    Load,
    /// The member of the first operand at the index that the second is, the member of that at the index
    /// that the third is, and so on.
    Index,
    /// Give the variable `to` the value `a`.
    Assign,
    /// Go on at `b` unless `a` is true.
    Unless,
    /// Go on at `b` with this as the result if `a` is it. The first is `&&`, which stops at a false left,
    /// and the second is `||`.
    IfFalse,
    IfTrue,
    /// Go on at `b`.
    Jump,
    /// Call a function with `a` that makes a string. This and what follows is always work for a
    /// [`Frame`](crate::frame::Frame).
    Make,
    /// Replace what number `b` matches. There are three operands from place `a`.
    #[cfg_attr(not(feature = "regex"), allow(dead_code))]
    Replace,
    /// A call with `a` of the caller's function at place `b` in [`Rare::functions`].
    Custom,
    /// A call with `a` of a function that the evaluation's caller may have, by its name in [`Rare::late`].
    Late,
    /// A list of many operands.
    Tuple,
    /// The text of many operands, one after the other.
    Join,
    /// An assignment to a name that is only known now: the one at `b` in [`Rare::named`].
    AssignNamed,
    /// Ask the evaluation's caller for the variable `to`, whether it has a value or not. Only [`Program::asking`] has it.
    LoadAgain,
    /// The error at `b` in [`Rare::failures`]. An expression that is wrong is one when it is evaluated,
    /// where the mistake is, unless its compiler is strict.
    Fail,
}

/// The operators, in the order of the codes.
const OPERATORS: [(Code, Binary); 24] = [
    (Code::Add, Binary::Add),
    (Code::Sub, Binary::Sub),
    (Code::Mul, Binary::Mul),
    (Code::Div, Binary::Div),
    (Code::Rem, Binary::Rem),
    (Code::Pow, Binary::Pow),
    (Code::Eq, Binary::Eq),
    (Code::Ne, Binary::Ne),
    (Code::Gt, Binary::Gt),
    (Code::Lt, Binary::Lt),
    (Code::Ge, Binary::Ge),
    (Code::Le, Binary::Le),
    (Code::And, Binary::And),
    (Code::Or, Binary::Or),
    (Code::FloatDiv, Binary::FloatDiv),
    (Code::AndThen, Binary::AndThen),
    (Code::OrElse, Binary::OrElse),
    (Code::DecimalAdd, Binary::DecimalAdd),
    (Code::DecimalSub, Binary::DecimalSub),
    (Code::DecimalMul, Binary::DecimalMul),
    (Code::DecimalDiv, Binary::DecimalDiv),
    (Code::DecimalRem, Binary::DecimalRem),
    (Code::DecimalPow, Binary::DecimalPow),
    (Code::DecimalFloatDiv, Binary::DecimalFloatDiv),
];

const _: () = {
    let mut at = 0;
    while at < OPERATORS.len() {
        assert!(OPERATORS[at].0 as usize == at && OPERATORS[at].1 as usize == at);
        at += 1;
    }
};

impl From<Binary> for Code {
    fn from(operator: Binary) -> Self {
        OPERATORS[operator as usize].0
    }
}

/// The operator of a code by its number.
pub(crate) fn operator(code: u16) -> Option<Binary> {
    OPERATORS.get(code as usize).map(|(_, operator)| *operator)
}

impl Code {
    pub(crate) fn operator(self) -> Option<Binary> {
        operator(self as u16)
    }

    /// Whether its operands are in [`Program::words`], from place `a` on.
    pub(crate) fn takes_any(self) -> bool {
        matches!(self, Code::CallMany | Code::Replace | Code::Tuple | Code::Join | Code::Index)
    }

    /// Whether it always makes a string or a list, or asks the host.
    #[inline(always)]
    pub(crate) fn makes(self) -> bool {
        self as u8 >= Code::Make as u8
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub code: Code,
    pub function: Builtin,
    pub to: u32,
    pub a: u32,
    pub b: u32,
}

/// Four of them fit into a line of the processor's cache.
const _: () = assert!(std::mem::size_of::<Step>() == 16);

/// An assignment to a name that the expression makes: `("a" + "b") += 1`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Named {
    pub operator: Option<Binary>,
    /// The registers of both.
    pub name: u32,
    pub value: u32,
}

/// What an evaluation has to know beside its steps, and how the text was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Setup {
    /// The most bytes of strings and lists that it may build in all.
    pub max_built: usize,
    /// The most of them that there may be at one time, beside what the values given take.
    pub max_held: usize,
    /// The most lists inside each other.
    pub max_nesting: u32,
    /// Whether an assignment may change the type of a variable.
    pub untyped: bool,
    /// Whether `+` joins a string with any other value.
    pub joins: bool,
    /// Whether the expression has enough lists, or gets values from others that may have them, to put more
    /// than `max_nesting` inside each other.
    pub deep: bool,
    pub reading: Reading,
}

/// What most expressions are compiled with.
const PLAIN: Setup = Setup {
    max_built: MAX_BUILT_BYTES,
    max_held: usize::MAX,
    max_nesting: MAX_NESTING as u32,
    untyped: false,
    joins: false,
    deep: false,
    reading: Reading { square: false, rust_numbers: false, located: false },
};

/// Settings that are not for the evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Whether square brackets are more than parts of names.
    pub square: bool,
    /// Whether `1_000` is a number.
    pub rust_numbers: bool,
    /// Whether errors say where they are, so that [`Program::words`] has the place of each step and that of the end.
    pub located: bool,
}

/// A variable that the expression assigns to, or whose value comes from the caller of the evaluation. Its register
/// is the one of its own number.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Variable {
    /// Where its name is in the text of the expression, or behind that in [`Rare::names`].
    pub start: u32,
    pub end: u32,
    pub kind: Whose,
}

/// Where the value of a variable comes from, and what the expression does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    /// From the caller of the evaluation. It is read more than once,
    Asked,
    /// or once,
    AskedOnce,
    /// or may be assigned to.
    Assigned,
    /// From a slot, since the compiler was given its name.
    Slot,
}

/// The variables of a program: two words for each, and then maybe one that is of no use here.
#[derive(Clone, Copy)]
pub(crate) struct AllVariables<'p>(&'p [u32]);

impl<'p> AllVariables<'p> {
    #[inline]
    pub(crate) fn get(self, at: u32) -> Variable {
        Variable::of(&self.0[2 * at as usize..][..2])
    }

    /// Where the name of one is.
    #[inline(always)]
    pub(crate) fn place(self, at: u32) -> (usize, usize) {
        let words = &self.0[2 * at as usize..][..2];
        ((words[0] & !WHOSE) as usize, (words[1] & !WHOSE) as usize)
    }

    #[inline]
    pub(crate) fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    #[inline]
    pub(crate) fn iter(self) -> impl ExactSizeIterator<Item = Variable> + 'p {
        self.0.chunks_exact(2).map(Variable::of)
    }
}

/// The highest bit of both words of a variable, which no text is long enough for, says [`Whose`] it is.
const WHOSE: u32 = 1 << 31;

impl Variable {
    fn words(self) -> [u32; 2] {
        let (first, second) = match self.kind {
            Whose::Asked => (0, 0),
            Whose::AskedOnce => (WHOSE, 0),
            Whose::Assigned => (0, WHOSE),
            Whose::Slot => (WHOSE, WHOSE),
        };
        [self.start | first, self.end | second]
    }

    #[inline]
    fn of(words: &[u32]) -> Self {
        let kind = match (words[0] & WHOSE, words[1] & WHOSE) {
            (0, 0) => Whose::Asked,
            (_, 0) => Whose::AskedOnce,
            (0, _) => Whose::Assigned,
            (_, _) => Whose::Slot,
        };
        Self { start: words[0] & !WHOSE, end: words[1] & !WHOSE, kind }
    }
}

/// A slot that is read before the first step, and the register for its value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Input {
    pub slot: u32,
    pub to: u32,
}

/// A variable that the caller of the evaluation has is read again after something was assigned. A [`Store`] with rules
/// of its own may give another value then.
///
/// [`Store`]: crate::Store
#[derive(Clone, Copy, Debug)]
pub(crate) struct Again {
    /// The step before which that is, the variable, and its place in the text.
    pub step: u32,
    pub variable: u32,
    pub span: Span,
}

/// Puts [`Program::words`] together, in this order.
#[derive(Default)]
pub(crate) struct Words {
    words: Vec<u32>,
    /// Whether [`END`] is among them.
    ended: bool,
    /// What there is at the end: [`SETUP`] and [`NAMED`].
    flags: u32,
}

/// The first word of a constant is its register, from this bit on, and its [`Tag`] below that.
const REGISTER: u32 = 3;
/// In the place of a register: a constant that a step loads,
const LATER: u32 = MOST_REGISTERS + 1;
/// the place of a slot in the text,
const PLACE: u32 = MOST_REGISTERS << REGISTER;
/// and the end of what has a register or one of these.
const END: u32 = PLACE + 1;

/// The most registers that a program can have.
pub(crate) const MOST_REGISTERS: u32 = (u32::MAX >> REGISTER) - 1;

impl Words {
    /// With room for so many.
    pub(crate) fn new(words: usize) -> Self {
        Self { words: Vec::with_capacity(words), ..Self::default() }
    }

    /// A slot that is read before the first step.
    #[inline]
    pub(crate) fn input(&mut self, input: Input) {
        self.words.extend([input.slot, input.to]);
    }

    /// A constant, and its register if it is there before the first step. Those come first.
    #[inline]
    pub(crate) fn constant(&mut self, cell: Cell, to: Option<u32>) {
        debug_assert!(cell.tag as u32 >> REGISTER == 0 && to.unwrap_or(0) < MOST_REGISTERS);
        let first = to.unwrap_or(LATER) << REGISTER | cell.tag as u32;
        self.words.extend([first, cell.bits as u32, (cell.bits >> 32) as u32]);
    }

    /// Where a slot is in the text.
    pub(crate) fn place(&mut self, at: u32, slot: u32) {
        self.words.extend([PLACE, at, slot]);
    }

    fn end(&mut self) {
        if !self.ended {
            self.words.push(END);
            self.ended = true;
        }
    }

    /// The operands of the steps that take any number, whose `a` then says where theirs are.
    pub(crate) fn operands(&mut self, operands: &[u32], steps: &mut [Step]) {
        if operands.is_empty() {
            return;
        }
        self.end();
        let first = self.words.len() as u32;
        steps.iter_mut().filter(|step| step.code.takes_any()).for_each(|step| step.a += first);
        self.words.extend_from_slice(operands);
    }

    /// The place of each step and that of the end.
    pub(crate) fn spans(&mut self, spans: &[Span]) {
        self.end();
        self.words.extend(spans.iter().flat_map(|span| [span.start as u32, span.end as u32]));
    }

    /// The settings, if they are not those of most expressions.
    #[inline]
    pub(crate) fn setup(&mut self, setup: &Setup) {
        if setup.len() > 0 {
            self.end();
            self.words.extend(setup.words());
            self.flags |= SETUP;
        }
    }

    /// The variables, and how many there are.
    #[inline]
    pub(crate) fn variables(&mut self, variables: impl ExactSizeIterator<Item = Variable>) {
        let count = variables.len() as u32;
        if count > 0 {
            self.end();
            self.words.extend(variables.flat_map(Variable::words));
            self.words.push(count);
            self.flags |= NAMED;
        }
    }
}

/// The cell of a constant's three words.
#[inline(always)]
fn cell(first: u32, low: u32, high: u32) -> Cell {
    Cell { tag: Tag::of(first), bits: low as u64 | (high as u64) << 32 }
}

/// The constants that are in registers before the first step, and these.
struct Loaded<'p>(&'p [u32]);

impl Iterator for Loaded<'_> {
    type Item = (u32, Cell);

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        match self.0 {
            [first, low, high, rest @ ..] if *first < PLACE => {
                self.0 = rest;
                Some((first >> REGISTER, cell(*first, *low, *high)))
            }
            _ => None,
        }
    }
}

/// An expression as it is evaluated. Many programs keep thousands of them, so what few expressions have is in [`More`].
#[derive(Clone, Debug)]
pub(crate) struct Program {
    /// What it was compiled from.
    pub text: Box<str>,
    pub steps: Box<[Step]>,
    /// All that is only numbers, as [`Words`] puts it together: two for each slot that is read before the first step, three
    /// for each constant and for each slot in the text, the operands of steps that take any number, the places of the
    /// steps, a [`Setup`], and two for each [`Variable`].
    pub words: Box<[u32]>,
    /// The strings and lists that the expression writes.
    pub texts: Box<[Value<'static>]>,
    /// The compiler makes it if there is anything for it, or else the first evaluation that needs [`More::floats`].
    more: OnceLock<Box<More>>,
    /// How many slots are read before the first step.
    pub inputs: u32,
    pub registers: u32,
    /// The register of the result, and [`SETUP`], [`NAMED`] and [`DEEP`].
    end: u32,
    /// How many slots an evaluation must give.
    pub needs: u32,
}

/// The words have a [`Setup`] near their end.
const SETUP: u32 = 1 << 31;
/// The words end with variables and their number.
const NAMED: u32 = 1 << 30;
/// [`Setup::deep`].
const DEEP: u32 = 1 << 29;
const FLAGS: u32 = SETUP | NAMED | DEEP;
const _: () = assert!(MOST_REGISTERS < DEEP);

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Program>() == 96);

/// What an expression that compares or calculates does not have.
#[derive(Clone, Debug, Default)]
pub(crate) struct More {
    /// The regular expressions that are part of the expression.
    #[cfg(feature = "regex")]
    pub patterns: Box<[regex::Regex]>,
    /// The same program for slots that are all floats, made when it is first needed. `None` if there is something in it
    /// that floats cannot do.
    pub floats: OnceLock<Option<Box<Floats>>>,
    pub rare: Option<Box<Rare>>,
}

impl More {
    fn is_empty(&self) -> bool {
        #[cfg(feature = "regex")]
        if !self.patterns.is_empty() {
            return false;
        }
        self.rare.is_none()
    }
}

/// What very few expressions have.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rare {
    /// The caller's functions, one for each call.
    pub functions: Box<[Function]>,
    /// The names that are looked up at each evaluation, one for each time that they are.
    pub late: Box<[Box<str>]>,
    /// The names of variables that are not in the text as they are, one after the other.
    pub names: Box<str>,
    pub named: Box<[Named]>,
    /// Names that nothing can be assigned to, for [`Code::AssignNamed`].
    pub fixed: Box<[Box<str>]>,
    pub failures: Box<[Error]>,
    /// How to find the members of the long lists in [`Program::texts`], for those that are searched, by their numbers there.
    pub members: Box<[(usize, Members)]>,
    pub asking: Option<Box<Asking>>,
}

/// For a store with rules of its own.
#[derive(Clone, Debug)]
pub(crate) struct Asking {
    pub again: Box<[Again]>,
    /// The program with a step for each of these, made when it is first needed.
    pub program: OnceLock<Program>,
}

impl Rare {
    pub(crate) fn is_empty(&self) -> bool {
        let Self { functions, late, names, named, fixed, failures, members, asking } = self;
        let no_names = late.is_empty() && names.is_empty() && named.is_empty() && fixed.is_empty() && asking.is_none();
        no_names && functions.is_empty() && failures.is_empty() && members.is_empty()
    }
}

/// The numbers of a program.
pub(crate) struct Sizes {
    pub inputs: u32,
    pub registers: u32,
    pub end: u32,
    pub needs: u32,
    pub deep: bool,
}

impl Setup {
    const WORDS: usize = 6;

    /// How many words it takes. That of most expressions is not written. `deep` never is, as it has a flag.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        if (Setup { deep: false, ..*self }) == PLAIN {
            0
        } else {
            Self::WORDS
        }
    }

    fn words(&self) -> [u32; Self::WORDS] {
        let Reading { square, rust_numbers, located } = self.reading;
        let flags = [self.untyped, self.joins, square, rust_numbers, located];
        let flags = flags.iter().rev().fold(0, |flags, flag| flags << 1 | *flag as u32);
        let halves = |bytes: usize| [bytes as u32, (bytes as u64 >> 32) as u32];
        let ([a, b], [c, d]) = (halves(self.max_built), halves(self.max_held));
        [a, b, c, d, self.max_nesting, flags]
    }

    #[cold]
    fn of(words: &[u32]) -> Self {
        let bytes = |at: usize| (words[at] as u64 | (words[at + 1] as u64) << 32) as usize;
        let flag = |at: u32| words[5] >> at & 1 != 0;
        Self {
            max_built: bytes(0),
            max_held: bytes(2),
            max_nesting: words[4],
            untyped: flag(0),
            joins: flag(1),
            deep: false,
            reading: Reading { square: flag(2), rust_numbers: flag(3), located: flag(4) },
        }
    }

    pub(crate) fn too_deep(&self) -> Error {
        match self.max_nesting as usize {
            MAX_NESTING => Error::TooDeep,
            most => Error::TooNested(most),
        }
    }
}

impl Program {
    /// Put a program together.
    pub(crate) fn new(text: Box<str>, steps: Box<[Step]>, words: Words, texts: Box<[Value<'static>]>, sizes: Sizes, more: More) -> Self {
        let Sizes { inputs, registers, end, needs, deep } = sizes;
        let more = if more.is_empty() { OnceLock::new() } else { Box::new(more).into() };
        let end = end | words.flags | if deep { DEEP } else { 0 };
        Self { text, steps, words: words.words.into(), texts, more, inputs, registers, end, needs }
    }

    #[inline(always)]
    pub(crate) fn result(&self) -> u32 {
        self.end & !FLAGS
    }

    #[inline(always)]
    pub(crate) fn setup(&self) -> Setup {
        let setup = match self.end & SETUP {
            0 => PLAIN,
            _ => Setup::of(&self.words[self.first_variable() - Setup::WORDS..]),
        };
        Setup { deep: self.end & DEEP != 0, ..setup }
    }

    fn maybe_rare(&self) -> Option<&Rare> {
        self.more.get()?.rare.as_deref()
    }

    /// How many variables there are.
    #[inline]
    pub(crate) fn named(&self) -> usize {
        match self.end & NAMED {
            0 => 0,
            _ => self.words[self.words.len() - 1] as usize,
        }
    }

    /// Where the variables are in the words, or their end if there are none.
    #[inline(always)]
    fn first_variable(&self) -> usize {
        match self.end & NAMED {
            0 => self.words.len(),
            _ => self.words.len() - 1 - 2 * self.named(),
        }
    }

    #[inline(always)]
    pub(crate) fn variables(&self) -> AllVariables<'_> {
        AllVariables(&self.words[self.first_variable()..])
    }

    /// The name of a variable.
    #[inline(always)]
    pub(crate) fn name(&self, (start, end): (usize, usize)) -> &str {
        match self.text.get(start..end) {
            Some(name) => name,
            None => self.name_apart(start, end),
        }
    }

    #[cold]
    fn name_apart(&self, start: usize, end: usize) -> &str {
        let before = self.text.len();
        &self.rare().names[start - before..end - before]
    }

    /// For the steps that need something of this.
    #[cfg(feature = "regex")]
    pub(crate) fn pattern(&self, at: u32) -> &regex::Regex {
        &self.more.get().expect("a step that needs it was made with it").patterns[at as usize]
    }

    /// For the steps that need something of this.
    pub(crate) fn rare(&self) -> &Rare {
        self.maybe_rare().expect("a step that needs it was made with it")
    }

    /// The program for slots that are all floats, if there is one.
    #[inline(always)]
    pub(crate) fn floats(&self) -> Option<&Floats> {
        match self.more.get().and_then(|more| more.floats.get()) {
            Some(floats) => floats.as_deref(),
            None => self.make_floats(),
        }
    }

    #[cold]
    fn make_floats(&self) -> Option<&Floats> {
        // The new one first, as making it asks for what is there.
        let floats = Floats::new(self).map(Box::new);
        self.more.get_or_init(Box::default).floats.get_or_init(|| floats).as_deref()
    }

    /// The operands of a step that takes any number.
    pub(crate) fn many(&self, step: Step) -> &[u32] {
        let n = if step.code == Code::Replace { 3 } else { step.b as usize };
        &self.words[step.a as usize..][..n]
    }

    /// The slots that are read before the first step, and the constants that are in registers then.
    #[inline(always)]
    pub(crate) fn loads(&self) -> (impl Iterator<Item = Input> + '_, impl Iterator<Item = (u32, Cell)> + '_) {
        let (inputs, others) = self.words.split_at(2 * self.inputs as usize);
        (inputs.chunks_exact(2).map(|words| Input { slot: words[0], to: words[1] }), Loaded(others))
    }

    /// The words after those of the slots.
    fn others(&self) -> &[u32] {
        &self.words[2 * self.inputs as usize..]
    }

    /// How many registers steps write. Those of the slots and the constants come after them.
    pub(crate) fn written(&self) -> usize {
        let (inputs, constants) = self.loads();
        let first = inputs.map(|input| input.to).chain(constants.map(|(to, _)| to));
        first.filter(|to| !self.is_variable(*to)).min().unwrap_or(self.registers) as usize
    }

    /// The constant of this number.
    pub(crate) fn constant(&self, at: u32) -> Cell {
        let words = &self.others()[3 * at as usize..][..3];
        cell(words[0], words[1], words[2])
    }

    /// Where the slots are in the text, and which.
    fn places(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let words = self.others().chunks_exact(3).take_while(|words| words[0] != END);
        words.filter(|words| words[0] == PLACE).map(|words| (words[1], words[2]))
    }

    /// Whether there are slots in the text, and not only names for them.
    #[cfg(feature = "serde")]
    pub(crate) fn has_places(&self) -> bool {
        self.places().next().is_some()
    }

    /// Where the places of the steps are in the words, if errors are to say them.
    fn first_span(&self) -> Option<usize> {
        let after = Setup::WORDS + 2 * (self.steps.len() + 1);
        self.setup().reading.located.then(|| self.first_variable() - after)
    }

    /// The place of a step.
    fn span(&self, at: usize) -> Option<Span> {
        let words = &self.words[self.first_span()? + 2 * at..][..2];
        Some(Span { start: words[0] as usize, end: words[1] as usize })
    }

    /// The error of a step, with its place if it is to have one.
    pub(crate) fn locate(&self, at: usize, error: Error) -> Error {
        match self.span(at) {
            Some(span) => span.locate(error),
            None => error,
        }
    }

    /// The slots that are read, in the order they are.
    pub(crate) fn reads(&self) -> impl Iterator<Item = usize> + '_ {
        let later = self.steps.iter().filter(|step| step.code == Code::Slot).map(|step| step.b);
        self.loads().0.map(|input| input.slot).chain(later).map(|slot| slot as usize)
    }

    /// Read the text again, with a compiler that reads it as the one that compiled it.
    fn again<T>(&self, read: impl FnOnce(Compiler<'static>, Source<'_>) -> T) -> T {
        let Reading { square: square_brackets, rust_numbers, .. } = self.setup().reading;
        let compiler = Compiler { max_operators: usize::MAX, max_code_len: usize::MAX, square_brackets, rust_numbers, ..Compiler::new() };
        read(compiler, Source { text: &self.text, slots: &self.places().collect::<Vec<_>>() })
    }

    pub(crate) fn identifiers(&self) -> Vec<Identifier> {
        // The text was compiled, so there is no mistake in it.
        self.again(|compiler, source| identifiers(&compiler, source).unwrap_or_default())
    }

    pub(crate) fn syntax(&self) -> Syntax {
        self.again(|compiler, source| Syntax::new(&compiler.locate_errors(), source))
    }

    /// The program for a store with rules of its own.
    pub(crate) fn asking(&self) -> &Program {
        match self.maybe_rare().and_then(|rare| Some((rare, rare.asking.as_deref()?))) {
            Some((rare, asking)) => asking.program.get_or_init(|| self.with_again(&asking.again, rare)),
            None => self,
        }
    }

    fn with_again(&self, again: &[Again], rare: &Rare) -> Program {
        let mut steps = Vec::with_capacity(self.steps.len() + again.len());
        let mut spans = Vec::new();
        // The places of the steps are among the last of the words, and those of the new ones take their place.
        let first_span = self.first_span();
        let mut words = Words { words: self.words.to_vec(), ended: true, flags: 0 };
        // Where each step is now. A jump to a step goes to what is put before it.
        let mut places = Vec::with_capacity(self.steps.len() + 1);
        let mut again = again.iter().peekable();
        for at in 0..=self.steps.len() {
            places.push(steps.len() as u32);
            while let Some(Again { variable, span, .. }) = again.next_if(|again| again.step as usize == at) {
                steps.push(Step { code: Code::LoadAgain, function: Builtin::If, to: *variable, a: 0, b: 0 });
                spans.push(*span);
            }
            steps.extend(self.steps.get(at));
            spans.extend(self.span(at));
        }
        for step in &mut steps {
            if matches!(step.code, Code::Jump | Code::Unless | Code::IfFalse | Code::IfTrue) {
                step.b = places[step.b as usize];
            }
        }
        if let Some(first) = first_span {
            words.words.truncate(first);
            words.spans(&spans);
            words.setup(&self.setup());
            words.variables(self.variables().iter());
        }
        let rare = Rare { asking: None, ..rare.clone() };
        let more = More {
            #[cfg(feature = "regex")]
            patterns: self.more.get().map_or_else(Box::default, |more| more.patterns.clone()),
            floats: OnceLock::new(),
            rare: Some(Box::new(rare)),
        };
        Program { steps: steps.into(), words: words.words.into(), more: Box::new(more).into(), ..self.clone() }
    }

    /// Whether an evaluation may assign to anything.
    pub(crate) fn assigns(&self) -> bool {
        self.steps.iter().any(|step| matches!(step.code, Code::Assign | Code::AssignNamed))
    }

    /// The list that a cell stands for and how to find its members, if it is a long one that the expression writes.
    pub(crate) fn members(&self, list: Cell) -> Option<(&[Value<'static>], &Members)> {
        if list.tag != Tag::Constant {
            return None;
        }
        let all = &self.maybe_rare()?.members;
        let (at, members) = &all[all.binary_search_by_key(&(list.bits as usize), |(at, _)| *at).ok()?];
        match &self.texts[*at] {
            Value::Tuple(list) => Some((list, members)),
            _ => None,
        }
    }

    /// Whether a register is that of a variable.
    pub(crate) fn is_variable(&self, register: u32) -> bool {
        (register as usize) < self.named()
    }
}
