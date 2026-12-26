//! The pairs of places, and the commands of `sde`, through the C ABI: feature `io`.

use std::ffi::c_char;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use sharpdx::registry::Device;
use sharpdx::{bail, msg, Result};
use sharpdx_io::command::{self, Conversion, Reach, Shell, Style};
use sharpdx_io::link::Link;
use sharpdx_io::location::PocketDrive;
use sharpdx_io::pairs::{self, Emulator, Place};
use sharpdx_io::pocket_drive::Way;

use crate::io::{answer, config_of, device_of, format_of, link_of, text};
use crate::message_json::to_json;

pub(crate) fn place_of(key: Option<String>) -> Result<Option<Place>> {
    Ok(key.map(|p| Place::from_key(&p).ok_or_else(|| msg::request_unknown_place(&p))).transpose()?)
}

pub(crate) fn style_of(shell: Option<String>) -> Result<Style> {
    let shell = shell.map(|s| Shell::from_key(&s).ok_or_else(|| msg::request_unknown_shell(&s))).transpose()?;
    Ok(Style::of(shell.unwrap_or_else(Shell::here)))
}

fn devices_of(keys: Vec<String>) -> Result<Vec<Device>> {
    Ok(keys.into_iter().map(|k| device_of(Some(k))).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairsRequest {
    from: String,
    to: String,
    /// For each file selected, the computers it fits.
    #[serde(default)]
    files: Vec<Vec<String>>,
    /// `"emulator"` of the answer of `sde_io_links`.
    #[serde(default)]
    emulator: Option<EmulatorState>,
}

/// Its other fields are for the caller.
#[derive(Default, Deserialize)]
struct EmulatorState {
    running: bool,
    #[serde(default)]
    models: Vec<String>,
}

/// From where to where files can go. `request_json` has `"from"` and `"to"` (`"folder"`,
/// `"floppy"`, `"pocket"`, `"emulator"`) and may have `"files"` and `"emulator"`; library.md,
/// "From where to where", has them and the answer: what the pair does, and for every place on
/// either side why it doesn't go with the other side as it is. Asks the system nothing. Only in
/// a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn sde_io_pairs(request_json: *const c_char) -> *mut c_char {
    answer(|| {
        let r: PairsRequest = serde_json::from_str(text(request_json)?).map_err(msg::request_not_json)?;
        let place = |key| place_of(Some(key)).map(|p| p.expect("given"));
        let (from, to) = (place(r.from)?, place(r.to)?);
        let files = r.files.into_iter().map(devices_of).collect::<Result<Vec<_>>>()?;
        let e = r.emulator.unwrap_or_default();
        let emulator = Emulator { running: e.running, models: devices_of(e.models)? };
        let reasons = |of: &dyn Fn(Place) -> (Place, Place)| -> Map<String, Value> {
            let why = |p| {
                let (from, to) = of(p);
                pairs::way(from, to, &files, &emulator).err()
            };
            Place::ALL.into_iter().map(|p| (p.key().into(), json!(why(p).as_ref().map(to_json)))).collect()
        };
        let way = pairs::way(from, to, &files, &emulator);
        Ok(json!({"ok": true, "way": way.as_ref().ok().map(|w| w.key()), "problem": way.as_ref().err().map(to_json),
                  "from": reasons(&|p| (p, to)), "to": reasons(&|p| (from, p))}))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRequest {
    #[serde(default)]
    convert: Vec<Converted>,
    /// `convert` goes onto or off a drive of a PC-1600: how it is reached.
    #[serde(default)]
    pocket: Option<PocketReach>,
    #[serde(default)]
    drive: Option<Served>,
    #[serde(default)]
    shell: Option<String>,
}

/// As in a request of `sde_io_pocket`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PocketReach {
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    flow_control: Option<bool>,
    #[serde(default)]
    settings: Option<String>,
}

fn pocket_command(files: &[Conversion], r: PocketReach, style: &Style) -> Result<Option<String>> {
    let config = config_of(r.settings.as_deref())?;
    let same = Way::same(link_of(r.link)?.unwrap_or(Link::Serial), &config);
    let flow_control = r.flow_control.map(|on| (on, command::flow_control_set(PocketDrive::COMPUTER, &config)));
    let port = r.port.as_deref();
    let reach = Reach { device: same.device, emulator: same.emulator, port, setting: same.setting, flow_control };
    Ok(command::pocket(files, &reach, style))
}

/// A request of `sde_io_plan`, as far as a command has it.
#[derive(Deserialize)]
struct Converted {
    input: String,
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    drive: Option<String>,
    #[serde(default)]
    copy: bool,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    start_address: Option<u32>,
    #[serde(default)]
    run_address: Option<u32>,
    #[serde(default)]
    replaces: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Served {
    x: String,
    #[serde(default)]
    y: Option<String>,
    #[serde(default)]
    port: Option<String>,
}

fn conversion(c: Converted) -> Result<Conversion> {
    let target = match (c.dir, c.file, c.drive) {
        // The slash says that it is a folder.
        (Some(d), None, None) => format!("{}/", d.trim_end_matches('/')),
        (None, Some(t), None) | (None, None, Some(t)) => t,
        _ => bail!(msg::request_dir_or_file()),
    };
    Ok(Conversion {
        input: c.input,
        target,
        copy: c.copy,
        format: format_of(c.format)?,
        device: device_of(c.device)?,
        start_address: c.start_address,
        run_address: c.run_address,
        replaces: c.replaces,
    })
}

/// The `sde` command that does the same as a conversion or as serving a drive. `request_json` has
/// `"convert"`, a list of requests of `sde_io_plan` (with `"pocket"` onto or off a drive of a PC-1600), or `"drive"`, a request of `sde_io_serve`;
/// library.md, "The command of sde", has the rest. That of a transfer is in the answer of
/// `sde_io_transfer_plan`. Only in a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn sde_io_command(request_json: *const c_char) -> *mut c_char {
    answer(|| {
        let r: CommandRequest = serde_json::from_str(text(request_json)?).map_err(msg::request_not_json)?;
        let style = style_of(r.shell)?;
        let command = match r.drive {
            Some(d) => Some(command::drive(&d.x, d.y.as_deref(), d.port.as_deref(), &style)),
            None => {
                let files = r.convert.into_iter().map(conversion).collect::<Result<Vec<_>>>()?;
                match r.pocket {
                    Some(p) => pocket_command(&files, p, &style)?,
                    None => command::convert(&files, &style),
                }
            }
        };
        Ok(json!({"ok": true, "command": command}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{c_string, tests::take};

    fn pairs(r: Value) -> Value {
        take(unsafe { sde_io_pairs(c_string(r).as_ptr()) })
    }

    #[test]
    fn the_places_that_go_with_the_other_side() {
        let v = pairs(json!({"from": "folder", "to": "folder", "files": [["pc1403"]],
                             "emulator": {"running": true, "models": ["pc1600"], "direct": null}}));
        assert_eq!((&v["way"], &v["problem"]), (&json!("convert"), &json!(null)), "{v}");
        assert_eq!((&v["to"]["pocket"], &v["to"]["floppy"]), (&json!(null), &json!(null)));
        assert_eq!(v["to"]["emulator"]["code"], "pair.other-model");
        assert_eq!(v["from"]["emulator"], json!(null));
        let v = pairs(json!({"from": "folder", "to": "pocket"}));
        assert_eq!((&v["way"], &v["from"]["emulator"]["code"]), (&json!("send"), &json!("pair.two-devices")));
        assert_eq!(v["to"]["emulator"]["code"], "pair.emulator-not-running");
        assert_eq!(pairs(json!({"from": "folder", "to": "moon"}))["error"]["code"], "request.unknown-place");
    }

    #[test]
    fn the_command_of_a_request() {
        let command = |r: Value| take(unsafe { sde_io_command(c_string(r).as_ptr()) });
        let r = json!({"shell": "unix", "convert": [
            {"input": "/p/a.bas", "dir": "/o", "device": "pc1500", "settings": "", "include_dirs": []},
            {"input": "/p/b.bas", "dir": "/o/", "device": "pc1500"},
            {"input": "/p/c.bin", "drive": "/o/P.floppy.yaml:0:C.BIN", "start_address": 0xC5, "replaces": true}]});
        assert_eq!(
            command(r)["command"],
            // windows: ok, the shell is given
            "sde convert /p/a.bas /p/b.bas -d pc1500 /o/ && sde convert /p/c.bin --start-address 00C5 --force /o/P.floppy.yaml:0:C.BIN"
        );
        // windows: ok, there is no command
        assert_eq!(command(json!({"convert": [{"input": "/a", "dir": "/o", "copy": true}]}))["command"], json!(null));
        let r = json!({"shell": "windows", "drive": {"x": "host:D:/my games:"}});
        assert_eq!(command(r)["command"], "sde drive \"host:D:\\my games:\"");
        let mut r = json!({"shell": "unix", "convert": [{"input": "/p/a.bas", "drive": "S2:"}], "pocket": {"settings": "", "link": "emulator"}});
        // windows: ok, the shell is given
        assert_eq!(command(r.clone())["command"], "sde put -d pc1600emul /p/a.bas S2:");
        r["convert"] = json!([{"input": "S2:A.BAS", "drive": "/p/P.floppy.yaml:0:"}]);
        assert_eq!(command(r)["command"], json!(null));
        assert_eq!(command(json!({"shell": "x"}))["error"]["code"], "request.unknown-shell");
    }
}
