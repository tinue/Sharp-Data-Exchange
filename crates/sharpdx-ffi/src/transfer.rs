//! Put and Get through the C ABI: feature `io`, over the crate `sharpdx-io`.
//! [`sde_io_links`] lists what is connected, [`sde_io_transfer_plan`] decides everything about a
//! transfer, [`sde_io_transfer_run`] makes it.

// The C names of the types.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_void};

use serde::Deserialize;
use serde_json::{json, Value};

use sharpdx::config::Config;
use sharpdx::decide::{computer_key, computer_name};
use sharpdx::registry::Device;
use sharpdx::{bail, msg, Result};
use sharpdx_io::carriers::{self, Carrier, Carry};
use sharpdx_io::command::{self, Reach};
use sharpdx_io::get::{self, GetPlan};
use sharpdx_io::hints::{cassette_interface, Steps};
use sharpdx_io::link::{self, EmulatorApp, Inbox, Link, Probe, RealProbe, Route};
use sharpdx_io::load::{self, LoadPlan};
use sharpdx_io::location::PocketDrive;
use sharpdx_io::monitor::Silent;
use sharpdx_io::pairs::Place;
use sharpdx_io::pocket_device::PocketDevice;
use sharpdx_io::put::{self, PutPlan, Same};
use sharpdx_io::send_as::{self, Form, Offer};
use sharpdx_io::settings::Output;
use sharpdx_io::{Event, Monitor};

use crate::io::{
    answer, config_of, device_of, eol_of, format_of, sde_io_canceller, sde_io_event_fn, tape_of, CMonitor, text,
};
use crate::message_json::to_json;
use crate::places::{place_of, style_of};

/// A transfer that is decided but not started, made by `sde_io_transfer_plan`. It may move to
/// another thread.
pub struct sde_io_transfer(Plan);

enum Plan {
    Put(Box<PutPlan>),
    Get(Box<GetPlan>),
    Load(Box<LoadPlan>),
}

// A caller plans on one thread and runs on another.
const _: () = {
    const fn movable<T: Send>() {}
    movable::<sde_io_transfer>();
};

/// What is connected, in place of the computer's own devices: for tests.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pretend {
    #[serde(default)]
    ports: Vec<String>,
    #[serde(default)]
    outputs: Vec<String>,
    #[serde(default)]
    inputs: Vec<String>,
    #[serde(default)]
    interfaces: Vec<String>,
    /// Calc-U-1600 runs, and a file for it goes into this folder.
    #[serde(default)]
    emulator: Option<std::path::PathBuf>,
}

impl Probe for Pretend {
    fn emulator_app(&self) -> EmulatorApp {
        match &self.emulator {
            Some(folder) => EmulatorApp::Running(Inbox::Folder(folder.clone())),
            None => EmulatorApp::NotRunning,
        }
    }

    fn interfaces(&self) -> Vec<String> {
        self.interfaces.clone()
    }

    fn serial_ports(&self) -> Vec<String> {
        self.ports.clone()
    }

    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn audio_devices(&self, inputs: bool) -> Result<Vec<(String, bool)>> {
        let names = if inputs { &self.inputs } else { &self.outputs };
        Ok(names.iter().enumerate().map(|(i, n)| (n.clone(), i == 0)).collect())
    }
}

pub(crate) fn probe(connected: Option<Pretend>) -> Box<dyn Probe> {
    match connected {
        Some(p) => Box::new(p),
        None => Box::new(RealProbe::default()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinksRequest {
    #[serde(default)]
    settings: Option<String>,
    #[serde(default)]
    connected: Option<Pretend>,
}

/// The request of `sde_io_transfer_plan`; library.md describes the fields.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// The file to send.
    #[serde(default)]
    put: Option<String>,
    /// The file or folder to receive into.
    #[serde(default)]
    get: Option<String>,
    /// `"pocket"` or `"emulator"`.
    #[serde(default)]
    place: Option<String>,
    #[serde(default)]
    device: Option<String>,
    /// `"direct"` too, into the emulator.
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    eol: Option<String>,
    #[serde(default)]
    start_address: Option<u32>,
    /// Without a header.
    #[serde(default)]
    raw: bool,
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
    /// With RTS/CTS or without.
    #[serde(default)]
    flow_control: Option<bool>,
    #[serde(default)]
    dry_run: bool,
    /// Whose quoting the command has.
    #[serde(default)]
    shell: Option<String>,
    #[serde(default)]
    settings: Option<String>,
    #[serde(default)]
    connected: Option<Pretend>,
}

/// What could reach a pocket computer right now: for each computer its serial port and its
/// emulator socket, and all serial ports and audio devices. `request_json` may be `{}`;
/// library.md, "Put and Get", has the answer. Quick, but it asks the system: not on the thread
/// of a user interface. Only in a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn sde_io_links(request_json: *const c_char) -> *mut c_char {
    answer(|| {
        let r: LinksRequest = serde_json::from_str(text(request_json)?).map_err(msg::request_not_json)?;
        let config = config_of(r.settings.as_deref())?;
        Ok(describe_links(&link::connected(&config, &*probe(r.connected)), &config))
    })
}

/// Decide everything about sending one file or receiving one, as `sde put` and `sde get` do it:
/// the computer, the link, the port, and what to do on the pocket computer. Nothing is sent and
/// no port is opened. `request_json` needs `"put"` (the file) or `"get"` (the file or folder to
/// write to); library.md, "Put and Get", has the other fields and the answer.
///
/// On success `*out` is the plan, for `sde_io_transfer_run` or `sde_io_transfer_free`; otherwise
/// NULL, and the answer has `"ok": false` and `"error"`, a message for `sde_message_text`.
/// `event` and `cancel` may be NULL. Only in a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// As for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_transfer_plan(
    request_json: *const c_char,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
    out: *mut *mut sde_io_transfer,
) -> *mut c_char {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    answer(|| {
        if out.is_null() {
            bail!(msg::request_null());
        }
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let (p, command) = plan(text(request_json)?, &mut mon)?;
        let mut v = describe(&p);
        v["command"] = json!(command);
        *out = Box::into_raw(Box::new(sde_io_transfer(p)));
        Ok(v)
    })
}

/// Make the transfer, and wait for its end: a Get waits until the pocket computer sends.
/// Stop it with `cancel`. A Get that fails or is stopped writes nothing. The plan is used up,
/// whatever the answer: don't free it. Only in a library built with the feature `io`.
///
/// Returns JSON as `sde_io_run` does: `{"ok": true, "report": [{…}]}` or `{"ok": false,
/// "error": {…}}`.
///
/// # Safety
/// `transfer` is NULL or from `sde_io_transfer_plan`, used once; the rest as for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_transfer_run(
    transfer: *mut sde_io_transfer,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
) -> *mut c_char {
    answer(|| {
        if transfer.is_null() {
            bail!(msg::request_no_plan());
        }
        let plan = Box::from_raw(transfer).0;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        let report = match plan {
            Plan::Get(p) => p.run(&mut mon)?,
            Plan::Load(p) => vec![p.run(&mut mon)?],
            Plan::Put(p) => {
                // `sde` prints its outcome as an event; here it is the report.
                let mut mon = Reporting { mon, report: Vec::new() };
                p.run(&mut mon)?;
                mon.report
            }
        };
        Ok(json!({"ok": true, "report": report.iter().map(to_json).collect::<Vec<_>>()}))
    })
}

/// Release a transfer that was not run. NULL is ignored. Only in a library built with the
/// feature `io`.
///
/// # Safety
/// `transfer` is NULL or from `sde_io_transfer_plan`, not run and released once.
#[no_mangle]
pub unsafe extern "C" fn sde_io_transfer_free(transfer: *mut sde_io_transfer) {
    if !transfer.is_null() {
        drop(Box::from_raw(transfer));
    }
}

/// Keeps the results for the answer.
pub(crate) struct Reporting<'a> {
    pub(crate) mon: CMonitor<'a>,
    pub(crate) report: Vec<sharpdx::Message>,
}

impl Monitor for Reporting<'_> {
    fn event(&mut self, e: Event) {
        match e {
            Event::Result(m) => self.report.push(m),
            e => self.mon.event(e),
        }
    }

    fn cancelled(&self) -> bool {
        self.mon.cancelled()
    }
}

/// The plan, and the command of `sde` that does the same.
fn plan(request: &str, mon: &mut dyn Monitor) -> Result<(Plan, Option<String>)> {
    let r: Request = serde_json::from_str(request).map_err(msg::request_not_json)?;
    let config = config_of(r.settings.as_deref())?;
    let probe = probe(r.connected);
    let device = device_of(r.device)?;
    let place = place_of(r.place)?;
    let style = style_of(r.shell)?;
    let direct = r.link.as_deref() == Some(Carry::Direct.key());
    let link = r.link.filter(|_| !direct);
    let link = link.map(|l| Link::from_key(&l).ok_or_else(|| msg::request_unknown_link(&l))).transpose()?;
    let format = format_of(r.format)?;
    let tape = tape_of(r.name, r.sample_rate, r.leader)?;
    let no_flow_control = r.flow_control.map(|on| !on);
    let port = r.port.clone();
    let flow_control = |d| r.flow_control.map(|on| (on, command::flow_control_set(d, &config)));
    let done = match (r.put, r.get) {
        (Some(input), None) => {
            let request = put::Request {
                input,
                device,
                link,
                port: r.port,
                // Over the audio output there is only the tape.
                format: format.filter(|f| *f != Output::Wav || link != Some(Link::Audio)),
                tape,
                start_address: r.start_address,
                run_address: r.run_address,
                include_dirs: r.include_dirs,
                raw: r.raw,
                dry_run: r.dry_run,
                no_flow_control,
                hints: Some(true),
                place,
            };
            if direct || (place == Some(Place::Emulator) && link.is_none()) {
                let p = load::plan(request.clone(), &config, &*probe, &mut Silent)?;
                if direct || carriers::usual(&p.carriers) == Some(Carry::Direct) {
                    return Ok((Plan::Load(Box::new(p)), None));
                }
            }
            let asked = request.clone();
            let p = put::plan(request, &config, &*probe, mon)?;
            let format = if p.same.tape { Some(Output::Wav) } else { asked.format };
            let reach = reach(&p.same, port.as_deref(), flow_control(p.decision.device.device));
            let command = command::put(&asked.input, &reach, format, asked.raw, (asked.start_address, asked.run_address), &style);
            (Plan::Put(Box::new(p)), Some(command))
        }
        (None, Some(output)) => {
            let request = get::Request {
                device,
                link,
                port: r.port,
                format,
                tape,
                eol: eol_of(r.eol)?,
                skip_header: false,
                raw: r.raw,
                dry_run: r.dry_run,
                no_flow_control,
                hints: Some(true),
                output: Some(output.clone()),
                place,
            };
            let p = get::plan(request, &config, &*probe, mon)?;
            let reach = reach(&p.same, port.as_deref(), flow_control(p.device));
            let command = command::get(&output, &reach, format, r.raw, &style);
            (Plan::Get(Box::new(p)), Some(command))
        }
        _ => bail!(msg::request_put_or_get()),
    };
    Ok(done)
}

fn reach<'a>(same: &Same, port: Option<&'a str>, flow_control: Option<(bool, bool)>) -> Reach<'a> {
    Reach { device: same.device, emulator: same.emulator, port, setting: same.setting.clone(), flow_control }
}

fn describe_load(p: &LoadPlan) -> Value {
    let d = p.decision.device.device;
    let file = p.file();
    json!({
        "ok": true,
        "device": computer_key(d),
        "device_why": to_json(&p.decision.device.term()),
        "link": Carry::Direct.key(),
        "kind": to_json(&p.decision.kind.term()),
        "form": p.form.key(),
        "forms": p.forms.iter().map(describe_form).collect::<Vec<_>>(),
        "carriers": describe_carriers(&p.carriers),
        "load": p.addresses.map(|a| a.0),
        "run": p.addresses.and_then(|a| a.1),
        "size": file.as_ref().ok().map(|f| f.1),
        "steps": describe_steps(&p.steps),
        "next": p.next.as_ref().map(to_json),
        "start": p.start,
        "unreachable": p.problem.as_ref().map(|e| to_json(e.message())),
        "problem": file.err().map(|e| to_json(e.message())),
    })
}

fn describe_carriers(all: &[Carrier]) -> Vec<Value> {
    all.iter().map(|c| json!({"link": c.by.key(), "usual": c.usual, "refused": c.refused.as_ref().map(to_json)})).collect()
}

fn describe(plan: &Plan) -> Value {
    let (device, why, route, steps, unreachable, same, carriers) = match plan {
        Plan::Put(p) => {
            let d = &p.decision.device;
            (d.device, d.term(), &p.route, &p.steps, &p.unreachable, &p.same, &p.carriers)
        }
        Plan::Get(p) => (p.device, p.how.clone(), &p.route, &p.steps, &p.unreachable, &p.same, &p.carriers),
        Plan::Load(p) => return describe_load(p),
    };
    let mut v = json!({
        "ok": true,
        "device": computer_key(device),
        "device_why": to_json(&why),
        "steps": steps.as_ref().map(describe_steps).unwrap_or_default(),
        "unreachable": unreachable.as_ref().map(|e| to_json(e.message())),
        "setting": same.setting,
        "carriers": describe_carriers(carriers),
    });
    let o = v.as_object_mut().expect("an object");
    o.extend(describe_route(route));
    match plan {
        Plan::Put(p) => {
            o.insert("kind".into(), to_json(&p.decision.kind.term()));
            o.insert("start".into(), json!(p.start));
            o.insert("next".into(), json!(p.next.as_ref().map(to_json)));
            o.insert("form".into(), json!(p.form.key()));
            o.insert("forms".into(), p.forms.iter().map(describe_form).collect());
            o.insert("load".into(), json!(p.addresses.map(|a| a.0)));
            o.insert("run".into(), json!(p.addresses.and_then(|a| a.1)));
        }
        Plan::Get(p) => {
            o.insert("format".into(), json!(p.format.key()));
            let forms = send_as::written();
            o.insert("forms".into(), forms.iter().map(|w| {
                json!({"format": w.format.key(), "title": to_json(&w.title), "about": to_json(&w.about)})
            }).collect());
        }
        Plan::Load(_) => unreachable!("described above"),
    }
    v
}

fn describe_form(f: &Offer) -> Value {
    json!({"form": f.form.key(), "title": to_json(&f.form.term()), "about": to_json(&f.form.about()),
           "format": f.form.format().map(|o| o.key()), "raw": f.form == Form::Raw,
           "addresses": f.addresses.key(), "needs_load": f.needs_load, "refused": f.refused.as_ref().map(to_json)})
}

pub(crate) fn describe_steps(s: &Steps) -> Vec<Value> {
    s.steps.iter().map(|s| json!({"action": s.action.key(), "text": s.text, "typed": s.typed})).collect()
}

fn describe_route(route: &Route) -> serde_json::Map<String, Value> {
    let name = match route {
        Route::Audio { name, .. } => name.as_deref(),
        _ => route.address().map(link::port_basename),
    };
    let how = match route {
        Route::Serial { how, .. } => Some(to_json(how)),
        _ => None,
    };
    let v = json!({"link": route.link().key(), "port": route.address(), "port_name": name, "port_why": how});
    match v {
        Value::Object(o) => o,
        _ => unreachable!("an object"),
    }
}

fn describe_links(c: &link::Connected, config: &Config) -> Value {
    let computers: Vec<Value> = c
        .computers
        .iter()
        .map(|r| {
            let d = r.device;
            let (port, problem) = match &r.serial {
                Ok(p) => (p.as_ref(), None),
                Err(e) => (None, Some(to_json(e.message()))),
            };
            let to = carriers::to_pocket(d, |_| None, config, !c.interfaces.is_empty());
            let from = carriers::from_pocket(d, config);
            let has = |l| d.links().available.contains(&l);
            let target = if d == Device::Pc1600 { PocketDevice::Pc1600 } else { PocketDevice::Pc1500 };
            json!({
                "key": computer_key(d),
                "name": computer_name(d),
                "links": d.links().available.iter().map(|l| l.key()).collect::<Vec<_>>(),
                // Its own drives, which the sde manager reaches.
                "drives": PocketDrive::of(d).iter().map(|p| p.to_string()).collect::<Vec<_>>(),
                "usual": link::links_for(d, config).iter().find(|l| **l != Link::Interface || !c.interfaces.is_empty()).map(|l| l.key()),
                "port": port.map(|p| &p.port),
                "port_name": port.map(|p| link::port_basename(&p.port)),
                "port_why": port.map(|p| to_json(&p.how)),
                "port_problem": problem,
                "baud": has(Link::Serial).then(|| target.baud_rate()),
                "flow_control": r.flow_control,
                "socket": r.socket.as_ref().map(|s| &s.0),
                "emulator": r.socket.as_ref().is_some_and(|s| s.1),
                "cassette": has(Link::Audio).then(|| cassette_interface(d)),
                "emulated": d.is_emulated(),
                "send": describe_carriers(&to),
                "receive": describe_carriers(&from),
                "send_floppy": describe_carriers(&carriers::beside_floppy(to, true)),
                "receive_floppy": describe_carriers(&carriers::beside_floppy(from, false)),
                "audio_output": r.output,
                "audio_input": r.input,
            })
        })
        .collect();
    let ports: Vec<Value> = c
        .ports
        .iter()
        .map(|(p, d)| {
            let names: Vec<&str> = d.iter().copied().map(computer_name).collect();
            json!({"port": p, "name": link::port_basename(p), "computers": names})
        })
        .collect();
    let devices = |d: &Result<Vec<(String, bool)>>| -> Vec<Value> {
        let list = d.as_deref().unwrap_or_default();
        list.iter().map(|(name, default)| json!({"name": name, "default": default})).collect()
    };
    let interfaces: Vec<Value> =
        c.interfaces.iter().map(|p| json!({"port": p, "name": link::port_basename(p)})).collect();
    let direct = match c.emulator_app {
        EmulatorApp::Unsupported => Some(msg::carrier_not_from_here()),
        EmulatorApp::NotRunning => Some(msg::pair_emulator_not_running()),
        EmulatorApp::Running(_) => None,
    };
    let load = carriers::to_any_emulator(&c.emulator_app, &c.emulator, config);
    let save = c.emulator.models.first().map(|d| carriers::from_emulator(*d, &c.emulator, config)).unwrap_or_default();
    let models: Vec<&str> = c.emulator.models.iter().map(|d| computer_key(*d)).collect();
    json!({"ok": true, "computers": computers, "ports": ports, "outputs": devices(&c.outputs),
           "emulator": {"running": c.emulator.running, "models": models, "direct": direct.as_ref().map(to_json),
                        "send": describe_carriers(&load), "receive": describe_carriers(&save),
                        "send_floppy": describe_carriers(&carriers::beside_floppy(load, true)),
                        "receive_floppy": describe_carriers(&carriers::beside_floppy(save, false))},
           "inputs": devices(&c.inputs), "interfaces": interfaces,
           "output": config.get("audio.output"), "input": config.get("audio.input"),
           "output_name": c.output, "input_name": c.input})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;
    use crate::io::{c_string, tests::{scratch, take}};

    fn plan_of(request: Value) -> (Value, *mut sde_io_transfer) {
        let mut out = std::ptr::null_mut();
        let r = c_string(request);
        let v = take(unsafe { sde_io_transfer_plan(r.as_ptr(), None, std::ptr::null_mut(), std::ptr::null(), &mut out) });
        assert_eq!(v["ok"] == true, !out.is_null());
        (v, out)
    }

    unsafe extern "C" fn keep(ctx: *mut c_void, event: *const c_char) {
        let log = &mut *(ctx as *mut Vec<Value>);
        log.push(serde_json::from_str(CStr::from_ptr(event).to_str().unwrap()).unwrap());
    }

    fn run(t: *mut sde_io_transfer, cancel: *const sde_io_canceller) -> (Value, Vec<Value>) {
        let mut log: Vec<Value> = Vec::new();
        let v = take(unsafe { sde_io_transfer_run(t, Some(keep), &mut log as *mut _ as *mut c_void, cancel) });
        (v, log)
    }

    #[test]
    fn what_is_connected() {
        let r = json!({"settings": "pc1600.port = cu.usbserial-A\naudio.output = Line\nemulator.dir = /none",
                       "connected": {"ports": ["/dev/cu.usbserial-A", "/dev/cu.usbserial-B"], "outputs": ["Speakers", "Line"]}});
        let v = take(unsafe { sde_io_links(c_string(r).as_ptr()) });
        let of = |key: &str| v["computers"].as_array().unwrap().iter().find(|c| c["key"] == key).unwrap().clone();
        let c = of("pc1600");
        assert_eq!((&c["port_name"], &c["baud"], &c["flow_control"]), (&json!("cu.usbserial-A"), &json!(9600), &json!(true)));
        assert_eq!((&c["socket"], &c["emulator"]), (&json!("/none/calcu1600-rs232c.serial"), &json!(false)));
        assert_eq!((&c["drives"], &of("pc1500")["drives"]), (&json!(["S1:", "S2:", "X:", "Y:"]), &json!([])));
        assert_eq!(of("pc1500")["port_name"], "cu.usbserial-B", "the only one left");
        let c = of("pc1403");
        assert_eq!((&c["links"], &c["baud"], &c["cassette"]), (&json!(["interface", "audio"]), &json!(null), &json!("CE-126P")));
        assert_eq!((&c["usual"], &v["interfaces"]), (&json!("audio"), &json!([])));
        assert_eq!(v["ports"][0]["computers"], json!(["PC-1600"]));
        assert_eq!((&c["audio_output"], &c["audio_input"]), (&json!("Line"), &json!(null)));
        assert_eq!((&v["output_name"], &v["input_name"]), (&json!("Line"), &json!(null)));
        assert_eq!((&v["output"], &v["outputs"][0]), (&json!("Line"), &json!({"name": "Speakers", "default": true})));
    }

    #[test]
    fn a_put_and_a_get_over_the_interface() {
        let d = scratch("interface");
        let f = d.join("sum.bas");
        std::fs::write(&f, "10 PRINT 1\n").unwrap();
        let connected = json!({"interfaces": ["/dev/cu.usbmodem1"], "outputs": ["Speakers"]});
        let (v, t) = plan_of(json!({"put": f, "device": "pc1403", "dry_run": true, "settings": "", "connected": connected}));
        assert_eq!((&v["link"], &v["port_name"], &v["setting"]), (&json!("interface"), &json!("cu.usbmodem1"), &json!(null)), "{v}");
        let steps = v["steps"].as_array().unwrap();
        assert_eq!(steps.iter().map(|s| s["action"].clone()).collect::<Vec<_>>(), ["connect", "type"]);
        assert_eq!(steps[1]["typed"], json!([r#"LOAD "X:SUM""#]));
        let (ran, _) = run(t, std::ptr::null());
        assert_eq!(ran["ok"], true, "{ran}");
        let (v, t) = plan_of(json!({"get": d, "device": "pc1403", "settings": "", "connected": connected}));
        assert_eq!(v["link"], "interface", "{v}");
        assert!(v["steps"][1]["typed"][0].as_str().unwrap().starts_with("SAVE \"X:"));
        unsafe { sde_io_transfer_free(t) };
        // Without it, a tape.
        let (v, t) = plan_of(json!({"get": d, "device": "pc1403", "settings": "", "connected": {"inputs": ["Line"]}}));
        assert_eq!((&v["link"], &v["setting"]), (&json!("audio"), &json!(null)), "{v}");
        unsafe { sde_io_transfer_free(t) };
    }

    #[test]
    fn a_put_is_planned_and_tried() {
        let d = scratch("put");
        let f = d.join("p.bas");
        std::fs::write(&f, "10 CLS\n20 LLINE 0,1\n").unwrap();
        let r = json!({"put": f, "dry_run": true, "settings": "", "connected": {"ports": ["/dev/cu.usbserial-A"]}});
        let (v, t) = plan_of(r.clone());
        assert_eq!((&v["device"], &v["link"], &v["port_name"]), (&json!("pc1600"), &json!("serial"), &json!("cu.usbserial-A")), "{v}");
        let actions: Vec<_> = v["steps"].as_array().unwrap().iter().map(|s| s["action"].clone()).collect();
        assert_eq!(actions, ["connect", "set-up", "type"]);
        assert_eq!(v["steps"][2]["typed"], json!(["LOAD \"COM1:\""]));
        assert_eq!((&v["unreachable"], &v["setting"]), (&json!(null), &json!(null)));
        let forms: Vec<_> = v["forms"].as_array().unwrap().iter().map(|f| (f["form"].clone(), f["format"].clone())).collect();
        assert_eq!(forms, [(json!("tokenized"), json!("binary")), (json!("text"), json!("ascii"))]);
        assert_eq!((&v["form"], &v["forms"][1]["refused"], &v["load"]), (&json!("tokenized"), &json!(null), &json!(null)));
        let (v, _) = run(t, std::ptr::null());
        assert_eq!(v["report"][0]["code"], "put.would-send", "{v}");
        assert!(v["report"][0]["values"]["bytes"].as_u64().unwrap() > 16);

        // Without the cable only a dry run gets this far.
        let mut r = r;
        r["connected"] = json!({});
        r["link"] = json!("serial");
        let (v, t) = plan_of(r.clone());
        assert_eq!((&v["unreachable"]["code"], &v["port"]), (&json!("link.unreachable"), &json!(null)));
        unsafe { sde_io_transfer_free(t) };
        r["dry_run"] = json!(false);
        assert_eq!(plan_of(r).0["error"]["code"], "link.unreachable");
    }

    #[test]
    fn a_place_decides_the_link_and_the_command() {
        let d = scratch("place");
        let f = d.join("p.bas");
        std::fs::write(&f, "10 PRINT 1\n").unwrap();
        let inbox = d.join("inbox");
        std::fs::create_dir(&inbox).unwrap();
        // The PC-1600 of the emulator is there; a file stands for its socket.
        std::fs::write(d.join("calcu1600-rs232c.serial"), "").unwrap();
        let settings = format!("emulator.dir = {}\npc1600.link = emulator, serial\n", d.display());
        let ask = |more: Value| {
            let mut r = json!({"put": f, "dry_run": true, "settings": settings, "shell": "unix",
                               "connected": {"ports": ["/dev/cu.usbserial-A"], "emulator": inbox}});
            r.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let (v, t) = plan_of(r);
            unsafe { sde_io_transfer_free(t) };
            v
        };
        let usual = |v: &Value| v["carriers"].as_array().unwrap().iter().find(|c| c["usual"] == true).unwrap()["link"].clone();
        let v = ask(json!({"place": "pocket", "device": "pc1600"}));
        assert_eq!((&v["link"], usual(&v)), (&json!("serial"), json!("serial")), "{v}");
        let command = v["command"].as_str().unwrap();
        assert!(command.starts_with("sde put -d pc1600 --set pc1600.link=serial "), "{command}");
        let v = ask(json!({"place": "emulator"}));
        assert_eq!((&v["link"], usual(&v), &v["command"]), (&json!("direct"), json!("direct"), &json!(null)), "{v}");
        assert_eq!((&v["steps"][0]["action"], &v["next"]["code"]), (&json!("prepare"), &json!("load.run")));
        let v = ask(json!({"place": "emulator", "link": "emulator"}));
        assert_eq!((&v["link"], usual(&v)), (&json!("emulator"), json!("direct")), "{v}");
        assert!(v["command"].as_str().unwrap().starts_with("sde put -d pc1600emul "));

        let r = json!({"put": f, "place": "emulator", "settings": settings, "connected": {"emulator": inbox}});
        let (_, t) = plan_of(r);
        let (v, _) = run(t, std::ptr::null());
        assert_eq!(v["report"][0]["code"], "load.handed", "{v}");
        std::fs::remove_file(inbox.join("p.bas")).unwrap();
        let r = json!({"put": f, "place": "emulator", "dry_run": true, "settings": settings, "connected": {"emulator": inbox}});
        let (v, _) = run(plan_of(r).1, std::ptr::null());
        assert_eq!(v["report"][0]["code"], "load.would-hand", "{v}");
        assert!(!inbox.join("p.bas").exists());
        let (v, t) = plan_of(json!({"get": d, "place": "emulator", "settings": settings, "connected": {}}));
        unsafe { sde_io_transfer_free(t) };
        assert_eq!((&v["device"], &v["link"], &v["forms"][1]["format"]), (&json!("pc1600"), &json!("emulator"), &json!("binary")));
        assert_eq!(plan_of(json!({"get": d, "place": "moon"})).0["error"]["code"], "request.unknown-place");
        let v = take(unsafe { sde_io_links(c_string(json!({"settings": settings, "connected": {}})).as_ptr()) });
        assert_eq!(v["emulator"]["models"], json!(["pc1600"]));
        assert_eq!(v["emulator"]["send"][1]["link"], "emulator");
        assert_eq!(v["emulator"]["receive"][1]["link"], "manager");
        assert_eq!(v["emulator"]["send_floppy"][0]["refused"]["code"], "pair.pocket-to-floppy");
        assert_eq!(v["emulator"]["send_floppy"][2]["usual"], true);
        assert_eq!(v["computers"][0]["send"].as_array().unwrap().len(), 3);
        assert_eq!(v["emulator"]["direct"]["code"], "pair.emulator-not-running");
    }

    #[test]
    fn links_that_sde_needs_a_setting_for() {
        let d = scratch("links");
        let ask = |link: &str| {
            let (v, t) = plan_of(json!({"get": d, "device": "pc1500", "link": link, "settings": "",
                                        "connected": {"ports": ["/dev/cu.usbserial-A"], "inputs": ["Line"]}}));
            unsafe { sde_io_transfer_free(t) };
            v["setting"].clone()
        };
        assert_eq!(ask("audio"), "pc1500.link=audio");
        assert_eq!(ask("serial"), json!(null));
        assert_eq!(ask("emulator"), json!(null));
        let (v, _) = plan_of(json!({"get": d, "put": "x"}));
        assert_eq!(v["error"]["code"], "request.put-or-get");
        let (v, _) = plan_of(json!({"get": d, "link": "x"}));
        assert_eq!(v["error"]["code"], "request.unknown-link");
    }

    /// Both directions through a pseudo-terminal in place of the emulator's socket.
    #[cfg(unix)]
    #[test]
    fn through_the_emulators_socket() {
        use std::io::{Read, Write};
        use std::os::fd::FromRawFd;

        let d = scratch("pty");
        let (mut master, mut slave) = (0, 0);
        let mut name = [0 as c_char; 128];
        let none = std::ptr::null_mut();
        assert_eq!(unsafe { libc::openpty(&mut master, &mut slave, name.as_mut_ptr(), none, none as *mut _) }, 0);
        let tty = unsafe { CStr::from_ptr(name.as_ptr()) }.to_str().unwrap();
        std::os::unix::fs::symlink(tty, d.join("calcu1600-rs232c.serial")).unwrap();
        let mut far = unsafe { std::fs::File::from_raw_fd(master) };
        let settings = format!("emulator.dir = {}", d.display());
        let f = d.join("p.bas");
        std::fs::write(&f, "10 PRINT \"HELLO\"\n").unwrap();

        let (v, t) = plan_of(json!({"put": f, "device": "pc1600", "link": "emulator", "settings": settings, "connected": {}}));
        assert_eq!(v["port_name"], "calcu1600-rs232c.serial", "{v}");
        let reader = std::thread::spawn(move || {
            let mut got = vec![0; 16];
            far.read_exact(&mut got).unwrap();
            let length = got[5] as usize + 256 * got[6] as usize;
            let mut rest = vec![0; length];
            far.read_exact(&mut rest).unwrap();
            got.extend(rest);
            (far, got)
        });
        let (v, log) = run(t, std::ptr::null());
        assert_eq!(v["report"][0]["code"], "put.sent", "{v}");
        let last = log.iter().rfind(|e| e["event"] == "sent").unwrap();
        assert_eq!(last["done"], last["total"]);
        let (mut far, sent) = reader.join().unwrap();

        let out = d.join("got.bas");
        let (_, t) = plan_of(json!({"get": out, "device": "pc1600", "link": "emulator", "settings": settings, "connected": {}}));
        let writer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            far.write_all(&sent).unwrap();
            far
        });
        let (v, log) = run(t, std::ptr::null());
        assert_eq!(v["report"][0]["code"], "get.saving", "{v}");
        assert!(log.iter().any(|e| e["event"] == "received"));
        assert!(std::fs::read_to_string(&out).unwrap().contains("10 PRINT \"HELLO\""));
        let far = writer.join().unwrap();

        // Cancelled: no file.
        let out = d.join("none.bas");
        let (_, t) = plan_of(json!({"get": out, "device": "pc1600", "link": "emulator", "settings": settings, "connected": {}}));
        let c = crate::io::sde_io_canceller_new();
        unsafe { crate::io::sde_io_cancel(c) };
        let (v, _) = run(t, c);
        assert_eq!(v["error"]["code"], "run.cancelled");
        assert!(!out.exists());
        unsafe { crate::io::sde_io_canceller_free(c) };
        drop(far);
        unsafe { libc::close(slave) };
    }
}
