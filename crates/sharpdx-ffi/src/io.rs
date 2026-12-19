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

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::detokenize::LineEnding;
use sharpdx::registry::Device;
use sharpdx_io::convert;
use sharpdx_io::paths::Dest;
use sharpdx_io::plan::Plan;
use sharpdx_io::settings::{Output, TapeRequest};
use sharpdx_io::{Cancelled, Event, Monitor};

/// What a conversion will write, made by `sde_io_plan`. It may move to another thread.
pub struct sde_io_conversion(Plan);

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
/// `event_json` is `{"event": "note" | "warning" | "status" | "result" | "diagnostics",
/// "text": "…"}`, valid during the callback only. More events may be added: ignore those
/// you don't know. It must not unwind (throw). The pointer itself may be NULL: no events.
pub type sde_io_event_fn = Option<unsafe extern "C" fn(ctx: *mut c_void, event_json: *const c_char)>;

struct CMonitor<'a> {
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: Option<&'a sde_io_canceller>,
}

impl Monitor for CMonitor<'_> {
    fn event(&mut self, e: Event) {
        let Some(f) = self.event else { return };
        let (name, text) = match e {
            Event::Note(t) => ("note", t),
            Event::Warning(t) => ("warning", t),
            Event::Status(t) => ("status", t),
            Event::Result(t) => ("result", t),
            Event::Diagnostics(t) => ("diagnostics", t),
            // Transfers and tapes being played: not part of a conversion.
            _ => return,
        };
        let text = c_string(json!({"event": name, "text": text}));
        // SAFETY: the caller's contract (sde_io_event_fn).
        unsafe { f(self.ctx, text.as_ptr()) }
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|c| c.0.load(Ordering::Relaxed))
    }
}

/// The request of `sde_io_plan`; library.md describes the fields.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    input: String,
    #[serde(default)]
    dir: Option<PathBuf>,
    #[serde(default)]
    file: Option<PathBuf>,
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
    settings: Option<String>,
}

fn plan(request: &str, mon: &mut dyn Monitor) -> Result<Plan> {
    let r: Request = serde_json::from_str(request).context("request")?;
    let dest = match (r.dir, r.file) {
        (Some(d), None) => Dest::Dir(d),
        (None, Some(f)) => Dest::File(f),
        _ => bail!("request: give either `dir` or `file`"),
    };
    let device = r
        .device
        .map(|d| decide::computer_from_key(&d).ok_or_else(|| anyhow!("request: unknown device `{d}`")))
        .transpose()?;
    let format = r
        .format
        .map(|f| match f.as_str() {
            "ascii" => Ok(Output::Ascii),
            "binary" => Ok(Output::Binary),
            "wav" => Ok(Output::Wav),
            "img" => Ok(Output::Img),
            "tap" => Ok(Output::Tap),
            _ => Err(anyhow!("request: unknown format `{f}`")),
        })
        .transpose()?;
    let eol = r
        .eol
        .map(|e| match e.as_str() {
            "lf" => Ok(LineEnding::Lf),
            "crlf" => Ok(LineEnding::CrLf),
            "cr" => Ok(LineEnding::Cr),
            _ => Err(anyhow!("request: unknown eol `{e}`")),
        })
        .transpose()?;
    let leader = r
        .leader
        .map(|l| sharpdx_io::wav_cmd::parse_leader(&l).map_err(|e| anyhow!("request: leader {e}")))
        .transpose()?;
    if r.run_address.is_some() && r.start_address.is_none() {
        bail!("request: `run_address` needs `start_address`");
    }
    let config = match &r.settings {
        Some(text) => Config::from_text(text),
        None => Config::load_with(&[])?,
    };
    let request = convert::Request {
        device,
        format,
        eol,
        start_address: r.start_address,
        run_address: r.run_address,
        tape: TapeRequest {
            name: r.name,
            sample_rate: r.sample_rate,
            leader,
        },
        include_dirs: r.include_dirs,
        raw: false,
    };
    convert::plan(&r.input, &dest, &request, &config, mon)
}

/// The answer that describes `p`.
fn describe(p: &Plan) -> Value {
    let key = |d: Option<Device>| d.map(decide::computer_key);
    let writes: Vec<Value> = p
        .writes
        .iter()
        .map(|w| {
            json!({"path": w.path.to_string_lossy(), "what": w.what, "device": key(w.device),
                   "size": w.bytes.len(), "replaces": p.replaces(w)})
        })
        .collect();
    json!({
        "ok": true,
        "kind": p.decision.as_ref().map(|d| d.kind.describe()),
        "device": key(p.decision.as_ref().map(|d| d.device.device)),
        "device_why": p.decision.as_ref().map(|d| d.device.describe()),
        "writes": writes,
        "rename": p.rename.as_ref().map(|(from, to)| {
            json!({"from": from.to_string_lossy(), "to": to.to_string_lossy()})
        }),
        "incomplete": p.error.as_ref().map(|e| format!("{e:#}")),
    })
}

fn failure(e: &anyhow::Error) -> Value {
    json!({"ok": false, "error": format!("{e:#}"), "cancelled": e.is::<Cancelled>()})
}

fn c_string(v: Value) -> CString {
    CString::new(v.to_string()).expect("JSON escapes a NUL")
}

/// The answer of `f`; an error or a panic is an answer too.
fn answer(f: impl FnOnce() -> Result<Value>) -> *mut c_char {
    let v = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => failure(&e),
        Err(_) => failure(&anyhow!("panic in sharpdx")),
    };
    c_string(v).into_raw()
}

/// Plan the conversion of one file, as `sde convert` does it. Nothing is written.
/// `request_json` needs `"input"` and either `"dir"` or `"file"`; library.md, "Converting
/// files", has the other fields and the answer: the files that would be written and
/// whether each replaces one. Only in a library built with the feature `io`.
///
/// On success `*out` is the plan, for `sde_io_run` or `sde_io_plan_free`; otherwise NULL,
/// and the answer has `"ok": false` and `"error"`. `event` and `cancel` may be NULL.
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
        if request_json.is_null() || out.is_null() {
            bail!("request or out: NULL");
        }
        let request = CStr::from_ptr(request_json).to_str().context("request")?;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let p = plan(request, &mut mon)?;
        let v = describe(&p);
        *out = Box::into_raw(Box::new(sde_io_conversion(p)));
        Ok(v)
    })
}

/// Write what `plan` holds. Without `replace`, a file that is there by now is an error and
/// nothing is written. The plan is used up, whatever the answer: don't free it. Only in a
/// library built with the feature `io`.
///
/// Returns JSON as `sde_io_plan` does: `{"ok": true, "text": "…"}` with the line `sde`
/// prints, or `{"ok": false, "error": "…", "cancelled": …}`.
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
            bail!("plan: NULL");
        }
        let p = Box::from_raw(plan).0;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let text = p.run(replace, &mut mon)?;
        Ok(json!({"ok": true, "text": text}))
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

/// Release an answer of `sde_io_plan` or `sde_io_run`. NULL is ignored. Only in a library
/// built with the feature `io`.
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
/// `"cancelled": true`. From any thread. NULL is ignored. Only in a library built with the
/// feature `io`.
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
mod tests {
    use super::*;
    use std::path::Path;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sde_ffi_io_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn take(p: *mut c_char) -> Value {
        let v = serde_json::from_str(unsafe { CStr::from_ptr(p) }.to_str().unwrap()).unwrap();
        unsafe { sde_io_free(p) };
        v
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
        assert_eq!(a["kind"], "BASIC listing");
        assert_eq!(a["device"], "pc1500");
        assert_eq!(a["writes"][0]["path"], json!(out));
        assert_eq!(a["writes"][0]["what"], "tokenized BASIC");
        assert_eq!(a["writes"][0]["replaces"], false);
        assert!(!out.exists());

        // The plan runs on another thread, as a GUI's worker does.
        let plan = plan as usize;
        let ran = std::thread::spawn(move || run_c(plan as *mut _, false, std::ptr::null()))
            .join()
            .unwrap();
        assert_eq!(ran["ok"], true, "{ran}");
        assert!(ran["text"].as_str().unwrap().contains("p.bbas"), "{ran}");
        let written = std::fs::read(&out).unwrap();
        assert_eq!(a["writes"][0]["size"], written.len());

        let (a, plan) = plan_c(&request, &mut events, none);
        assert_eq!(a["writes"][0]["replaces"], true);
        let ran = run_c(plan, false, none);
        assert!(ran["error"].as_str().unwrap().ends_with("already exists"), "{ran}");
        assert_eq!(ran["cancelled"], false);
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
        assert_eq!((&ran["ok"], &ran["cancelled"]), (&json!(false), &json!(true)), "{ran}");
        assert!(!d.join("p.bbas").exists());
        let (a, plan) = plan_c(&request, &mut Vec::new(), cancel);
        assert_eq!(a["cancelled"], true);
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
            (json!({"input": "a"}), "either `dir` or `file`"),
            (json!({"input": "a", "dir": ".", "device": "pc9"}), "unknown device `pc9`"),
            (json!({"input": "a", "dir": ".", "format": "x"}), "unknown format `x`"),
            (json!({"input": "a", "dir": ".", "nonsense": 1}), "nonsense"),
        ] {
            let (a, plan) = plan_c(&request, &mut Vec::new(), std::ptr::null());
            assert!(a["error"].as_str().unwrap().contains(error), "{a}");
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
