//! A list that takes no memory of its own while it is short.

use std::ops::{Deref, DerefMut};

/// The first `N` members are here, and once there are more, all of them are in a `Vec`.
#[derive(Clone, Debug)]
pub(crate) struct Stack<T, const N: usize> {
    few: [T; N],
    len: usize,
    many: Vec<T>,
}

impl<T: Copy, const N: usize> Stack<T, N> {
    /// `any` is what the unused places hold.
    #[inline(always)]
    pub(crate) fn new(any: T) -> Self {
        Self { few: [any; N], len: 0, many: Vec::new() }
    }

    fn is_short(&self) -> bool {
        self.many.capacity() == 0
    }

    #[inline]
    pub(crate) fn push(&mut self, member: T) {
        if self.is_short() {
            if let Some(place) = self.few.get_mut(self.len) {
                *place = member;
                self.len += 1;
                return;
            }
        }
        self.push_many(member);
    }

    #[inline(never)]
    fn push_many(&mut self, member: T) {
        if self.is_short() {
            self.many.reserve(4 * N);
            self.many.extend_from_slice(&self.few);
        }
        self.many.push(member);
    }

    #[inline]
    pub(crate) fn pop(&mut self) -> Option<T> {
        if !self.is_short() {
            return self.many.pop();
        }
        self.len = self.len.checked_sub(1)?;
        self.few.get(self.len).copied()
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
        self.many.truncate(len);
    }

    pub(crate) fn extend(&mut self, members: impl IntoIterator<Item = T>) {
        members.into_iter().for_each(|member| self.push(member));
    }
}

impl<T: Copy, const N: usize> Deref for Stack<T, N> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        match self.is_short() {
            true => &self.few[..self.len],
            false => &self.many,
        }
    }
}

impl<T: Copy, const N: usize> DerefMut for Stack<T, N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        match self.is_short() {
            true => &mut self.few[..self.len],
            false => &mut self.many,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Stack;

    #[test]
    fn it_is_a_vec() {
        let (mut stack, mut vec) = (Stack::<u32, 4>::new(0), Vec::new());
        let mut random = 7u32;
        for n in 0..20_000 {
            random = random.wrapping_mul(48271) % 0x7fff_ffff;
            match random % 7 {
                0..=2 => {
                    stack.push(n);
                    vec.push(n);
                }
                3..=4 => assert_eq!(stack.pop(), vec.pop()),
                _ if random % 5 == 0 => {
                    let len = random as usize / 35 % 12;
                    stack.truncate(len);
                    vec.truncate(len);
                    // A new one is short again.
                    if vec.is_empty() {
                        stack = Stack::new(0);
                    }
                }
                _ => {
                    stack.extend([n, n + 1]);
                    vec.extend([n, n + 1]);
                }
            }
            assert_eq!(*stack, *vec);
        }
    }
}
