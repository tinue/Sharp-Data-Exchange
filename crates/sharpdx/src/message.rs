//! What the libraries report: codes with values, never text.
//!
//! The codes, their values and their wording are in one table, `messages/messages.txt`
//! (its head explains the format). [`Code`] and the constructors in [`msg`] are generated
//! from it, so a message without a code, or with a missing value, doesn't compile. The
//! crate `sharpdx-messages` turns a [`Message`] into text.

use std::fmt;
use std::path::PathBuf;

include!(concat!(env!("OUT_DIR"), "/messages_data.rs"));

/// The values of a code: name, kind, and whether it is a list.
type Values = &'static [(&'static str, Kind, bool)];

impl Code {
    /// The permanent name: `file.read`.
    pub fn name(self) -> &'static str {
        TABLE[self as usize].0
    }

    pub fn from_name(name: &str) -> Option<Code> {
        TABLE.iter().position(|e| e.0 == name).map(|i| Code::ALL[i])
    }

    /// The values a message of this code has: name, kind, and whether it is a list.
    pub fn values(self) -> Values {
        TABLE[self as usize].1
    }
}

/// What a value is, and how it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Text shown in quotes.
    Quoted,
    Path,
    Int,
    /// A number in upper-case hex, with at least that many digits.
    Hex(u8),
    /// A decimal number, with that many digits after the point.
    Dec(Option<u8>),
    Message,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Path(PathBuf),
    Int(i64),
    Dec(f64),
    Message(Message),
    List(Vec<Value>),
}

/// A code with its values, and what caused it.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    code: Code,
    values: Vec<(&'static str, Value)>,
    cause: Option<Box<Message>>,
}

impl Message {
    /// Use the constructors in [`msg`]; this one is for a message that comes back from
    /// outside (the C ABI's JSON).
    pub fn new(code: Code, values: Vec<(&'static str, Value)>) -> Message {
        Message { code, values, cause: None }
    }

    pub fn code(&self) -> Code {
        self.code
    }

    pub fn values(&self) -> &[(&'static str, Value)] {
        &self.values
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    pub fn cause(&self) -> Option<&Message> {
        self.cause.as_deref()
    }

    /// This message, caused by `cause` (which goes to the end of the chain).
    pub fn because(mut self, cause: impl Into<Message>) -> Message {
        self.cause = Some(Box::new(match self.cause.take() {
            Some(c) => c.because(cause),
            None => cause.into(),
        }));
        self
    }

    /// Whether this message or one that caused it has `code`.
    pub fn has(&self, code: Code) -> bool {
        self.code == code || self.cause().is_some_and(|c| c.has(code))
    }
}

/// For logs and tests: `file.read (path=A.BAS, reason=…): …`. Not for a user.
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code.name())?;
        for (i, (name, value)) in self.values.iter().enumerate() {
            write!(f, "{}{name}={value}", if i == 0 { " (" } else { ", " })?;
        }
        if !self.values.is_empty() {
            f.write_str(")")?;
        }
        match self.cause() {
            Some(c) => write!(f, ": {c}"),
            None => Ok(()),
        }
    }
}

impl From<String> for Value {
    fn from(t: String) -> Value {
        Value::Text(t)
    }
}

impl From<&str> for Value {
    fn from(t: &str) -> Value {
        Value::Text(t.into())
    }
}

impl From<Message> for Value {
    fn from(m: Message) -> Value {
        Value::Message(m)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(t) => f.write_str(t),
            Value::Path(p) => p.display().fmt(f),
            Value::Int(n) => n.fmt(f),
            Value::Dec(x) => x.fmt(f),
            Value::Message(m) => m.fmt(f),
            Value::List(l) => {
                f.write_str("[")?;
                for (i, v) in l.iter().enumerate() {
                    write!(f, "{}{v}", if i == 0 { "" } else { ", " })?;
                }
                f.write_str("]")
            }
        }
    }
}

/// The error of the libraries: a [`Message`].
#[derive(Clone, Debug, PartialEq)]
pub struct Error(Box<Message>);

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn code(&self) -> Code {
        self.0.code
    }

    pub fn message(&self) -> &Message {
        &self.0
    }

    /// Whether this error or one that caused it has `code`.
    pub fn has(&self, code: Code) -> bool {
        self.0.has(code)
    }
}

impl From<Message> for Error {
    fn from(m: Message) -> Error {
        Error(Box::new(m))
    }
}

impl From<Error> for Message {
    fn from(e: Error) -> Message {
        *e.0
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Error {}

/// Say what was being done when an error came up.
pub trait Context<T> {
    /// `context`, caused by the error.
    fn with_context(self, context: impl FnOnce() -> Message) -> Result<T>;
}

impl<T, E: Into<Message>> Context<T> for std::result::Result<T, E> {
    fn with_context(self, context: impl FnOnce() -> Message) -> Result<T> {
        self.map_err(|e| context().because(e).into())
    }
}

/// `bail!(msg::file_read(path, reason))`: return the message as the error.
#[macro_export]
macro_rules! bail {
    ($message:expr $(,)?) => {
        return ::std::result::Result::Err($crate::message::Error::from($message))
    };
}

/// The numbers a constructor takes.
pub trait Number {
    fn number(self) -> i64;
}

macro_rules! numbers {
    ($($t:ty)*) => {$(
        impl Number for $t {
            fn number(self) -> i64 {
                i64::try_from(self).unwrap_or(i64::MAX)
            }
        }
    )*};
}
numbers!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);

impl<T: Number + Copy> Number for &T {
    fn number(self) -> i64 {
        (*self).number()
    }
}

impl Number for char {
    /// The character's code (`U+00E4`).
    fn number(self) -> i64 {
        i64::from(u32::from(self))
    }
}
