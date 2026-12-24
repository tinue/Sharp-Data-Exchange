//! The settings and the audio devices they name, through the C ABI: feature `io`, over the
//! crate `sharpdx-io`.

// The C names of the types.
#![allow(non_camel_case_types)]

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};

use serde::Deserialize;
use serde_json::{json, Value};

use sharpdx::config::{self, Config, Source, ValueType};
use sharpdx::decide::{computer_from_key, computer_key, computer_name, known_extensions, COMPUTERS};
use sharpdx::{bail, msg, Result};
use sharpdx_io::link::{self, Probe};
use sharpdx_io::{location, sound_check};

use crate::io::{answer, sde_io_canceller, sde_io_event_fn, text, CMonitor};
use crate::message_json::to_json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsRequest {
    /// A key and its new value, `null` to remove it.
    #[serde(default)]
    changes: BTreeMap<String, Option<String>>,
    /// Say what the changes would do.
    #[serde(default)]
    dry_run: bool,
    /// In place of the settings file, which is then left alone.
    #[serde(default)]
    settings: Option<String>,
}

/// The settings `sde` and a user interface share (`~/.sderc`), and changing them.
/// `request_json` may be `{}`; library.md, "Settings", has the fields and the answer. Only in a
/// library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn sde_io_settings(request_json: *const c_char) -> *mut c_char {
    answer(|| settings(text(request_json)?))
}

fn settings(request: &str) -> Result<Value> {
    let r: SettingsRequest = serde_json::from_str(request).map_err(msg::request_not_json)?;
    let changes: Vec<_> = r.changes.into_iter().collect();
    let own_text = r.settings.is_some();
    let before = match r.settings {
        Some(t) => t,
        None => Config::read_file()?,
    };
    let after = config::edited(&before, &changes)?;
    if !own_text && !r.dry_run && !changes.is_empty() {
        Config::change_file(&changes)?;
    }
    let config = Config::from_text(&after);
    let mut v = describe(&config);
    v["path"] = json!(Config::path()?.to_string_lossy());
    v["text"] = json!(after);
    Ok(v)
}

fn describe(config: &Config) -> Value {
    let setting = |key: &str, built_in: &dyn Fn(&str) -> Option<String>| {
        let default = built_in(key);
        let (value, from) = match config.current(key) {
            Some((v, Source::File(k) | Source::Set(k))) => (Some(v.to_string()), Some(k)),
            _ => (default.clone(), None),
        };
        json!({"value": value, "from": from, "default": default})
    };
    let mut all = serde_json::Map::new();
    for s in config::SPECS {
        let mut v = setting(s.key, &config::built_in);
        v["words"] = match s.ty {
            ValueType::Choice(w) | ValueType::List { of: w, .. } => json!(w),
            _ => Value::Null,
        };
        all.insert(s.key.to_string(), v);
        for d in COMPUTERS.into_iter().filter(|_| s.per_device) {
            let key = format!("{}.{}", computer_key(d), s.key);
            all.insert(key.clone(), setting(&key, &config::built_in));
        }
    }
    let computers: Vec<Value> = COMPUTERS
        .into_iter()
        .map(|d| {
            let keys = |l: &[link::Link]| l.iter().map(|l| l.key()).collect::<Vec<_>>();
            let aliases: Vec<&str> =
                config::ALIASES.iter().filter(|(_, of)| *of == computer_key(d)).map(|(a, _)| *a).collect();
            json!({"key": computer_key(d), "name": computer_name(d), "aliases": aliases,
                   "links": keys(d.links().available), "used": keys(&link::links_for(d, config)),
                   "flow_control": link::has_flow_control(d), "drive": location::host_key(d)})
        })
        .collect();
    // With the names as they are written: an alias stays one.
    let order: Vec<Value> = config
        .device_order()
        .into_iter()
        .filter_map(|w| computer_from_key(w).map(|d| json!({"word": w, "key": computer_key(d), "name": computer_name(d)})))
        .collect();
    json!({"ok": true, "settings": all, "computers": computers, "order": order,
           "extensions": known_extensions(config),
           "problems": config.problems().iter().map(to_json).collect::<Vec<_>>()})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SoundRequest {
    /// An output by its name, `null` for the system default.
    #[serde(default, deserialize_with = "given")]
    output: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    input: Option<Option<String>>,
}

/// Tells a `null` from a key that is missing.
fn given<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Option<String>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// Try an audio device: `{"output": NAME}` plays a short tone and returns, `{"input": NAME}`
/// reports the level as events until `cancel` ends it. library.md, "Settings", has more. Only in
/// a library built with the feature `io`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// As for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_sound_check(
    request_json: *const c_char,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
) -> *mut c_char {
    answer(|| {
        let r: SoundRequest = serde_json::from_str(text(request_json)?).map_err(msg::request_not_json)?;
        let mut mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        // As the settings name one: by a part of its name, too. One that isn't there is the error below.
        let full = |name: Option<String>, inputs| {
            let there = link::RealProbe::default().audio_devices(inputs).unwrap_or_default();
            let names: Vec<String> = there.into_iter().map(|(n, _)| n).collect();
            name.map(|n| link::match_name(&n, &names).cloned().unwrap_or(n))
        };
        match (r.output, r.input) {
            (Some(name), None) => sound_check::play_tone(full(name, false).as_deref(), &mut mon)?,
            (None, Some(name)) => sound_check::watch_level(full(name, true).as_deref(), &mut mon)?,
            _ => bail!(msg::request_output_or_input()),
        }
        Ok(json!({"ok": true}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{c_string, tests::take};

    fn ask(r: Value) -> Value {
        take(unsafe { sde_io_settings(c_string(r).as_ptr()) })
    }

    #[test]
    fn each_value_and_where_it_is_from() {
        let v = ask(json!({"settings": "eol = cr\npc1600.port = X\nlink = audio\ncolour = red\n"}));
        let s = &v["settings"];
        assert_eq!(s["pc1600.eol"], json!({"value": "cr", "from": "eol", "default": "auto"}));
        assert_eq!(s["pc1600.port"], json!({"value": "X", "from": "pc1600.port", "default": null}));
        assert_eq!(s["pc1500.port"]["value"], json!(null));
        assert_eq!(s["pc1600.link"]["default"], "serial, emulator");
        assert_eq!(s["detect.extension"]["words"], json!(["on", "off"]));
        let pc1600 = &v["computers"][1];
        assert_eq!((&pc1600["key"], &pc1600["used"]), (&json!("pc1600"), &json!(["audio"])));
        assert_eq!(pc1600["links"], json!(["serial", "emulator", "audio"]));
        assert_eq!(pc1600["drive"], "host.ce1600f");
        assert_eq!((&pc1600["flow_control"], v["order"].as_array().unwrap().len()), (&json!(true), sharpdx::decide::COMPUTERS.len()));
        let v2 = ask(json!({"settings": "device = pc1402\n"}));
        assert_eq!(v2["order"], json!([{"word": "pc1402", "key": "pc1401", "name": "PC-1401"}]));
        assert_eq!(v["problems"][0]["code"], "setting.ignored");
        assert_eq!(v["extensions"][0], "bas");
    }

    #[test]
    fn changes_to_a_text() {
        let v = ask(json!({"settings": "# mine\neol = cr\n", "changes": {"eol": null, "device": "pc1403"}}));
        assert_eq!(v["text"], "# mine\ndevice = pc1403\n");
        assert_eq!(v["settings"]["device"]["from"], "device");
        let v = ask(json!({"settings": "", "changes": {"pc1403.link": "serial"}}));
        assert_eq!(v["error"]["code"], "setting.no-link");
    }

    /// No device is opened.
    #[test]
    fn one_device_at_a_time() {
        let check = |r| take(unsafe {
            sde_io_sound_check(c_string(r).as_ptr(), None, std::ptr::null_mut(), std::ptr::null())
        });
        assert_eq!(check(json!({}))["error"]["code"], "request.output-or-input");
        assert_eq!(check(json!({"output": null, "input": null}))["error"]["code"], "request.output-or-input");
    }
}
