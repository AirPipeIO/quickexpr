//! The strings and lists that cells stand for.

use crate::cell::{Cell, Tag};
use crate::value::Value;
use std::borrow::Cow;
use std::mem::ManuallyDrop;

/// Where a number or a boolean is put that has to be a [`Value`] for a moment. There is nothing in it to
/// drop, and this says so to the compiler.
pub(crate) type Spare<'a> = ManuallyDrop<Value<'a>>;

pub(crate) fn spare<'a>() -> Spare<'a> {
    ManuallyDrop::new(Value::Empty)
}

/// The strings and lists that an evaluation has made, each under the number of the register whose cell says
/// that it is there. Most have one at a time, which takes no memory of its own.
#[derive(Debug)]
pub(crate) struct Kept<'a> {
    /// Whether each assignment has to reach the caller of the evaluation: see [`Host::keeps`](crate::frame::Host::keeps).
    pub through: bool,
    at: u32,
    one: Value<'a>,
    more: Vec<Value<'a>>,
}

impl<'a> Kept<'a> {
    pub(crate) fn new(through: bool) -> Self {
        Self { through, at: 0, one: Value::Empty, more: Vec::new() }
    }

    /// Whether it has no memory: there is nothing in it, or only a string of someone else.
    #[inline]
    pub(crate) fn is_free(&self) -> bool {
        matches!(self.one, Value::Empty | Value::String(Cow::Borrowed(_))) && self.more.capacity() == 0
    }

    #[inline]
    pub(crate) fn get(&self, at: u32) -> &Value<'a> {
        match self.at == at {
            true => &self.one,
            false => &self.more[at as usize],
        }
    }

    /// Keep a value for register `at`. `registers` says how many may have one.
    pub(crate) fn put(&mut self, at: u32, value: Value<'a>, registers: impl FnOnce() -> usize) {
        // The place of the one is free once it was taken.
        if self.at == at || matches!(self.one, Value::Empty) {
            if self.at != at && !self.more.is_empty() {
                self.more[at as usize] = Value::Empty;
            }
            (self.at, self.one) = (at, value);
            return;
        }
        if self.more.is_empty() {
            self.more.resize_with(registers(), || Value::Empty);
        }
        self.more[at as usize] = value;
    }

    /// Take the value of a register out.
    pub(crate) fn take(&mut self, at: u32) -> Value<'a> {
        let value = match self.at == at {
            true => &mut self.one,
            false => &mut self.more[at as usize],
        };
        std::mem::replace(value, Value::Empty)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Value<'a>> {
        std::iter::once(&self.one).chain(&self.more)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Values<'v, 'a> {
    pub slots: &'v [Value<'a>],
    pub texts: &'v [Value<'a>],
    /// `None` before there are any.
    pub kept: Option<&'v Kept<'a>>,
}

impl<'v, 'a> Values<'v, 'a> {
    /// The value of a cell. One that is no string and no list is put into `spare`.
    #[inline]
    pub(crate) fn get(self, cell: Cell, spare: &'v mut Spare<'a>) -> &'v Value<'a> {
        match (cell.tag, self.kept) {
            (Tag::Slot, _) => &self.slots[cell.bits as usize],
            (Tag::Constant, _) => &self.texts[cell.bits as usize],
            (Tag::Kept, Some(kept)) => kept.get(cell.bits as u32),
            _ => {
                *spare = ManuallyDrop::new(cell.scalar().unwrap_or(Value::Empty));
                spare
            }
        }
    }

    /// Whether two strings or lists are the same.
    #[inline]
    pub(crate) fn same(self, a: Cell, b: Cell) -> bool {
        let (first, second) = (&mut spare(), &mut spare());
        match (self.get(a, first), self.get(b, second)) {
            (Value::String(a), Value::String(b)) => a == b,
            (a, b) => a.is(b),
        }
    }
}
