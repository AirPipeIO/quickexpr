//! Regular expressions, for the `regex` feature.

use crate::error::Error;
use crate::value::Value;
use crate::{MAX_BUILT_BYTES, MAX_CODE_LEN};
use regex::{Regex, RegexBuilder};

/// What a compiled pattern may take. The last is the regex crate's own limit, and so evalexpr's. The
/// crate does not say what a pattern took, so smaller sizes are tried first and the one that was
/// enough is what counts.
const SIZES: [usize; 3] = [256 << 10, 2 << 20, 10 << 20];

/// What may still be built.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    pub left: usize,
    /// What there was at first, for the error.
    pub max: usize,
}

/// About the most memory that the regex crate takes to read a pattern, which it does before it looks at any limit.
/// A class of three characters such as `\pL` takes many kilobytes.
fn reading(pattern: &str) -> usize {
    let mut size = pattern.len().saturating_mul(512);
    let mut bytes = pattern.bytes();
    while let Some(byte) = bytes.next() {
        let class = match byte {
            b'\\' => match bytes.next() {
                Some(b'p' | b'P') => 110 << 10,
                Some(b'w' | b'W') => 56 << 10,
                Some(b'd' | b'D' | b's' | b'S') => 16 << 10,
                _ => 0,
            },
            b'.' | b'[' => 5 << 10,
            _ => 0,
        };
        size = size.saturating_add(class);
    }
    size
}

/// Compile a pattern. Also gives the bytes to count for it.
fn compile(pattern: &str, room: Room) -> Result<(Regex, usize), Error> {
    let invalid = |message: String| Error::InvalidRegex { regex: pattern.into(), message: message.into() };
    // A short one never takes much.
    if pattern.len() > MAX_CODE_LEN && reading(pattern) > room.left {
        return Err(Error::TooLarge(room.max));
    }
    let mut result = Err(Error::TooLarge(room.max));
    for size in SIZES.into_iter().take_while(|size| *size <= room.left) {
        match RegexBuilder::new(pattern).size_limit(size).build() {
            Ok(regex) => return Ok((regex, size)),
            Err(e @ regex::Error::CompiledTooBig(_)) if size == SIZES[2] => result = Err(invalid(e.to_string())),
            Err(regex::Error::CompiledTooBig(_)) => {}
            Err(e) => return Err(invalid(e.to_string())),
        }
    }
    result
}

/// Whether a text matches a pattern, or the text with every match replaced: `None` for a text without
/// one, which stays as it is. Also gives the bytes to count.
pub(crate) fn apply(
    compiled: Option<&Regex>,
    text: &Value<'_>,
    pattern: &Value<'_>,
    with: Option<&Value<'_>>,
    room: Room,
) -> Result<(Option<Value<'static>>, usize), Error> {
    let (text, pattern, with) = (text.as_str()?, pattern.as_str()?, with.map(Value::as_str).transpose()?);
    let made;
    let (regex, size) = match compiled {
        Some(regex) => (regex, 0),
        None => {
            made = compile(pattern, room)?;
            (&made.0, made.1)
        }
    };
    match with {
        None => Ok((Some(regex.is_match(text).into()), size)),
        Some(with) => Ok(match replace_all(regex, text, with, Room { left: room.left - size, ..room })? {
            Some((text, built)) => (Some(text.into()), size + built),
            None => (None, size),
        }),
    }
}

/// The patterns that are part of an expression, compiled with it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Patterns {
    pub all: Vec<Regex>,
    bytes: usize,
}

impl Patterns {
    /// Compile a pattern of the expression, and say where it is. One that fails, or that there is no
    /// room for, is left to the evaluation, which then says why. The evaluation ends there, so
    /// patterns after one that fails are not worth compiling.
    pub(crate) fn add(&mut self, pattern: &str) -> Option<u32> {
        match compile(pattern, Room { left: MAX_BUILT_BYTES - self.bytes, max: MAX_BUILT_BYTES }) {
            Ok((regex, size)) => {
                self.bytes += size;
                self.all.push(regex);
                Some(self.all.len() as u32 - 1)
            }
            Err(_) => {
                self.bytes = MAX_BUILT_BYTES;
                None
            }
        }
    }
}

/// A stretch of a replacement.
enum Piece<'r> {
    Text(&'r str),
    /// `$1`, `$name` or `${name}`
    Group(&'r str),
}

/// The first piece of a replacement and the rest of it, as the regex crate reads them. `closed` says
/// whether there is a `}` in it, so that many `${` without one are not each looked up to the end.
fn first_piece(with: &str, closed: bool) -> (Piece<'_>, &str) {
    let Some(after) = with.strip_prefix('$') else {
        let (text, rest) = with.split_at(with.find('$').unwrap_or(with.len()));
        return (Piece::Text(text), rest);
    };
    if let Some(rest) = after.strip_prefix('$') {
        return (Piece::Text("$"), rest);
    }
    if let Some((name, rest)) = after.strip_prefix('{').filter(|_| closed).and_then(|braced| braced.split_once('}')) {
        return (Piece::Group(name), rest);
    }
    match after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len()) {
        0 => (Piece::Text("$"), after),
        end => (Piece::Group(&after[..end]), &after[end..]),
    }
}

/// Text that is written up to a limit.
struct Output {
    /// How long it will be, about.
    about: usize,
    text: String,
    count: usize,
    room: Room,
}

impl Output {
    /// Add text that was written as `written` bytes. The longer of the two counts, so that many
    /// pieces that come to nothing end too.
    fn push(&mut self, text: &str, written: usize) -> Result<(), Error> {
        self.count = self.count.saturating_add(text.len().max(written));
        if self.count > self.room.left {
            return Err(Error::TooLarge(self.room.max));
        }
        if self.text.capacity() == 0 {
            self.text.reserve(self.about.max(text.len()));
        }
        self.text.push_str(text);
        Ok(())
    }
}

/// The text with every match replaced and the bytes to count for it, or `None` if nothing matches.
/// It is what `Regex::replace_all` gives, within the room there is.
fn replace_all(regex: &Regex, text: &str, with: &str, room: Room) -> Result<Option<(String, usize)>, Error> {
    let mut out = Output { about: text.len().min(room.left), text: String::new(), count: 0, room };
    // Where the last match ended.
    let mut end = None;
    if !with.contains('$') {
        for found in regex.find_iter(text) {
            out.push(&text[end.unwrap_or(0)..found.start()], 0)?;
            out.push(with, 0)?;
            end = Some(found.end());
        }
    } else {
        let last_close = with.rfind('}').unwrap_or(0);
        for groups in regex.captures_iter(text) {
            let Some(found) = groups.get(0) else { continue };
            out.push(&text[end.unwrap_or(0)..found.start()], 0)?;
            let mut rest = with;
            while !rest.is_empty() {
                let closed = last_close > with.len() - rest.len();
                let (piece, after) = first_piece(rest, closed);
                let text = match piece {
                    Piece::Text(text) => text,
                    Piece::Group(name) => match name.parse::<usize>() {
                        Ok(number) => groups.get(number),
                        Err(_) => groups.name(name),
                    }
                    .map_or("", |group| group.as_str()),
                };
                out.push(text, rest.len() - after.len())?;
                rest = after;
            }
            end = Some(found.end());
        }
    }
    let Some(end) = end else { return Ok(None) };
    out.push(&text[end..], 0)?;
    Ok(Some((out.text, out.count)))
}
