//! The drives of a PC-1600 (`S2:`) through the C ABI, over the sde manager: feature `io`.

use std::ffi::{c_char, c_void};

use serde::Deserialize;
use serde_json::{json, Value};

use sharpdx::diskfs::FileName;
use sharpdx::{bail, msg, Code, Error, Message, Result};
use sharpdx_io::anywhere;
use sharpdx_io::disk_cmd::ListedFile;
use sharpdx_io::link::{self, Link};
use sharpdx_io::location::{parse_pocket, PocketDrive};
use sharpdx_io::manager::Manager;
use sharpdx_io::monitor::Silent;
use sharpdx_io::pocket_drive::{self, Fetch, Reach, Surveyed, Way};
use sharpdx_io::pocket_plan;
use sharpdx_io::serial::Transport;

use crate::io::{self, answer, config_of, sde_io_canceller, sde_io_event_fn, text, CMonitor};
use crate::message_json::to_json;
use crate::transfer::{describe_steps, probe, Pretend, Reporting};

/// What is on a drive, as an answer of `sde_io_pocket` has it; what else is in there is for the caller.
#[derive(Deserialize)]
pub(crate) struct Listing {
    files: Vec<Listed>,
    #[serde(default)]
    free: u64,
    #[serde(default)]
    cluster: u64,
}

#[derive(Deserialize)]
struct Listed {
    name: String,
    size: u64,
    #[serde(default)]
    protected: bool,
}

impl Listing {
    pub(crate) fn known(self) -> pocket_plan::Listing {
        let file = |f: Listed| ListedFile { name: f.name, size: f.size, protected: f.protected };
        pocket_plan::Listing { files: self.files.into_iter().map(file).collect(), free: self.free, cluster: self.cluster }
    }
}

/// The request of `sde_io_pocket`: one of the actions, and how the PC-1600 is reached.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// What to do on the PC-1600 before `connect`; asks it nothing.
    #[serde(default)]
    steps: bool,
    #[serde(default)]
    connect: bool,
    /// Until the manager is gone.
    #[serde(default)]
    watch: bool,
    #[serde(default)]
    list: bool,
    /// Requests of `sde_io_plan`.
    #[serde(default)]
    put: Option<Vec<io::Request>>,
    #[serde(default)]
    get: Option<Vec<io::Request>>,
    /// Addresses.
    #[serde(default)]
    delete: Option<Vec<String>>,
    /// Over files that are there.
    #[serde(default)]
    replace: bool,
    /// `"serial"` or `"emulator"`.
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    flow_control: Option<bool>,
    #[serde(default)]
    settings: Option<String>,
    #[serde(default)]
    connected: Option<Pretend>,
}

pub(crate) fn link_of(key: Option<String>) -> Result<Option<Link>> {
    Ok(key.map(|l| Link::from_key(&l).ok_or_else(|| msg::request_unknown_link(&l))).transpose()?)
}

type Remote = Manager<Box<dyn Transport>>;

/// An action, with everything read and converted before the port is opened.
enum Action {
    Connect,
    List,
    Put(PocketDrive, Vec<sharpdx_io::disk_cmd::StoreFile>),
    Get(Vec<Fetch>, sharpdx::config::Config),
    Delete(Vec<(PocketDrive, String)>),
}

impl Action {
    fn of(r: &mut Request, mon: &mut CMonitor) -> Result<Action> {
        Ok(match (r.connect, r.list, r.put.take(), r.get.take(), r.delete.take()) {
            (true, false, None, None, None) => Action::Connect,
            (false, true, None, None, None) => Action::List,
            (false, false, Some(files), None, None) => {
                let mut onto = None;
                let mut all = Vec::new();
                for mut f in files {
                    let Some(arg) = f.drive.take() else { bail!(msg::request_dir_or_file()) };
                    let copy = f.copy;
                    f.settings = f.settings.take().or_else(|| r.settings.clone());
                    let (input, request, config) = io::resolve(f)?;
                    let (drive, files) = anywhere::for_pocket(&input, &arg, &request, copy, &config, mon)?;
                    if onto.replace(drive).is_some_and(|d| d != drive) {
                        bail!(msg::request_one_drive());
                    }
                    all.extend(files);
                }
                let Some(drive) = onto else { bail!(msg::request_one_action()) };
                Action::Put(drive, all)
            }
            (false, false, None, Some(files), None) => {
                let mut all = Vec::new();
                for mut f in files {
                    let target = io::target_of(&mut f)?;
                    let copy = f.copy;
                    f.settings = f.settings.take().or_else(|| r.settings.clone());
                    let (input, request, _) = io::resolve(f)?;
                    let (drive, name) = address(&input)?;
                    all.push(Fetch { drive, name: FileName::parse(&name)?, target, request, copy });
                }
                Action::Get(all, config_of(r.settings.as_deref())?)
            }
            (false, false, None, None, Some(files)) => {
                Action::Delete(files.iter().map(|f| address(f)).collect::<Result<_>>()?)
            }
            _ => bail!(msg::request_one_action()),
        })
    }

    /// The drives whose files it changes; none: every drive is looked at.
    fn touches(&self) -> Option<Vec<PocketDrive>> {
        match self {
            Action::Connect | Action::List => None,
            Action::Put(d, _) => Some(vec![*d]),
            Action::Get(..) => Some(Vec::new()),
            Action::Delete(files) => {
                Some(PocketDrive::ALL.into_iter().filter(|d| files.iter().any(|f| f.0 == *d)).collect())
            }
        }
    }

    /// Carry it out; the answer is the files of a `get` that could not be written.
    fn run(self, m: &mut Remote, replace: bool, mon: &mut Reporting) -> Result<Vec<(FileName, Message)>> {
        match self {
            Action::Connect | Action::List => {}
            Action::Put(drive, files) => pocket_drive::put(m, drive, &files, replace, mon)?,
            Action::Get(files, config) => return pocket_drive::take(m, files, replace, &config, mon),
            Action::Delete(files) => pocket_drive::delete(m, &files, true, false, mon)?,
        }
        Ok(Vec::new())
    }
}

/// `S2:NAME`.
fn address(arg: &str) -> Result<(PocketDrive, String)> {
    match parse_pocket(arg) {
        Some(a) => match a.name {
            Some(name) => Ok((a.drive, name)),
            None => bail!(msg::drive_no_name(arg, msg::drive_name_or_pattern())),
        },
        None => bail!(msg::drive_not_a_drive(arg)),
    }
}

fn survey(m: &mut Remote, touched: Option<&[PocketDrive]>, mon: &mut dyn sharpdx_io::Monitor) -> Result<Vec<Surveyed>> {
    match touched {
        None => pocket_drive::survey(m, mon),
        Some(drives) => {
            let mut all = Vec::new();
            for &d in drives {
                all.push((d, Ok(pocket_drive::listing(m, d, mon)?)));
            }
            Ok(all)
        }
    }
}

fn describe(all: &[Surveyed]) -> Vec<Value> {
    let one = |(drive, there): &Surveyed| match there {
        Ok(l) => {
            let files: Vec<Value> =
                l.files.iter().map(|f| json!({"name": f.name, "size": f.size, "protected": f.protected})).collect();
            json!({"drive": drive.to_string(), "files": files, "free": l.free, "cluster": l.cluster, "problem": null})
        }
        Err(why) => json!({"drive": drive.to_string(), "files": [], "free": 0, "cluster": 0, "problem": to_json(why)}),
    };
    all.iter().map(one).collect()
}

/// The steps for a link that may not be there yet.
fn steps(reach: &Reach, config: &sharpdx::config::Config, probe: &dyn link::Probe) -> Value {
    let way = Way::to(reach, config, probe);
    let link = reach.link.unwrap_or(Link::Serial);
    let steps = way.as_ref().map_or_else(|_| Way::steps_for(reach, link, config), |w| w.steps.clone());
    let port = way.as_ref().ok().map(Way::port);
    json!({"ok": true, "steps": describe_steps(&steps), "port": port, "port_name": port.map(link::port_basename),
           "unreachable": way.as_ref().err().map(|e| to_json(e.message()))})
}

fn failed(e: &Error, connected: bool, drives: &[Surveyed], report: &[Message]) -> Value {
    let mut v = io::failure(e.message());
    v["connected"] = json!(connected);
    v["drives"] = json!(describe(drives));
    v["report"] = json!(report.iter().map(to_json).collect::<Vec<_>>());
    v
}

/// Files on the drives of a PC-1600 (S1:, S2:, X:, Y:), through the sde manager running there.
/// `request_json` has one action: `"steps"`, `"connect"`, `"watch"`, `"list"`, `"put"`, `"get"` or `"delete"`;
/// library.md, "The drives of a PC-1600", has them, how the PC-1600 is reached, and the answer. The
/// port is open only during the call. After `cancel` the answer comes once the manager has closed its
/// file, and deleted one that is only half there. Only in a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// As for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_pocket(
    request_json: *const c_char,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
) -> *mut c_char {
    answer(|| {
        let mut r: Request = serde_json::from_str(text(request_json)?).map_err(msg::request_not_json)?;
        let config = config_of(r.settings.as_deref())?;
        let reach = Reach {
            device: None,
            link: link_of(r.link.take())?,
            port: r.port.take(),
            no_flow_control: r.flow_control.map(|on| !on),
            hints: Some(true),
        };
        let probe = probe(r.connected.take());
        if r.steps {
            return Ok(steps(&reach, &config, &*probe));
        }
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        if r.watch {
            if r.connect || r.list || r.put.is_some() || r.get.is_some() || r.delete.is_some() {
                bail!(msg::request_one_action());
            }
            let Err(e) = Way::to(&reach, &config, &*probe).and_then(|way| way.watch(&mut mon));
            // Stopped, or another program has the port: that says nothing about the manager.
            let connected = matches!(e.code(), Code::RunCancelled | Code::PortOpen);
            return Ok(failed(&e, connected, &[], &[]));
        }
        let action = Action::of(&mut r, &mut mon);
        // What is wrong with a file says nothing about the connection.
        let action = match action {
            Ok(a) => a,
            Err(e) => return Ok(failed(&e, true, &[], &[])),
        };
        let connecting = matches!(action, Action::Connect);
        let found = Way::to(&reach, &config, &*probe)
            .and_then(|way| if connecting { way.connect(&mut mon) } else { way.again(&mut mon) });
        let mut manager = match found {
            Ok(m) => m,
            Err(e) => return Ok(failed(&e, false, &[], &[])),
        };
        let touched = action.touches();
        let mut mon = Reporting { mon, report: Vec::new() };
        let done = action.run(&mut manager, r.replace, &mut mon);
        let gone = |e: &Error| e.code() != Code::RunCancelled && pocket_drive::is_gone(e.code());
        if let Some(e) = done.as_ref().err().filter(|e| gone(e)) {
            return Ok(failed(e, false, &[], &mon.report));
        }
        // Also after a cancel: the files that were done are there.
        let drives = if done.is_ok() && touched.is_none() {
            survey(&mut manager, None, &mut mon)
        } else {
            survey(&mut manager, touched.as_deref(), &mut Silent)
        };
        Ok(match (done, drives) {
            (Err(e), Ok(drives)) => failed(&e, true, &drives, &mon.report),
            (Err(e), Err(_)) => failed(&e, false, &[], &mon.report),
            (Ok(_), Err(e)) => failed(&e, !gone(&e), &[], &mon.report),
            (Ok(not_written), Ok(drives)) => {
                let not_written: Vec<Value> =
                    not_written.iter().map(|(name, why)| json!({"name": name.to_string(), "problem": to_json(why)})).collect();
                json!({"ok": true, "connected": true, "drives": describe(&drives), "failed": not_written,
                       "report": mon.report.iter().map(to_json).collect::<Vec<_>>()})
            }
        })
    })
}

/// What needs no PC-1600; `gui/tests/manager_test.cpp` talks to one that is played.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{c_string, tests::{scratch, take}};

    fn call(mut r: Value) -> Value {
        r["settings"] = json!("");
        take(unsafe { sde_io_pocket(c_string(r).as_ptr(), None, std::ptr::null_mut(), std::ptr::null()) })
    }

    #[test]
    fn the_steps_are_there_before_the_cable_is() {
        let v = call(json!({"steps": true, "connected": {"ports": ["/dev/cu.usbserial-A"]}}));
        assert_eq!((&v["port_name"], &v["unreachable"]), (&json!("cu.usbserial-A"), &json!(null)), "{v}");
        let typed = |v: &Value| v["steps"].as_array().unwrap().last().unwrap()["typed"].clone();
        assert_eq!(typed(&v), json!([r#"BLOAD "COM1:""#]));
        let v = call(json!({"steps": true, "link": "serial", "connected": {}}));
        assert_eq!((typed(&v), &v["unreachable"]["code"]), (json!([r#"BLOAD "COM1:""#]), &json!("link.unreachable")));
    }

    #[test]
    fn one_action_and_files_that_can_be_read() {
        let code = |r: Value| call(r)["error"]["code"].clone();
        assert_eq!(code(json!({})), "request.one-action");
        assert_eq!(code(json!({"list": true, "connect": true})), "request.one-action");
        assert_eq!(code(json!({"list": true, "watch": true})), "request.one-action");
        assert_eq!(code(json!({"watch": true, "connected": {}})), "link.unreachable");
        assert_eq!(code(json!({"list": true, "link": "x"})), "request.unknown-link");
        assert_eq!(code(json!({"delete": ["S2:"]})), "drive.no-name");
        assert_eq!(code(json!({"get": [{"input": "A.BAS", "dir": "/"}]})), "drive.not-a-drive");
        let f = scratch("pocket").join("a.bas");
        std::fs::write(&f, "10 PRINT 1\n").unwrap();
        let two = json!([{"input": f, "drive": "S2:"}, {"input": f, "drive": "X:"}]);
        assert_eq!(code(json!({"put": two})), "request.one-drive");
        // The files are fine, but nothing is plugged in.
        let v = call(json!({"put": [{"input": f, "drive": "S2:"}], "connected": {}}));
        assert_eq!((&v["error"]["code"], &v["connected"]), (&json!("link.unreachable"), &json!(false)));
    }

    #[test]
    fn a_plan_knows_the_drive_from_its_listing() {
        let f = scratch("pocket-plan").join("a.bas");
        std::fs::write(&f, "10 PRINT 1\n").unwrap();
        let listing = json!({"drive": "S2:", "files": [{"name": "A.BAS", "size": 5}], "free": 1024, "cluster": 512, "problem": null});
        let r = json!({"input": f, "drive": "S2:", "listing": listing, "settings": ""});
        let mut out = std::ptr::null_mut();
        let plan = |r: Value, out: &mut _| {
            take(unsafe { io::sde_io_plan(c_string(r).as_ptr(), None, std::ptr::null_mut(), std::ptr::null(), out) })
        };
        let v = plan(r, &mut out);
        assert_eq!((&v["writes"][0]["name"], &v["writes"][0]["replaces"]), (&json!("A.BAS"), &json!(true)), "{v}");
        assert_eq!((&v["free"], &v["takes"]), (&json!(1024), &json!(0)));
        unsafe { io::sde_io_plan_free(out) };
    }
}
