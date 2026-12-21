//! What the libraries report, in the words of `sde`: they report codes, the table of
//! `sharpdx-messages` has the text.

use sharpdx::message::Value;
use sharpdx::Message;
use sharpdx_messages::Reader;

pub fn message(m: &Message) -> String {
    sharpdx_messages::text(m, Reader::Sde)
}

pub fn value(v: &Value) -> String {
    sharpdx_messages::value(v, Reader::Sde)
}

/// `lines`, a line each.
pub fn lines(lines: &[Message]) -> String {
    lines.iter().map(message).collect::<Vec<_>>().join("\n")
}

/// An error and what caused it. `sde`'s own errors are text, those of the libraries codes.
pub fn error(e: &anyhow::Error) -> String {
    let part = |e: &(dyn std::error::Error + 'static)| match e.downcast_ref::<sharpdx::Error>() {
        Some(e) => message(e.message()),
        None => e.to_string(),
    };
    e.chain().map(part).collect::<Vec<_>>().join(": ")
}
