# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). This project may contain
breaking changes in every release, major or minor, until version 1.0.0 is reached
(the C ABI and the Rust API included); from 1.0.0 on it follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The `release` command ([ReleaseIt](https://github.com/tinue/ReleaseIt)) reads the section for the version being released and uses it as the
GitHub release notes, so keep entries user-facing.

## [Unreleased]

## [0.9.0] - WIP

### Added

- `put` and `get` say what to do on the pocket computer, for the computer, link and file at
  hand: the setup commands (only the side the transfer uses: `SETDEV U1,CI,CO`; on the
  PC-1600 `SETCOM`, `INIT`, `OUTSTAT`, `RCVSTAT` for a `put`, `SNDSTAT` for a `get`), what to
  connect (CE-158X, USB/UART cable, Calc-U-1600, cassette interface), and what to type
  (`CLOAD`, `CLOADa`, `CLOADM`, `CLOADr`, `LOAD "COM1:"`, `BLOAD "COM1:"`, `CLOAD M`,
  `CSAVE` …). A `put` then waits for Enter, on every link. Floppy images and host folders
  get no hints.
- Setting `hints` (default `true`, per computer), and `--hints` / `--no-hints`.
- PC-1403 machine code: a tape `put` takes `--run-address` (it was refused) and, for an
  `.asm` source, its `.entry` (with cuasm 0.9.0), as the start for the hint after playing:
  "To start it, type CALL &XXXX". Neither goes on the tape, which has no run address.
- An `.asm` source's `.usage` lines (cuasm 0.9.0) say how to start the program, with values
  filled in (`.usage "X=[number of passes]: CALL &{ENTRY},X"`); `put` shows them after
  sending or playing, on every computer, in place of the PC-1403's `CALL` line.
- `put` of machine code names where it is loaded: "Sent 211 bytes to … (pc1500), loaded at
  &40C5"; tape files are described with their load address too.
- Rust: `sharpdx::loadable` makes the file a machine loads (PC-1403 `.tap`, CE-158 file,
  PC-1600 file) from an assembled program's plain bytes.

### Changed

- `-y` / `--yes` and the setting `yes` are gone: `--no-hints` (or `hints = false`) sends at
  once, without hints or waiting. A `yes` in `~/.sderc` is still read, as the reverse of
  `hints`, with a warning. `sde config` no longer asks about it.
- The documentation describes the current version only: the Manual's appendix "changes
  from 0.3.x" is gone (this file keeps them, under 0.4.0).
- `sde convert/put X.asm` and the C library's `cuasm_*` functions use cuasm 0.9.0.
- cuasm 0.9.0 writes the plain bytes only (`cuasm -f load` is gone): sde makes the loadable
  file of an `.asm` source itself, with the same bytes as before. `sde convert X.asm` is now
  the way to get the `.tap`, CE-158 or PC-1600 file. cuasm no longer depends on sharpdx.
- C library: `cuasm_assemble` still answers `"formats"` and `"name"` with the loadable
  files, now made by the library; its answer has cuasm's new `"program"` (`.machine`,
  `.cpu`, `.entry`, `.usage`, the outputs).

## [0.4.6] - 2026-12-08

### Added

- `sde convert X.asm` and `sde put X.asm`: an assembly source is assembled by the
  [cuasm](https://github.com/tinue/Calc-U-Asm) library into the loadable file of its
  `.machine` (`X.tap` for the PC-1403, `X.ce158.bin` for the PC-1500, `X.pc1600.bin` for
  the PC-1600), the same bytes as `cuasm -f load`. `convert` writes it, `put` sends it
  without writing it. `-I <dir>` and `--name` are passed to the assembler; diagnostics are
  printed as cuasm prints them, and on an error nothing is written or sent. On a floppy
  image or host drive an `.asm` file is still stored as text. See README, "Assembly
  sources".
- C library: `cuasm_assemble` and `cuasm_free` (feature `asm`): cuasm's assembler by
  request, a JSON request in and its JSON answer out (diagnostics, rendered messages, the
  files `cuasm` would write, as base64), sources read through a callback. See library.md,
  "Assembler".

### Changed

- The `asm` feature uses cuasm 0.7.0, with its loadable files; cuasm's sharpdx is this
  workspace's (one copy is compiled).

## [0.4.5] - 2026-12-08

### Changed

- `sharpdx-ffi`'s `asm` feature uses cuasm 0.6.0: the undocumented LH5801 vector calls `vej 0xF8` … `vej 0xFE`
  (F8, FA, FC, FE) decode as instructions with `undoc` set, flow `CUASM_FLOW_VECTOR`, instead of as data.

## [0.4.4] - 2026-12-08

### Added

- C library: the disassembler of [cuasm](https://github.com/tinue/Calc-U-Asm) 0.5.0
  (SC61860, LH5801/LH5803, Z80 with or without its undocumented instructions), behind
  the `sharpdx-ffi` feature `asm`: `cuasm_decode` decodes one instruction into a
  `cuasm_insn` (length, control flow, target, cuasm text, with names from a callback),
  `cuasm_version` gives cuasm's version. The header always declares them; the release
  archives' libraries are built with the feature. See library.md, "Disassembler".

### Changed

- License: sde and the library are now under the GNU General Public License, version 3
  or (at your option) any later version (previously version 3 only).
- Source layout: the repository is a Cargo workspace of three crates: `sharpdx` (the Rust
  library, `crates/sharpdx`), `sharpdx-ffi` (the C ABI, `crates/sharpdx-ffi`) and `sde`
  (the program, `crates/sde`). The C ABI, `include/sharpdx.h` and the file names
  `libsharpdx.a` / `libsharpdx.dylib` / `libsharpdx.so` / `sharpdx.dll` and `sde` stay
  the same. To build from source: `cargo build --release -p sde` for the program,
  `-p sharpdx-ffi` for the C library (was `--lib --no-default-features`). The static
  library is now built with link-time optimization, which makes it smaller.
- Rust library: the modules only the program uses moved to the `sde` crate (`paths`,
  `pocket_device`, `verbosity`, `serial`, `receiver`, `sender`, `get_cmd`, `put_cmd`,
  `wav_cmd`, `audio_out`, `audio_in`, `numfmt`, `disk_cmd`, `setup`, `decide::link` as
  `link`), and the library has no features any more (`cli`, `serial` and `audio` are the
  `sde` crate's). The C ABI is no longer a module of the library (`sharpdx::ffi`).

## [0.4.3] - 2026-12-07

### Added

- `get` through the audio input shows the bytes received so far on its status line
  (`Receiving BASIC program "NAME" … 17'000 bytes, 42.3 s`), grouped with the thousands
  separator of the system's region settings.

### Changed

- License: sde and the library are now under the GNU General Public License, version 3
  (previously Polyform Noncommercial 1.0.0), so commercial use is allowed as well.

## [0.4.2] - 2026-12-05

### Added

- Library and C ABI: the PC-1401 and PC-1402 (`SDE_DEVICE_PC1401`, `Device::Pc1401`),
  with their own keywords and characters, checked against their ROM; they read and write
  PC-1403 tape images. The `sde` command line does not offer them yet.

## [0.4.1] - 2026-12-04

### Fixed

- `put` through the audio output cut off the end of the tape on outputs with a long
  buffer (about 2 s on Linux with PulseAudio / PipeWire): the pocket computer loaded but
  never saw the end of the file and kept waiting. `put` now waits until the last sample
  has actually been played; `-v` shows the measured output latency.

### Changed

- `install.sh` installs `sde` to `~/.local/bin`, where `release` puts the signed
  binary, instead of `~/Applications`: one place, so no stale copy shadows the other.

## [0.4.0] - 2026-12-04

### Added

- **PC-1403 cassette WAVs** (library and C ABI): tapes of the PC-1403 / PC-1403H with a CE-126P are read and
  written next to the PC-1500 and PC-1600. Reading finds every file on a tape and returns only files whose every
  checksum matches; a real PC-1403H recording at −26 dBFS reads. Writing frames each byte with the stop bits the
  PC-1403 ROM uses, and every tape written was loaded by the ROM's `CLOAD`, `CLOAD M` and `INPUT#` in Calc-U-1403.
  `SdeTapeFormat` gains `SDE_TAPE_FORMAT_PC1403_CE126P`; `sde_wav_decode` returns a PC-1403 file as its `.tap` tape
  image, and `sde_wav_encode` takes one.
- **PC-1403 `PRINT#` files** (tape ID 74): tape images with fixed variables, simple variables and arrays are read and
  written; `info` lists their blocks. New `sde_file_kind` tokens: `data-pc1403` and `wav-pc1403`.
- **PC-1403 tapes on the command line**: `sde convert prog.bas -d pc1403 -f wav` writes a tape; a `.tap` tape image
  (BASIC, `CSAVE M`, `PRINT#`) needs no `-d`. `sde convert tape.wav` takes the files off a PC-1403 tape: BASIC as a
  listing, machine code and `PRINT#` data as `.tap`. `sde put … -d pc1403 -f wav` plays the tape for the CE-126P.
  `sde info tape.wav` describes it.
- **`get` through the audio input**: `sde get -d pc1403` records from the audio input (`--port`, the setting
  `audio.input`, else the system default) and decodes the tape while it plays, for any computer whose first link is
  audio (`pc1600.link = audio` makes the PC-1600 one). The file is written as soon as it is complete, like `convert`
  writes one off a WAV (`-f binary`: the image; `-f wav`: a re-encoded tape); a failing checksum or a signal that
  stops inside the file ends it at once. No gain or level setting: the tape's leader starts the decoding and gives
  the level; sde warns when the signal clips, is very quiet or is close to the noise (`-v` prints the level). Library:
  `wav::live::LiveDecoder`, the same parsers as the batch decoder.
- **Settings** (Manual §4): every option is a setting with the same name (`eol`, `no-flowcontrol`, `leader`, …),
  except `--start-address`, `--run-address`, `--raw`, `--force` and `--name`. A setting applies to all computers
  (`eol = crlf`) or to one (`pc1600.eol = crlf`); an option on the command line wins, then `--set key=value` (new,
  for every command), then the computer's key, then the key, then the built-in default. New settings: `device` (the
  computers in order of preference; `convert` without `-d` tokenizes for the first), `emulator.dir`, `link`,
  `audio.output`, `audio.input`, `detect.extension`, `detect.device`, `ext.<extension>` (the last six are used from
  the next steps on).
- `sde config` lists every setting with its value and where it comes from; `config set` checks keys and values;
  `config unset` removes one; `config pick` chooses from a numbered list (the words a setting takes, the serial
  ports plugged in, the audio outputs). Editing keeps the file's comments.
- `convert` and `info` take `-q`, and read the setting `verbose`.
- **How sde decides, steps ① and ②** (Manual §2.2, §2.3), for `convert` and `info`:
  - The file extension is trusted first and checked against the content; when it doesn't fit, it is ignored
    (`info` says so). Under `.bas` a looser listing check applies (lines start with line numbers); a `.txt` file
    stays text. The table can be changed (`ext.<extension>`) or switched off (`detect.extension = off`).
  - The computer of a listing without a header comes from clues: keywords (`PSET` → PC-1600, `DECI` → PC-1403,
    `CLS` → not the PC-1403), characters (`√`, `π`, `♠` → PC-1403), and for bare program lines (`.img`) their token
    format. When several computers are left, the setting `device` picks one. `info` shows the computer and why; with
    `-v` what each clue ruled out. `-d` that contradicts a header is an error.
  - Bare program lines (`.img`) convert without `-d`: their dialect comes from the line structure.
- **Steps ③ and ④: links and ports** (Manual §2.4). Each computer has a list of links (setting `link`): PC-1500
  serial; PC-1600 serial, then the emulator (used when its socket exists); PC-1403 audio. `put` takes the first one
  that is available:
  - Serial ports: `--port`, else the setting `port` for the computer (`pc1600.port`), else the only USB serial
    port no other computer is assigned. Names may be shortened (`--port D30IUOSH`). Several ports and none
    assigned: sde stops and says how to choose.
  - Audio: `--port` or the setting `audio.output` (shortened names allowed), else the system default output. A
    configured output that isn't connected stops sde with the list of outputs.
  - The connected ports are a clue for step ②: a computer none of whose links is there is ruled out.
- **`put` without options** (Manual §1.3): `sde put globe.bas` finds the PC-1600 by its keywords and sends over its
  serial port; `sde put charset.bas` finds the PC-1403 and plays the tape (no `-f wav` needed for a computer whose
  link is audio). Every `put` prints the **decision line** on stderr (`globe.bas: BASIC listing → PC-1600
  (keywords: PSET, LLINE) → serial cu.usbserial-FTD4RJIR (RTS/CTS)`); `-v` adds what each clue ruled out.
  `--dry-run` stops after deciding, and reports what is missing when the computer can't be reached now.
- **PC-1403 on floppy images and host drives** (CE-140F; Manual §1.6, §2.4): `put` stores each file for its own
  computer (step ②, the PC-1500 ruled out: it has no disk drive), so one floppy can hold PC-1600 and PC-1403
  programs. PC-1403 files are written as its ROM writes them (checked byte for byte against `SAVE`, `SAVE …,A` and
  `SAVE M` in Calc-U-1403): `SAVE` (16-byte header, tokenized), `-f ascii` → `SAVE …,A`, `--start-address` /
  `--run-address` → `SAVE M` with its entry address, text in the PC-1403's characters; a `.tap` becomes the
  matching disk file. No time stamp on a floppy: the CE-140F has no clock. `get`, `convert` and `info` read the
  PC-1403's disk files; `get -d pc1403` reads text files in its characters (√, π, ♠ …).
- **`get <folder>:<NAME|pattern>`** takes files off a host drive, wildcards included.
- **`get` over serial finds the port first** (Manual §3.3): `--port`, else a port assigned to a computer, else the
  only one plugged in; then the computer from the port's assignment, `-d`, or the setting `device`. It prints
  `Waiting on <port> (<computer>, <baud> baud) …`, warns when the file came from another computer than expected,
  and writes machine code as binary without `-f binary`.

- **Documentation**: `docs/Manual.md` is the user manual for 0.4.0 (receiving through the audio input marked
  planned); the README points to it and describes the PC-1403, settings and host drives;
  `docs/Autodetection-Design.md` records what was built.

### Changed

- **The PC-1500 in Calc-U-1600**: the emulator link reaches the PC-1500 through the emulated CE-158's socket
  (`calcu1600-ce158.serial`), the PC-1600 through its RS-232C (`calcu1600-rs232c.serial`); the socket belongs to
  the interface, so a PC-1600 there with its CE-158 is reached as a PC-1500. New `-d pc1500emul`; the PC-1500's
  links are now `serial, emulator`. When only one socket exists, it tells sde the computer. The setup offers the
  emulator for the PC-1500 too.
- **`emulator.dir` defaults to `~/Calc-U-1600`** (was `/tmp`), where Calc-U-1600 creates its sockets; a leading
  `~` in the setting is the home folder.
- **`sde config` is a setup**: alone, it first asks you to connect your cables and turn on the CE-158, then asks
  which pocket computers you use (most used first), then only about
  those: link, serial port, RTS/CTS of the PC-1600 cable, playing tapes at once, the audio output and input, the
  format of listings and `verbose`. Each question shows the current value, Enter keeps it, and nothing is written
  before the summary. `sde config list` lists the settings; `config pick` also shows the current value.
- **Help is a word**: `sde help`, `sde get help`, `sde config pick help` (or `sde help config pick`). `-h` /
  `--help` are gone; typing one says what to type instead. Bare `sde` prints the overview.
- **`get` only moves files**: the files on a tape WAV are taken off with `convert tape.wav[:NAME]` (`get
  tape.wav` stops and names the `convert` command). `convert` takes `tape.wav:NAME` for one file.
- Help texts describe the decision chain, ports by part of their name, host drives and the PC-1403.
- Floppy images and host drives no longer refuse non-PC-1600 files outright: a PC-1500 file or `-d pc1500` is
  refused because the PC-1500 has no disk drive.
- `-d` that contradicts a file's header is an error (it was a warning for a PC-1600 header).
- A `.txt` file is sent as text, even when it looks like a listing (`-f binary` tokenizes it).
- `put` to the PC-1403 needs no `-f wav`; `put -f wav` plays through the output the settings name.
- `~/.sderc`: the key `pc1600emul.port` is now `emulator.dir` (the old key is still read, and replaced when
  `emulator.dir` is set). Unknown keys and bad values in the file are reported and ignored.

### Fixed

- **Linux: tapes play and record through the sound server** (PulseAudio, or PipeWire via `pipewire-pulse`), when
  one runs, else through ALSA as before. Through ALSA alone the output was "busy" whenever another program played
  through PipeWire (on Raspberry Pi OS, the FluidSynth service always does), and the device list had a dozen
  entries with the same names. Pure Rust: no extra library to install.
- **Linux: serial ports by their stable name**: a USB serial port is listed as its `/dev/serial/by-id` name
  (`usb-FTDI_TTL232R_FTD4RJIR-if00-port0`), not `ttyUSB0`, whose number depends on the order of plugging in. The
  name holds the cable's serial number, so `pc1600.port = FTD4RJIR` works on Linux as on macOS.
- **Windows: USB serial ports are found**: they were never listed, so `pc1500.port = COM3` counted as not plugged
  in, `put` without `-d` ruled out the PC-1500 and PC-1600, and `get` needed `--port`. Ports are now recognized
  as USB by the system on every platform (by name too on macOS and Linux). `config pick port` lists the same USB
  ports (no more Bluetooth or debug consoles on macOS).

## [0.3.9] - WIP

## [0.3.8] - 2026-12-01

### Added

- **Disk calls for the CE-140F (PC-1403), which takes the same disk:** `sde_disk_rename`, `sde_disk_set_attr` (the write-protect and hidden bits) and `sde_disk_format` (a side as `INIT` leaves it), and the `sde_disk_put` flag `SDE_DISK_NO_TIME` (no directory time stamp, as a drive without a clock writes).

### Changed

- **Floppy images are version 3** (`format: sharp-floppy`, sides `0` and `1`, optional `description`, `insert-notice` and `template`), the one format of Calc-U's CE-1600F and CE-140F. sde writes version 3 and still reads Calc-U-1600's versions 2 and 1 (`ce1600f-floppy`).

## [0.3.7] - 2026-11-30

### Fixed

- BASIC listings that line their statements up in a column (`10    REM ...`, several
  spaces after the line number) are now recognised as BASIC. Before, they were taken for
  plain text (or, with CP437 characters such as `√`, for unknown data). Padded lines count
  only while their line numbers go up and the statement doesn't start with a digit, so
  number-column data files are still treated as text.

## [0.3.6] - 2026-11-30

### Added

- **PC-1403 / PC-1403H BASIC** (`--device pc1403`, `SDE_DEVICE_PC1403`, `Device::Pc1403`):
  tokenize and de-tokenize by the PC-1403 ROM's own rules. Its abbreviations (`DE.` is
  `DEGREE`, `AS.` is `ASN`), no longest match (`TOTAL` is `TO` + `TAL`), spaces dropped
  outside strings and `REM`, lower case stored upper case, `DATA` tokenized, `√` and `π`,
  the line-number rules. Checked byte for byte against program areas the real ROM
  stored in the Calc-U-1403 emulator. The bare output is the lines of the program area,
  as the PC-1403 stores them, without the end markers.
- **PC-1403 tape images** (`.tap`, the bytes of a `CSAVE` / `CSAVE M` file with its
  checksums, as PocketTools and SharpManager write them): `convert` and `info` read
  BASIC (also with a password) and machine code, `convert` writes BASIC
  (`--device pc1403`) and machine code (`--start-address`). New file kinds
  `basic-pc1403` and `ml-sc61860`. `-f img` writes bare program lines (PocketTools'
  `.img`), and `convert --device pc1403` reads them.
- C ABI: `SDE_DEVICE_PC1403`, `SDE_CONTENT_PC1403_BASIC`, `sde_payload` (a file's
  payload without its header and tape checksums) and `sde_tape_image_info` (a tape
  image's ID, name, password, start address). Additions only: nothing existing changed.
- `docs/PC-1403-File-Formats.md`: the PC-1403 program files in circulation and why sde
  reads the ones it does.

### Changed

- The BASIC keyword table now comes from
  [Sharp-BASIC-Ref](https://github.com/tinue/Sharp-BASIC-Ref)'s `Keyword-Tokens.md`, a
  git submodule (clone with `--recursive`), and is generated at build time. The Java
  SharpBasicShared project and `tools/extract_keywords.py` are no longer needed. The
  PC-1500 and PC-1600 token tables are unchanged; the file's `Code` column may now be 2
  or 4 hex digits.

- `sde info` on a BASIC listing names the PC-1403 among the keyword tables it
  tokenizes for.

- Recommended PC-1600 setting for sending is now `SNDSTAT "COM1:",24,0` (was `28,0`):
  the PC-1600 then waits for the PC's RTS before each byte, so RTS/CTS works in both
  directions. With `--no-flowcontrol` (cables without RTS/CTS) keep `SNDSTAT "COM1:",28,0`.
  `RCVSTAT "COM1:",28,0` is unchanged.

## [0.3.5] - 2026-10-10

### Changed

- **`--device pc1600` uses RTS/CTS hardware flow control by default again** and sends
  at full speed, throttled by the PC-1600's RTS. The `ERROR 142` that led to the change
  in 0.2.2 was a cable problem (RTS/CTS not wired or not inverted), not a flow-control
  problem. Recommended PC-1600 settings are now `RCVSTAT "COM1:",28,0` and
  `SNDSTAT "COM1:",28,0`: `RCVSTAT` is only a filter, so `28` is right with RTS/CTS too,
  and the `0` turns off the timeout behind `ERROR 142`. A bad cable now shows up as a
  hang; see the README's troubleshooting section. `pc1600emul` and the PC-1500 family are
  unchanged.

### Added

- `--no-flowcontrol` for `get` and `put` (`pc1600` only): no RTS/CTS, paced transfer as
  for `pc1600emul`. The fallback for cables without working RTS/CTS lines.
- `put` fails with a clear message when the PC-1600 never raises CTS, instead of
  reporting success with the data still stuck in the serial buffer.

### Removed

- `--flowcontrol`. It is the default for `pc1600` now; on `pc1600emul` it had no effect.

## [0.3.4] - 2026-10-07

### Fixed

- **PC-1600 `MODE` is tokenized again.** The PC-1600 keyword table spelled token F2B3H
  `MOOE`, so a listing line `10 MODE 0` became `10 MOD E0`, and F2B3H listed as `MOOE`.
  `WIDTH` (F087H) is gone from the PC-1600 table: a real PC-1600 cannot type it (the
  ROM has it only as a masked entry). Both checked against the PC-1600 ROM's own token
  table.

## [0.3.3] - 2026-10-04

### Added

- **Cassette WAV files** for the PC-1500 / PC-1500A with CE-150 and the PC-1600 with
  CE-1600P (MODE 0): BASIC programs, machine code and the PC-1500 Reserve Area.
  - Reading needs no option: a WAV is recognized by its content. `sde info tape.wav`
    names the tape format and every file on it; `sde get tape.wav` and
    `sde convert tape.wav` write the files as a received file would be (`tape.wav:NAME`
    picks one); `sde put tape.wav` sends it over serial or onto a floppy image.
  - Decoding is tolerant — 5 kHz to 192 kHz, 8 to 32 bit or float, mono or stereo,
    quiet, noisy, inverted, ±25 % speed, wow and flutter — and safe: a file is only
    accepted when all of its checksums match; damaged ones are reported with their
    position on the tape.
  - `-f wav` writes a WAV: `sde convert prog.bas -f wav`, `sde get -f wav` (serial or
    floppy image), with `--name`, `--sample-rate` (16000 to 192000, default 48000; below
    16 kHz the PC-1600's `CLOAD` fails) and `--leader` (default about 2 s on the PC-1500
    and 3 s on the PC-1600 instead of the ROMs' 8 s / 3.3 s; `rom` for the original
    length).
  - `sde put <file> -f wav` plays the tape through the computer's default audio output,
    to load programs into a pocket computer with a CE-150 / CE-1600P but no CE-158.
  - C ABI: `sde_wav_count`, `sde_wav_decode`, `sde_wav_encode`; `sde_file_kind` reports
    `wav-pc1500`, `wav-pc1600` and `wav`. See library.md.
- `sde put <file>... <directory>` stores files in a folder as on a PC-1600 disk:
  BASIC tokenized as `NAME.BAS`, 8.3 names, `-f ascii`, `--force`, `--dry-run`. It
  prepares a folder for Calc-U-1600's host drive (**Mount Directory…**, `S3:`), whose
  `LOAD` expects tokenized BASIC.

### Changed

- **One file-naming convention.** Files sde writes are named the same way whether they
  come from serial, a disk image, a tape or `convert`: `.bas` / `.bbas` for a BASIC
  listing / tokenized BASIC, `.sdar` / `.bsdar` and `.sdav` / `.bsdav` for Reserve Area
  and Variables, `.bin` for machine code only. On a PC-1600 disk BASIC stays `NAME.BAS`
  in both forms, as the PC-1600 saves it.
  - **Breaking:** `convert` writes tokenized BASIC as `.bbas` (was `.bbin`). Old
    `.bbin` files still load.
  - `get -f binary` of BASIC writes `.bbas`; it was `.bas` over serial and `.bin` from a
    disk image or tape. Binary Reserve Area / Variables files are `.bsdar` / `.bsdav`
    (were `.sdar` / `.sdav` over serial and `.bin` from tape).
  - Input extensions are no longer checked: `convert` of a `.bas` file holding tokenized
    BASIC (or a `.bbas` holding a listing) goes by its content instead of failing; `-v`
    mentions the mismatch. When the listing of a tokenized `PROG.bas` would overwrite
    it, the input is renamed to `PROG.bbas` first.

- On Linux, `sde` now uses ALSA for the audio output: building it needs the
  development package (`libasound2-dev`), running it the ALSA library (`libasound2`,
  present on desktop systems). The library build (`--no-default-features`) is
  unchanged.

## [0.3.2] - 2026-09-30

### Changed

- `sde put` of a file with a PC-1600 header (BASIC or machine code) now uses
  `--device pc1600` automatically instead of asking for `--device`; an explicit
  `pc1500`/`pc1500a` is overridden with a warning rather than rejected.
  `--device pc1600emul` is still honored.
- **Breaking:** `--device pc1600emul` now looks for `calcu1600-rs232c.serial`
  (was `calcu1600.serial`). Calc-U-1600 0.7.0 names its serial port files after
  their connector, and this is the PC-1600's RS-232C port. A configured
  `pc1600emul.port` directory stays valid. With an older Calc-U-1600, pass the
  full path instead: `--port <dir>/calcu1600.serial`.

## [0.3.1] - 2026-09-27

### Added

- `sde convert` adds or strips a machine-code header offline:
  `sde convert prog.bin --start-address 38C5 [--run-address …]` writes
  `prog.ce158.bin` (or `prog.pc1600.bin` with `-d pc1600`), and
  `sde convert prog.ce158.bin` writes the bare code to `prog.pure.bin`. A headerless
  file without `--start-address` is an error.
- `sde info <file>` describes a file: BASIC (tokenized or listing), machine code,
  Reserve Area, Variables or text, with its header, name, load/run addresses, sizes and
  line numbers, and warns about truncated or padded files. For machine code without a
  header it guesses the CPU (LH5801 or Z80), labelled as a guess; `-v` shows why.
- Library: `sde_file_kind` returns what a buffer holds as a stable one-word token
  (`basic-pc1500`, `ml-lh5801`, `ml-z80`, `raw-z80`, `text`, …, or `damaged`), and
  `sde_file_info` fills an `SdeFileInfo` with that token, problem flags
  (`SDE_PROBLEM_*`), the payload's offset and length, the load/run address and the
  name, so a program loader needn't parse headers. Rust: `sharpdx::classify`,
  `FileKind`, `FileSummary`. `sde info` shows the same token on its `kind:` line.
- `sde convert -v` now explains each step (detected content, header found or added,
  addresses, bytes written); before, it printed nothing extra.

### Changed

- `sde convert` refuses to write its output over its input file.

### Fixed

- macOS: release builds are stripped by Apple's linker instead of rustc's own strip
  step, whose output macOS 27 refuses to load ("mis-aligned LINKEDIT string pool").
  This made `cargo build --release` fail on macOS 27 and left `libsharpdx.dylib`
  unloadable there.

## [0.3.0] - 2026-09-22

### Changed

- macOS builds (`sde`, `libsharpdx.a`, `libsharpdx.dylib`) now require **macOS 15.8 or
  later**, and the `.pkg` installer refuses to install on older versions. Apps that
  link `libsharpdx` should target macOS 15.8 or later too. (Earlier releases were
  listed as macOS 12+ but were really built for macOS 11, and their installer did not
  check the OS version.)

## [0.2.3] - 2026-09-22

### Added

- Files on Calc-U-1600 CE-1600F floppy images (`<name>.floppy.yaml`):
  `sde dir <image>[:A|:B]` lists a disk, `sde get <image>:<side>:<NAME|pattern>`
  and `sde put <file>... <image>:<side>:[NAME]` copy files off and onto it with the
  same conversions as the serial transfer (BASIC tokenized / de-tokenized, text
  converted, machine code wrapped with `--start-address`), and
  `sde del <image>:<side>:<NAME|pattern>...` deletes files. `put --force` replaces an
  existing file. Checked against the PC-1600 ROM in Calc-U-1600: it loads what sde
  writes, and sde reads what it saves.
- Plain text (assembler source, config files, …) is a recognized content type:
  converted between UTF-8 and the Sharp character set with CRLF line ends and a
  trailing `1A`, for disk images and for serial `get`/`put` on the PC-1600.
- `get --eol auto|lf|crlf|cr` sets the line ending of a listing or text file.
- `put -f binary` on input detected as text tokenizes it as a BASIC listing anyway —
  the override when a listing isn't recognized (C ABI: `SDE_DISK_PUT_MODE_TOKENIZE`).
- C ABI: `sde_disk_list`, `sde_disk_get`, `sde_disk_put`, `sde_disk_delete` work on
  one floppy side in memory, with new error codes `SDE_ERR_NOT_FOUND` …
  `SDE_ERR_DIRECTORY_FULL`. See `library.md`.

### Changed

- `sde_detect` / `sde_convert` report plain text as the new `SDE_CONTENT_TEXT`
  instead of `SDE_CONTENT_UNKNOWN`.
- `get` of a headerless ASCII listing now honours `--eol` (default on Windows is
  therefore CRLF, was LF); a received binary with no recognizable content is saved
  as `unnamed.bin` instead of `unnamed.bas`.

- Stricter test for ASCII BASIC: a line counts as a listing line only with at most 4
  leading spaces, a line number, exactly one space or tab, and the statement. A data
  file starting with a number (e.g. a high-score file `      50        1 MARTIN`) is
  now text instead of BASIC, so `put` no longer tokenizes it by mistake.

### Fixed

- A short ASCII listing ending in the end-of-file byte `1A` is recognized as BASIC.
- The `sde_tokenize` calls in `library.md` and `examples/` pass the
  `segment_marker` argument added in 0.2.2.

## [0.2.2] - 2026-09-20

### Added

- `--flowcontrol` option for `get` and `put` (`pc1600` / `pc1600emul` only)
  enables RTS/CTS hardware flow control. On `pc1600emul` it is a best-effort
  attempt that probably has no effect.

### Changed

- `pc1600` no longer uses RTS/CTS flow control by default and paces the transfer
  like `pc1600emul`, which avoids the frequent `ERROR 142`. On the PC-1600 use
  `RCVSTAT "COM1:",28` and `SNDSTAT "COM1:",28` (was `24`); with `--flowcontrol`,
  keep `24` (only `RCVSTAT` matters for `put`).
- Hardware notes (adapter photos, serial cable and flow-control hints) moved into
  `docs/HardwareNotes.md`, linked from the README; the Apple Silicon RTS/CTS note
  and its Raspberry Pi workaround are gone, as RTS/CTS is no longer the default.

### Fixed

- `get --raw` on a headerless capture (e.g. a ROM dump) no longer drops 16 bytes
  when the data happens to contain the PC-1600 header magic `FF 10 00 00`. A
  header is now only recognized at the start of the received data (optionally
  after `0x00` noise), for both `--raw` and normal `get`.

## [0.2.1] - 2026-09-19

### Changed

- The libraries in release archives (`lib/`) are now built without the serial
  transport, so embedders no longer link `serialport` or, on Windows, its extra
  import libs (e.g. `windows.0.52.0.lib`). The C ABI is unchanged.
- New Cargo features: `serial` (`get`/`put` transport) and `cli` (the `sde`
  binary, implies `serial`), both on by default. Build a serial-free lib with
  `cargo build --release --lib --no-default-features`.
- Windows arm64 release builds now run natively on an arm64 runner and run the
  test suite before packaging.
- The GitHub repository is now `tinue/SharpDataExchange` (formerly
  `SharpDataExchangeRust`; old URLs redirect). Release, changelog and
  `library.md` links point to the new name.

## [0.2.0] - 2026-09-18

### Added

- `sde get` / `sde put`: Reserve Area (SDAR ASCII form, key-assignment layers)
  and Variables (SDAV ASCII form) transfer support for PC-1500/PC-1500A.
  Both are get/put-only and PC-1500-only — `convert` stays BASIC-only and the
  C ABI keeps collapsing them to `Unknown`. Adds a PC-1500 8-byte BCD numeric
  codec (`src/bcd.rs`) to encode/decode Variables' numeric records.
- `install.sh`: builds `sde` in release mode and installs it to
  `~/Applications` on macOS.

### Fixed

- Windows release archives: `sharpdx.lib` is now shipped alongside any
  transitively-linked import lib that isn't a standard Windows SDK/CRT lib
  (e.g. an older `windows-sys`'s classic import lib, pulled in by a
  dependency's Windows backend). Without it, a downstream consumer linking
  the raw static lib directly hit "cannot open input file" for a name
  `native-static-libs` listed but never supplied.

## [0.1.5] - 2026-09-18

### Added

- `sde get` / `sde put`: real serial transfer of BASIC and machine-language
  programs to/from a real or emulated Sharp PC-1500 / PC-1500A / PC-1600, on top
  of the existing offline `convert` verb. Supports all four transport targets
  (`pc1500`/`pc1500a`/`pc1600`/`pc1600emul`), `--raw`, `--dry-run`, and
  header auto-add/ambiguity handling. Reserve Area and Variables transfer remain
  out of scope.
- `sde config`: reads an optional `~/.sderc` (`key = value`) for two defaults --
  the `pc1600emul` socket directory (fixed filename `calcu1600.serial`, default
  `/tmp`) and default verbosity -- plus `-v`/`-q` CLI overrides shared by `get`
  and `put`.
- PC-1600 patches a constant `GOTO`/`GOSUB`/bare-`THEN` jump target into a
  compact binary form (`0x1F [hi] [lo] 0x00`) instead of leaving it as ASCII
  digits (PC-1500 always uses ASCII digits). Confirmed against real
  PC-1500/PC-1600 memory dumps; `scanner::tokenize` reproduces this on PC-1600
  only, `detokenize::detokenize` decodes it on both devices.
- The device supports multiple `GOSUB "LABEL"`-addressable program segments per
  save, separated on the wire by `0xFF 0x00 0x00`. Confirmed on real PC-1600
  hardware. The reserved `#SEGMENT` marker line now round-trips this boundary in
  both directions; `sde_tokenize` (and `convert_with`/`scanner::tokenize`) take
  a `SdeSegmentMarker` option controlling how it tokenizes: `Wire`
  (`0xFF 0x00 0x00`, what `SAVE "COM1:"` actually transmits, the previous and
  default behavior) or `Memory` (bare `0xFF`, what the ROM's serial receiver
  actually stores into the program area). A caller poking tokenized bytes
  directly into RAM -- bypassing the serial protocol entirely -- should use
  `Memory`, since including the two wire-only pacing bytes made `BASPRG_END`
  come out 2 bytes too high per marker.

### Fixed

- `header::build_pc1600`'s end-of-header marker was `{0x00, 0xF0}`; a real
  PC-1600 capture confirms it should be `{0x00, 0x0F}`. Fixed, with the
  `depreciation-tokenized-pc1600header.bin` fixture regenerated to match.

## [0.1.4] - 2026-09-16

### Fixed

- PC-1600 keyword table: added native `PEEK`, `PEEK#`, `POKE`, and `CALL` tokens
  (0xF26D, 0xF26E, 0xF28C, 0xF282), distinct from `XPEEK`/`XPEEK#`/`XPOKE`/`XCALL`,
  which tokenize the PC-1500's codes for those same names.
- PC-1600 keyword table: removed the spurious `PROTOCOL` entry, which is a CE-158
  extension keyword, not a native PC-1600 one.
- PC-1600 keyword table: listed `DEV$` and `COM$` explicitly (same codes as
  CE-158's), since they are native to the PC-1600's built-in serial port.

## [0.1.3] - 2026-09-11

### Fixed

- `bin/release --release` crashed with `MAIN_BRANCH: unbound variable` while
  tagging the release commit: this bash mis-parses a bare `$VAR` immediately
  followed by a multi-byte UTF-8 character (here the `…` right after
  `$MAIN_BRANCH`) as part of the variable name. Braced `${MAIN_BRANCH}` fixes
  it; the release commit and tag still land correctly, only the final "no
  rebuild" promotion step was interrupted, so `v0.1.2`'s promotion had to be
  finished by hand.
- The tokenizer discarded a `'` (the `REM` shorthand) instead of keeping it,
  then went on to parse the rest of the line as code — a comment like
  `10 'X1 = 1.POSITION ON STACK` had `POSITION`/`ON` mistaken for keywords.
  `'` now behaves exactly like `REM`: it is kept, and everything after it on
  the line is copied through verbatim. The dotted-abbreviation expander had
  the same gap (`'CALL P. HERE` was corrupted into `'CALL PRINT HERE` before
  the scanner ever saw it) and is fixed the same way.
- `bin/release`'s `publish` job 403'd downloading its own build artifacts
  ("Failed to ListArtifacts") — a side effect of the earlier
  `download-artifact@v4->v7` bump: v5+ lists/downloads artifacts via the
  Actions REST API, which needs `actions: read`, but the job's `permissions:`
  block only granted `contents: write`. Added `actions: read`.

## [0.1.2] - 2026-09-11

### Fixed

- `lib/native-libs-windows.txt` (added in 0.1.1) was corrupted by a stray ANSI
  color-reset escape (`CARGO_TERM_COLOR=always` in CI coloring a note captured
  from a redirected, non-tty stderr) and its doc comment wrongly described the
  content as GCC `-lname` syntax; it's actually MSVC linker tokens (bare
  `name.lib` filenames and the occasional `/defaultlib:x` flag). Packaging now
  captures it with `CARGO_TERM_COLOR=never` and strips escapes defensively.

## [0.1.1] - 2026-09-11

### Added

- Windows release archives now include `lib/native-libs-windows.txt`: the Windows
  system import libs (`ws2_32`, `userenv`, `bcrypt`, ...) a non-cargo consumer
  linking the raw `sharpdx.lib` needs to supply itself, captured straight from
  `rustc --print=native-static-libs` for that build rather than left for every
  downstream consumer to guess.
- Platform-aware line endings for de-tokenized listings. The output now uses the
  host convention by default — `CRLF` on Windows, `LF` on macOS / Linux — and the
  terminator is overridable: `--eol auto|lf|crlf|cr` on the CLI,
  `sharpdx::convert_with(.., LineEnding)` in the crate, and a new
  `SdeLineEnding line_ending` argument on `sde_detokenize` / `sde_convert` in the
  C ABI.
- macOS releases are signed with a Developer ID and notarized (hardened runtime),
  so they run without a Gatekeeper warning. The `sde` / `libsharpdx.dylib` in the
  `.tar.gz` are notarized; a new **`SharpDataExchange-<version>.pkg`** installer is
  published alongside it — signed, notarized, and stapled — with a choice between
  an all-users install (`/usr/local/bin`) and a per-user one (`~/.local/bin`,
  added to `~/.zshrc`).

### Changed

- Tokenizing now accepts `CR` and `CRLF` line endings in the input listing on
  every platform (previously a real Windows `.bas` file with `CRLF` endings could
  leave a stray `0x0D` in the payload).
- **C ABI break:** `sde_detokenize` and `sde_convert` take an extra
  `SdeLineEnding line_ending` parameter (pass `SDE_LINE_ENDING_PLATFORM` for the
  previous-style host default). `sde_tokenize` is unchanged.

## [0.1.0] - 2026-09-08

### Added

- ROM-style linear scanner (`src/scanner.rs`) that tokenizes Sharp PC-1500 /
  PC-1600 BASIC in one left-to-right pass with a 3-state (normal / string /
  verbatim) model, instead of a grammar.
- `sde convert` CLI: content-detected direction, `-d/--device`
  `pc1500|pc1500a|pc1600|pc1600emul`, file or stdin/stdout I/O, output-path
  derivation.
- `libsharpdx` C ABI (`sde_convert`, `sde_tokenize`, `sde_detokenize`,
  `sde_detect`, `sde_version`, `sde_last_error`, `sde_buf_free`) with a
  panic-free boundary and caller-freed buffers. Committed C header and Swift
  module map generated from `src/ffi.rs`.
- `sharpdx` Rust crate exposing the pure `convert` core.
- Byte-parity test suite against the Java `SharpDataExchange` `convert` fixtures,
  plus round-trip and C-ABI tests.
- Release archives for macOS (Apple Silicon), Linux x86-64 / arm64, and Windows
  x64 / arm64, each bundling the CLI, the static and shared libraries, and the
  `include/` directory.

### Known limitations

- `convert` only — no `get` / `put` / `terminal`, serial I/O, Variables /
  Reserve-Area conversion, or cassette headers.
- PC-1600-only token values are limited to what `Pc1600Keywords.java` lists;
  unknown `>= 0xE0` byte pairs pass through opaquely.
- The CE-158 header filename field is upper-cased (the historical fixture stored
  it lower-case); `testsuite.md` marks those bytes "don't care". Payloads match
  the Java output exactly.

[Unreleased]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.9.0...HEAD
[0.9.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.6...v0.9.0
[0.4.6]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.5...v0.4.6
[0.4.5]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.4...v0.4.5
[0.4.4]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.9...v0.4.0
[0.3.9]: https://github.com/tinue/Sharp-Data-Exchange/compare/v0.3.8...v0.3.9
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
