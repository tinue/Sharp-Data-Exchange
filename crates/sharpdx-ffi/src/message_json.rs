//! Messages as JSON, for the GUI: `{"code": "file.read", "values": {"path": "…"}, "cause":
//! {…}}`. `values` and `cause` are left out when there are none.

use serde_json::{json, Map, Value as Json};

use sharpdx::message::{Code, Kind, Message, Value};

pub(crate) fn to_json(m: &Message) -> Json {
    let mut o = Map::new();
    o.insert("code".into(), m.code().name().into());
    if !m.values().is_empty() {
        let values = m.values().iter().map(|(n, v)| (n.to_string(), value_to_json(v))).collect();
        o.insert("values".into(), Json::Object(values));
    }
    if let Some(c) = m.cause() {
        o.insert("cause".into(), to_json(c));
    }
    Json::Object(o)
}

fn value_to_json(v: &Value) -> Json {
    match v {
        Value::Text(t) => json!(t),
        Value::Path(p) => json!(p.to_string_lossy()),
        Value::Int(n) => json!(n),
        Value::Dec(x) => json!(x),
        Value::Message(m) => to_json(m),
        Value::List(l) => l.iter().map(value_to_json).collect(),
    }
}

/// The message `j` holds; `None` for a code this library doesn't know, or no message.
/// Values that are missing or of another kind stay away.
pub(crate) fn from_json(j: &Json) -> Option<Message> {
    let code = Code::from_name(j["code"].as_str()?)?;
    let values = code.values().iter().filter_map(|&(name, kind, list)| {
        let v = &j["values"][name];
        let v = if list {
            Value::List(v.as_array()?.iter().filter_map(|v| value_from_json(v, kind)).collect())
        } else {
            value_from_json(v, kind)?
        };
        Some((name, v))
    });
    let m = Message::new(code, values.collect());
    Some(match from_json(&j["cause"]) {
        Some(c) => m.because(c),
        None => m,
    })
}

fn value_from_json(v: &Json, kind: Kind) -> Option<Value> {
    Some(match kind {
        Kind::Text | Kind::Quoted => Value::Text(v.as_str()?.into()),
        Kind::Path => Value::Path(v.as_str()?.into()),
        Kind::Int | Kind::Hex(_) => Value::Int(v.as_i64()?),
        Kind::Dec(_) => Value::Dec(v.as_f64()?),
        // A code from a newer library: its name.
        Kind::Message => match from_json(v) {
            Some(m) => Value::Message(m),
            None => Value::Text(v["code"].as_str()?.into()),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::msg;

    #[test]
    fn messages_survive_the_way_through_json() {
        let m = msg::file_in("a b.bas").because(msg::tape_issue(msg::tape_data_checksum(), 1.5));
        let j = to_json(&m);
        assert_eq!(j["code"], "file.in");
        assert_eq!(j["values"]["path"], "a b.bas");
        assert_eq!(j["cause"]["values"]["problem"]["code"], "tape.data-checksum");
        assert_eq!(from_json(&j), Some(m));
        assert_eq!(from_json(&json!({"code": "no.such-code"})), None);
        assert_eq!(from_json(&json!(3)), None);
    }
}
