# TODO

## 1. Release-scaffolding loose ends

- Native arm64 runners (`ubuntu-22.04-arm` / `ubuntu-24.04-arm` / `windows-11-arm`)
  are used; fall back to cross-compilation if those labels are ever unavailable.

## 2. Abbreviations via keyword ordering (not an explicit abbreviation list)

The ROM does not store a list of valid abbreviations. It stores an **ordered list of
keywords per initial letter** and matches greedily: `P.` resolves to whatever the first
`P*` entry in that list is (`PRINT`), because the table is ordered so the intended
keyword comes first. This currently relies on the explicit `abbrev` field extracted from
the upstream keyword tables; replace that with ROM-order-driven resolution.

Research needed:
- **a) What is the keyword order?** Recover the per-letter ordering of the PC-1500 ROM
  keyword table (linked lists at `$C020` / `$C054` in the disassembly). This is the
  authority for which keyword a bare `X.` abbreviation expands to.
- **b) How does the order interact with CE-150 and/or CE-158?** Peripheral keywords live
  in their own token ranges (`0xE6xx`–`0xE8xx`) — determine where/whether they are
  inserted into the per-letter match order when the peripheral is attached, and how that
  affects abbreviation resolution (e.g. does `L.` change meaning with a CE-150 present?).

## 4. Manual follow-ups (trigger yourself)

- [ ] PC-1600 ROM dump using the Rust version; once successful, update the PC-1600 ROM
      repository.
- [ ] Full test with PC-1500, including reserve area and variables.
- [ ] Load assembly programs on both PC-1600 and PC-1500.
- [ ] Clean/fix the serial setup on PC-1600 for both emulation (no flow control) and real
      hardware; store this information in an easy-to-reach location (real hardware: S2-Card).
- [ ] PC-1360 on real hardware: `put`/`get` through a CE-126P, and a CE-140F disk (the emulator
      checks are done).
- [ ] PC-1280: same tape IDs as the PC-1360 (72/76); add it once Sharp-BASIC-Ref has its keyword
      table.
- [ ] The computers added in 1.4.0 (PC-1450, 1425, 1475, 1350, 2500, 1250, 1245, 1253) on real hardware:
      nothing is tried yet; a `PRINT#` recording of a PC-125x is missing too.
- [ ] `.asm` sources for them: cuasm has no `.machine` for any of the eight.
- [ ] A listing with a line number over 999 should rule out the PC-1250, PC-1245 and PC-1253.
- [ ] PC-1360 tokenizer, two differences from its ROM (seen by running `TOKEN_LINE`, B0:5478, in the
      SC61860 core of PC-1403-ROM-Dev): the limit is 80 bytes with the digits of the line number and
      the `0D`, so 77 behind a two-digit number, not always 78 (`MAX_BODY`); and `OP. $` stays `OPEN`
      and `$`. sde does both right for the PC-1475 (`pc1360/basic.rs`); try them in Calc-U-1403 and
      drop the difference.

- [ ] The sde manager (1.6.0) on a real PC-1600 with a superRAM r4 and a floppy: a large `put`, `get --raw` of
      everything and a compare, the cable unplugged in the middle, and a cable without RTS/CTS after the upload.
- [ ] The same through the GUI: connect with and without a running manager, S2: and a floppy in X:, another disk and
      "Read again", Cancel, BREAK, delete.

### The sde manager, later

- [ ] Rename on a drive: neither the protocol nor `sde` has it, so it is off in the GUI (D39).
- [ ] Disk machines of the PC-1403 family; only the directory entry in the protocol is the PC-1600's.
- [ ] Rates over 9600 baud: every block is checked, so a lost byte costs only a repetition.

## 5. Disk/card images: open items

Floppy images (CE-1600F `.floppy.yaml`) are supported; layering and the
settled ROM facts are in `crates/sharpdx/src/diskfs/` and `PC-1600-Filesystem.md` §5.4.

- [ ] **RAM-disk cards** (CE-1601M, superRAM …): geometry from the `55 80` boot sector,
      `FF` end of chain; card instance files are spliced in place with comments preserved
      (Calc-U-1600 `BatteryCardInstance.hpp`) and the RAM-disk byte layout across card
      banks still needs pinning down. Program modules (`"P"`) and PC-1500 cards have no
      filesystem — fail cleanly.
- [ ] **Use it in Calc-U-1600**: refresh the vendored libsharpdx and, e.g., let a preset
      put a `.bas` file straight onto a disk (`sde_disk_put`). In Calc-U-1600 only the
      CE-140F calls the `sde_disk_*` functions so far (also tracked in its `TODO.md`).
- [ ] `#SEGMENT` programs on disk: sde stores the in-memory form (bare `FF`); confirm
      with a ROM `SAVE` of a segmented program.
- [ ] Machine code in a bank other than 0: sde writes run address `<bank>:FFFF` for "no
      auto-start"; the ROM was only observed with bank 0 (`00FFFF`).
- [ ] Maybe `format` (INIT) and `info`; raw `.img` import/export.
- Out of scope: real CE-1600F disks (no flux/sector-format tooling exists).

## 6. Tokenizer: line numbers after the first in `ON … GOTO/GOSUB`

Conflicting evidence: `scanner.rs` binary-encodes every target and cites a memory dump
(`10 ON A GOSUB 10,20,30` → `1F 00 0A 00 2C 1F 00 14 00 2C 1F 00 1E 00 0D`). The
disk observation below shows the opposite. Find out which one is right (typed in
directly vs. loaded/saved? PC-1600 ROM version?).

Found while reading a ROM-saved disk (`GLOBUS.BAS` on Calc-U-1600's `dw.img`): the ROM
stored `ON V GOTO 310,330` (line 300) as `F1 9C 56 F1 92 1F 01 36 00 2C 33 33 30` — only
the first target is a binary line-number reference (`1F hi lo 00`), the following ones
stay ASCII digits. sde encodes every target as `1F hi lo 00`, so re-tokenizing that
program comes out 2 bytes longer than the ROM's (`BIO.BAS` on the same disk re-tokenizes
byte-identically). Check the PC-1500 behaviour too, then match the ROM.

### Calculated line numbers on the PC-1600 (bug)

- [ ] A number after `GOTO`, `GOSUB`, `RESTORE` or `THEN` becomes `1F hi lo 00` even when an operator follows
      (`scan_line` in `crates/sharpdx/src/scanner.rs`). The ROM keeps the digits then. Memory of the emulator for
      `10 GOTO 20+10*P`: typed `F1 92 32 30 2B 31 30 2A 50`, loaded by sde `F1 92 1F 00 14 00 2B 31 30 2A 50`; the
      same for `30 RESTORE 10+P`. The typed line runs, the loaded one stops with ERROR 1. Found with `SCHIFFEV` (line
      3000), `MONDPHAS` (596), `BARCODE` (100) and `39-ZEICH` (45). Until then: `RESTORE (3090+MU)`.

## 6a. PC-1600 serial defaults (from the driver analysis)

Basis: [docs/SerialDriverAnalysis.md](docs/SerialDriverAnalysis.md) (2026-10-10). RTS/CTS
is the only flow control both the macOS (AppleUSBFTDI) and Linux (ftdi_sio) drivers
implement correctly; XON/XOFF is broken on macOS for binary data.

- [ ] Hardware test: `put`/`get` with the new default (RTS/CTS) and
      `RCVSTAT "COM1:",28,0` / `SNDSTAT "COM1:",24,0` on macOS and Linux (file larger than the `INIT`
      buffer, binary with 0x11/0x13); `put --no-flowcontrol`; CTS wire disconnected →
      PC-1600 hangs in `LOAD`, sde fails after ~5 s with the cable hint.
  Done on macOS (2026-10-10): `put` of a 54603-byte file, unpaced.
- [ ] Optional: check CTS before sending (`read_clear_to_send`).

## 7. Code-quality follow-ups (skipped by the 2026-10-04 `/simplify` pass)

The first full-codebase simplify (`30f34d6`, tag `simplified`) left these alone. Each one
would change behaviour or is too large for a cleanup pass. Grouped by why it was skipped.

### 7a. Would change behaviour: decide first, then do

- [ ] **One machine-header builder.** Three places wrap headerless machine code:
      `convert::add_machine_header`, serial `transfer::build_put` (the `--start-address`
      branch) and `transfer::build_disk_put`. They have drifted:
      - Default run address: serial uses a flat `0xFFFF`, while convert and disk use
        `(start & 0xFF0000) | PC1600_NO_AUTORUN` on the PC-1600 (keeping the bank).
      - Address-range checks: convert checks 16/24 bits per device, disk checks 24 bits
        only, and serial checks nothing.
      - Payload-length limit: in convert, and again in `wav::from_image`.

      Fix: put the per-device facts on `registry::Device` (`max_addr()`,
      `no_autorun_run(start)`, `max_payload()`) and have both `transfer` paths call
      `add_machine_header`. Needs a decision on serial PC-1600's default (keep the bank or
      not) and on which error texts survive.
- [ ] **PC-1600 tape polarity.** `wav/pc1600.rs` decodes the whole signal in both
      polarities and keeps the better one. Choosing the polarity from the leader
      (`find_steady`) would halve the work, but could change which recordings decode;
      re-verify against the tape matrix (`dev/tape-matrix` in Calc-U-1600) first.
- [ ] **C ABI error text.** `sharpdx-ffi`'s `lib.rs::finish_bytes` and `wav.rs::fail` set
      the message with `to_string()` (top-level error only), while `disk.rs::fail` uses
      `{e:#}` (the full context chain). One `fail_with(e, code_fn)` would unify them, but
      the message text that C callers see would change.
- [ ] **Serial `put --format ascii`.** `transfer.rs` claims to be the one place that
      decides what `--format` means, but for serial the "headerless ASCII BASIC +
      `--format ascii` → send line by line" rule lives in `put_cmd::run_put`, and
      `build_put` relies on the caller having intercepted it. Disk already models this as
      `PutKind::AsciiListing`. Fix: a `PutKind` for serial line-by-line sending, with
      `run_put` dispatching on `kind`.
- [ ] **"Can this go on tape?" policy.** `wav_cmd::tape_files_from` rejects
      Text/Raw/AsciiListing/Variables itself; `wav::from_image` partly does too. Letting
      `from_image` own it would change the error wording.

### 7b. Too large for a cleanup pass

- [ ] **C ABI WAV handle.** `sde_wav_count`, `sde_wav_decode` (per index) and
      `sde_file_info`/`sde_file_kind` (via `info::classify`) each run a full `wav::decode`
      on the same buffer. A host that counts, fetches every file and asks for info runs
      N+2 full decodes, which takes seconds and hundreds of MB on a long recording. Fix:
      `sde_wav_open` → handle, `sde_wav_get(h, i)`, `sde_wav_free(h)` (or one call that
      returns every file). This is a C API addition, so Calc-U-1600 needs updating too.
- [ ] **Decoder passes.** `wav/pc1500.rs` and `wav/pc1600.rs` each build their own
      edge-difference vectors (pc1600 twice, once per polarity, plus strided copies), and
      the two decoders run one after the other. Since samples stream (no copy of the
      recording), these vectors are most of the remaining decode memory: a 24 KB
      PC-1500 tape (30 min, 171 MB mono WAV) peaks at 466 MB, about 300 MB of it edges.
      The PC-1403 decoder (`decode_runs` via `pc1403::RUNS`) now builds the same `d` and
      sweeps it a third time. Fix: compute `d` once (a PC-1600 cycle is
      `d[i] + d[i+1]`), and optionally run the sweeps under `std::thread::scope`.
- [ ] **Channel selection.** `wav/riff.rs` picks the loudest channel with
      2·channels + 1 passes and re-matches the sample format per sample. Fix: one pass
      accumulating sum and sum-of-squares for all channels, with the format `match`
      hoisted out of the loop.
- [ ] **Encoding cost.** `wav/encode.rs` grows its `Vec<f32>` without reserving, calls
      `sin` + `tanh` per sample, and `riff::write_pcm16` then copies everything into a
      second buffer (about 6 bytes resident per sample, ~1.3 GB peak for a 64 KB PC-1500
      file). Fix: a one-cycle lookup table for the shaped wave, capacity reserved from
      the exact duration, and `i16` written straight into the WAV buffer (or streamed to
      the file). Output must stay byte-identical, or be re-verified with CLOAD.
- [ ] **Dry runs that synthesize the tape.** `wav_cmd::write_tape` encodes the whole WAV
      even with `--dry-run` just to report seconds, and `run_play`'s dry run calls
      `encode_samples` for the same reason. Fix: a duration-only mode in `Synth` (advance
      `t` without pushing samples), then return early on dry run.
- [ ] **One `-f wav` decision for `get`.** Serial and disk `get` carry
      `format: Option<Format>` and `tape: Option<TapeOptions>` side by side and branch
      internally; `put` and `convert` branch in `main.rs`. Fix:
      `enum GetOutput { Host(GetSpec), Tape(TapeOptions) }` built once in `main.rs`, plus
      a shared `wav_cmd::write_image_as_tape(...)` for the near-identical serial and disk
      tape branches. This also removes the hand-written `--skip-header`/`--raw` +
      `-f wav` checks.
- [ ] **Parallel file classifiers.** `detect::Content`, `info::FileKind`,
      `transfer::DiskFileKind` and the C ABI's `SdeContent` each classify files, and
      `Content` is a content × device cross-product (hence the `unreachable!` in
      `detect.rs`). Unifying them is an architectural change.
- [ ] **Header magic and type-byte tables.** `info::header_magic` re-implements
      `header::find`'s magic matching (`01 ?? "COM"`, `FF 10 00 00`, the leading-`00`
      skip), and each file-type ↔ byte mapping is written once per direction (header.rs
      `ce158_file_type`/`build_ce158`, `pc1600_file_type`/`build_pc1600`, and again in
      both tape codecs). Fix: `header::magic_at(data)` plus one `const` table per format,
      searched both ways. These tables are format-critical, so this needs careful
      round-trip tests.

### 7c. Not worth it on its own (pick up when touching the code anyway)

- [ ] `info::describe` analyzes a tape's first file twice (`wav_summary` → `analyze`,
      then `tape_file_details` → `describe` → `analyze`). It is cheap (≤ 64 KB) but needs
      the image and `Analysis` passed down.
- [ ] The 16-bit byte-sum checksum is inlined in `get_cmd` and exists as
      `wav::pc1500::sum16`. It is one line, and sharing it couples serial and tape code.
- [ ] `fixture()` / `fixture_dir()` / `sde(dir, args)` are copied across the integration
      tests. A `tests/common/mod.rs` would need `#[allow(dead_code)]`, and each helper is
      about 3 lines.
- [ ] The tokenize pipeline copies the listing about 4 times (`text::decode_bas_listing`,
      `normalize`, trim, `convert::expand_all`). Inputs are ≤ 64 KB.
- [ ] `floppy_image.rs` clones each side's ~200 KB hex block when parsing and builds
      ~4096 small `String`s per side in `format_addressed_hex` when writing. This could be
      `&str` plus writing into `out` directly.
- [ ] `detect.rs` decodes the whole file to CP437 twice in order to examine at most 5
      lines. It could walk lines over the bytes lazily.
- Kept on purpose: `PocketDevice::supports_flow_control` (an alias of
  `is_pc1600_family`, but it states intent at the call site).

## 8. Code-quality follow-ups (skipped by the 2026-12-04 `/simplify` pass)

The second simplify (since tag `simplified`, commits `677d271`, `4df944a`) left these
alone, for the same reasons as §7.

### 8a. Would change behaviour

- [ ] **Two answers to "has a serial port".** `get` without `-d` picks the first
      computer with `!matches!(d, DeviceArg::Pc1403)` (main.rs), while
      `link::get_route` asks `links_for(d).contains(&Link::Serial)`, which follows the
      `link` setting. Use the second in both places.
- [ ] **`get` works out the emulator socket itself** (main.rs, the `Pc1500emul` /
      `Pc1600emul` arms) instead of `link::route(d, Some(Link::Emulator), …)` as `put`
      does. Its error texts would change.
- [ ] **Disk `put` of a PC-1403 listing** (`transfer::build_disk_put_pc1403`) decodes
      with `decode_host_text` (UTF-8 only, BOM stripped). `convert::tokenize_listing`
      (used by `convert`, tape `put` and `info`) uses `decode_bas_listing` (CP437
      fallback, CR/CRLF, trailing `1A`). Switching makes disk `put` accept what the others
      do.
- [ ] **"Damaged PC-1403 tape image" texts.** `pc1403::tape::read` now serves convert,
      transfer and `disk::from_tap`. `paths::strip_tape` ("{path} is a damaged …") and
      `wav::pc1403::{from_tap, schedule}` (`TapeError`, "PC-1403 tape image: …") still
      word it their own way.
- [ ] **`sde config pick port|audio.*`** asks `serial::usb_serial_ports()` and
      `audio_out::device_names()` directly. `link::RealProbe` would do (and is what setup
      uses), but it turns a listing error into an empty list ("nothing to choose from").
- [ ] **`computer_from_key("pc1600emul")`** can only be reached from an old settings
      file's `device` line. Drop it once such files can no longer be around.

### 8b. Too large for a cleanup pass

- [ ] **Audio devices listed twice.** `link::audio_device` lists them (`device_names`),
      then `Input::open` / `Output::open` list them again to find the one by name (slow
      on ALSA). Fix: the route keeps the `cpal::Device` it matched.
- [ ] **Header family type.** `ParsedHeader.device` / `BuildHeader.device` are
      `registry::Device`, but a serial header is only CE-158 or PC-1600: seven
      `Pc1403 => unreachable!` arms and one `panic!` (header.rs, detect.rs, info.rs,
      put_cmd.rs, paths.rs, wav/mod.rs). Fix: `header::Family { Ce158, Pc1600 }`.
- [ ] **Computer facts on `registry::Device`.** `has_ce140f`, `has_disk_drive` and `keyword_set` are there; names
      and keys (`decide::computer_name`, `computer_key`/`computer_from_key`, `DeviceArg::scope`), default links and
      emulator socket (link.rs) and the setup options are not. Fix: `Device::ALL`, `name()`, `key()`, `links()`, …
- [ ] **One file-form wrapper per computer.** "CE-158 header, PC-1600 header or PC-1403
      tape image" is decided branch by branch (convert.rs `tokenize_listing`, paths.rs
      extension/tag picks, transfer.rs). Fix: `wrap_basic(device, name, payload)` next
      to `add_machine_header`, with the extension and description beside it. Pairs with
      the §7a machine-header builder.
- [ ] **The PC-1403 `PRINT#` rule** ("blocks, no end mark: complete when the signal
      ends") is written in `wav_cmd` and in `wav::live::waits_for_end`. Fix:
      `TapeFile::open_ended()` (and `set_name()` for the name inside the image).

## 9. From the 0.9.0 cleanup (2026-12-08)

- [ ] `sde put X.tap --run-address …` asks for `--start-address` too, although the tape carries its load address.
- [ ] The tree is not rustfmt-clean; nothing checks it.
- [ ] To decide: compatibility code (`pc1600emul.port`, the `yes` key, `computer_from_key("pc1600emul")`, floppy
      format versions 1–2): drop any in a release? sde is public.

## 10. Code-quality follow-ups (skipped by the 2026-12-18 `/simplify` pass)

### 10a. Would change behaviour: decide first, then do

- [ ] **`convert tape.wav -f ascii|binary`** ignores the format without a word.
- [ ] **`del` with several targets** deletes host drive files while it still parses the later ones.
- [ ] **`wav::read_samples`** has no caller left, but is public in 1.0.0: deprecate, remove in 2.0.

### 10b. Needs a design first

- [ ] **One encoder for all targets.** `paths::run_convert`, `transfer::build_put`, `build_disk_put` and
      `wav_cmd::tape_files_from` each turn an input into what the target takes, and treat an existing header with
      `--start-address` differently (an error, or ignored over serial). `tape_files_from` belongs into `sharpdx`.
- [ ] **`convert` reads an input two or three times** (`convert_file`, `tape_source`, `paths::run_convert`). `put`'s
      `wav_cmd::Source` could serve it.
- [ ] **Module boundaries.** `main.rs` still holds the bodies of `get`, `put` and `convert`; `paths.rs` the `convert` verb;
      `disk_cmd.rs` matches floppy or host drive in four places.
- [ ] **One dialect type for the SC61860 computers.** `pc1360::basic` (with its `kanji: bool`) beside
      `pc1403::basic::Dialect`: callers branch, and the line loops of `tokenize_as` are nearly the same.

### 10c. Not done here

- [ ] Shared helpers for the ROM tests (`tests/pc1401.rs`, `pc1403.rs`, `pc1421.rs`) and for running `sde` in
      `crates/sde/tests`; one `make_fixtures.py` for the PC-1401 and PC-1421 (needs the Calc-U harness to check).
- [ ] `release.yml` runs `cargo test --release` without `--target`, so every job compiles the dependencies twice.

## 11. Found with the GUI (2026-12-19): recorded, not fixed yet

The first two are in `sde` 1.2.0 as of commit 170f2db. The PC-1360 files they name were in `~/Downloads` and are gone
(2026-12-23): record or make them again.

- [ ] **A PC-1360 cassette WAV is not recognized.** `CHANGER1360-play.wav` (48 kHz, 16-bit, mono, 39.6 s, -16.3 dBFS)
      should be seen as a PC-1360 file; `convert` and `info` both decode 0 files. Cause not looked into.
      `CHANGER1360.tap` beside it, `CSAVE M` of `CHANGER` (ID 76, load 8030, 2957 bytes), is read correctly.
- [ ] **`info` and `convert` word the same failure differently,** in the current build too. `info`: "no PC-1500 / PC-1600
      tape signal found", which leaves out the SC61860 computers. `convert` and the GUI: "no PC-1500 (CE-150),
      PC-1600 (CE-1600P) or PC-1403 tape signal found in the WAV file", which leaves out the PC-1360. One message for
      both, naming every computer whose tapes are read.
- [ ] **A `.ce140f.bin` is refused on a drive.** `sde convert prog.ce140f.bin host:~/s3:` fails: "name longer than 8
      characters", because the tag counts as part of the name. The manual (21.3) says such a file is stored unchanged, and
      `sde` writes these names itself. Likely fix: drop the tags `.pure`, `.ce158`, `.pc1600` and `.ce140f` for the name
      on the disk, as `convert` does for its other outputs.
- [ ] **A listing off a drive is reported as tokenized.** `sde convert P.floppy.yaml:0:A.BAS dir/` writes the listing
      `A.bas`, and says "tokenized BASIC (PC-1403), 11 bytes"; the GUI's preview says the same. Cause: `plan_off`
      (`disk_cmd.rs`) names the content it read (`x.content.term()`), not the form it wrote.
- [ ] **A dry run of `put` names the file as the target:** "would send 31 bytes to globe.bas" (`put.would-send` in
      `messages.txt` gets the input file). The GUI shows it under "Dry run" too.
- [ ] **A text file picks the wrong computer:** `sde put t.txt` with the setting `device = pc1403` goes for the PC-1403 and
      then fails, although only the PC-1600 takes text.
- [ ] **A listing with `99999` lines sent as text loads only its first program:** the PC-1600 ends the load at `99999`.
      Tokenized, all programs arrive. `put -f ascii` should say so. Seen with `39-ZEICH.BAS` (three programs).
- [ ] **Wish, not specified:** the GUI's source list grays out files that are no Sharp files at all. Today a PDF is
      "Binary data, no header" that "needs address", like machine code without a header.
- [ ] **Messages name a computer as the code does:** "Converted hello.bas -> hello.bbas (tokenized, Pc1500)", which should
      be PC-1500. `paths.rs`, `get_cmd.rs` and `convert.rs` pass `format!("{:?}", device)` instead of `computer_name`. The
      manual (four examples) and `docs/formats.md` show the old form. The GUI shows it too.
- [ ] **`sde config set` can empty `~/.sderc`:** `Config::set` and `Config::unset` (`config.rs`) take a file they cannot
      read for an empty one (`read_to_string(…).unwrap_or_default()`) and then write it with the one key. One byte that is
      not UTF-8 is enough. Found by reading the code. The GUI's `Config::change_file` reports the error instead.

Not checked yet, from the GUI's build plan and the design of the detection:

- [ ] **Put and Get in the GUI with real hardware**, over a cable and over audio; the tests use a pseudo-terminal and
      made-up devices.
- [ ] **Settings:** the test tone and the input level with a real audio device.
- [ ] **Installation** on a real Windows and on a Linux desktop, there also with a serial port and sound.
- [ ] **The icon** is a proposal: to be confirmed.
- [ ] **Settings and the transfer states** are drawn in light only.
- [ ] **`CLOAD` on a real PC-1403H** of a WAV recorded by the emulator, through EAR (level and polarity).
- [ ] **Output levels:** whether the CE-126P, CE-150 and CE-1600P differ (`-v` shows it); it only matters for the warnings.

## 12. Ideas for further work (2026-12-21): recorded, not designed

- [ ] **PC-1460 and PC-1261 on real hardware.** Checked with their ROMs in Calc-U (keywords, tapes both ways), not yet on
      the machines, nor the Sharp Pocket Interface with a PC-1460. Whether the PC-1261's `CSAVE` writes its simulation
      programs (lines starting with `#`) is not known.
- [ ] **The PC-1460's serial port** (`LOAD` and `SAVE` without a file name, by default `1200,N,8,1,A,C,&1A`) is not a link of
      `sde`: to be decided.
- [ ] **Use the `CASSETTE` signal of Calc-U-Audio** (the Sharp Pocket Interface's USB sound card) to write perfect WAV files:
      the event says when the Sharp switches the cassette on and off, so a recording can start and end exactly there. See
      `Specification.md` §6.5 (event 41) and §7.4 in Sharp-Data-Exchange-Hardware. The event doesn't say whether the Sharp
      reads or writes.
- [ ] **A program catalog as another source for Put and Convert** (GUI). If the source folder has a top-level catalog file,
      the source side switches from the files view to a catalog view: browse the programs, select one, put it to the
      device, then read its full instructions there.
      - The catalog lists every program: its purpose, its usage, possibly a screenshot, and the path to its `.bas`, `.bin` or
        `.asm` file. The instructions may be a Markdown file of their own that the catalog points to and `sde` renders.
      - First collection to serve: `~/Development/sharp/PC-1600/PC-1600-Material/Basic` (about 250 programs). It has
        `programs.md` (the packages), one `.md` with a table of programs per package, and full instructions for a few
        programs (e.g. `atlantis/atlantis.md`). A first catalog could be generated from these.
      - To decide: the format (YAML, XML or Markdown) and the file's name; how a `.asm` gets assembled (`cuasm`), or whether
        its `.bin` is listed; whether the CLI gets the catalog too.
      - Parked on 2026-12-22 until the GUI has its single Transfer page:
        [Catalog-Handover.md](docs/gui-design/Catalog-Handover.md) has the findings and the design prompt.
      - The format is decided: its specification, schema and checker are in the sibling repository
        `Vintage-Catalog-Browser`, `docs/program-catalog/catalog-format.md`.
- [ ] **The emulator's mounted media as targets** (2026-12-24; assessed by reading the code of both repos, nothing tried).
      With the emulator as the target, offer the media its machine has mounted: `X:` on a PC-1600, `S3:` (host drive),
      perhaps `S1:`/`S2:`. It saves the long way of today: start the emulator, initialize and save a floppy image, fill it
      with `sde`, insert it again. Feasible; most of the work is in Calc-U. Do `S3:` and `X:` first.
      - **`S3:` is easy:** a live host folder, which `sde` already writes to. The emulator only has to report the folder (its
        control state has it). Until then, pointing `sde` at the mounted folder already works.
      - **`X:` always goes through the emulator,** also when the floppy is a `.floppy.yaml` on disk: Calc-U reads the file
        once at insert and autosaves the whole image after the machine's next write, so a change made to the file by `sde`
        would not be seen and then be overwritten. In-memory and on-disk floppies are thus the same case.
      - **How:** `sde` reads the image with its revision number, adds the files with its existing code (formatting the side
        if needed) and sends it back; the emulator refuses if the revision has changed or the drive is running.
      - **Missing in Calc-U, a channel that answers:** today a file is handed over through macOS, without a reply. A small
        local socket: list media, read image, replace image. Not the harness attach (test builds, POSIX only, full remote
        control) nor the debugger port (one client, which VS Code would take). Not for the Web version.
      - **Missing in Calc-U, a command that replaces a disk's content in place:** `media.open-file` swaps the disk, which goes
        back to side 0 and loses its name and file. Autosave then writes an on-disk floppy as usual.
      - **To test on the running machine:** `LOAD`, `SAVE` and open files after a replacement. The ROM rereads the FAT when the
        drive signals "disk changed" (the emulator raises that at insert); with files open it gives error 163 if the FAT
        differs. The commented CE-1600P ROM (bank 5, `518FH`) marks a bug in a "disk changed" reread path.
      - **`S1:`/`S2:` later, if missed:** a RAM disk has its own geometry (boot sector, cluster size, end mark `FF`), which
        `diskfs` doesn't know, and it means writing into the running machine's module RAM; what the ROM caches there is
        not checked.
      - The PC-1403's CE-140F has the same disk format and drive interface in Calc-U, so it should mostly come along.

## 13. PC-G850 and PC-E500 tapes are taken for a PC-1600's (2026-12-23)

- [ ] Both families use the PC-1600's tape signal and 48-byte header, with another header block before the program
      ([Supported-Machines.md](docs/Supported-Machines.md)). `convert` turns a PC-G850 WAV into the useless line `65280`
      without an error; a PC-E500 WAV stops with "malformed payload", but is named a PC-1600 tape. Recognize both and
      refuse them by name until they are supported. Seen with sde 1.3.0 and WAVs made by PocketTools' `bin2wav`
      (`-p G850`, `-p E500`), not with recordings of the machines.
