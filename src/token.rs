//! Text to tokens, in two passes as evalexpr makes them. The first finds strings, comments and
//! words and counts what the limits count; the second joins characters into operators and reads
//! numbers. A comment leaves nothing behind, so what stands either side of it joins up.

use crate::error::{Error, Span};
use crate::value::Value;
use crate::{Compiler, Part, MAX_CODE_LEN};
use std::ops::Range;
use std::str::Chars;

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
}

/// A stretch of a string literal.
#[derive(Clone, Debug)]
pub(crate) enum Piece {
    Text(String),
    Slot(u32),
}

#[derive(Clone, Debug)]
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
    Word(String),
    Value(Value<'static>),
    Slot(u32),
    /// A string literal with slots in it.
    Template(Vec<Piece>),
}

impl Token {
    /// Whether the token starts a value, which makes a name before it a call.
    pub(crate) fn starts_value(&self) -> bool {
        matches!(self, Token::Open | Token::Word(_) | Token::Value(_) | Token::Slot(_) | Token::Template(_))
    }
    /// Whether the token ends a value, which makes a `-` after it a subtraction.
    pub(crate) fn ends_value(&self) -> bool {
        matches!(self, Token::Close | Token::CloseSquare | Token::Word(_) | Token::Value(_) | Token::Slot(_) | Token::Template(_))
    }
}

/// What the first pass leaves.
enum Raw {
    Space,
    /// A character that is, or is part of, an operator.
    Operator(char),
    /// Where the word is in the text of all words.
    Word(Range<usize>),
    String(String),
    Template(Vec<Piece>),
    Slot(u32),
}

enum Input {
    Char(char),
    Slot(usize),
}

/// The characters and slots of an expression, one by one.
struct Reader<'p> {
    parts: std::slice::Iter<'p, Part<'p>>,
    /// What is left of the text it is in.
    text: Chars<'p>,
    /// Where that text ends, counted through all of them.
    end: usize,
}

impl<'p> Reader<'p> {
    fn new(parts: &'p [Part<'p>]) -> Self {
        Reader { parts: parts.iter(), text: "".chars(), end: 0 }
    }

    /// Where the next character is, in bytes.
    fn at(&self) -> usize {
        self.end - self.text.as_str().len()
    }

    fn next(&mut self) -> Option<Input> {
        loop {
            if let Some(c) = self.text.next() {
                return Some(Input::Char(c));
            }
            match self.parts.next()? {
                Part::Text(text) => self.enter(text),
                Part::Slot(slot) => return Some(Input::Slot(*slot)),
            }
        }
    }

    /// The next character, if it is not a slot that comes next.
    fn peek(&mut self) -> Option<char> {
        loop {
            if let Some(c) = self.text.clone().next() {
                return Some(c);
            }
            match self.parts.as_slice().first()? {
                Part::Text(text) => {
                    self.parts.next();
                    self.enter(text);
                }
                Part::Slot(_) => return None,
            }
        }
    }

    /// Take the letters, digits, `_`, `.` and `:` that come next, up to `most` of them. They are always
    /// part of a word; what else is, `read` decides one by one.
    fn word(&mut self, most: usize) -> &'p str {
        let text = self.text.as_str();
        let plain = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':');
        let len = text.bytes().take(most).take_while(plain).count();
        let (word, rest) = text.split_at(len);
        self.text = rest.chars();
        word
    }

    fn enter(&mut self, text: &'p str) {
        self.text = text.chars();
        self.end += text.len();
    }

    /// Skip the rest of a comment, if the `/` just read starts one.
    fn skip_comment(&mut self) -> Result<bool, Error> {
        match self.peek() {
            Some('/') => {
                while !matches!(self.next(), Some(Input::Char('\n')) | None) {}
                Ok(true)
            }
            Some('*') => {
                self.next();
                while let Some(next) = self.next() {
                    if matches!(next, Input::Char('*')) && self.peek() == Some('/') {
                        self.next();
                        return Ok(true);
                    }
                }
                Err(Error::UnmatchedComment)
            }
            _ => Ok(false),
        }
    }

    /// The rest of a string, after its opening quote.
    fn read_string(&mut self) -> Result<Raw, Error> {
        let (mut pieces, mut text) = (Vec::new(), String::new());
        while let Some(next) = self.next() {
            match next {
                Input::Char('"') => {
                    if pieces.is_empty() {
                        return Ok(Raw::String(text));
                    }
                    if !text.is_empty() {
                        pieces.push(Piece::Text(text));
                    }
                    return Ok(Raw::Template(pieces));
                }
                Input::Char('\\') => match self.next() {
                    Some(Input::Char(c @ ('"' | '\\'))) => text.push(c),
                    Some(Input::Char(c)) => return Err(Error::IllegalEscape(Some(c))),
                    Some(Input::Slot(_)) | None => return Err(Error::IllegalEscape(None)),
                },
                Input::Char(c) => text.push(c),
                Input::Slot(index) => {
                    if !text.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut text)));
                    }
                    pieces.push(Piece::Slot(slot(index)?));
                }
            }
        }
        Err(Error::UnmatchedQuote)
    }
}

fn slot(index: usize) -> Result<u32, Error> {
    u32::try_from(index).map_err(|_| Error::MissingSlot(index))
}

/// What the first pass makes.
struct Read {
    raws: Vec<Raw>,
    /// The text of all words.
    words: String,
    /// Where each of `raws` is, if errors are to say it.
    spans: Vec<Span>,
}

impl Read {
    /// The first pass. An error is about what lies between `start` and where the reader is then.
    fn read(&mut self, compiler: &Compiler<'_>, input: &mut Reader<'_>, start: &mut usize) -> Result<(), Error> {
        let (locate, square) = (compiler.locate_errors, compiler.square_brackets);
        let (mut operators, mut code) = (0, 0);
        loop {
            if locate {
                *start = input.at();
            }
            let Some(next) = input.next() else { return Ok(()) };
            let raw = match next {
                Input::Slot(index) => Raw::Slot(slot(index)?),
                Input::Char('"') => input.read_string()?,
                Input::Char('/') if input.skip_comment()? => continue,
                Input::Char(c) => match c {
                    '(' | '+' | '-' | '*' | '/' | '%' | '^' | '=' | '!' | '<' | '>' | '&' | '|' | ',' | ';' => {
                        operators += 1;
                        Raw::Operator(c)
                    }
                    ')' => Raw::Operator(c),
                    '[' if square => {
                        operators += 1;
                        Raw::Operator(c)
                    }
                    ']' if square => Raw::Operator(c),
                    c if c.is_whitespace() => Raw::Space,
                    c => {
                        let from = self.words.len();
                        self.words.push(c);
                        // One more than there may be, for the check below to find.
                        let more = input.word(compiler.max_code_len.saturating_sub(code));
                        self.words.push_str(more);
                        code += more.len();
                        // After a comment inside it, a word goes on.
                        if let Some(Raw::Word(word)) = self.raws.last_mut() {
                            word.end = self.words.len();
                            code += 1;
                            if code > compiler.max_code_len {
                                *start = input.at() - self.words.chars().next_back().map_or(0, char::len_utf8);
                                return Err(Error::TooLong(compiler.max_code_len));
                            }
                            if let Some(word) = self.spans.last_mut() {
                                word.end = input.at();
                            }
                            continue;
                        }
                        Raw::Word(from..self.words.len())
                    }
                },
            };
            if operators > compiler.max_operators {
                return Err(Error::TooManyOperators(compiler.max_operators));
            }
            self.raws.push(raw);
            if locate {
                self.spans.push(Span { start: *start, end: input.at() });
            }
            code += 1;
            if code > compiler.max_code_len {
                if let Some(Raw::Word(_)) = self.raws.last() {
                    *start = input.at() - self.words.chars().next_back().map_or(0, char::len_utf8);
                }
                return Err(Error::TooLong(compiler.max_code_len));
            }
        }
    }
}

fn read(compiler: &Compiler<'_>, parts: &[Part<'_>]) -> Result<Read, Error> {
    let size = parts.iter().map(|part| if let Part::Text(text) = part { text.len() } else { 1 }).sum::<usize>();
    let size = size.min(MAX_CODE_LEN);
    let mut read = Read { raws: Vec::with_capacity(size), words: String::with_capacity(size), spans: Vec::new() };
    let (mut input, mut start) = (Reader::new(parts), 0);
    match read.read(compiler, &mut input, &mut start) {
        Ok(()) => Ok(read),
        Err(e) => {
            let end = input.at();
            if let Error::IllegalEscape(c) = e {
                start = end - 1 - c.map_or(0, char::len_utf8);
            }
            Err(compiler.at(Span { start, end }, e))
        }
    }
}

/// The tokens, and where each is if errors are to say it.
pub(crate) fn tokens(compiler: &Compiler<'_>, parts: &[Part<'_>]) -> Result<(Vec<Token>, Vec<Span>), Error> {
    let Read { raws, words, spans } = read(compiler, parts)?;
    let count = raws.len();
    let mut raws = raws.into_iter();
    let mut tokens = Vec::with_capacity(count);
    let mut places = Vec::new();
    while let Some(raw) = raws.next() {
        let first = count - raws.len() - 1;
        // From the first to the last that the token took.
        let place = |raws: &Raws| spans[first].join(spans[count - raws.len() - 1]);
        tokens.push(match raw {
            Raw::Space => continue,
            Raw::Slot(slot) => Token::Slot(slot),
            Raw::String(text) => Token::Value(text.into()),
            Raw::Template(pieces) => Token::Template(pieces),
            Raw::Word(word) => word_token(&words[word], &mut raws, &words),
            Raw::Operator(c) => match operator_token(c, &mut raws, &words) {
                Ok(token) => token,
                Err(e) if spans.is_empty() => return Err(e),
                Err(e) => return Err(spans[first].locate(e)),
            },
        });
        if !spans.is_empty() {
            places.push(place(&raws));
        }
    }
    Ok((tokens, places))
}

type Raws = std::vec::IntoIter<Raw>;

/// Take the next character if it is this one.
fn next_is(raws: &mut Raws, wanted: char) -> bool {
    let found = matches!(raws.as_slice(), [Raw::Operator(c), ..] if *c == wanted);
    if found {
        raws.next();
    }
    found
}

fn operator_token(c: char, raws: &mut Raws, words: &str) -> Result<Token, Error> {
    // `+`, or `+=`.
    let arithmetic = |operator, raws: &mut Raws| match next_is(raws, '=') {
        true => Token::Assign(Some(operator)),
        false if operator == Binary::Sub => Token::Minus,
        false => Token::Binary(operator),
    };
    // `>`, or `>=`.
    let or_equal = |alone, with, raws: &mut Raws| if next_is(raws, '=') { with } else { alone };
    Ok(match c {
        '(' => Token::Open,
        ')' => Token::Close,
        '[' => Token::OpenSquare,
        ']' => Token::CloseSquare,
        ',' => Token::Comma,
        ';' => Token::Semicolon,
        '+' => arithmetic(Binary::Add, raws),
        '-' => arithmetic(Binary::Sub, raws),
        '*' => arithmetic(Binary::Mul, raws),
        '/' => arithmetic(Binary::Div, raws),
        '%' => arithmetic(Binary::Rem, raws),
        '^' => arithmetic(Binary::Pow, raws),
        '=' => or_equal(Token::Assign(None), Token::Binary(Binary::Eq), raws),
        '!' => or_equal(Token::Not, Token::Binary(Binary::Ne), raws),
        '>' => or_equal(Token::Binary(Binary::Gt), Token::Binary(Binary::Ge), raws),
        '<' => or_equal(Token::Binary(Binary::Lt), Token::Binary(Binary::Le), raws),
        _ => {
            if !next_is(raws, c) {
                let second = raws.next().map(|raw| raw.shown(words).into());
                return Err(Error::PartialOperator { first: c, second });
            }
            arithmetic(if c == '&' { Binary::And } else { Binary::Or }, raws)
        }
    })
}

impl Raw {
    /// The text of it, for an error.
    fn shown(&self, words: &str) -> String {
        match self {
            Raw::Space => " ".into(),
            Raw::Operator(c) => c.to_string(),
            Raw::Word(word) => words[word.clone()].into(),
            Raw::Slot(slot) => format!("slot {slot}"),
            Raw::String(text) => format!("{text:?}"),
            Raw::Template(pieces) => {
                let text = |piece: &Piece| match piece {
                    Piece::Text(text) => text.clone(),
                    Piece::Slot(slot) => format!("slot {slot}"),
                };
                format!("{:?}", pieces.iter().map(text).collect::<String>())
            }
        }
    }
}

fn word_token(word: &str, raws: &mut Raws, words: &str) -> Token {
    let int = match word.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16),
        None => word.parse(),
    };
    if let Ok(int) = int {
        return Token::Value(Value::Int(int));
    }
    if let Ok(float) = word.parse() {
        return Token::Value(Value::Float(float));
    }
    if let Ok(boolean) = word.parse() {
        return Token::Value(Value::Boolean(boolean));
    }
    // `1e-3` arrives in three pieces, since `-` is an operator.
    if let [Raw::Operator(sign @ ('+' | '-')), Raw::Word(exponent), ..] = raws.as_slice() {
        // Only a word that is a number up to its `e` can be the start of one.
        let number = word.starts_with(|c: char| c.is_ascii_digit() || c == '.');
        if let Some(Ok(float)) = number.then(|| format!("{word}{sign}{}", &words[exponent.clone()]).parse()) {
            raws.nth(1);
            return Token::Value(Value::Float(float));
        }
    }
    Token::Word(word.into())
}
