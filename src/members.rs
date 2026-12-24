//! The members of a long list that an expression writes, found without looking at each.

use crate::value::Value;
use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::BuildHasher;

/// Looking at each member of a list with fewer takes no longer.
pub(crate) const MANY: usize = 16;

/// A table of the places in the list, by what is there. How a value is hashed is another each time, so nobody can
/// write a list whose members all get into each other's way.
#[derive(Clone)]
pub(crate) struct Members {
    hasher: RandomState,
    /// The number from one of a member, or zero. No more than half of them have one.
    places: Box<[u32]>,
}

impl Members {
    /// `None` for a list that is short, or too long to number its members.
    pub(crate) fn of(list: &[Value<'_>]) -> Option<Self> {
        if list.len() < MANY || list.len() > u32::MAX as usize / 4 {
            return None;
        }
        let places = vec![0; (list.len() * 2).next_power_of_two()].into();
        let mut members = Self { hasher: RandomState::new(), places };
        for (at, value) in list.iter().enumerate() {
            if let Some(Err(free)) = members.find(list, value) {
                members.places[free] = at as u32 + 1;
            }
        }
        Some(members)
    }

    /// Where a value is in the list, or the place in the table where it would be. `None` if nothing is the same as this
    /// value, or if it is no value to look for.
    fn find(&self, list: &[Value<'_>], value: &Value<'_>) -> Option<Result<usize, usize>> {
        let hash = match value {
            Value::String(text) => self.hasher.hash_one(&**text),
            Value::Int(int) => self.hasher.hash_one(int),
            // The two zeros are the same.
            Value::Float(float) if !float.is_nan() => self.hasher.hash_one((float + 0.0).to_bits()),
            Value::Boolean(boolean) => self.hasher.hash_one(boolean),
            _ => return None,
        };
        let last = self.places.len() - 1;
        let mut place = hash as usize & last;
        loop {
            match self.places[place] {
                0 => return Some(Err(place)),
                number if list[number as usize - 1].is(value) => return Some(Ok(number as usize - 1)),
                _ => place = (place + 1) & last,
            }
        }
    }

    /// Whether a value is in the list that this was made of. A list or nothing is no value to look for.
    pub(crate) fn has(&self, list: &[Value<'_>], value: &Value<'_>) -> bool {
        matches!(self.find(list, value), Some(Ok(_)))
    }
}

impl fmt::Debug for Members {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Members").field("places", &self.places.len()).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_there() {
        let mut list: Vec<Value> = (0..500).map(|n| Value::Int(n * 3)).collect();
        list.extend((0..500).map(|n| Value::from(format!("word {n}"))));
        list.extend([1.5, -0.0, f64::NAN, f64::INFINITY].map(Value::Float));
        list.extend([Value::Boolean(true), Value::Empty, Value::Tuple(vec![1.into()]), Value::Int(3), "word 7".into()]);
        let members = Members::of(&list).unwrap();
        let mut others: Vec<Value> = (0..500).map(Value::Int).collect();
        others.extend((0..600).map(|n| Value::from(format!("word {}", n * 7))));
        others.extend([0.0, 1.0, 3.0, f64::NEG_INFINITY].map(Value::Float));
        others.extend([Value::Boolean(false), "".into(), "word".into()]);
        for value in list.iter().chain(&others).filter(|value| !matches!(value, Value::Empty | Value::Tuple(_))) {
            assert_eq!(members.has(&list, value), list.iter().any(|member| member.is(value)), "{value:?}");
        }
        assert!(Members::of(&list[..MANY - 1]).is_none());
    }
}
