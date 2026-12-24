use crate::{msg, Code};
use super::*;

fn cfg(text: &str) -> Config {
    Config::from_text(text)
}

fn kind(name: &str, data: &[u8]) -> Kind {
    kind_of(Some(Path::new(name)), data, &cfg(""))
}

fn device(name: &str, data: &[u8], config: &str) -> Result<DeviceDecision> {
    let c = cfg(config);
    let k = kind_of(Some(Path::new(name)), data, &c);
    decide_device(&k, data, None, &[], &COMPUTERS, &[], &c)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// Machine code behind a CE-158 header.
fn ce158_machine() -> Vec<u8> {
    crate::convert::add_machine_header(
        &[0x9A, 0x00, 0x00],
        Device::Pc1500,
        Some("ML"),
        0x4000,
        None,
    )
    .unwrap()
}

/// PC-1403 program lines without a header, as PocketTools' bas2img writes them.
fn pc1403_img() -> Vec<u8> {
    crate::pc1403::tape::parse(&fixture("pc1403/tap/CHRONO.tap"))
        .unwrap()
        .payload
}

// ── ① ──

#[test]
fn bas_takes_a_relaxed_listing() {
    // Too much indentation for the strict check, but every line starts with a number.
    let loose = b"      10 PRINT 1\n      20 GOTO 10\n";
    assert_eq!(detect::detect(loose), Content::Text);
    let k = kind("x.bas", loose);
    assert_eq!(
        (k.content, k.ext_ignored.is_none()),
        (Content::AsciiBasic, true)
    );
    assert_eq!(kind("x.dat", loose).content, Content::Text);
}

#[test]
fn txt_stays_text() {
    let listing = b"10 PRINT 1\n20 GOTO 10\n";
    assert_eq!(kind("x.txt", listing).content, Content::Text);
    assert_eq!(kind("x", listing).content, Content::AsciiBasic);
    // With the extension table switched off, or `.txt` mapped to `none`, content decides.
    assert_eq!(
        kind_of(
            Some(Path::new("x.txt")),
            listing,
            &cfg("detect.extension = off\n")
        )
        .content,
        Content::AsciiBasic
    );
    assert_eq!(
        kind_of(Some(Path::new("x.txt")), listing, &cfg("ext.txt = none\n")).content,
        Content::AsciiBasic
    );
}

#[test]
fn an_extension_that_does_not_fit_is_ignored() {
    let ml = ce158_machine();
    let k = kind("prog.bas", &ml);
    assert_eq!(k.content, Content::Ce158Machine);
    assert_eq!(k.ext_ignored, Some(("bas".into(), ExtKind::Basic)));
    assert!(kind("prog.bin", &ml).ext_ignored.is_none());
    // A listing named .bin.
    assert_eq!(
        kind("x.bin", b"10 PRINT 1\n20 END\n")
            .ext_ignored
            .map(|e| e.0),
        Some("bin".into())
    );
}

#[test]
fn extensions_for_a_list_of_files() {
    let all = known_extensions(&cfg("ext.b16 = basic\next.txt = none\n"));
    for e in ["bas", "bbas", "bin", "tap", "asm", "txt", "b16"] {
        assert_eq!(all.iter().filter(|x| *x == e).count(), 1, "{e}");
    }
}

#[test]
fn extension_table_setting() {
    let c = cfg("ext.b16 = basic\n");
    let loose = b"      10 PRINT 1\n      20 GOTO 10\n";
    assert_eq!(
        kind_of(Some(Path::new("x.b16")), loose, &c).content,
        Content::AsciiBasic
    );
}

#[test]
fn bare_program_lines() {
    let img = pc1403_img();
    let k = kind("CHRONO.img", &img);
    assert!(k.bare_basic && k.ext_ignored.is_none(), "{k:?}");
    assert!(kind("CHRONO", &img).bare_basic);
}

// ── ② ──

#[test]
fn a_header_is_certain() {
    let ml = ce158_machine();
    let d = device("x.bin", &ml, "device = pc1600\n").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1500, How::Certain));
    let c = cfg("");
    let k = kind_of(None, &ml, &c);
    let e = decide_device(&k, &ml, Some(Device::Pc1600), &[], &COMPUTERS, &[], &c).unwrap_err();
    assert_eq!(e.code(), Code::DeviceMismatch);
}

#[test]
fn keywords_rule_out() {
    let d = device(
        "globe.bas",
        b"10 PSET (1,2)\n20 LLINE (0,0)-(5,5)\n30 PRINT TIME$\n",
        "",
    )
    .unwrap();
    assert_eq!(d.device, Device::Pc1600);
    assert_eq!(d.how, How::Clues(vec![msg::clue_keywords(["PSET", "LLINE", "TIME$"])]));
    // PSET alone: the PC-1600 and the PC-1360 have it.
    let d = device("x.bas", b"10 PSET (1,2)\n", "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1600, How::Setting));
    // AUTOGOTO: the PC-1360 and the PC-1475 have it.
    let d = device("goto.bas", b"10 AUTOGOTO 5\n", "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1360, How::Setting));
    // CIRCLE: the PC-1360 and the PC-1460 have it.
    let circle = b"10 CIRCLE (5,5),3\n";
    let d = device("circle.bas", circle, "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1360, How::Setting));
    let d = device("circle.bas", circle, "device = pc1460, pc1360\n").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1460, How::Setting));
    // Words of one computer alone.
    for (line, name, word) in [
        ("10 A=XDS 1\n", "PC-1425", "XDS"),
        ("10 DEFDBL\n", "PC-1475", "DEFDBL"),
        ("10 PRINT MEM#\n", "PC-1261", "MEM#"),
        ("10 EQU# 1\n", "PC-1261", "EQU#"),
    ] {
        let d = device("x.bas", line.as_bytes(), "").unwrap();
        assert_eq!(d.term(), msg::device_clues(name, [msg::clue_keywords([word])]));
    }
    // DECI: the PC-1403 family but the PC-1261 has it; the setting prefers the PC-1403.
    let d = device("charset.bas", b"10 DECI\n20 PRINT \"HELLO\"\n", "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1403, How::Setting));
    // A financial word leaves the PC-1421.
    let d = device("loan.bas", b"10 n=12:i=0.5:PV=1000:PRINT PMT\n", "").unwrap();
    assert_eq!(d.term(), msg::device_clues("PC-1421", [msg::clue_keywords(["PMT"])]));
    // Two letters are no evidence: PV is a variable on the PC-1500.
    let d = device("x.bas", b"10 PV=1:PRINT PV\n", "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1500, How::Setting));
    // A keyword the PC-1403 lacks leaves the PC-1500 and PC-1600: the setting decides.
    let d = device("x.bas", b"10 CLS\n20 PRINT 1\n", "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1500, How::Setting));
    let d = device(
        "x.bas",
        b"10 CLS\n20 PRINT 1\n",
        "device = pc1403, pc1600\n",
    )
    .unwrap();
    assert_eq!(d.device, Device::Pc1600);
    // Strings, REM and DATA don't count, nor lower case.
    let d = device(
        "x.bas",
        b"10 PRINT \"PSET\"\n20 REM PSET\n30 DATA PSET\n40 pset\n",
        "",
    )
    .unwrap();
    assert_eq!(d.how, How::Setting);
}

#[test]
fn only_common_keywords_the_setting_decides() {
    let hello = b"10 PRINT \"HELLO\"\n20 GOTO 10\n";
    assert_eq!(
        device("hello.bas", hello, "").unwrap().term(),
        msg::device_setting("PC-1500")
    );
    assert_eq!(
        device("hello.bas", hello, "device = pc1600\n")
            .unwrap()
            .device,
        Device::Pc1600
    );
    let e = device("hello.bas", b"10 CLS\n", "device = pc1403\n").unwrap_err();
    assert_eq!(e, msg::device_several(["pc1500", "pc1600", "pc1360", "pc1261", "pc1350", "pc2500", "pc1475"], ["pc1403"]).into());
}

#[test]
fn characters_rule_out() {
    let d = device("x.bas", "10 PRINT \"♥\"\n20 END\n".as_bytes(), "").unwrap();
    // The PC-1403 and the PC-1460 show it.
    assert_eq!((d.device, d.how), (Device::Pc1403, How::Setting));
    // √ leaves the PC-1403 family and the PC-1360: the setting decides.
    let d = device("x.bas", "10 PRINT \"√2\"\n20 END\n".as_bytes(), "").unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1403, How::Setting));
    // CP437 but not the PC-1403's: the PC-1600.
    let d = device("x.bas", "10 PRINT \"Grüße\"\n20 END\n".as_bytes(), "").unwrap();
    assert_eq!(d.device, Device::Pc1600);
    // Switched off: the setting decides.
    let d = device(
        "x.bas",
        "10 PRINT \"√2\"\n".as_bytes(),
        "detect.device = keywords\n",
    )
    .unwrap();
    assert_eq!(d.how, How::Setting);
}

/// Program line 10 with these bytes behind its number and length.
fn line(body: &[u8]) -> Vec<u8> {
    [&[0, 10, body.len() as u8 + 1][..], body, &[13]].concat()
}

/// A BASIC disk file (`SAVE`) is for the machines with a drive that have its tokens.
#[test]
fn disk_files_of_the_pc1403_family() {
    use crate::pc1403::disk::build_basic_for;
    let file = |body: &[u8]| build_basic_for(Series::New, &line(body));
    let certain = |data: &[u8]| kind("X.BAS", data).certain_devices(data);
    let family = [Device::Pc1403, Device::Pc1460, Device::Pc1425];
    assert_eq!(certain(&file(&[0xD8])), family);
    assert_eq!(certain(&file(&[0xED])), family[1..]);
    // Machine code (`SAVE M`) names no BASIC; the PC-1360 has a header of its own.
    let code = |series| crate::pc1403::disk::build_machine_for(series, &[0x37], 0x8000, None).unwrap();
    assert_eq!(ce140f_computers(&code(Series::New)), family);
    assert_eq!(ce140f_computers(&code(Series::Pc1360)), [Device::Pc1360, Device::Pc1475]);
    assert!(ce140f_computers(b"10 CLS").is_empty());
    let c = cfg("");
    let data = file(&[0xD8]);
    let k = kind_of(None, &data, &c);
    let d = |typed| decide_device(&k, &data, Some(typed), &[], &COMPUTERS, &[], &c);
    assert_eq!(d(Device::Pc1460).unwrap().device, Device::Pc1460);
    assert_eq!(d(Device::Pc1401).unwrap_err().code(), Code::DeviceMismatch);
}

#[test]
fn contradicting_clues_stop() {
    let e = device("x.bas", "10 PRINT MEM#\n20 PRINT \"♥\"\n".as_bytes(), "").unwrap_err();
    assert_eq!(e.code(), Code::DeviceNoneFits);
    // PSET and ü together: only the PC-1600 has both.
    let d = device("x.bas", "10 PSET (1,2)\n20 PRINT \"ü\"\n".as_bytes(), "").unwrap();
    let clues = [msg::clue_keywords(["PSET"]), msg::clue_characters("ü")];
    assert_eq!(d.term(), msg::device_clues("PC-1600", clues));
}

#[test]
fn structure_of_bare_lines() {
    let img = pc1403_img();
    assert!(bare_lines_fit(&img, Device::Pc1403));
    assert!(
        !bare_lines_fit(&img, Device::Pc1500),
        "PC-1403 one-byte tokens are not PC-1500 tokens"
    );
    assert_eq!(
        device("CHRONO.img", &img, "").unwrap().term(),
        msg::device_setting("PC-1403"),
        "one-byte tokens of the PC-1403 family: the setting"
    );
    assert!(bare_lines_fit(&img, Device::Pc1460));
    // A word of one machine alone leaves that one.
    for (body, want) in [(&[0xED][..], Device::Pc1460), (&[0xDE, 0xBA], Device::Pc1261)] {
        assert_eq!(device("x.img", &line(body), "").unwrap().device, want);
    }
    // PC-1500 program lines: the payload of a CE-158 BASIC file.
    let bas = fixture("depreciation-tokenized-ce158header.bin");
    let lines = &bas[27..];
    assert!(bare_lines_fit(lines, Device::Pc1500));
    assert!(!bare_lines_fit(lines, Device::Pc1403));
    let d = device("dep.img", lines, "").unwrap();
    assert_eq!(
        (d.device, d.how),
        (Device::Pc1500, How::Setting),
        "PC-1500 or PC-1600: the setting"
    );
}

#[test]
fn outside_clues_and_allowed_targets() {
    let hello = b"10 PRINT 1\n";
    let c = cfg("");
    let k = kind_of(None, hello, &c);
    let port = Clue {
        detector: "ports",
        label: msg::clue_structure(),
        keeps: vec![Device::Pc1600, Device::Pc1403],
        why: msg::clue_token_format(),
    };
    let d = decide_device(
        &k,
        hello,
        None,
        &[],
        &COMPUTERS,
        std::slice::from_ref(&port),
        &c,
    )
    .unwrap();
    assert_eq!((d.device, d.how), (Device::Pc1600, How::Setting));
    let d = decide_device(
        &k,
        hello,
        None,
        &[],
        &[Device::Pc1600, Device::Pc1403],
        &[],
        &c,
    )
    .unwrap();
    assert_eq!(d.device, Device::Pc1600);
    // `ports` switched off: the clue is not used.
    let c = cfg("detect.device = keywords\n");
    assert_eq!(
        decide_device(&k, hello, None, &[], &COMPUTERS, &[port], &c)
            .unwrap()
            .device,
        Device::Pc1500
    );
}

#[test]
fn keyword_scan() {
    let k = listing_keywords("10 IFA=1THENPRINT\"GOTO\":GOSUB 100\n20 REM CLS\n");
    assert_eq!(k, ["IF", "THEN", "PRINT", "GOSUB", "REM"]);
}

#[test]
fn a_ports_clue_that_rules_out_everything_is_not_used() {
    let c = cfg("");
    let globe = b"10 PSET (1,2)\n";
    let k = kind_of(None, globe, &c);
    let port = Clue {
        detector: "ports",
        label: msg::clue_structure(),
        keeps: vec![Device::Pc1403],
        why: msg::clue_token_format(),
    };
    let d = decide_device(&k, globe, None, &[], &COMPUTERS, &[port], &c).unwrap();
    assert_eq!(d.device, Device::Pc1600);
}
