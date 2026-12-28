# Changelog

One or two lines per release; the Manual, README and library.md describe the current version. From 1.0.0 on, a breaking
change (C ABI and Rust API included) raises the major version. The `release` command
([ReleaseIt](https://github.com/tinue/ReleaseIt)) uses a version's section as its GitHub release notes.

## [Unreleased]

## [1.7.1] - WIP

## [1.7.0] - 2026-12-28
- **PC-1500 in Calc-U-1600:** the setup asks for `SETCOM 2400`, the CE-158's maximum, and sde sends at that speed, so
  that the progress shows how far the load is.
- **Calculated line numbers on the PC-1600** (`GOTO 20+10*P`, `RESTORE 10+P`) no longer stop with `ERROR 1`. A line
  number after `ELSE` is stored as the ROM does it.

## [1.6.0] - 2026-12-26
- **Files on the PC-1600's own drives:** `sde put`, `get`, `dir` and `del` with `S1:`, `S2:`, `X:` or `Y:`, any number
  of files of any kind, through a program sde sends to the PC-1600. `sde get X:NAME` no longer means drive X: of Windows.
  In the desktop application: "SDE Manager" under Channel, also with Calc-U-1600.
- **Desktop application, a filter for files:** type `DWX.*` or `*.BAS, *.BIN` under the list, in place of "All files".
- **Desktop application:** drive X: is started and stopped under Channel, like the SDE Manager. Only what the chosen
  channel needs is shown, and buttons that are off are easier to tell. The port row fits the smallest window (macOS).

## [1.5.1] - 2026-12-26
- **cuasm 1.5.0:** assembly sources with `SC61860.inc`, one include for every SC61860 model. **Breaking for sources:**
  some ROM names in the built-in includes of the PC-1401, PC-1421, PC-1261, PC-1360 and PC-1475 changed (`INP_KEY` is
  `WAIT_KEY_DISP`; the others are in [its changelog](https://github.com/tinue/Calc-U-Asm/blob/main/CHANGELOG.md)).

## [1.5.0] - 2026-12-25
- **cuasm 1.4.0:** assembly sources for the PC-1475 (`.machine pc1475`, `.mem1` and `.mem2` for its RAM cards).

## [1.4.0] - 2026-12-24
- **Eight more computers:** PC-1450, PC-1425, PC-1475, PC-1350, PC-2500, PC-1250 (also PC-1250A, PC-1251, PC-1255),
  PC-1245 and PC-1253 (also PC-1252): BASIC, machine code and tapes, and disk files for the PC-1425 and the PC-1475.
- **PC-1600 abbreviations** (`P.`, `S.` for `SAVE`) are expanded. On the PC-1500, `REM Vers. 2` and `STEP.1` no longer
  turn into other keywords.
- **The desktop application has one screen,** From · Channel · To, in place of Convert, Put and Get. It also loads files
  into the running Calc-U-1600 (macOS). The C library answers what goes where, and the `sde` command for it.
  It also has pictures of the PC-1261, PC-1350 and PC-1475, and lists the files of subfolders.

## [1.3.0] - 2026-12-22
- **PC-1460 and PC-1260, PC-1261, PC-1262** (`-d pc1460`, `pc1261`): BASIC, machine code and tapes, and disk files for the
  PC-1460. `-d` also takes `pc1403h`, `el5500ii`, `el5500iii` and `el5510`.

## [1.2.0] - 2026-12-21
- **`sde printer`** shows what a PC-1403, PC-1401, PC-1402 or PC-1245 to PC-1262 prints, through the Sharp Pocket Interface
  (a prototype).
- **Disk drive of the Sharp Pocket Interface:** `put` and `get` use it for a PC-1403 or PC-1360 while it is plugged in
  (`LOAD "X:SUM"`, `SAVE "X:FILE"`), and **`sde drive`** serves a host drive or a floppy image as `X:`, as does Convert in
  the desktop application (`sde_io_serve` in the C library).
- **Tape hints** ask for the audio cable only with a Sharp cassette interface: the Sharp Pocket Interface is a sound card.
- **Desktop application** for macOS, Windows and Linux: Convert, Put and Get in a window, with the settings of `sde`.
- **`convert --dry-run`** names every file it would write and which it would replace.
- **`.asm` sources:** `--start-address` and `--run-address` change the header, `convert -f wav` and `-f tap` write a tape,
  and `-f binary` assembles onto a floppy side or a host drive.
- **`put --start-address`** with a file that has a header sends it with the new addresses; it was ignored.
- **PC-1401, PC-1402 and PC-1421:** `convert` writes their machine code as a `.tap`; `-f binary` or the setting `machine-file`
  (`pc1401.machine-file = ce140f`) writes a `.ce140f.bin`, which keeps the run address.
- **Run address of a `.ce140f.bin`:** `sde_file_info` reports it, and `cuasm_assemble` returns this file, no longer a
  `.tap`, for a PC-1403, PC-1401, PC-1421 or PC-1360 source, with `.entry` in it.
- **Errors have codes:** `sde_last_error_code()` names the error (`disk.not-found`); the library's texts no longer name
  `sde`'s options. **Breaking for Rust callers:** errors and notes are `sharpdx::Error` and `Message`, not text.

## [1.1.0] - 2026-12-18
- **Formats Manual** (`docs/formats.md`): how the PC-1500, PC-1600 and PC-1403 write a program to tape, serial and
  floppy (headers, checksums, the ROMs' own bytes), and how Sharp-Data-Exchange converts between its files.
- **Tape images for the PC-1500 and PC-1600:** `convert -f tap` writes the `.tap` of any program or WAV (all three
  machines), and a PocketTools PC-1500 or PC-1600 `.tap` converts, plays, goes onto a disk and shows in `info` as its WAV does.
- **PC-1360, PC-1365 and their K models** (`-d pc1360`, `pc1360k`, `pc1365`, `pc1365k`): tokenizing, tape images, WAVs,
  CE-140F disk files and autodetection as for the PC-1403, byte for byte as its ROM writes them; `SDE_DEVICE_PC1360`.
- **`put` and `get` only talk to the pocket computer; `convert` writes floppy sides (`0`, `1`) and host drives
  (`host:<folder>:`, `host:`).** PC-1403/1360 machine code becomes `.ce140f.bin` with its run address; `--clean` is gone.
- **PC-1401, PC-1402 and PC-1421** (`-d pc1401`, `pc1402`, `pc1421`): tokenizing as their ROMs do, the PC-1421's
  financial keywords, `n` and `i` included, and autodetection; `SDE_DEVICE_PC1421`.
- **Settings for one computer** (`pc1600.format`) also count when `put` or `get` finds the computer itself, without `-d`.
- **A link the computer doesn't have** (`link = serial` and a PC-1403) is an error; `convert hello` reads `hello`, no
  longer `hello.bas`.
- **`pc1500a` is only another name for `pc1500`**, as `pc1402` is for `pc1401`: `pc1500a.port` and the like are refused
  with the name to use (in `~/.sderc`: a warning, and the line is ignored).
- **Floppy images with `menu-sort`**, as the current emulators' bundled disks have it, are read again.

## [1.0.0] - 2026-12-14
- **First stable release:** the C ABI and the Rust API stay compatible within a major version (library.md, *Versioning
  and ABI stability*). `sde` and the library themselves are unchanged against 0.9.5.
- **cuasm 1.0.0:** `&7C` in an `.asm` source gives the error that names the cuasm form, `0x7C`.

## [0.9.5] - 2026-12-13
- **cuasm 0.9.5:** the built-in includes are reviewed and have many more names. **Breaking:** some names are replaced or
  have a corrected address; cuasm's changelog lists them.

## [0.9.4] - 2026-12-12
- **cuasm 0.9.4:** the built-in PC-1600 includes have corrected descriptions of `LWIDTH` and `CGSET80`.

## [0.9.3] - 2026-12-11
- **cuasm from Calc-U-Asm itself:** the Rust crates' cuasm dependency is `https://github.com/tinue/Calc-U-Asm`; the mirror `Calc-U-Asm-sha1` is gone.

## [0.9.2] - 2026-12-11
- **Each machine by name:** with cuasm 0.9.2, `.machine` names each model (`pc1401` … `pc1421`, `pc1500a`) and
  takes a list; `sde convert/put X.asm` and `cuasm_assemble` make the one file they all load.

## [0.9.1] - 2026-12-09
- **Built-in includes:** an `.asm` that includes its machine's ROM names (`.include "PC1600.inc"`, `PC1500.inc`,
  `PC1403.inc`, …) assembles without `-I` and without the SDK: cuasm 0.9.1 holds them; a file of that name beside
  the source or in a `-I` folder still wins.

## [0.9.0] - 2026-12-08
- **Hints:** `put` and `get` say what to set up, connect and type on the pocket computer (`--no-hints` / `hints`
  replace `--yes`); `put` names the load address and shows an `.asm` source's `.usage` lines.
- **Assembly sources:** cuasm 0.9.0 writes plain bytes only; sde adds the header itself (`sharpdx::loadable`).

## [0.4.6] - 2026-12-08
- `sde convert/put X.asm` assemble a cuasm source into the file its `.machine` loads; C library: `cuasm_assemble`.

## [0.4.5] - 2026-12-08
- C library: cuasm 0.6.0, so the undocumented LH5801 vector calls `vej 0xF8` … `0xFE` decode as instructions.

## [0.4.4] - 2026-12-08
- C library: cuasm's disassembler (`cuasm_decode`, feature `asm`). Licence GPL-3.0-or-later; the source is a Cargo
  workspace of `sharpdx`, `sharpdx-ffi` and `sde`.

## [0.4.3] - 2026-12-07
- `get` through the audio input shows the bytes received so far. Licence GPL-3.0 (was Polyform Noncommercial).

## [0.4.2] - 2026-12-05
- Library and C ABI: the PC-1401 and PC-1402.

## [0.4.1] - 2026-12-04
- Fixed: tapes played on outputs with a long buffer (PulseAudio / PipeWire) lost their end.

## [0.4.0] - 2026-12-04
- **Zero options:** sde decides the computer, link and port itself, and every option is a setting (`sde config`).
- **PC-1403:** cassette WAVs both ways, `get` through the audio input, and CE-140F files on floppy images.

## [0.3.8] - 2026-12-01
- Floppy images version 3 (Calc-U's CE-1600F and CE-140F); C ABI disk rename, attributes and format.

## [0.3.7] - 2026-11-30
- Fixed: listings with their statements lined up in a column are recognised as BASIC.

## [0.3.6] - 2026-11-30
- **PC-1403 BASIC** and its `.tap` tape images; the keyword table comes from Sharp-BASIC-Ref (a git submodule).

## [0.3.5] - 2026-10-10
- The PC-1600 uses RTS/CTS by default again; `--no-flowcontrol` replaces `--flowcontrol`.

## [0.3.4] - 2026-10-07
- Fixed: PC-1600 `MODE` tokenizes again (the table had `MOOE`).

## [0.3.3] - 2026-10-04
- **Cassette WAVs** for the PC-1500 (CE-150) and PC-1600 (CE-1600P), read and written; `put` to a host folder.
- One file-naming convention everywhere (tokenized BASIC is `.bbas`, was `.bbin`).

## [0.3.2] - 2026-09-30
- A PC-1600 header picks `pc1600` for `put`; `pc1600emul` uses `calcu1600-rs232c.serial` (Calc-U-1600 0.7.0).

## [0.3.1] - 2026-09-27
- `sde info`, and `convert` adds or strips machine-code headers; C ABI `sde_file_kind`, `sde_file_info`.

## [0.3.0] - 2026-09-22
- macOS builds require macOS 15.8 or later.

## [0.2.3] - 2026-09-22
- Calc-U-1600 floppy images (`dir`, `get`, `put`, `del`, C ABI `sde_disk_*`); plain text is a content type.

## [0.2.2] - 2026-09-20
- The PC-1600 paces instead of using RTS/CTS (`--flowcontrol` opts in); fixed: `get --raw` lost 16 bytes.

## [0.2.1] - 2026-09-19
- Release libraries without the serial transport; features `serial` and `cli`.

## [0.2.0] - 2026-09-18
- PC-1500 Reserve Area and Variables for `get` / `put`; `install.sh`.

## [0.1.5] - 2026-09-18
- **`sde get` / `sde put`** over serial (PC-1500, PC-1500A, PC-1600, Calc-U-1600); `~/.sderc`; `#SEGMENT`.

## [0.1.4] - 2026-09-16
- Fixed: PC-1600 keyword table (`PEEK`, `POKE`, `CALL`, `DEV$`, `COM$`; no `PROTOCOL`).

## [0.1.3] - 2026-09-11
- Fixed: `'` works like `REM`; release script fixes.

## [0.1.2] - 2026-09-11
- Fixed: Windows archives' `lib/native-libs-windows.txt`.

## [0.1.1] - 2026-09-11
- Platform line endings (`--eol`, an `SdeLineEnding` argument in the C ABI); signed and notarized macOS builds, `.pkg`.

## [0.1.0] - 2026-09-08
- First version: `sde convert` tokenizes and de-tokenizes PC-1500 / PC-1600 BASIC; the C library `libsharpdx`.

[Unreleased]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.7.1...HEAD
[1.7.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.7.0...v1.7.1
[1.7.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.5.1...v1.6.0
[1.5.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.5...v1.0.0
[0.9.5]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.4...v0.9.5
[0.9.4]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.3...v0.9.4
[0.9.3]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.6...v0.9.0
[0.4.6]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.5...v0.4.6
[0.4.5]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.4...v0.4.5
[0.4.4]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.8...v0.4.0
[0.3.8]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.7...v0.3.8
[0.3.7]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.2.3...v0.3.0
[0.2.3]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.1.5...v0.2.0
[0.1.5]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/tinue/Sharp-Data-Exchange/releases/tag/v0.1.0
