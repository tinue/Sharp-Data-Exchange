//! Checks of the table (`messages/messages.txt`) beyond what the build checks.

use std::path::Path;

use sharpdx::{msg, Code, Message};
use sharpdx_messages::{text, Reader};

const TABLE: &str = include_str!("../../../messages/messages.txt");

/// The text for the GUI and the emulators never names an option or a command.
#[test]
fn neutral_texts_name_no_options() {
    let mut code = "";
    for line in TABLE.lines() {
        if line.starts_with('[') {
            code = line;
        }
        let Some(t) = line.strip_prefix("text   = ") else { continue };
        let option = t
            .split(|c: char| c.is_whitespace() || "(`\"".contains(c))
            .any(|w| w.starts_with("--") || (w.starts_with('-') && w[1..].starts_with(|c: char| c.is_ascii_alphabetic())));
        let command = t.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "sde");
        assert!(!option && !command, "{code}: {t}");
    }
}

/// Every code has a constructor some library calls.
#[test]
fn every_code_is_used() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut source = String::new();
    for c in ["sharpdx", "sharpdx-io", "sharpdx-ffi"] {
        read_all(&crates.join(c).join("src"), &mut source);
    }
    let unused: Vec<&str> = Code::ALL
        .iter()
        .map(|c| c.name())
        .filter(|n| {
            let call = format!("msg::{}", n.replace(['.', '-'], "_"));
            !source
                .match_indices(&call)
                .any(|(i, _)| !source[i + call.len()..].starts_with(|c: char| c == '_' || c.is_ascii_alphanumeric()))
        })
        .collect();
    assert!(unused.is_empty(), "no library reports {unused:?}");
}

fn read_all(dir: &Path, out: &mut String) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            read_all(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push_str(&std::fs::read_to_string(p).unwrap());
        }
    }
}

#[test]
fn names_lead_back_to_codes() {
    for c in Code::ALL {
        assert_eq!(Code::from_name(c.name()), Some(*c));
    }
    assert_eq!(Code::from_name("no.such-code"), None);
}

#[test]
fn values_are_filled_in() {
    let gui = |m: Message| text(&m, Reader::Gui);
    assert_eq!(gui(msg::file_read("a/b.bas", "gone")), "cannot read a/b.bas: gone");
    assert_eq!(gui(msg::machine_past_end(3, 0x1Fu32)), "3 bytes from 0x001F run past the end of the 16-bit address space");
    assert_eq!(gui(msg::setting_twice("link", "audio")), "link: audio is listed twice");
    assert_eq!(gui(msg::setting_unknown("a\"b")), "unknown setting \"a\\\"b\"");
    assert_eq!(gui(msg::tape_issue(msg::tape_data_checksum(), 1.234)), "data checksum error (at 1.23 s)");
    assert_eq!(gui(msg::file_unusable([msg::tape_cut(), msg::info_noise(2)])),
        "unusable file: the tape image ends before the file's end mark; 2 bytes of 00 noise before the header");
}

#[test]
fn sde_has_its_own_wording_and_causes_follow() {
    let exists = msg::disk_exists("A.BAS");
    assert_eq!(text(&exists, Reader::Gui), "A.BAS already exists");
    assert_eq!(text(&exists, Reader::Sde), "A.BAS already exists (use --force to replace it)");
    let chain = msg::file_in("x.yaml").because(msg::disk_corrupt()).because(msg::disk_chain_ends("B"));
    assert!(chain.has(Code::DiskChainEnds));
    assert_eq!(text(&chain, Reader::Gui), "x.yaml: filesystem is corrupt: B: chain runs into free cluster");
}

/// The words `sde info` uses are the table's.
#[test]
fn tape_kinds_agree() {
    use sharpdx::wav::TapeKind::*;
    for k in [Basic, Machine, Reserve, DefKeys, Data, Ascii] {
        assert_eq!(text(&k.term(), Reader::Gui), k.describe());
    }
}
