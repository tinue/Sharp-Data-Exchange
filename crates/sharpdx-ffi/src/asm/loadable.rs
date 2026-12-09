//! `cuasm_assemble`'s loadable files. cuasm writes the plain bytes only; the request keeps
//! the two fields that ask for the files a machine loads, and they are answered here with
//! [`sharpdx::loadable`] from the answer's `program`:
//!
//! - `"formats"`: `"bin"`, `"load"` or `"bin,load"`, per output. Without it: the loadable file
//!   with a `.machine` (an output with `size=` stays plain), else the plain file. With
//!   `"debug"` the plain file is always there too (the debug info names it).
//! - `"name"`: the name in the header (default: the source's stem).
//!
//! The files come per output, the loadable file first, then the listing, symbols and debug
//! info, whose `outputs[]` get `"loadable": {"file", "format", "header_len"}`: the answer
//! cuasm gave before 0.9.0. An answer that needs none of this is cuasm's, unchanged.

use serde_json::{json, Map, Value};

/// What the request asks of the outputs: (plain file, loadable file); None for the default.
type Formats = Option<(bool, bool)>;

fn parse_formats(text: &str) -> Result<(bool, bool), String> {
    let (mut bin, mut load) = (false, false);
    for p in text.split(',').map(str::trim) {
        match p {
            "bin" => bin = true,
            "load" => load = true,
            _ => return Err(format!("-f {text}: unknown format `{p}`; known: bin, load")),
        }
    }
    Ok((bin, load))
}

/// `cuasm::request::run` with the loadable files.
pub(super) fn run(request: &str, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> String {
    // A request that is not a JSON object is cuasm's to refuse.
    let Ok(Value::Object(mut req)) = serde_json::from_str::<Value>(request) else {
        return cuasm::request::run(request, read);
    };
    let formats = req.remove("formats");
    let name = req.remove("name");
    if formats.is_none() && name.is_none() && cuasm_loads_nothing(&req) {
        return cuasm::request::run(request, read);
    }
    let formats: Formats = match &formats {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => match parse_formats(s) {
            Ok(f) => Some(f),
            Err(e) => return bad_request(&e),
        },
        Some(_) => return bad_request("formats: not a string"),
    };
    let name = match name {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s),
        Some(_) => return bad_request("name: not a string"),
    };
    let debug = req.get("debug").and_then(Value::as_bool).unwrap_or(false);
    let answer = cuasm::request::run(&Value::Object(req).to_string(), read);
    let Ok(mut a) = serde_json::from_str::<Value>(&answer) else {
        return answer;
    };
    if a["exit"] != 0 || a["program"].is_null() {
        return answer;
    }
    match add_loadables(&mut a, formats, name.as_deref(), debug) {
        Ok(true) => a.to_string(),
        Ok(false) => answer,
        Err(Refusal::BadRequest(e)) => bad_request(&e),
        Err(Refusal::Error(e)) => {
            let d = cuasm::Diagnostic::error(None, e.clone());
            let rendered = format!("{}{}", d.render(&[]), cuasm::nothing_written(1)) + "\n";
            a["ok"] = json!(false);
            a["exit"] = json!(1);
            a["files"] = json!([]);
            a["rendered"] = json!(format!(
                "{}{rendered}",
                a["rendered"].as_str().unwrap_or("")
            ));
            push_diagnostic(&mut a, "error", &e);
            a.to_string()
        }
    }
}

/// Whether the request asks for no files at all (diagnostics while typing): then cuasm's
/// answer is the whole answer.
fn cuasm_loads_nothing(req: &Map<String, Value>) -> bool {
    req.get("files") == Some(&Value::Bool(false))
}

enum Refusal {
    BadRequest(String),
    Error(String),
}

fn push_diagnostic(a: &mut Value, severity: &str, message: &str) {
    if let Some(d) = a["diagnostics"].as_array_mut() {
        d.push(
            json!({"severity": severity, "file": null, "line": null, "col": null, "len": null,
                      "message": message, "notes": []}),
        );
    }
}

/// Adds the loadable files to the answer; false when there are none (the answer is cuasm's).
fn add_loadables(
    a: &mut Value,
    formats: Formats,
    name: Option<&str>,
    debug: bool,
) -> Result<bool, Refusal> {
    let program = a["program"].clone();
    let machine = program["machine"].as_str();
    let cpu = program["cpu"].as_str().unwrap_or("");
    if formats.is_some_and(|(_, load)| load) && machine.is_none() {
        return Err(Refusal::BadRequest(
            "-f load: the source has no `.machine`, so there is no loadable file to write".into(),
        ));
    }
    let files = a["files"].as_array().cloned().unwrap_or_default();
    let outputs = program["outputs"].as_array().cloned().unwrap_or_default();
    // The plain bytes of each output, from the files cuasm returned.
    let mut plain: Vec<(String, Vec<u8>)> = Vec::new();
    for o in &outputs {
        let path = o["path"].as_str().unwrap_or("").to_string();
        let f = files
            .iter()
            .find(|f| f["path"] == path.as_str())
            .ok_or_else(|| {
                Refusal::BadRequest(format!("cuasm's answer has no file {path} for an output"))
            })?;
        let bytes =
            base64_decode(f["base64"].as_str().unwrap_or("")).map_err(Refusal::BadRequest)?;
        plain.push((path, bytes));
    }
    let p = sharpdx::loadable::Program {
        machine: machine.unwrap_or(""),
        cpu,
        entry: program["entry"].as_u64().map(|e| e as u32),
        entry_bank: program["entry_bank"].as_i64(),
        outputs: outputs
            .iter()
            .zip(&plain)
            .map(|(o, (_, bytes))| sharpdx::loadable::Output {
                start: o["start"].as_u64().unwrap_or(0) as u32,
                number: o["number"].as_i64(),
                bytes,
            })
            .collect(),
    };
    let name = name
        .map(str::to_string)
        .unwrap_or_else(|| program["stem"].as_str().unwrap_or("").to_string());

    let mut out = Vec::new();
    let mut records: Vec<Option<Value>> = Vec::new();
    let mut warnings = Vec::new();
    for (i, (o, (path, _))) in outputs.iter().zip(&plain).enumerate() {
        let sized = o["sized"].as_bool().unwrap_or(false);
        let (bin, load) = formats.unwrap_or_else(|| {
            let load = machine.is_some() && !sized;
            (!load, load)
        });
        let mut record = None;
        if load {
            let l = p.loadable(i, &name).map_err(Refusal::Error)?;
            warnings.extend(l.name_warning.clone());
            let lpath = with_extension(path, l.extension);
            if lpath == *path {
                return Err(Refusal::BadRequest(format!(
                    "out: {path} is the loadable file's name; give the plain file another extension"
                )));
            }
            record =
                Some(json!({"format": l.format, "header_len": l.header_len, "ext": l.extension}));
            out.push(json!({"path": lpath, "base64": base64_encode(&l.bytes)}));
        }
        if bin || debug {
            out.push(
                files
                    .iter()
                    .find(|f| f["path"] == path.as_str())
                    .cloned()
                    .unwrap_or(Value::Null),
            );
        }
        records.push(record);
    }
    // The side files (listing, symbols, debug info) after the outputs, as cuasm orders them.
    for f in files
        .iter()
        .filter(|f| !plain.iter().any(|(p, _)| f["path"] == p.as_str()))
    {
        let mut f = f.clone();
        if debug && f["path"].as_str().is_some_and(|p| p.ends_with(".dbg.json")) {
            f = with_loadable_records(&f, &records)?;
        }
        out.push(f);
    }
    if records.iter().all(Option::is_none) {
        return Ok(false);
    }
    a["files"] = Value::Array(out);
    for w in &warnings {
        let d = cuasm::Diagnostic::warning(None, w.clone());
        a["rendered"] = json!(format!(
            "{}{}",
            a["rendered"].as_str().unwrap_or(""),
            d.render(&[])
        ));
        push_diagnostic(a, "warning", w);
    }
    Ok(true)
}

/// The debug info with each output's `loadable` record: the file beside the plain one.
fn with_loadable_records(f: &Value, records: &[Option<Value>]) -> Result<Value, Refusal> {
    let bytes = base64_decode(f["base64"].as_str().unwrap_or("")).map_err(Refusal::BadRequest)?;
    let mut dbg: Value = serde_json::from_slice(&bytes)
        .map_err(|e| Refusal::BadRequest(format!("cuasm's debug info is not JSON: {e}")))?;
    if let Some(outs) = dbg["outputs"].as_array_mut() {
        for (o, r) in outs.iter_mut().zip(records) {
            if let Some(r) = r {
                let file = with_extension(
                    o["file"].as_str().unwrap_or(""),
                    r["ext"].as_str().unwrap_or(""),
                );
                o["loadable"] =
                    json!({"file": file, "format": r["format"], "header_len": r["header_len"]});
            }
        }
    }
    let text = serde_json::to_string_pretty(&dbg).unwrap_or_default() + "\n";
    let mut f = f.clone();
    f["base64"] = json!(base64_encode(text.as_bytes()));
    Ok(f)
}

/// `p` with its extension (after the file name's last dot, unless the name starts with it)
/// replaced by `ext`.
fn with_extension(p: &str, ext: &str) -> String {
    let name_at = p.rfind('/').map_or(0, |i| i + 1);
    let stem = match p[name_at..].rfind('.') {
        Some(i) if i > 0 => &p[..name_at + i],
        _ => p,
    };
    format!("{stem}.{ext}")
}

fn bad_request(msg: &str) -> String {
    json!({"ok": false, "exit": 2, "error": msg, "diagnostics": [],
           "rendered": format!("cuasm: error: {msg}\n"), "sources": [], "files": [], "program": null,
           "symbols": [], "references": [], "includes": []})
    .to_string()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes().filter(|&b| b != b'=') {
        let v = B64
            .iter()
            .position(|&b| b == ch)
            .ok_or("cuasm's answer has a file that is not base64")? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for data in [&b""[..], b"f", b"fo", b"foo", b"foob", b"\x00\xFF\x10\x80"] {
            assert_eq!(base64_decode(&base64_encode(data)).unwrap(), data);
        }
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(with_extension("/w/a-B.bin", "tap"), "/w/a-B.tap");
        assert_eq!(with_extension("x.d/a", "tap"), "x.d/a.tap");
    }
}
