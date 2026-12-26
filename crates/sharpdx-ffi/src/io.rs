//! Conversions of files through the C ABI: feature `io`, over the crate `sharpdx-io`.
//! [`sde_io_plan`] answers what a conversion would write, [`sde_io_run`] writes it.
//!
//! The header always declares these functions; the library has them only when built with
//! `--features io` (library.md, "Converting files").

// The C names of the types.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use serde_json::{json, Value};

use sharpdx::{bail, msg, Message, Result};
use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::detokenize::LineEnding;
use sharpdx::registry::Device;
use sharpdx_io::anywhere::{self, AnyPlan, Target};
use sharpdx_io::examine::{self, Examined};
use sharpdx_io::disk_cmd::ListedFile;
use sharpdx_io::link::Link;
use sharpdx_io::paths::Dest;
use sharpdx_io::{convert, disk_cmd, location};
use sharpdx_io::settings::{Output, TapeRequest};
use sharpdx_io::{Event, Monitor};

use crate::message_json::{from_json, to_json};
use crate::pocket::Listing;

/// What a conversion will write, made by `sde_io_plan`. It may move to another thread.
pub struct sde_io_conversion(AnyPlan);

/// Stops a call: `sde_io_cancel` may be called from any thread while the call runs.
pub struct sde_io_canceller(AtomicBool);

// A caller plans on one thread and runs on another.
const _: () = {
    const fn movable<T: Send>() {}
    const fn shared<T: Sync>() {}
    movable::<sde_io_conversion>();
    shared::<sde_io_canceller>();
};

/// Called with each event of a running call, on the thread that made the call:
/// `event_json` is `{"event": "note" | "detail" | "warning" | "status" | "result",
/// "message": {…}}` (a message for `sde_message_text`) or `{"event": "diagnostics",
/// "text": "…"}` (the assembler's own text), valid during the callback only; a transfer also
/// reports its progress (library.md, "Put and Get"). More events may be added: ignore those you don't know. It must not unwind (throw). The pointer itself may be NULL: no events.
pub type sde_io_event_fn = Option<unsafe extern "C" fn(ctx: *mut c_void, event_json: *const c_char)>;

pub(crate) struct CMonitor<'a> {
    pub(crate) event: sde_io_event_fn,
    pub(crate) ctx: *mut c_void,
    pub(crate) cancel: Option<&'a sde_io_canceller>,
}

impl CMonitor<'_> {
    pub(crate) fn send(&self, f: unsafe extern "C" fn(*mut c_void, *const c_char), event: Value) {
        let text = c_string(event);
        // SAFETY: the caller's contract (sde_io_event_fn).
        unsafe { f(self.ctx, text.as_ptr()) }
    }
}

impl Monitor for CMonitor<'_> {
    fn event(&mut self, e: Event) {
        let Some(f) = self.event else { return };
        let (name, message) = match &e {
            Event::Note(m) => ("note", m),
            Event::Detail(m) => ("detail", m),
            Event::Warning(m) => ("warning", m),
            Event::Status(m) => ("status", m),
            Event::Result(m) => ("result", m),
            Event::Diagnostics(text) => return self.send(f, json!({"event": "diagnostics", "text": text})),
            Event::Sent { done, total } => return self.send(f, json!({"event": "sent", "done": done, "total": total})),
            Event::Received { done, total } => {
                return self.send(f, json!({"event": "received", "done": done, "total": total}))
            }
            Event::Playing { done, seconds } => {
                return self.send(f, json!({"event": "playing", "done": done, "seconds": seconds}))
            }
            Event::Tape(p) => {
                // JSON has no infinity, the level of silence.
                let level = p.level_dbfs.is_finite().then_some(p.level_dbfs);
                return self.send(f, json!({"event": "tape", "found": p.lock.is_some(), "name": p.name,
                                           "kind": p.kind.map(|k| to_json(&k.term())), "done": p.bytes,
                                           "seconds": p.seconds, "level": level}));
            }
            Event::Level { dbfs } => {
                return self.send(f, json!({"event": "level", "level": dbfs.is_finite().then_some(*dbfs)}))
            }
            // What to do on the pocket computer is in the plan's answer.
            Event::Hints(_) | Event::Played { .. } | Event::TapeEnd => return,
        };
        self.send(f, json!({"event": name, "message": to_json(message)}));
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|c| c.0.load(Ordering::Relaxed))
    }
}

/// The request of `sde_io_plan`; library.md describes the fields.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub(crate) input: String,
    #[serde(default)]
    dir: Option<PathBuf>,
    #[serde(default)]
    file: Option<PathBuf>,
    /// A floppy side, a host drive or a drive of a PC-1600, by its address.
    #[serde(default)]
    pub(crate) drive: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    eol: Option<String>,
    #[serde(default)]
    start_address: Option<u32>,
    #[serde(default)]
    run_address: Option<u32>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    sample_rate: Option<u32>,
    #[serde(default)]
    leader: Option<String>,
    #[serde(default)]
    include_dirs: Vec<String>,
    #[serde(default)]
    pub(crate) settings: Option<String>,
    /// Of `sde_io_plan`: the same bytes under the same name.
    #[serde(default)]
    pub(crate) copy: bool,
    /// Of `sde_io_plan`: what is on the PC-1600's drive that is input or target.
    #[serde(default)]
    listing: Option<Listing>,
    /// Of `sde_io_examine`: without the offers.
    #[serde(default)]
    brief: bool,
}

fn parse(request: &str) -> Result<Request> {
    Ok(serde_json::from_str(request).map_err(msg::request_not_json)?)
}

fn plan(request: &str, mon: &mut dyn Monitor) -> Result<AnyPlan> {
    let mut r = parse(request)?;
    let target = target_of(&mut r)?;
    let copy = r.copy;
    let listing = r.listing.take().map(Listing::known);
    let (input, request, config) = resolve(r)?;
    anywhere::plan(&input, &target, &request, copy, &config, listing.as_ref(), mon)
}

pub(crate) fn target_of(r: &mut Request) -> Result<Target> {
    Ok(match (r.dir.take(), r.file.take(), r.drive.take()) {
        (Some(d), None, None) => Target::Files(Dest::Dir(d)),
        (None, Some(f), None) => Target::Files(Dest::File(f)),
        (None, None, Some(d)) => Target::Drive(d),
        _ => bail!(msg::request_dir_or_file()),
    })
}

/// The request in the terms of `sharpdx_io`: input, options, settings.
pub(crate) fn resolve(r: Request) -> Result<(String, convert::Request, Config)> {
    let device = device_of(r.device)?;
    let format = format_of(r.format)?;
    let eol = eol_of(r.eol)?;
    let tape = tape_of(r.name, r.sample_rate, r.leader)?;
    let config = config_of(r.settings.as_deref())?;
    let request = convert::Request {
        device,
        format,
        eol,
        start_address: r.start_address,
        run_address: r.run_address,
        tape,
        include_dirs: r.include_dirs,
        raw: false,
        propose_name: false,
    };
    Ok((r.input, request, config))
}

// The words of a request.

pub(crate) fn device_of(key: Option<String>) -> Result<Option<Device>> {
    Ok(key.map(|d| decide::computer_from_key(&d).ok_or_else(|| msg::request_unknown_device(&d))).transpose()?)
}

pub(crate) fn link_of(key: Option<String>) -> Result<Option<Link>> {
    Ok(key.map(|l| Link::from_key(&l).ok_or_else(|| msg::request_unknown_link(&l))).transpose()?)
}

pub(crate) fn format_of(key: Option<String>) -> Result<Option<Output>> {
    Ok(key.map(|f| Output::from_key(&f).ok_or_else(|| msg::request_unknown_format(&f))).transpose()?)
}

pub(crate) fn eol_of(key: Option<String>) -> Result<Option<LineEnding>> {
    Ok(key
        .map(|e| match e.as_str() {
            "lf" => Ok(LineEnding::Lf),
            "crlf" => Ok(LineEnding::CrLf),
            "cr" => Ok(LineEnding::Cr),
            _ => Err(msg::request_unknown_eol(&e)),
        })
        .transpose()?)
}

pub(crate) fn tape_of(name: Option<String>, sample_rate: Option<u32>, leader: Option<String>) -> Result<TapeRequest> {
    let leader = leader
        .map(|l| sharpdx_io::wav_cmd::parse_leader(&l).map_err(msg::request_leader))
        .transpose()?;
    Ok(TapeRequest { name, sample_rate, leader })
}

/// The answer that describes `x`.
fn describe_examined(x: &Examined) -> Value {
    let offers: Vec<Value> = x
        .offers
        .iter()
        .map(|o| {
            let writes: Vec<Value> = o
                .writes
                .iter()
                .map(|w| {
                    json!({"name": w.path.to_string_lossy(), "what": to_json(&w.what),
                           "device": w.device.map(decide::computer_key), "size": w.bytes.len()})
                })
                .collect();
            json!({"conversion": o.conversion.key(), "title": to_json(&o.conversion.term()),
                   "about": to_json(&o.conversion.about()), "format": o.format.map(Output::key),
                   "device": o.device.map(decide::computer_key),
                   "addresses": o.addresses.key(), "keeps": o.keeps.key(), "needs_load": o.needs_load,
                   "proposed": o.proposed, "writes": writes})
        })
        .collect();
    json!({
        "ok": true,
        "kind": x.kind.as_ref().map(to_json),
        "devices": x.computers.iter().map(|&d| {
            json!({"key": decide::computer_key(d), "name": decide::computer_name(d),
                   "drive": d.has_disk_drive()})
        }).collect::<Vec<_>>(),
        "device": x.device.map(decide::computer_key),
        "device_why": x.device_why.as_ref().map(to_json),
        "load": x.addresses.map(|a| a.0),
        "run": x.addresses.and_then(|a| a.1),
        "run_is_load": x.run_is_load,
        "bare_bytes": x.bare_bytes,
        "offers": offers,
        "problem": x.problem.as_ref().map(to_json),
    })
}

/// The answer that describes `p`.
fn describe(plan: &AnyPlan) -> Result<Value> {
    let key = |d: Option<Device>| d.map(decide::computer_key);
    let files = match plan {
        AnyPlan::Files(p) => Some(&**p),
        _ => None,
    };
    let space = plan.space()?;
    let on_a_side = space.is_some();
    let writes: Vec<Value> = plan
        .writes()?
        .iter()
        .map(|(w, replaces)| {
            let path = w.path.to_string_lossy();
            // A side's address is no path: the name is what follows its last `:`.
            let name = match path.rsplit_once(':') {
                Some((_, n)) if on_a_side => n.to_string(),
                _ => w.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            };
            json!({"path": path, "name": name, "what": to_json(&w.what), "device": key(w.device),
                   "size": w.bytes.len(), "replaces": replaces})
        })
        .collect();
    let decision = files.and_then(|p| p.decision.as_ref());
    Ok(json!({
        "ok": true,
        "kind": decision.map(|d| to_json(&d.kind.term())),
        "device": key(decision.map(|d| d.device.device)),
        "device_why": decision.map(|d| to_json(&d.device.term())),
        "writes": writes,
        "rename": files.and_then(|p| p.rename.as_ref()).map(|(from, to)| {
            json!({"from": from.to_string_lossy(), "to": to.to_string_lossy()})
        }),
        "incomplete": files.and_then(|p| p.error.as_ref()).map(|e| to_json(e.message())),
        "free": space.map(|s| s.0),
        "takes": space.map(|s| s.1),
    }))
}

/// The request of `sde_io_drive`: one of the actions.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct DriveRequest {
    /// The files on a drive.
    #[serde(default)]
    list: Option<String>,
    /// A file on a drive, or a pattern.
    #[serde(default)]
    delete: Option<String>,
    /// A file on a floppy side, and its new name.
    #[serde(default)]
    rename: Option<String>,
    #[serde(default)]
    to: Option<String>,
    /// A floppy image to make.
    #[serde(default)]
    create: Option<PathBuf>,
    /// The host drives of the settings.
    #[serde(default)]
    host_drives: bool,
    #[serde(default)]
    settings: Option<String>,
}

pub(crate) fn config_of(settings: Option<&str>) -> Result<Config> {
    match settings {
        Some(text) => Ok(Config::from_text(text)),
        None => Config::load_with(&[]),
    }
}

/// The files of a drive, as every answer has them.
pub(crate) fn describe_files(files: &[ListedFile]) -> Vec<Value> {
    files.iter().map(|f| json!({"name": f.name, "size": f.size, "protected": f.protected})).collect()
}

fn drive(request: &str) -> Result<Value> {
    let r: DriveRequest = serde_json::from_str(request).map_err(msg::request_not_json)?;
    let config = config_of(r.settings.as_deref())?;
    let report = match (r.list, r.delete, r.rename, r.create, r.host_drives) {
        (Some(drive), None, None, None, false) => {
            let l = disk_cmd::list(&drive, &config)?;
            let unreadable: Vec<Value> = l
                .unreadable
                .iter()
                .map(|n| json!({"name": n, "to": sharpdx::diskfs::FileName::propose(n).to_string()}))
                .collect();
            return Ok(json!({"ok": true, "files": describe_files(&l.files), "unreadable": unreadable, "free": l.free_bytes,
                             "disk_name": l.disk_name, "formatted": l.formatted}));
        }
        (None, None, None, None, true) => {
            let folders: Vec<Value> = [Device::Pc1600, Device::Pc1403]
                .into_iter()
                .filter_map(location::host_key)
                .filter(|key| config.get(key).is_some())
                // A folder that is gone is none to recognize.
                .filter_map(|key| Some(json!({"setting": key, "folder": location::host_folder(key, &config).ok()?})))
                .collect();
            return Ok(json!({"ok": true, "host_drives": folders}));
        }
        (None, Some(file), None, None, false) => {
            disk_cmd::run_del(&[file], true, false, &mut sharpdx_io::monitor::Silent, None, &config)?
        }
        (None, None, Some(file), None, false) => {
            vec![disk_cmd::rename(&file, &r.to.unwrap_or_default())?]
        }
        (None, None, None, Some(image), false) => vec![disk_cmd::create(&image)?],
        _ => bail!(msg::request_one_action()),
    };
    Ok(json!({"ok": true, "report": report.iter().map(to_json).collect::<Vec<_>>()}))
}

pub(crate) fn failure(e: &Message) -> Value {
    json!({"ok": false, "error": to_json(e)})
}

pub(crate) fn c_string(v: Value) -> CString {
    CString::new(v.to_string()).expect("JSON escapes a NUL")
}

/// The answer of `f`; an error or a panic is an answer too.
pub(crate) fn answer(f: impl FnOnce() -> Result<Value>) -> *mut c_char {
    let v = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => failure(e.message()),
        Err(_) => failure(&msg::library_panic()),
    };
    c_string(v).into_raw()
}

pub(crate) unsafe fn text<'a>(json: *const c_char) -> Result<&'a str> {
    if json.is_null() {
        bail!(msg::request_null());
    }
    Ok(CStr::from_ptr(json).to_str().map_err(|_| msg::request_not_utf8())?)
}

/// Plan the conversion of one file, as `sde convert` does it. Nothing is written.
/// `request_json` needs `"input"` and one of `"dir"`, `"file"` and `"drive"`; library.md, "Converting
/// files", has the other fields and the answer: the files that would be written and
/// whether each replaces one. Only in a library built with the feature `io`.
///
/// On success `*out` is the plan, for `sde_io_run` or `sde_io_plan_free`; otherwise NULL,
/// and the answer has `"ok": false` and `"error"`, a message for `sde_message_text`.
/// `event` and `cancel` may be NULL.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string; `event` follows `sde_io_event_fn`;
/// `cancel` is NULL or alive during the call; `out` is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sde_io_plan(
    request_json: *const c_char,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
    out: *mut *mut sde_io_conversion,
) -> *mut c_char {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    answer(|| {
        if out.is_null() {
            bail!(msg::request_null());
        }
        let request = text(request_json)?;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let p = plan(request, &mut mon)?;
        let v = describe(&p)?;
        *out = Box::into_raw(Box::new(sde_io_conversion(p)));
        Ok(v)
    })
}

/// What a file is, which pocket computers it fits and which conversions work on it; nothing
/// is written. `request_json` is that of `sde_io_plan` without `"dir"` and `"file"`;
/// `"drive"` asks for the conversions onto that drive instead of into a folder; with
/// `"brief": true` the conversions are left out. library.md, "Converting files", has the
/// answer. `event` and `cancel` may be NULL. Only in a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// As for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_examine(
    request_json: *const c_char,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
) -> *mut c_char {
    answer(|| {
        let request = text(request_json)?;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let mut r = parse(request)?;
        let brief = r.brief;
        let drive = r.drive.take();
        let (input, request, config) = resolve(r)?;
        Ok(describe_examined(&examine::examine(&input, drive.as_deref(), &request, &config, brief, &mut mon)?))
    })
}

/// The files on a floppy side or a host drive, and what a file manager does with them.
/// `request_json` has one action: `"list"`, `"delete"`, `"rename"` with `"to"`, `"create"` or
/// `"host-drives"`; library.md, "Converting files", has them and their answers. Nothing is
/// asked: a deleted file is gone. Only in a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn sde_io_drive(request_json: *const c_char) -> *mut c_char {
    answer(|| drive(text(request_json)?))
}

/// Write what `plan` holds. Without `replace`, a file that is there by now is an error and
/// nothing is written. The plan is used up, whatever the answer: don't free it. Only in a
/// library built with the feature `io`.
///
/// Returns JSON as `sde_io_plan` does: `{"ok": true, "report": [{…}]}`, the lines
/// `sde` prints, or `{"ok": false, "error": {…}}`; all of them messages for
/// `sde_message_text`.
///
/// # Safety
/// `plan` is NULL or from `sde_io_plan`, used once; the rest as for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_run(
    plan: *mut sde_io_conversion,
    replace: bool,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
) -> *mut c_char {
    answer(|| {
        if plan.is_null() {
            bail!(msg::request_no_plan());
        }
        let p = Box::from_raw(plan).0;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let report = p.run(replace, &mut mon)?;
        Ok(json!({"ok": true, "report": report.iter().map(to_json).collect::<Vec<_>>()}))
    })
}

/// Release a plan that was not run. NULL is ignored. Only in a library built with the
/// feature `io`.
///
/// # Safety
/// `plan` is NULL or from `sde_io_plan`, not run and released once.
#[no_mangle]
pub unsafe extern "C" fn sde_io_plan_free(plan: *mut sde_io_conversion) {
    if !plan.is_null() {
        drop(Box::from_raw(plan));
    }
}

/// The text of a message: `message_json` is a message (`{"code": …, "values": {…},
/// "cause": {…}}`) from an answer or an event of `sde_io_*`. A code this library doesn't
/// know gives its name, anything else that isn't a message an empty string. Only in a
/// library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `message_json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn sde_message_text(message_json: *const c_char) -> *mut c_char {
    let text = catch_unwind(AssertUnwindSafe(|| {
        let json = serde_json::from_str(crate::opt_str(message_json)?).ok()?;
        Some(match from_json(&json) {
            Some(m) => crate::message_text(&m),
            None => json["code"].as_str()?.to_string(),
        })
    }));
    let text = text.ok().flatten().unwrap_or_default().replace('\0', " ");
    CString::new(text).unwrap_or_default().into_raw()
}

/// Release an answer of `sde_io_plan` or `sde_io_run`, or a text of `sde_message_text`. NULL is
/// ignored. Only in a library built with the feature `io`.
///
/// # Safety
/// `answer` is NULL or such an answer, released once.
#[no_mangle]
pub unsafe extern "C" fn sde_io_free(answer: *mut c_char) {
    if !answer.is_null() {
        drop(CString::from_raw(answer));
    }
}

/// A new canceller, for one call or several: release it with `sde_io_canceller_free`.
/// Only in a library built with the feature `io`.
#[no_mangle]
pub extern "C" fn sde_io_canceller_new() -> *mut sde_io_canceller {
    Box::into_raw(Box::new(sde_io_canceller(AtomicBool::new(false))))
}

/// Stop the calls that were given `cancel`, now and later ones; their answer has
/// the error code `run.cancelled`. From any thread. NULL is ignored. Only in a library
/// built with the feature `io`.
///
/// # Safety
/// `cancel` is NULL or from `sde_io_canceller_new`, not yet released.
#[no_mangle]
pub unsafe extern "C" fn sde_io_cancel(cancel: *const sde_io_canceller) {
    if let Some(c) = cancel.as_ref() {
        c.0.store(true, Ordering::Relaxed);
    }
}

/// Release a canceller once no call uses it. NULL is ignored. Only in a library built with
/// the feature `io`.
///
/// # Safety
/// `cancel` is NULL or from `sde_io_canceller_new`, released once.
#[no_mangle]
pub unsafe extern "C" fn sde_io_canceller_free(cancel: *mut sde_io_canceller) {
    if !cancel.is_null() {
        drop(Box::from_raw(cancel));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::Path;

    pub(crate) fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sde_ffi_io_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn take(p: *mut c_char) -> Value {
        let v = serde_json::from_str(unsafe { CStr::from_ptr(p) }.to_str().unwrap()).unwrap();
        unsafe { sde_io_free(p) };
        v
    }

    fn text(message: &Value) -> String {
        let p = unsafe { sde_message_text(c_string(message.clone()).as_ptr()) };
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        unsafe { sde_io_free(p) };
        s
    }

    #[test]
    fn unknown_messages_have_a_text_too() {
        assert_eq!(text(&json!({"code": "no.such-code", "values": {"a": 1}})), "no.such-code");
        assert_eq!(text(&json!({"code": "file.read", "values": {"path": "A"}})), "cannot read A: ");
        assert_eq!(text(&json!([1])), "");
        let p = unsafe { sde_message_text(std::ptr::null()) };
        assert_eq!(unsafe { CStr::from_ptr(p) }, c"");
        unsafe { sde_io_free(p) };
    }

    unsafe extern "C" fn log(ctx: *mut c_void, event: *const c_char) {
        let v = serde_json::from_str(CStr::from_ptr(event).to_str().unwrap()).unwrap();
        (*ctx.cast::<Vec<Value>>()).push(v);
    }

    fn plan_c(
        request: &Value,
        events: &mut Vec<Value>,
        cancel: *const sde_io_canceller,
    ) -> (Value, *mut sde_io_conversion) {
        let request = c_string(request.clone());
        let mut plan = std::ptr::null_mut();
        let ctx = std::ptr::from_mut(events).cast();
        let a = unsafe { sde_io_plan(request.as_ptr(), Some(log), ctx, cancel, &mut plan) };
        (take(a), plan)
    }

    fn run_c(plan: *mut sde_io_conversion, replace: bool, cancel: *const sde_io_canceller) -> Value {
        take(unsafe { sde_io_run(plan, replace, None, std::ptr::null_mut(), cancel) })
    }

    fn listing(d: &Path) -> Value {
        std::fs::write(d.join("p.bas"), "10 PRINT \"HI\"\n").unwrap();
        json!({"input": d.join("p.bas"), "dir": d, "device": "pc1500", "settings": ""})
    }

    #[test]
    fn plan_then_run() {
        let d = scratch("run");
        let request = listing(&d);
        let out = d.join("p.bbas");
        let mut events = Vec::new();
        let none = std::ptr::null();
        let (a, plan) = plan_c(&request, &mut events, none);
        assert_eq!(a["ok"], true, "{a}");
        assert_eq!(a["kind"]["code"], "kind.listing");
        assert_eq!(a["device"], "pc1500");
        assert_eq!(a["writes"][0]["path"], json!(out));
        assert_eq!(a["writes"][0]["what"], json!({"code": "form.tokenized"}));
        assert_eq!(a["writes"][0]["replaces"], false);
        assert!(!out.exists());

        // The plan runs on another thread, as a GUI's worker does.
        let plan = plan as usize;
        let ran = std::thread::spawn(move || run_c(plan as *mut _, false, std::ptr::null()))
            .join()
            .unwrap();
        assert_eq!(ran["ok"], true, "{ran}");
        assert_eq!(ran["report"][0]["code"], "convert.done", "{ran}");
        let line = text(&ran["report"][0]);
        assert!(line.starts_with("Converted ") && line.contains("p.bbas"), "{line}");
        assert!(events.iter().any(|e| e["event"] == "note" && e["message"]["code"] == "convert.content"));
        let written = std::fs::read(&out).unwrap();
        assert_eq!(a["writes"][0]["size"], written.len());

        let (a, plan) = plan_c(&request, &mut events, none);
        assert_eq!(a["writes"][0]["replaces"], true);
        let ran = run_c(plan, false, none);
        assert_eq!(ran["error"]["code"], "file.exists", "{ran}");
        assert!(text(&ran["error"]).ends_with("p.bbas already exists"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn drives() {
        let d = scratch("drives");
        let drive = |v: Value| take(unsafe { sde_io_drive(c_string(v).as_ptr()) });
        let image = d.join("P.floppy.yaml");
        let side = format!("{}:0:", image.display());
        assert_eq!(drive(json!({"create": image}))["ok"], true);
        assert_eq!(drive(json!({"create": image}))["error"]["code"], "file.exists");
        std::fs::write(d.join("hi.bas"), "10 PRINT 1\n").unwrap();

        let store = json!({"input": d.join("hi.bas"), "drive": side, "settings": ""});
        let x = examine_c(&store);
        assert_eq!(x["offers"][0]["conversion"], "save");
        assert_eq!(x["devices"][0], json!({"key": "pc1500", "name": "PC-1500", "drive": false}));
        let run = |request: &Value| {
            let (a, p) = plan_c(request, &mut Vec::new(), std::ptr::null());
            (a, take(unsafe { sde_io_run(p, false, None, std::ptr::null_mut(), std::ptr::null()) }))
        };
        let (a, r) = run(&store);
        assert_eq!((&a["writes"][0]["name"], &a["writes"][0]["replaces"]), (&json!("HI.BAS"), &json!(false)));
        assert!(a["free"].as_i64() > a["takes"].as_i64() && a["takes"].as_i64() > Some(0), "{a}");
        assert_eq!(r["report"][0]["code"], "drive.stored");
        let (a, r) = run(&store);
        assert_eq!(a["writes"][0]["replaces"], true);
        assert_eq!(r["error"]["code"], "disk.exists", "{r}");

        let renamed = json!({"rename": format!("{side}HI.BAS"), "to": "ho.bas"});
        assert_eq!(drive(renamed)["report"][0]["code"], "drive.renamed");
        let l = drive(json!({"list": side}));
        assert_eq!((&l["files"][0]["name"], &l["formatted"]), (&json!("HO.BAS"), &json!(true)));
        // And off it again.
        let (a, r) = run(&json!({"input": format!("{side}HO.BAS"), "dir": d, "settings": ""}));
        assert_eq!(a["writes"][0]["name"], "HO.bas");
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(drive(json!({"delete": format!("{side}HO.BAS")}))["ok"], true);
        assert_eq!(drive(json!({"list": side}))["files"], json!([]));

        let settings = format!("host.ce140f = {}\n", d.display());
        let h = drive(json!({"host-drives": true, "settings": settings}));
        assert_eq!(h["host_drives"], json!([{"setting": "host.ce140f", "folder": d}]));
        assert_eq!(drive(json!({"list": side, "delete": "x"}))["error"]["code"], "request.one-action");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn examine_c(request: &Value) -> Value {
        let request = c_string(request.clone());
        take(unsafe { sde_io_examine(request.as_ptr(), None, std::ptr::null_mut(), std::ptr::null()) })
    }

    #[test]
    fn an_offer_is_a_request() {
        let d = scratch("examine");
        std::fs::write(d.join("p.bas"), "10 PRINT \"HI\"\n").unwrap();
        std::fs::create_dir(d.join("to")).unwrap();
        let base = json!({"input": d.join("p.bas"), "device": "pc1500", "settings": ""});
        let x = examine_c(&base);
        assert_eq!(x["devices"].as_array().unwrap().len(), sharpdx::decide::COMPUTERS.len(), "{x}");
        assert_eq!(x["devices"][0], json!({"key": "pc1500", "name": "PC-1500", "drive": false}));
        assert_eq!(x["kind"]["code"], "kind.listing");
        assert_eq!(text(&x["offers"][0]["title"]), "Tokenize");
        for o in x["offers"].as_array().unwrap() {
            let mut r = base.clone();
            r["dir"] = json!(d.join("to"));
            if o["conversion"] == "copy" {
                r["copy"] = json!(true);
            } else {
                r["format"] = o["format"].clone();
            }
            let (a, plan) = plan_c(&r, &mut Vec::new(), std::ptr::null());
            assert_eq!(a["ok"], true, "{o} {a}");
            let name = if r["copy"] == true { json!("p.bas") } else { o["writes"][0]["name"].clone() };
            assert_eq!(a["writes"][0]["path"], json!(d.join("to").join(name.as_str().unwrap())));
            unsafe { sde_io_plan_free(plan) };
        }
        let mut brief = base.clone();
        brief["brief"] = json!(true);
        assert_eq!(examine_c(&brief)["offers"], json!([]));
        assert_eq!(examine_c(&json!({"input": d.join("none")}))["error"]["code"], "file.read");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cancelled_calls_write_nothing() {
        let d = scratch("cancel");
        let request = listing(&d);
        let cancel = sde_io_canceller_new();
        let (_, plan) = plan_c(&request, &mut Vec::new(), cancel);
        unsafe { sde_io_cancel(cancel) };
        let ran = run_c(plan, true, cancel);
        assert_eq!(ran, json!({"ok": false, "error": {"code": "run.cancelled"}}));
        assert!(!d.join("p.bbas").exists());
        let (a, plan) = plan_c(&request, &mut Vec::new(), cancel);
        assert_eq!(a["error"]["code"], "run.cancelled");
        assert!(plan.is_null());
        unsafe { sde_io_canceller_free(cancel) };
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_assembler_reports_through_events() {
        let d = scratch("asm");
        std::fs::write(d.join("b.asm"), ".cpu sc61860\n.machine pc1403\n.org 0x8030\nlia Y\n").unwrap();
        let mut events = Vec::new();
        let request = json!({"input": d.join("b.asm"), "dir": d, "settings": ""});
        let (a, plan) = plan_c(&request, &mut events, std::ptr::null());
        assert_eq!(a["ok"], false);
        assert!(plan.is_null());
        assert!(events.iter().any(|e| e["event"] == "diagnostics"
            && e["text"].as_str().unwrap().contains("b.asm")), "{events:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_requests_are_answers() {
        for (request, error) in [
            (json!({"input": "a"}), "one of `dir`, `file` and `drive`"),
            (json!({"input": "a", "dir": ".", "device": "pc9"}), "unknown device `pc9`"),
            (json!({"input": "a", "dir": ".", "format": "x"}), "unknown format `x`"),
            (json!({"input": "a", "dir": ".", "nonsense": 1}), "nonsense"),
        ] {
            let (a, plan) = plan_c(&request, &mut Vec::new(), std::ptr::null());
            assert!(text(&a["error"]).contains(error), "{a}");
            assert!(plan.is_null());
        }
        let mut plan = std::ptr::null_mut();
        let none = std::ptr::null_mut();
        let a = take(unsafe { sde_io_plan(std::ptr::null(), None, none, std::ptr::null(), &mut plan) });
        assert_eq!(a["ok"], false);
        assert_eq!(run_c(std::ptr::null_mut(), true, std::ptr::null())["ok"], false);
        unsafe {
            sde_io_free(none.cast());
            sde_io_plan_free(std::ptr::null_mut());
            sde_io_cancel(std::ptr::null());
            sde_io_canceller_free(std::ptr::null_mut());
        }
    }
}
