//! The wording of the messages of `sharpdx` and `sharpdx-io`, which report only codes.
//! It comes from the same table as the codes, `messages/messages.txt`.

use std::fmt::Write as _;

use sharpdx::message::{Code, Kind, Message, Value};

include!(concat!(env!("OUT_DIR"), "/texts_data.rs"));

/// Who reads the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// The user of `sde`: the text may name its options and commands.
    Sde,
    /// Anyone else (the GUI, the emulators).
    Gui,
}

/// The text of `m`, its causes after a colon.
pub fn text(m: &Message, reader: Reader) -> String {
    let mut out = String::new();
    write(&mut out, m, reader);
    out
}

/// The text of a value on its own.
pub fn value(v: &Value, reader: Reader) -> String {
    let mut out = String::new();
    show(&mut out, v, Kind::Text, reader);
    out
}

fn write(out: &mut String, m: &Message, reader: Reader) {
    fill(out, template(m.code(), reader), m, reader);
    if let Some(cause) = m.cause() {
        out.push_str(": ");
        write(out, cause, reader);
    }
}

fn template(code: Code, reader: Reader) -> &'static str {
    let (text, sde) = TEXTS[code as usize];
    sde.filter(|_| reader == Reader::Sde).unwrap_or(text)
}

/// `template` with its placeholders replaced by the values of `m`; the build has checked
/// that they fit.
fn fill(out: &mut String, template: &str, m: &Message, reader: Reader) {
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let at = &rest[i..];
        if at.starts_with("{{") || at.starts_with("}}") {
            out.push_str(&at[..1]);
            rest = &at[2..];
            continue;
        }
        let end = at.find('}').unwrap_or(at.len() - 1);
        placeholder(out, &at[1..end], m, reader);
        rest = &at[end + 1..];
    }
    out.push_str(rest);
}

fn placeholder(out: &mut String, inner: &str, m: &Message, reader: Reader) {
    let name = inner.split(['|', '~']).next().unwrap_or_default();
    let Some(value) = m.get(name) else { return };
    let mut forms = inner.split('|').skip(1);
    if let (Some(one), Some(many)) = (forms.next(), forms.next()) {
        out.push_str(if *value == Value::Int(1) { one } else { many });
        return;
    }
    let kind = m.code().values().iter().find(|v| v.0 == name).map_or(Kind::Text, |v| v.1);
    match value {
        Value::List(l) => {
            let between = inner.split_once('~').map_or(", ", |(_, s)| s);
            for (i, v) in l.iter().enumerate() {
                if i > 0 {
                    out.push_str(between);
                }
                show(out, v, kind, reader);
            }
        }
        v => show(out, v, kind, reader),
    }
}

fn show(out: &mut String, value: &Value, kind: Kind, reader: Reader) {
    let r = match (value, kind) {
        (Value::Text(t), Kind::Quoted) => write!(out, "{t:?}"),
        (Value::Int(n), Kind::Hex(digits)) => write!(out, "{n:0w$X}", w = usize::from(digits)),
        (Value::Dec(x), Kind::Dec(Some(digits))) => write!(out, "{x:.w$}", w = usize::from(digits)),
        (Value::Message(m), _) => {
            self::write(out, m, reader);
            Ok(())
        }
        (v, _) => write!(out, "{v}"),
    };
    r.expect("writing to a string");
}
