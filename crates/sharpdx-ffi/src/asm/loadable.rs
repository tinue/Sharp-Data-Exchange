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

use serde_json::{json, Value};

use crate::message_text;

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

/// A field of the request that is a string, or absent (or null).
fn opt_string(v: Option<Value>, field: &str) -> Result<Option<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(format!("{field}: not a string")),
    }
}

/// `cuasm::request::run` with the loadable files.
pub(super) fn run(request: &str, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> String {
    // A request that is not a JSON object is cuasm's to refuse.
    let Ok(Value::Object(mut req)) = serde_json::from_str::<Value>(request) else {
        return cuasm::request::run(request, read);
    };
    let formats = req.remove("formats");
    let name = req.remove("name");
    // A request for no files at all (diagnostics while typing): cuasm's answer is the whole
    // answer.
    if formats.is_none() && name.is_none() && req.get("files") == Some(&Value::Bool(false)) {
        return cuasm::request::run(request, read);
    }
    let formats: Formats = match opt_string(formats, "formats") {
        Ok(f) => match f.as_deref().map(parse_formats).transpose() {
            Ok(f) => f,
            Err(e) => return bad_request(&e),
        },
        Err(e) => return bad_request(&e),
    };
    let name = match opt_string(name, "name") {
        Ok(n) => n,
        Err(e) => return bad_request(&e),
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
            a["ok"] = json!(false);
            a["exit"] = json!(1);
            a["files"] = json!([]);
            push_diagnostic(&mut a, true, e, &(cuasm::nothing_written(1) + "\n"));
            a.to_string()
        }
    }
}

enum Refusal {
    BadRequest(String),
    Error(String),
}

/// Adds a diagnostic without a place to the answer: its rendered text (then `then`) to
/// `rendered`, the diagnostic to `diagnostics`.
fn push_diagnostic(a: &mut Value, error: bool, message: String, then: &str) {
    let severity = if error { "error" } else { "warning" };
    let d = json!({"severity": severity, "file": null, "line": null, "col": null, "len": null,
                   "message": message, "notes": []});
    let d_rendered = if error {
        cuasm::Diagnostic::error(None, message)
    } else {
        cuasm::Diagnostic::warning(None, message)
    }
    .render(&[]);
    a["rendered"] = json!(format!(
        "{}{d_rendered}{then}",
        a["rendered"].as_str().unwrap_or("")
    ));
    if let Some(ds) = a["diagnostics"].as_array_mut() {
        ds.push(d);
    }
}

/// What the debug info records of an output's loadable file: (extension, format, header length).
type Record = (&'static str, &'static str, Option<usize>);

/// Adds the loadable files to the answer; false when there are none (the answer is cuasm's).
fn add_loadables(
    a: &mut Value,
    formats: Formats,
    name: Option<&str>,
    debug: bool,
) -> Result<bool, Refusal> {
    let machines: Vec<String> = a["program"]["machines"]
        .as_array()
        .map(|m| {
            m.iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let has_machine = !machines.is_empty();
    if formats.is_some_and(|(_, load)| load) && !has_machine {
        return Err(Refusal::BadRequest(
            "-f load: the source has no `.machine`, so there is no loadable file to write".into(),
        ));
    }
    let sized = |o: &Value| o["sized"].as_bool().unwrap_or(false);
    let outputs = a["program"]["outputs"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let loads_any = match formats {
        Some((_, load)) => load,
        None => has_machine && !outputs.iter().all(sized),
    };
    if !loads_any || outputs.is_empty() {
        return Ok(false);
    }
    // The answer is rebuilt from here on: move its parts out rather than copy them.
    let program = std::mem::take(&mut a["program"]);
    let files = match std::mem::take(&mut a["files"]) {
        Value::Array(f) => f,
        _ => Vec::new(),
    };
    // The plain file of each output, with its bytes, from the files cuasm returned.
    let mut plain: Vec<(String, Vec<u8>, &Value)> = Vec::new();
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
        plain.push((path, bytes, f));
    }
    let p = sharpdx::loadable::Program {
        machines: machines.iter().map(String::as_str).collect(),
        cpu: program["cpu"].as_str().unwrap_or(""),
        entry: program["entry"].as_u64().map(|e| e as u32),
        entry_bank: program["entry_bank"].as_i64(),
        outputs: outputs
            .iter()
            .zip(&plain)
            .map(|(o, (_, bytes, _))| sharpdx::loadable::Output {
                start: o["start"].as_u64().unwrap_or(0) as u32,
                number: o["number"].as_i64(),
                bytes,
            })
            .collect(),
    };
    let name = name.unwrap_or_else(|| program["stem"].as_str().unwrap_or(""));

    let mut out = Vec::new();
    let mut records: Vec<Option<Record>> = Vec::new();
    let mut warnings = Vec::new();
    for (i, (o, (path, _, file))) in outputs.iter().zip(&plain).enumerate() {
        let (bin, load) = formats.unwrap_or_else(|| {
            let load = has_machine && !sized(o);
            (!load, load)
        });
        let mut record = None;
        if load {
            let l = p.loadable(i, name).map_err(|e| Refusal::Error(message_text(&e.into())))?;
            warnings.extend(l.name_warning);
            let lpath = sharpdx::loadable::with_extension(path, l.extension);
            if lpath == *path {
                return Err(Refusal::BadRequest(format!(
                    "out: {path} is the loadable file's name; give the plain file another extension"
                )));
            }
            record = Some((l.extension, l.format, l.header_len));
            out.push(json!({"path": lpath, "base64": base64_encode(&l.bytes)}));
        }
        if bin || debug {
            out.push((*file).clone());
        }
        records.push(record);
    }
    // The side files (listing, symbols, debug info) after the outputs, as cuasm orders them.
    for f in files
        .iter()
        .filter(|f| !plain.iter().any(|(p, _, _)| f["path"] == p.as_str()))
    {
        if debug && f["path"].as_str().is_some_and(|p| p.ends_with(".dbg.json")) {
            out.push(with_loadable_records(f, &records)?);
        } else {
            out.push(f.clone());
        }
    }
    a["program"] = program;
    a["files"] = Value::Array(out);
    for w in warnings {
        push_diagnostic(a, false, message_text(&w), "");
    }
    Ok(true)
}

/// The debug info with each output's `loadable` record: the file beside the plain one.
fn with_loadable_records(f: &Value, records: &[Option<Record>]) -> Result<Value, Refusal> {
    let bytes = base64_decode(f["base64"].as_str().unwrap_or("")).map_err(Refusal::BadRequest)?;
    let mut dbg: Value = serde_json::from_slice(&bytes)
        .map_err(|e| Refusal::BadRequest(format!("cuasm's debug info is not JSON: {e}")))?;
    if let Some(outs) = dbg["outputs"].as_array_mut() {
        for (o, r) in outs.iter_mut().zip(records) {
            if let Some((ext, format, header_len)) = r {
                let file = sharpdx::loadable::with_extension(o["file"].as_str().unwrap_or(""), ext);
                o["loadable"] = json!({"file": file, "format": format, "header_len": header_len});
            }
        }
    }
    let text = serde_json::to_string_pretty(&dbg).unwrap_or_default() + "\n";
    let mut f = f.clone();
    f["base64"] = json!(base64_encode(text.as_bytes()));
    Ok(f)
}

/// The answer to a request cuasm never saw or that this layer refuses: the shape of cuasm's
/// own "bad request" answer, exit 2.
pub(super) fn bad_request(msg: &str) -> String {
    json!({"ok": false, "exit": 2, "error": msg, "diagnostics": [],
           "rendered": format!("cuasm: error: {msg}\n"), "sources": [], "files": [], "program": null,
           "symbols": [], "references": [], "includes": []})
    .to_string()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The value of each base64 character; 0xFF for the others.
const B64_VALUE: [u8; 256] = {
    let mut t = [0xFF; 256];
    let mut i = 0;
    while i < 64 {
        t[B64[i] as usize] = i as u8;
        i += 1;
    }
    t
};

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

pub(super) fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes().filter(|&b| b != b'=') {
        let v = B64_VALUE[ch as usize];
        if v == 0xFF {
            return Err("cuasm's answer has a file that is not base64".into());
        }
        acc = (acc << 6) | u32::from(v);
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
        assert!(base64_decode("Zm9v!").is_err());
    }
}
