//! Text to tokens, one at a time. They are evalexpr 11.3.1's, which are made in two passes: the first
//! finds strings, comments and words, and the second joins characters into operators and reads numbers.
//! Here both are one, and only an error looks at the rest of the text, for one that the first pass
//! would have found. A comment leaves nothing behind, so what stands either side of it joins up.

use crate::error::{Error, Span};
use crate::{Compiler, Part};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Binary {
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
    /// `/` where two integers give a float too.
    FloatDiv,
    /// `&&` and `||` that look at their right only if the left does not decide.
    AndThen,
    OrElse,
    /// Arithmetic on floats as on decimal numbers.
    DecimalAdd,
    DecimalSub,
    DecimalMul,
    DecimalDiv,
    DecimalRem,
    DecimalPow,
    DecimalFloatDiv,
}

impl Binary {
    /// The operator without what a setting changes about how it calculates.
    pub(crate) fn plain(self) -> Self {
        match self {
            Binary::DecimalAdd => Binary::Add,
            Binary::DecimalSub => Binary::Sub,
            Binary::DecimalMul => Binary::Mul,
            Binary::DecimalDiv => Binary::Div,
            Binary::DecimalRem => Binary::Rem,
            Binary::DecimalPow => Binary::Pow,
            Binary::DecimalFloatDiv => Binary::FloatDiv,
            operator => operator,
        }
    }

    /// The same operator for decimal numbers.
    pub(crate) fn decimal(self) -> Self {
        match self {
            Binary::Add => Binary::DecimalAdd,
            Binary::Sub => Binary::DecimalSub,
            Binary::Mul => Binary::DecimalMul,
            Binary::Div => Binary::DecimalDiv,
            Binary::Rem => Binary::DecimalRem,
            Binary::Pow => Binary::DecimalPow,
            Binary::FloatDiv => Binary::DecimalFloatDiv,
            operator => operator,
        }
    }
}

/// A name in the text: where it is, in bytes. One that a comment interrupts is put together in
/// [`Lexer::joined`], and has the highest bit set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Name {
    start: u32,
    end: u32,
}

const JOINED: u32 = 1 << 31;

/// Longest text there can be, so that a place in it leaves a bit.
pub(crate) const MAX_TEXT: usize = JOINED as usize - 1;

/// The content of a string literal: where it is, and whether it has an escape in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Text {
    pub start: u32,
    pub end: u32,
    pub escaped: bool,
}

/// A stretch of a string literal.
pub(crate) enum Piece {
    Text(Text),
    Slot(u32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Token {
    /// Any binary operator but `-`, which may also be unary.
    Binary(Binary),
    Minus,
    Not,
    /// `=`, or `+=` and its like with their operator.
    Assign(Option<Binary>),
    Open,
    Close,
    OpenSquare,
    CloseSquare,
    Comma,
    Semicolon,
    Word(Name),
    Int(i64),
    Float(f64),
    Boolean(bool),
    Text(Text),
    Slot(u32),
    /// A string literal with slots in it, and the first of them in [`Source::slots`].
    Template(Text, u32),
}

impl Token {
    /// Whether the token starts a value, which makes a name before it a call.
    pub(crate) fn starts_value(&self) -> bool {
        use Token::*;
        matches!(self, Open | Word(_) | Int(_) | Float(_) | Boolean(_) | Text(_) | Slot(_) | Template(..))
    }
    /// Whether the token ends a value, which makes a `-` after it a subtraction.
    pub(crate) fn ends_value(&self) -> bool {
        matches!(self, Token::Close | Token::CloseSquare) || self.starts_value() && !matches!(self, Token::Open)
    }
}

/// An expression's text in one piece, and the slots between.
#[derive(Clone, Copy)]
pub(crate) struct Source<'t> {
    pub text: &'t str,
    /// Each slot, and where in the text it is: before the byte there. In order.
    pub slots: &'t [(u32, u32)],
}

impl<'t> Source<'t> {
    /// The source of an expression in parts. More than one are put together in `text` and `slots`.
    pub(crate) fn new(parts: &'t [Part<'_>], text: &'t mut String, slots: &'t mut Vec<(u32, u32)>) -> Result<Self, Error> {
        if let [Part::Text(text)] = parts {
            return Self::plain(text);
        }
        text.reserve(parts.iter().map(|part| if let Part::Text(text) = part { text.len() } else { 0 }).sum());
        for part in parts {
            match part {
                Part::Text(more) => text.push_str(more),
                Part::Slot(slot) => {
                    let index = u32::try_from(*slot).map_err(|_| Error::MissingSlot(*slot))?;
                    slots.push((text.len().min(MAX_TEXT) as u32, index));
                }
            }
        }
        Source { text, slots }.checked()
    }

    /// The source of an expression without slots.
    pub(crate) fn plain(text: &'t str) -> Result<Self, Error> {
        Source { text, slots: &[] }.checked()
    }

    fn checked(self) -> Result<Self, Error> {
        match self.text.len() <= MAX_TEXT {
            true => Ok(self),
            false => Err(Error::TooLong(MAX_TEXT)),
        }
    }

    /// The content of a string literal.
    pub(crate) fn unescaped(&self, text: Text) -> String {
        let content = &self.text[text.start as usize..text.end as usize];
        if !text.escaped {
            return content.into();
        }
        let mut unescaped = String::with_capacity(content.len());
        let mut chars = content.chars();
        while let Some(c) = chars.next() {
            // The lexer let nothing else than `\"` and `\\` through.
            unescaped.extend(if c == '\\' { chars.next() } else { Some(c) });
        }
        unescaped
    }

    /// The text and slots of a string literal with slots, in order: each slot, or a stretch of text.
    pub(crate) fn pieces(&self, text: Text, first: u32, mut each: impl FnMut(Piece)) {
        let mut start = text.start;
        for &(at, slot) in self.slots[first as usize..].iter().take_while(|(at, _)| *at <= text.end) {
            if at > start {
                each(Piece::Text(Text { start, end: at, ..text }));
            }
            each(Piece::Slot(slot));
            start = at;
        }
        if text.end > start {
            each(Piece::Text(Text { start, ..text }));
        }
    }
}

/// What a byte is outside a string.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    /// Part of a word.
    Word,
    Space,
    Operator,
    Quote,
    /// The start of a longer character, which is part of a word unless it is a space.
    Long,
    /// `[` and `]`, which are part of a word or operators.
    Square,
}

const CLASSES: [Class; 256] = {
    let mut classes = [Class::Word; 256];
    let mut i = 0;
    while i < 256 {
        classes[i] = match i as u8 {
            // What `char::is_whitespace` is true of.
            b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ' => Class::Space,
            b'(' | b')' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'=' => Class::Operator,
            b'!' | b'<' | b'>' | b'&' | b'|' | b',' | b';' => Class::Operator,
            b'"' => Class::Quote,
            b'[' | b']' => Class::Square,
            0x80.. => Class::Long,
            _ => Class::Word,
        };
        i += 1;
    }
    classes
};

pub(crate) struct Lexer<'t> {
    pub source: Source<'t>,
    /// Words that a comment interrupts.
    joined: String,
    at: usize,
    /// Where the next slot is, or the end of the text.
    stop: usize,
    /// How many slots were passed.
    slots: usize,
    /// Where the last token is.
    pub start: usize,
    pub end: usize,
    square: bool,
    rust_numbers: bool,
    operators: Limit,
    code: Limit,
}

/// How much more there may be of something.
struct Limit {
    left: usize,
    max: usize,
}

impl Limit {
    fn new(max: usize) -> Self {
        Self { left: max, max }
    }
    /// Count so many, or say how many of them there may be.
    #[inline]
    fn take(&mut self, n: usize) -> Result<(), usize> {
        match self.left.checked_sub(n) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(self.left),
        }
    }
}

impl<'t> Lexer<'t> {
    pub(crate) fn new(compiler: &Compiler<'_>, source: Source<'t>) -> Self {
        let mut lexer = Lexer {
            source,
            joined: String::new(),
            at: 0,
            stop: 0,
            slots: 0,
            start: 0,
            end: 0,
            square: compiler.square_brackets,
            rust_numbers: compiler.rust_numbers,
            operators: Limit::new(compiler.max_operators),
            code: Limit::new(compiler.max_code_len),
        };
        lexer.find_stop();
        lexer
    }

    pub(crate) fn name(&self, name: Name) -> &str {
        match name.start & JOINED {
            0 => &self.source.text[name.start as usize..name.end as usize],
            _ => &self.joined[(name.start - JOINED) as usize..name.end as usize],
        }
    }

    /// A name that is in the text as it is.
    #[inline]
    pub(crate) fn plain_name(&self, name: Name) -> Option<&'t str> {
        self.source.text.get(name.start as usize..name.end as usize).filter(|_| name.start & JOINED == 0)
    }

    pub(crate) fn span(&self) -> Span {
        Span { start: self.start, end: self.end }
    }

    pub(crate) fn set_span(&mut self, span: Span) {
        (self.start, self.end) = (span.start, span.end);
    }

    fn find_stop(&mut self) {
        self.stop = self.source.slots.get(self.slots).map_or(self.source.text.len(), |slot| slot.0 as usize);
    }

    /// The next byte, if it is not a slot that comes next.
    #[inline]
    fn peek(&self) -> Option<u8> {
        match self.at < self.stop {
            true => self.source.text.as_bytes().get(self.at).copied(),
            false => None,
        }
    }

    #[inline]
    fn class(&self, byte: u8) -> Class {
        match CLASSES[byte as usize] {
            Class::Square if self.square => Class::Operator,
            Class::Square => Class::Word,
            Class::Long if self.long_space().is_none() => Class::Word,
            Class::Long => Class::Space,
            class => class,
        }
    }

    /// The length of the character here, if it is a space.
    #[cold]
    fn long_space(&self) -> Option<usize> {
        self.source.text[self.at..].chars().next().filter(|c| c.is_whitespace()).map(char::len_utf8)
    }

    /// Count characters of code.
    #[inline]
    fn count(&mut self, characters: usize) -> Result<(), Error> {
        self.code.take(characters).map_err(|_| Error::TooLong(self.code.max))
    }

    /// The next token. After it, and after an error, `start` and `end` say where it is.
    #[inline]
    pub(crate) fn next(&mut self) -> Result<Option<Token>, Error> {
        loop {
            self.start = self.at;
            let Some(byte) = self.peek() else { return self.slot() };
            match self.class(byte) {
                Class::Word => return self.word(),
                Class::Space => {
                    self.at += if byte < 0x80 { 1 } else { self.long_space().unwrap_or(1) };
                    match self.code.left {
                        0 => {
                            self.end = self.at;
                            return Err(Error::TooLong(self.code.max));
                        }
                        left => self.code.left = left - 1,
                    }
                }
                Class::Quote => return self.string().map(Some),
                _ => {
                    if byte == b'/' && self.skip_comment()? {
                        continue;
                    }
                    self.operator_character(byte)?;
                    return self.operator(byte).map(Some);
                }
            }
        }
    }

    /// The slot that is here, or the end.
    fn slot(&mut self) -> Result<Option<Token>, Error> {
        self.end = self.at;
        let Some(&(_, slot)) = self.source.slots.get(self.slots) else { return Ok(None) };
        self.slots += 1;
        self.find_stop();
        self.count(1)?;
        Ok(Some(Token::Slot(slot)))
    }

    /// Take the character of an operator, or of a part of one.
    #[inline]
    fn operator_character(&mut self, byte: u8) -> Result<(), Error> {
        self.at += 1;
        self.end = self.at;
        let counted = match matches!(byte, b')' | b']') || self.operators.take(1).is_ok() {
            true => self.count(1),
            false => Err(Error::TooManyOperators(self.operators.max)),
        };
        if counted.is_err() {
            self.start = self.at - 1;
        }
        counted
    }

    /// Skip a comment, if one starts here, where a `/` is.
    fn skip_comment(&mut self) -> Result<bool, Error> {
        if self.at + 1 >= self.stop {
            return Ok(false);
        }
        let bytes = self.source.text.as_bytes();
        self.at = match bytes[self.at + 1] {
            b'/' => bytes[self.at..].iter().position(|b| *b == b'\n').map_or(bytes.len() + 1, |n| self.at + n + 1),
            b'*' => {
                let mut from = self.at + 2;
                loop {
                    let Some(n) = bytes.get(from..).and_then(|rest| rest.windows(2).position(|pair| pair == b"*/")) else {
                        (self.start, self.end) = (self.at, bytes.len());
                        return Err(Error::UnmatchedComment);
                    };
                    // With a slot between the two, it is not the end.
                    from += n + 1;
                    self.pass_slots(from);
                    if self.source.slots.get(self.slots).map_or(true, |slot| slot.0 as usize != from) {
                        break from + 1;
                    }
                }
            }
            _ => return Ok(false),
        };
        // What is in a comment is not there. At the end of the text, neither is what follows.
        self.pass_slots(self.at);
        self.at = self.at.min(bytes.len());
        self.find_stop();
        Ok(true)
    }

    /// Pass the slots before this place.
    fn pass_slots(&mut self, place: usize) {
        while self.source.slots.get(self.slots).is_some_and(|slot| (slot.0 as usize) < place) {
            self.slots += 1;
        }
    }

    /// Skip comments before what may join up with what was read.
    #[inline]
    fn joins(&mut self) -> Result<Option<u8>, Error> {
        loop {
            match self.peek() {
                Some(b'/') if self.skip_comment()? => {}
                next => return Ok(next),
            }
        }
    }

    /// Take the next character if it is this one.
    #[inline]
    fn next_is(&mut self, wanted: u8) -> Result<bool, Error> {
        if self.joins()? != Some(wanted) {
            return Ok(false);
        }
        self.operator_character(wanted)?;
        Ok(true)
    }

    fn operator(&mut self, byte: u8) -> Result<Token, Error> {
        let or_equal = |lexer: &mut Self, alone, with| lexer.next_is(b'=').map(|equal| if equal { with } else { alone });
        let arithmetic = |lexer: &mut Self, operator| or_equal(lexer, Token::Binary(operator), Token::Assign(Some(operator)));
        match byte {
            b'(' => Ok(Token::Open),
            b')' => Ok(Token::Close),
            b'[' => Ok(Token::OpenSquare),
            b']' => Ok(Token::CloseSquare),
            b',' => Ok(Token::Comma),
            b';' => Ok(Token::Semicolon),
            b'+' => arithmetic(self, Binary::Add),
            b'-' => or_equal(self, Token::Minus, Token::Assign(Some(Binary::Sub))),
            b'*' => arithmetic(self, Binary::Mul),
            b'/' => arithmetic(self, Binary::Div),
            b'%' => arithmetic(self, Binary::Rem),
            b'^' => arithmetic(self, Binary::Pow),
            b'=' => or_equal(self, Token::Assign(None), Token::Binary(Binary::Eq)),
            b'!' => or_equal(self, Token::Not, Token::Binary(Binary::Ne)),
            b'>' => or_equal(self, Token::Binary(Binary::Gt), Token::Binary(Binary::Ge)),
            b'<' => or_equal(self, Token::Binary(Binary::Lt), Token::Binary(Binary::Le)),
            _ => {
                if !self.next_is(byte)? {
                    return Err(self.partial(byte));
                }
                arithmetic(self, if byte == b'&' { Binary::And } else { Binary::Or })
            }
        }
    }

    /// The error of a `&` or `|` alone, which shows what follows it.
    #[cold]
    fn partial(&mut self, first: u8) -> Error {
        let place = (self.start, self.end);
        match self.shown() {
            Ok(second) => {
                (self.start, self.end) = place;
                Error::PartialOperator { first: first as char, second: second.map(Into::into) }
            }
            Err(error) => error,
        }
    }

    /// Take what comes next, a space too, as an error shows it.
    fn shown(&mut self) -> Result<Option<String>, Error> {
        self.start = self.at;
        let Some(byte) = self.peek() else {
            return Ok(self.slot()?.map(|_| format!("slot {}", self.source.slots[self.slots - 1].1)));
        };
        Ok(Some(match self.class(byte) {
            Class::Word => {
                let name = self.name_here()?;
                self.name(name).into()
            }
            Class::Quote => match self.string()? {
                Token::Template(text, first) => {
                    let mut shown = String::new();
                    self.source.pieces(text, first, |piece| match piece {
                        Piece::Text(text) => shown += &self.source.unescaped(text),
                        Piece::Slot(slot) => shown += &format!("slot {slot}"),
                    });
                    format!("{shown:?}")
                }
                Token::Text(text) => format!("{:?}", self.source.unescaped(text)),
                _ => String::new(),
            },
            Class::Space => {
                self.at += self.long_space().unwrap_or(1);
                self.end = self.at;
                self.count(1)?;
                " ".into()
            }
            _ => {
                self.operator_character(byte)?;
                (byte as char).into()
            }
        }))
    }

    /// The rest of a string, whose opening quote is here.
    fn string(&mut self) -> Result<Token, Error> {
        let (bytes, first) = (self.source.text.as_bytes(), self.slots);
        let start = self.at + 1;
        let (mut at, mut escaped) = (start, false);
        loop {
            match bytes.get(at) {
                Some(b'"') => break,
                Some(b'\\') => {
                    at += 1;
                    self.pass_slots(at);
                    self.find_stop();
                    (self.start, self.end) = (at - 1, at);
                    // The character before a slot or the end escapes nothing.
                    if at >= self.stop {
                        return Err(Error::IllegalEscape(None));
                    }
                    if !matches!(bytes[at], b'"' | b'\\') {
                        let escape = self.source.text[at..].chars().next();
                        self.end += escape.map_or(0, char::len_utf8);
                        // So that the rest can be looked at.
                        self.at = self.end;
                        return Err(Error::IllegalEscape(escape));
                    }
                    escaped = true;
                    at += 1;
                }
                Some(_) => at += 1,
                None => {
                    self.end = at;
                    return Err(Error::UnmatchedQuote);
                }
            }
        }
        // Slots up to the closing quote are in the string.
        self.start = start - 1;
        self.at = at + 1;
        self.end = self.at;
        self.pass_slots(self.at);
        self.find_stop();
        self.count(1)?;
        let text = Text { start: start as u32, end: at as u32, escaped };
        Ok(if self.slots == first { Token::Text(text) } else { Token::Template(text, first as u32) })
    }

    /// Take the characters of a word up to the first that is none.
    #[inline]
    fn word_end(&mut self) -> Result<(), Error> {
        let start = self.at;
        let mut long = 0;
        // Up to the next slot.
        let bytes = self.source.text.as_bytes().get(..self.stop).unwrap_or_default();
        let mut at = start;
        while let Some(byte) = bytes.get(at) {
            if CLASSES[*byte as usize] == Class::Word {
                at += 1;
                continue;
            }
            self.at = at;
            if matches!(CLASSES[*byte as usize], Class::Space | Class::Operator | Class::Quote) || self.class(*byte) != Class::Word {
                break;
            }
            // The bytes of a character after its first are not counted.
            let size = self.source.text[at..].chars().next().map_or(1, char::len_utf8);
            at += size;
            long += size - 1;
        }
        self.at = at;
        self.end = at;
        self.code.take(at - start - long).map_err(|left| {
            // The first character that is too many is what the error is about.
            if let Some((at, c)) = self.source.text[start..self.end].char_indices().nth(left) {
                (self.start, self.end) = (start + at, start + at + c.len_utf8());
            }
            Error::TooLong(self.code.max)
        })
    }

    /// Take the whole word that starts here.
    #[inline]
    fn name_here(&mut self) -> Result<Name, Error> {
        let start = self.at as u32;
        self.word_end()?;
        let name = Name { start, end: self.end as u32 };
        match self.peek() {
            Some(b'/') => self.join(name),
            _ => Ok(name),
        }
    }

    #[inline]
    fn word(&mut self) -> Result<Option<Token>, Error> {
        let name = self.name_here()?;
        let word = self.bytes(name);
        let token = match word {
            [b'0'..=b'9' | b'.', ..] => match small(word) {
                Some(int) => Token::Int(int),
                None => self.number(name)?,
            },
            b"true" => Token::Boolean(true),
            b"false" => Token::Boolean(false),
            // `inf`, `infinity` and `nan`, in any case.
            [b'i' | b'I' | b'n' | b'N', ..] if matches!(word.len(), 3 | 8) => {
                self.name(name).parse().map_or(Token::Word(name), Token::Float)
            }
            _ => Token::Word(name),
        };
        Ok(Some(token))
    }

    /// The bytes of a name.
    #[inline]
    fn bytes(&self, name: Name) -> &[u8] {
        let (text, start) = match name.start & JOINED {
            0 => (self.source.text, name.start),
            _ => (&*self.joined, name.start - JOINED),
        };
        text.as_bytes().get(start as usize..name.end as usize).unwrap_or_default()
    }

    /// Put together a word that goes on after a comment.
    #[cold]
    fn join(&mut self, name: Name) -> Result<Name, Error> {
        let (start, mut end) = (self.start, self.end);
        let mut joined = None;
        while self.joins()?.is_some_and(|byte| self.class(byte) == Class::Word) {
            let from = joined.unwrap_or_else(|| {
                let from = self.joined.len();
                self.joined.push_str(&self.source.text[start..end]);
                from
            });
            joined = Some(from);
            let more = self.at;
            self.word_end()?;
            self.joined.push_str(&self.source.text[more..self.end]);
            end = self.end;
        }
        (self.start, self.end) = (start, end);
        Ok(joined.map_or(name, |from| Name { start: from as u32 | JOINED, end: self.joined.len() as u32 }))
    }

    /// The number that a word is, if it is one.
    fn number(&mut self, name: Name) -> Result<Token, Error> {
        let word = self.name(name);
        let int = match word.strip_prefix("0x") {
            Some(hex) => i64::from_str_radix(hex, 16),
            None => word.parse(),
        };
        if let Ok(int) = int {
            return Ok(Token::Int(int));
        }
        if let Ok(float) = word.parse() {
            return Ok(Token::Float(float));
        }
        if self.rust_numbers {
            if let Some(number) = rust_number(word) {
                return Ok(number);
            }
        }
        // `1e-3` is a word, an operator and a word.
        if matches!(word.as_bytes().last(), Some(b'e' | b'E')) {
            if let Some(float) = self.exponent(name)? {
                return Ok(Token::Float(float));
            }
        }
        Ok(Token::Word(name))
    }

    /// The number that a word ending in `e` is with a sign and a word after it. If it is none, nothing is
    /// taken.
    fn exponent(&mut self, name: Name) -> Result<Option<f64>, Error> {
        let (start, end) = (self.start, self.end);
        let before = (self.at, self.stop, self.slots, self.operators.left, self.code.left);
        // An error in here is one of the first pass, which is the first to be reported.
        let sign = self.joins()?.filter(|byte| matches!(byte, b'+' | b'-'));
        if let Some(sign) = sign {
            self.operator_character(sign)?;
            if self.joins()?.is_some_and(|byte| self.class(byte) == Class::Word) {
                self.start = self.at;
                let exponent = self.name_here()?;
                let mut number = format!("{}{}{}", self.name(name), sign as char, self.name(exponent));
                if self.rust_numbers {
                    number.retain(|c| c != '_');
                }
                if let Ok(float) = number.parse() {
                    self.start = start;
                    return Ok(Some(float));
                }
            }
        }
        (self.at, self.stop, self.slots, self.operators.left, self.code.left) = before;
        (self.start, self.end) = (start, end);
        Ok(None)
    }

    /// The error to report for one that was found at the last token, and where it is: the first that
    /// evalexpr finds, whose passes each read all of the text.
    #[cold]
    pub(crate) fn earliest(&mut self, mut error: Error) -> (Error, Span) {
        let mut span = self.span();
        loop {
            // A partial operator is found by the second pass, and so before anything but the lexer's.
            match self.next() {
                Ok(Some(_)) => {}
                Ok(None) => return (error, span),
                Err(found @ Error::PartialOperator { .. }) => {
                    if !matches!(error, Error::PartialOperator { .. }) {
                        (error, span) = (found, self.span());
                    }
                }
                Err(found) => return (found, self.span()),
            }
        }
    }
}

/// The integer that some digits are, if there are so few that every one of them fits.
#[inline]
fn small(word: &[u8]) -> Option<i64> {
    if word.len() > 18 {
        return None;
    }
    let mut int = 0;
    for byte in word {
        let digit = byte.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        int = int * 10 + i64::from(digit);
    }
    Some(int)
}

/// A number as Rust writes it: `1_000`, `0b101`, `0o17`, `0xff_ff`.
fn rust_number(word: &str) -> Option<Token> {
    let (digits, radix) = match word.as_bytes() {
        [b'0', b'b', ..] => (&word[2..], 2),
        [b'0', b'o', ..] => (&word[2..], 8),
        [b'0', b'x', ..] => (&word[2..], 16),
        _ => (word, 10),
    };
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    match i64::from_str_radix(&digits, radix) {
        Ok(int) => Some(Token::Int(int)),
        Err(_) if radix == 10 => digits.parse().ok().map(Token::Float),
        Err(_) => None,
    }
}
