//! Build-time reader of the message table, `messages/messages.txt` at the workspace root:
//! every code the libraries report, its values and its wording. The file itself states the
//! format; any violation fails the build with file:line.
//!
//! Two build scripts use this: `sharpdx`'s writes the codes and their constructors (no
//! text), `sharpdx-messages`' the wording.

// Each of the two uses a part.
#![allow(dead_code)]

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The kinds of values, as the table writes them: (word, `Kind`'s variant, the
/// constructor's parameter, how it becomes a `Value`).
const KINDS: [(&str, &str, &str, &str); 13] = [
    ("text", "Text", "impl ToString", "Value::Text({}.to_string())"),
    ("quoted", "Quoted", "impl ToString", "Value::Text({}.to_string())"),
    ("path", "Path", "impl AsRef<std::path::Path>", "Value::Path({}.as_ref().to_path_buf())"),
    ("int", "Int", "impl Number", "Value::Int({}.number())"),
    ("hex", "Hex(0)", "impl Number", "Value::Int({}.number())"),
    ("hex2", "Hex(2)", "impl Number", "Value::Int({}.number())"),
    ("hex4", "Hex(4)", "impl Number", "Value::Int({}.number())"),
    ("hex6", "Hex(6)", "impl Number", "Value::Int({}.number())"),
    ("dec", "Dec(None)", "impl Into<f64>", "Value::Dec({}.into())"),
    ("dec0", "Dec(Some(0))", "impl Into<f64>", "Value::Dec({}.into())"),
    ("dec1", "Dec(Some(1))", "impl Into<f64>", "Value::Dec({}.into())"),
    ("dec2", "Dec(Some(2))", "impl Into<f64>", "Value::Dec({}.into())"),
    ("message", "Message", "impl Into<Message>", "Value::Message({}.into())"),
];

pub struct Value {
    pub name: String,
    /// Index into [`KINDS`].
    kind: usize,
    pub list: bool,
}

pub struct Entry {
    /// `file.read`.
    pub name: String,
    pub values: Vec<Value>,
    /// The neutral wording.
    pub text: String,
    /// `sde`'s, where it differs.
    pub sde: Option<String>,
}

impl Entry {
    /// `file_read`: the constructor.
    fn function(&self) -> String {
        self.name.replace(['.', '-'], "_")
    }

    /// `FileRead`: the variant of `Code`.
    fn variant(&self) -> String {
        self.name
            .split(['.', '-'])
            .map(|w| w[..1].to_ascii_uppercase() + &w[1..])
            .collect()
    }
}

/// The table, from the build script of any crate of the workspace.
pub fn source_path(crate_dir: &Path) -> PathBuf {
    crate_dir.join("../../messages/messages.txt")
}

pub fn read(path: &Path) -> Vec<Entry> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse(&text).unwrap_or_else(|(line, why)| panic!("{}:{line}: {why}", path.display()))
}

fn parse(text: &str) -> Result<Vec<Entry>, (usize, String)> {
    let mut entries: Vec<Entry> = Vec::new();
    // The line of each entry's head.
    let mut heads = Vec::new();
    let mut seen = HashSet::new();
    let mut used = HashSet::new();
    for (i, line) in text.lines().enumerate() {
        let err = |why: String| (i + 1, why);
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let word = |w: &str| {
                w.starts_with(|c: char| c.is_ascii_lowercase())
                    && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            };
            let two = name.split_once('.').is_some_and(|(a, w)| a.split('-').all(word) && w.split('-').all(word));
            if !two {
                return Err(err(format!("a code is `area.what`, in lower case, not {name:?}")));
            }
            if !seen.insert(name.replace(['.', '-'], "_")) {
                return Err(err(format!("{name} is here twice")));
            }
            all_used(&entries, &heads, &mut used)?;
            entries.push(Entry { name: name.into(), values: Vec::new(), text: String::new(), sde: None });
            heads.push(i + 1);
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .map(|(k, v)| (k.trim(), v.trim()))
            .ok_or_else(|| err("expected `[area.what]` or `key = value`".into()))?;
        let e = entries.last_mut().ok_or_else(|| err("a line before the first code".into()))?;
        match key {
            "values" if e.values.is_empty() && e.text.is_empty() => {
                e.values = parse_values(value).map_err(err)?;
            }
            "text" if e.text.is_empty() => {
                check_text(value, &e.values, &mut used).map_err(err)?;
                e.text = value.into();
            }
            "sde" if !e.text.is_empty() && e.sde.is_none() => {
                check_text(value, &e.values, &mut used).map_err(err)?;
                e.sde = Some(value.into());
            }
            _ => return Err(err(format!("{key:?} is unknown, twice, or out of order (values, text, sde)"))),
        }
    }
    all_used(&entries, &heads, &mut used)?;
    Ok(entries)
}

/// The last entry is complete: it has a text, and each value is in one of its texts.
fn all_used(entries: &[Entry], heads: &[usize], used: &mut HashSet<&str>) -> Result<(), (usize, String)> {
    let (Some(e), Some(&line)) = (entries.last(), heads.last()) else { return Ok(()) };
    if e.text.is_empty() {
        return Err((line, format!("{} has no text", e.name)));
    }
    if let Some(v) = e.values.iter().find(|v| !used.contains(v.name.as_str())) {
        return Err((line, format!("no text uses the value {}", v.name)));
    }
    used.clear();
    Ok(())
}

fn parse_values(list: &str) -> Result<Vec<Value>, String> {
    let mut out: Vec<Value> = Vec::new();
    for v in list.split(',') {
        let (name, kind) = v.trim().split_once(':').ok_or_else(|| format!("{v:?} is not name:kind"))?;
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return Err(format!("{name:?} is no name for a value"));
        }
        let (kind, list) = match kind.strip_prefix("list ") {
            Some(k) => (k, true),
            None => (kind, false),
        };
        let kind = KINDS
            .iter()
            .position(|k| k.0 == kind)
            .ok_or_else(|| format!("unknown kind {kind:?} ({})", KINDS.map(|k| k.0).join(", ")))?;
        if out.iter().any(|v| v.name == name) {
            return Err(format!("the value {name} is here twice"));
        }
        out.push(Value { name: name.into(), kind, list });
    }
    Ok(out)
}

/// Every placeholder names a value; those go into `used`.
fn check_text<'a>(text: &'a str, values: &[Value], used: &mut HashSet<&'a str>) -> Result<(), String> {
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        let at = &rest[i..];
        if at.starts_with("{{") || at.starts_with("}}") {
            rest = &at[2..];
            continue;
        }
        let end = at.find('}').filter(|_| at.starts_with('{')).ok_or("a lone { or } (write {{ or }})")?;
        let inner = &at[1..end];
        let name = inner.split(['|', '~']).next().unwrap_or_default();
        let v = values.iter().find(|v| v.name == name).ok_or_else(|| format!("{{{name}}} is no value"))?;
        if inner.contains('|') && (inner.split('|').count() != 3 || v.list || KINDS[v.kind].0 != "int") {
            return Err(format!("{{{inner}}}: a plural is {{number|one|many}}"));
        }
        if inner.contains('~') && !v.list {
            return Err(format!("{{{inner}}}: {name} is no list"));
        }
        used.insert(name);
        rest = &at[end + 1..];
    }
    Ok(())
}

/// `Code` and the constructors, for `sharpdx::message`.
pub fn write_codes(entries: &[Entry], out: &Path) {
    let mut s = String::from(
        "/// What a library reports: the name of an entry in `messages/messages.txt`.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n#[non_exhaustive]\npub enum Code {\n",
    );
    for e in entries {
        writeln!(s, "    /// `{}`\n    {},", e.name, e.variant()).unwrap();
    }
    s.push_str("}\n\nimpl Code {\n    /// Every code, in the order of the table.\n    pub const ALL: &'static [Code] = &[\n");
    for e in entries {
        writeln!(s, "        Code::{},", e.variant()).unwrap();
    }
    s.push_str("    ];\n}\n\nconst TABLE: &[(&str, Values)] = &[\n");
    for e in entries {
        write!(s, "    ({:?}, &[", e.name).unwrap();
        for v in &e.values {
            write!(s, "({:?}, Kind::{}, {}), ", v.name, KINDS[v.kind].1, v.list).unwrap();
        }
        s.push_str("]),\n");
    }
    s.push_str("];\n\n/// One constructor per code.\n#[allow(clippy::too_many_arguments)]\npub mod msg {\n    use super::{Code, Message, Number, Value};\n");
    for e in entries {
        let params: Vec<String> = e
            .values
            .iter()
            .map(|v| {
                let t = KINDS[v.kind].2;
                if v.list {
                    format!("{}: impl IntoIterator<Item = {t}>", v.name)
                } else {
                    format!("{}: {t}", v.name)
                }
            })
            .collect();
        let values: Vec<String> = e
            .values
            .iter()
            .map(|v| {
                let make = KINDS[v.kind].3;
                let make = if v.list {
                    format!("Value::List({}.into_iter().map(|v| {}).collect())", v.name, make.replace("{}", "v"))
                } else {
                    make.replace("{}", &v.name)
                };
                format!("({:?}, {make})", v.name)
            })
            .collect();
        let doc = e.text.replace('`', "'");
        writeln!(
            s,
            "\n    /// ```text\n    /// {doc}\n    /// ```\n    pub fn {}({}) -> Message {{\n        Message::new(Code::{}, vec![{}])\n    }}",
            e.function(),
            params.join(", "),
            e.variant(),
            values.join(", ")
        )
        .unwrap();
    }
    s.push_str("}\n");
    std::fs::write(out, s).unwrap();
}

/// The wording, for `sharpdx-messages`: `(text, sde's)` in the order of `Code`.
pub fn write_texts(entries: &[Entry], out: &Path) {
    let mut s = String::from("const TEXTS: &[(&str, Option<&str>)] = &[\n");
    for e in entries {
        writeln!(s, "    ({:?}, {:?}),", e.text, e.sde).unwrap();
    }
    s.push_str("];\n");
    std::fs::write(out, s).unwrap();
}
