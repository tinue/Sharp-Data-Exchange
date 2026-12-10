# Sharp-Data-Exchange (`sde`)

Transfer BASIC programs and machine-language code to and from a Sharp PC-1500 /
PC-1500A / PC-1600 / PC-1403 / PC-1403H pocket computer (over serial, to the Calc-U-1600
emulator, or as a cassette tape through the audio output), read and write files on the
floppy images and host drives of the [Calc-U](https://github.com/tinue/Calc-U-1600)
emulators (CE-1600F, CE-140F), read and write cassette-tape WAV files, and tokenize /
de-tokenize BASIC listings offline. No Java runtime, a single self-contained binary.

**No options needed**: `sde put globe.bas` works out which computer the program is
for (from a header, its keywords and characters, the ports plugged in), how to reach it and
on which port, and prints its decision on one line. Every option can be made a setting, per
computer. The [**User Manual**](docs/Manual.md) describes how sde decides, every option and
the settings; this README covers installation, the hardware, the file formats and
troubleshooting. This is the
Rust reimplementation of the Java
[`SharpDataExchangeJava`](https://github.com/tinue/SharpDataExchangeJava), with
**byte-identical `convert` output** to the Java tool on the checked-in fixtures.

Embedding this in your own application (C / C++ / Swift / Rust)? See
[`library.md`](library.md): it covers tokenizing / de-tokenizing, file kinds, files on
a floppy side and cassette WAVs. Serial `get`/`put`, audio playback and `config` are
CLI-only.

## Table of Contents

1. [Install](#install)
2. [Hardware Setup](#hardware-setup)
3. [Quick Start](#quick-start)
4. [Concepts](#concepts)
5. [Command Reference](#command-reference)
6. [Pocket Computer Commands](#pocket-computer-commands)
7. [Data Formats](#data-formats)
8. [Common Workflows](#common-workflows)
9. [Troubleshooting](#troubleshooting)
10. [Scope / Known Limitations](#scope--known-limitations)
11. [Development](#development)
12. [License](#license)

---

## Install

### From a release

Download for your platform from the [Releases](../../releases) page. The
`.tar.gz` / `.zip` archives hold `bin/sde` plus the C library and header (see
`library.md`), the license, and this document — unpack and put `bin/sde` on your
`PATH`.

| download | platform |
|---|---|
| `SharpDataExchange-<version>.pkg` | macOS 15.8+ (Apple Silicon) — graphical installer |
| `sharpdx-macos-arm64.tar.gz` | macOS 15.8+ (Apple Silicon) — archive |
| `sharpdx-linux-x86_64.tar.gz` | Linux x86-64 (glibc 2.35+) |
| `sharpdx-linux-aarch64.tar.gz` | Linux arm64 (glibc 2.35+) |
| `sharpdx-windows-x86_64.zip` | Windows 10+ x64 |
| `sharpdx-windows-aarch64.zip` | Windows 11 arm64 |

### On macOS

Easiest: double-click **`SharpDataExchange-<version>.pkg`**. It is signed and
notarized (no Gatekeeper warning) and asks whether to install:

* **for all users** → `/usr/local/bin/sde` (already on `PATH`); or
* **for me only** → `~/.local/bin/sde`, creating that directory and adding it to
  `~/.zshrc` when needed — open a new terminal afterwards.

Prefer to place the binary yourself: use `sharpdx-macos-arm64.tar.gz`. Its `sde`
and `libsharpdx.dylib` are Developer-ID-signed and notarized (Gatekeeper verifies
online on first run); the archive itself carries no stapled ticket.

### From source

```
cargo build --release -p sde
```

`target/release/sde` is the CLI; it links only the system C library and the system's
audio library (for `put -f wav`). On Linux, building needs the ALSA development
package (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora). The C library
alone (`cargo build --release -p sharpdx-ffi`) needs neither.

The repository is a Cargo workspace of three crates:

| Crate | Path | Builds |
|---|---|---|
| `sharpdx` | `crates/sharpdx` | the Rust library: formats, headers, tokenizer (only dependency `anyhow`) |
| `sharpdx-ffi` | `crates/sharpdx-ffi` | its C ABI: `libsharpdx.a`, `libsharpdx.dylib`/`.so`/`sharpdx.dll`, `include/sharpdx.h` |
| `sde` | `crates/sde` | the `sde` program (serial, audio, disk-image and setup code) |

A plain `cargo build --release` builds all three. The C library's feature `asm`
(`cargo build --release -p sharpdx-ffi --features asm`, as in the release archives) adds
the disassembler and the assembler of [cuasm](https://github.com/tinue/Calc-U-Asm): see
[library.md](library.md#disassembler-feature-asm).

To build against a cuasm checkout instead of the pinned release (trying a cuasm change before
it is released), run `tools/pin-cuasm.sh --local ../path/to/Calc-U-Asm` once, then
`tools/build-local.sh`. The override is a cargo patch in `target/train-local/`. The pin and
`Cargo.lock` stay as they are. ReleaseIt's `release train local`, run from Calc-U, does both
steps for the whole chain.

---

## Hardware Setup

Photos and build notes (adapter board, wiring, CE-158X) are in
[`docs/HardwareNotes.md`](docs/HardwareNotes.md).

### PC-1500 / PC-1500A: CE-158X

The PC-1500 and PC-1500A do not have a built-in serial port. The original Sharp
CE-158 add-on provided serial and parallel ports, but it is not supported: its port
is RS-232 only and would most likely need a lower baud rate than sde uses (see
[`docs/HardwareNotes.md`](docs/HardwareNotes.md#pc-1500a-ce-158x)). Use the modern
CE-158X by Jeff Birt (available at soigeneris.com).

Connect the CE-158X to the PC via its USB port (labeled **U1**). No driver
configuration is necessary on modern systems; the device appears as a standard
USB serial adapter.

### PC-1600: USB/UART Adapter

The PC-1600 has a built-in 5V TTL serial port via a 15-pin connector. Connect it
to the PC using an FTDI USB/UART adapter (e.g. TTL-232R-5V-WE). The adapter
signals must be **inverted** before use — a one-time operation using FTDI's
configuration utility on a Windows machine.

Wiring (pin 1 is the rightmost pin of the PC-1600's 15-pin connector):

| PC-1600 pin | Signal | Adapter wire |
|---|---|---|
| 2 | TX | RX (yellow) |
| 3 | RX | TX (orange) |
| 4 | RTS | CTS (brown) |
| 5 | CTS | RTS (green) |
| 7 | Ground | Ground (black) |

Do not connect the red (5V) wire of the adapter.

### PC-1403 / PC-1403H: CE-126P (audio)

The PC-1403 has no serial interface sde can use; it loads programs from tape. Connect the
computer's headphone output to the CE-126P's tape input (the plug that normally goes into
the recorder's `EAR` socket) and turn the volume up. `sde put program.bas` plays the tape
when the program is for the PC-1403; type `CLOAD` (`CLOAD M` for machine code) first. Pick
the output once with `sde config pick audio.output`. To receive, connect the CE-126P's `MIC`
plug to the audio input, start `sde get -d pc1403` and type `CSAVE`: sde decodes the tape
while it plays (input chosen with `sde config pick audio.input`; no level to set).

**Linux:** sde plays and records through the sound server, PulseAudio or PipeWire (through
`pipewire-pulse`, part of every PipeWire desktop, Raspberry Pi OS included), so it shares
the output with other programs. Outputs and inputs are listed by the names the sound
settings show. A "Monitor of …" input is the sound of that output, not a microphone; use it
only to listen to your own computer. Without a sound server, sde uses ALSA directly, and
the devices are listed by their ALSA descriptions.
**Windows:** outputs and inputs are listed by their names in the sound settings.

### Serial Ports

`sde` finds the serial port for the PC-1500 and PC-1600:

- **macOS**: the USB serial devices, by their `cu.` name (`cu.usbserial-…`)
- **Linux**: the USB serial devices, by their stable name in `/dev/serial/by-id`
  (`usb-FTDI_TTL232R_FTD4RJIR-if00-port0`), which holds the cable's serial number. A setting
  such as `pc1600.port = FTD4RJIR` then names the same cable on Linux as on macOS, whatever
  `ttyUSB*` number it gets. Opening one needs membership
  in the group that owns it: `dialout` on Debian/Ubuntu/Fedora, `uucp` on Arch
  (`sudo usermod -aG dialout $USER`, then log in again).
- **Windows**: the COM ports of USB serial devices (`COM3`, …)

With both computers' cables plugged in, assign each port to its computer once
(`sde config pick pc1500.port`, `sde config pick pc1600.port`): the port then also tells
sde which computer a file goes to. `--port` and the settings accept a part of the name
that matches one port (`--port FTD4`). See [Manual §2.4](docs/Manual.md#24-which-link-and-which-port).

### Emulators (`pc1600emul`, `pc1500emul`)

Calc-U-1600 offers one pseudo-terminal per serial interface, as a file in the setting
`emulator.dir` (default `~/Calc-U-1600`):

| Socket | Interface | There while | sde uses it for |
|---|---|---|---|
| `calcu1600-rs232c.serial` | the PC-1600's RS-232C | the PC-1600 is the running model | the PC-1600: `-d pc1600emul` |
| `calcu1600-ce158.serial` | the emulated CE-158 | the CE-158 is powered | the PC-1500: `-d pc1500emul` |

The socket belongs to the interface, not to the computer: a PC-1600 in Calc-U-1600 with its
CE-158 is reached through `pc1500emul`, and sde treats it as a PC-1500 (tokens, header,
pacing).

```
sde put myprogram.bas -d pc1600emul       # ~/Calc-U-1600/calcu1600-rs232c.serial
sde put game.bas -d pc1500emul            # ~/Calc-U-1600/calcu1600-ce158.serial
sde config set emulator.dir /other/dir    # if the sockets are elsewhere
```

`pc1600emul` and `pc1500emul` are short for the computer reached through the emulator.
Both computers' links are serial, then the emulator: without a serial port plugged in,
`sde put globe.bas` uses the emulator when that computer's socket exists, and when only
one of the two sockets exists, it also tells sde which computer is meant. (The old key `pc1600emul.port` is still read as
`emulator.dir`.)

`pc1600emul` sends the same data as `pc1600`, but a pseudo-terminal has no
handshake lines: it never uses RTS/CTS and always paces the transfer like the
PC-1500. `pc1500emul` sends exactly what `pc1500` sends. A real `pc1600` uses RTS/CTS hardware flow control by default (see
[Sharp PC-1600](#sharp-pc-1600)).

---

## Quick Start

### Tokenize a BASIC listing offline (no hardware needed)

```
sde convert myprogram.bas       # -> myprogram.bbas (CE-158 header + tokens)
```

### Load a program from a cassette WAV, or play one to the pocket computer

```
sde info game.wav               # what's on the tape (PC-1500, PC-1600 or PC-1403, every file)
sde convert game.wav            # -> GAME.bas (de-tokenized listing) / GAME.bin
sde put myprogram.bas -f wav    # play it as a tape; type CLOAD on the pocket computer
sde put charset.bas             # a PC-1403 program (DECI): played as a tape, no -f wav needed
```

### Receive a BASIC program from the PC-1500

On the **PC-1500**: `SETDEV U1,CI,CO` then `CSAVE`.

On the **PC**, run `sde get` *before* triggering `CSAVE` (the device doesn't
buffer — see [Who goes first](#who-goes-first)):

```
sde get
```

The program is saved as readable ASCII BASIC; `sde` derives the filename from
the received header and de-tokenizes the binary automatically.

### Send a BASIC program to the PC-1500

On the **PC-1500**: `SETDEV U1,CI,CO`, then issue `CLOAD` *before* running `put`:

```
sde put myprogram.bas
```

### Receive from / send to the PC-1600

```
sde put globe.bas      # globe.bas: BASIC listing → PC-1600 (keywords: PSET, LLINE) → serial …
sde get myprogram.bas  # the port assigned to the PC-1600, or -d pc1600
```

A listing that only uses keywords every computer has goes to the first computer of the
setting `device` (built in: PC-1500); `-d pc1600` or `sde config set device pc1600`
changes that.

See [Pocket Computer Commands](#pocket-computer-commands) for the PC-1600's
one-time-per-session serial setup commands.

---

## Concepts

### Commands at a glance

`get` and `put` describe what the *PC* does: **`get`** takes a file from somewhere and
saves it on the PC, **`put`** takes a file on the PC and sends or stores it. On the
Pocket Computer, `get` pairs with a **save** command (`CSAVE`, `SAVE`) and `put` with a
**load** command (`CLOAD`, `LOAD`).

```mermaid
flowchart LR
    host["Files on the PC<br/>.bas .bbas .bin …"]
    pc["Pocket computer<br/>(serial)"]
    floppy["Floppy image (PC-1600, PC-1403)<br/>disk.floppy.yaml:A:"]
    folder["Host drive<br/>(Calc-U S3: / X:)"]
    wav["Cassette WAV"]
    audio["Audio output →<br/>CE-150 / CE-1600P / CE-126P"]
    host -- put --> pc
    pc -- get --> host
    host -- put --> floppy
    floppy -- get --> host
    host -- put --> folder
    folder -- get --> host
    wav -- convert --> host
    host -- "convert -f wav" --> wav
    host -- "put -f wav" --> audio
```

- **`convert`** works on the PC alone: tokenizes or de-tokenizes BASIC, adds or strips
  a machine-code header, unpacks or writes a cassette WAV, assembles an `.asm` source
  into its loadable file.
- **`info`** describes what a file holds.
- **`dir`** and **`del`** list and delete files on a floppy image.
- **`config`** shows and changes the settings; `sde config` alone walks through a setup.

**Help is a word**, not an option: `sde help` lists the commands, `sde get help` explains
`get`, `sde config pick help` one of `config`'s actions (`sde help config pick` works too).
There is no `--help`. `sde --version` prints the version.

### Disk images (Calc-U-1600, Calc-U-1403)

`get` and `put` can also take a file off, or store one on, a floppy image of the
Calc-U emulators (`<name>.floppy.yaml`) instead of talking to the pocket computer. The
same image goes into Calc-U-1600's CE-1600F and Calc-U-1403's CE-140F. `dir` lists such an
image and `del` deletes files from it. A file on the image is addressed as

```
<image>.floppy.yaml:<side>:<NAME.EXT>
```

- `<side>` is `A` or `B`: the CE-1600F drive is single-sided and the disk is turned
  over by hand, so each side is a separate volume with its own files.
- Names are 8.3 and upper-case on the disk (`prog.bas` is stored as `PROG.BAS`).
- `get` and `del` accept `*` and `?` wildcards (DOS rules: `*.BAS`, `G*.*`, `*`).
  Quote them so the shell doesn't expand them: `'disk.floppy.yaml:A:*.BAS'`.
- Each file is stored for its own computer, found as for `put` (`-d`, a header, keywords,
  characters, the setting `device`): a PC-1600 program in the PC-1600's form, a PC-1403
  program as the PC-1403 `SAVE`s it. A file only loads on the computer it was made for.
  The PC-1500 has no disk drive: its files and `-d pc1500` are refused.
- The image is always rewritten whole and atomically, and only if every file of the
  command succeeded — a failing `put` of three files stores none of them.

**Eject the disk in Calc-U-1600 first** (or quit the emulator). The emulator keeps an
inserted disk in memory and rewrites its file shortly after every disk access, which
would silently undo sde's changes.

The container format is specified in Calc-U-1600's `docs/Floppy-Image-Format.md`; the
filesystem inside a side is Sharp's (see the `PC-1600-Ref` corpus,
`PC-1600-Filesystem.md` §5).

### Cassette WAV files

The CE-150 (PC-1500 / PC-1500A), the CE-1600P (PC-1600, MODE 0) and the CE-126P
(PC-1403) save programs to cassette; a recording of such a tape is a WAV file. `sde` reads
one wherever it reads a file, **recognized by content** (any `.wav` name, or none):

- `sde info tape.wav` names the tape format — PC-1500 (CE-150), PC-1600 (CE-1600P) or
  PC-1403 (CE-126P) — and every file on it, with its type, name, addresses and content.
- `sde convert tape.wav [output]` writes each file on the tape as `get` writes a received
  one (BASIC as a listing, machine code with its header; PC-1403 machine code as a `.tap`).
  `tape.wav:NAME` picks one file of several.
- `sde put tape.wav` sends the file on the tape over serial (or onto a floppy image,
  `sde put tape.wav disk.floppy.yaml:A:`).

A WAV is **written only with `-f wav`**; no default changes:

- `sde convert prog.bas -f wav` / `sde get -f wav` write a WAV file,
- `sde put prog.bas -f wav` plays the tape through the audio output (the setting
  `audio.output`, else the system default) — for loading programs into a pocket computer
  that has a CE-150 or CE-1600P (with a cable from the headphone jack to the recorder
  input) but no serial interface. For the PC-1403, whose only link is audio, `put` plays
  the tape without `-f wav`.

The tape format follows the computer sde decides on (a header, keywords, `-d`, …).

**Reading is tolerant, but safe.** Recordings may be at any sample rate from 5 kHz, 8 to
32 bits or float, mono or stereo (the louder channel is used), quiet (down to about
−40 dBFS), noisy, polarity-inverted, played back up to 25 % too fast or too slow, and
with several % of wow and flutter. A file is only accepted when every checksum on the
tape matches; a damaged file is reported (`warning:` with its position on the tape),
never half-read.

**Writing is clean.** Phase-continuous tones at the nominal frequencies, the ROMs' own
framing, 16-bit mono at 48 kHz (`--sample-rate`). The ROMs write a very long lead-in
tone (PC-1500 about 8 s); sde writes about 2 s (PC-1500) or 3 s (PC-1600) by default,
enough for `CLOAD` with the recorder on the remote. `--leader <seconds>` sets any
length, `--leader rom` the original one.

Supported: BASIC programs and machine code on all three, the PC-1500's Reserve Area and
the PC-1403's `PRINT#` data (shown by `info`).
PC-1500 `DAT` / `DEF` files and PC-1600 ASCII (`CSAVE ,A`) and data files are
recognized and reported, but not converted.

### Who goes first

For `get`: start `sde get` first, then issue the save command on the Pocket
Computer. For `put`: issue the load command on the Pocket Computer first, then
run `sde put`. The device does not buffer outgoing data, so the ordering matters.

### What a file is: extension first, then content

sde takes the extension as the first guess (`.bas` a listing, `.bin` machine code, `.tap`
a PC-1403 tape image, `.txt` text, …) and checks the content. If the content doesn't fit,
the extension is ignored and the content decides; the decision line says so (`prog.bas:
machine code, CE-158 header (extension .bas ignored)`). A `.txt` file stays text even when
it looks like a listing. The table is a setting (`ext.<x>`), and `detect.extension = off`
goes by content alone. Details: [Manual §2.2](docs/Manual.md#22-what-is-the-file).

An `.asm` file is an assembly source: `convert` and `put` assemble it with the
[cuasm](https://github.com/tinue/Calc-U-Asm) library (see [Assembly sources](#assembly-sources-asm)).

When sde names a file it writes, it uses one convention everywhere (serial, disk image,
tape, `convert`):

| Content | ASCII form | Binary form |
|---|---|---|
| BASIC | `.bas` | `.bbas` |
| Reserve Area | `.sdar` | `.bsdar` |
| Variables | `.sdav` | `.bsdav` |
| Machine code | — | `.bin` |
| PC-1403 tape image (BASIC or machine code) | — | `.tap` |
| PC-1403 bare program lines | — | `.img` |
| Text | `.txt` | — |
| Unrecognized data | — | `.bin` |

The exception is a disk (a floppy image or a [host drive](#calc-u-1600-host-drive-s3)):
there BASIC is `NAME.BAS` in both forms, because that is how the PC-1600 and the PC-1403
save it.

### Scope: BASIC, machine language, Reserve Area, and Variables

`get`/`put` handle **BASIC programs, machine-language (assembly) programs, text,
Reserve Area, and Variables**. Reserve Area and Variables are PC-1500/1500A-only and
are not handled by `convert` — see [Data Formats](#data-formats) for their layout.

### Verbosity: `-v` / `-q` / config default

By default, every command runs quietly — only the essential result is printed
(the saved filename, a warning that matters regardless of verbosity, or an
error). `-v`/`--verbose` narrates every non-obvious decision made along the way
(which device was inferred and from where, whether a header was added/stripped,
which content type was detected, etc.) to stderr. `-q`/`--quiet` is *not* a
lower verbosity than the default — it exists only to force narration off for
one invocation when a config-file default has turned it on. Precedence:
`-v` > `-q` > the setting `verbose` > off.

### `--dry-run`

`--dry-run` reports what would happen and writes nothing:

- `get --dry-run` over serial still performs a **real receive** (it opens the port and
  waits for data) and runs detection, but doesn't write the output file. From a disk
  image or WAV it only reads.
- `put --dry-run` never opens the serial port, the audio device, or changes a disk
  image or folder.
- `del --dry-run` lists what would be deleted.

`convert` has no `--dry-run`.

### Config file

`sde` reads settings from `~/.sderc` (`%USERPROFILE%\.sderc` on Windows), a plain
`key = value` text file; nothing breaks if it's absent. **Every option is a setting**
(`eol = lf`, `leader = rom`, …) except `--start-address`, `--run-address`, `--raw`,
`--force` and `--name`, plus settings without an option: `device` (the order in which
computers are preferred), `link`, `port`, `emulator.dir`, `audio.output`,
`detect.extension`, `detect.device`, `ext.<x>`. A setting can be for one computer only:
`pc1600.port`, `pc1600.eol`. Keys and values are checked; `--set key=value` sets one for
a single command. The full list: [Manual §4](docs/Manual.md#4-configuration).

```
sde config                          # the setup: the settings most setups need, one by one
sde config list                     # every setting, its value and where it comes from
sde config set device pc1600, pc1403
sde config pick pc1600.port         # choose from the ports plugged in
sde config pick audio.output        # choose from the audio outputs
sde config unset device
sde put prog.bas --set eol=crlf
```

An option typed on the command line always wins over a setting.

---

## Command Reference

### `get` — Receive from Pocket Computer

```
sde get [options] [<output-file>]
```

Waits for the Pocket Computer to send data, then writes it to `<output-file>`.

If `<output-file>` is omitted, the filename is derived from the serial header
sent by the Pocket Computer; if the header also lacks a filename, `unnamed` is
used (a warning is printed in both fallback cases). If a filename is given but
lacks an extension, one is appended based on the data type and `--format`, per the
[extension table](#what-a-file-is-extension-first-then-content) (`.bas` for a listing, `.bbas`
for tokenized BASIC, `.bin` for machine language).

| Option | Description |
|---|---|
| `-d`, `--device <device>` | `pc1500`, `pc1500a`, `pc1600`, `pc1600emul`, `pc1500emul`, `pc1403`. The computer when the port isn't assigned to one; default: the first of the setting `device` that has a serial port. Configures baud rate and flow control before data arrives; decoding uses the device recorded in the received header, so a wrong guess doesn't corrupt the output, and sde warns about it. `pc1403` (or a computer whose link is audio): record the tape from the audio input (`--port` or the setting `audio.input` names the input) and decode it while it plays. |
| `-p`, `--port <port>` | Serial port: a name or a part of one. Default: the port assigned to a computer, else the only one plugged in (see [Serial Ports](#serial-ports)). sde prints `Waiting on <port> (<computer>, <baud> baud) …`. |
| `--no-flowcontrol` | `pc1600` only: open the port without RTS/CTS hardware flow control. Receiving needs no handshake (the host is fast enough), so this rarely matters for `get`. See [Sharp PC-1600](#sharp-pc-1600). |
| `-f`, `--format <format>` | Output format: `ascii` (default for BASIC and text), `binary` (default for machine code), `wav`. |
| `--eol <eol>` | Line ending of a de-tokenized listing or text file: `auto` (default: CRLF on Windows, LF elsewhere), `lf`, `crlf`, `cr`. |
| `--skip-header` | Omit the serial header from the saved binary file (`--format binary` only). The resulting file can't be auto-identified or reloaded by `sde` without it — a warning is printed. |
| `--raw` | Dump the received bytes verbatim, with no header/content detection at all. Requires an output file. See below. |
| `--dry-run` | Perform the real receive, run detection, but skip the file write — reports what would have been written. |
| `-v`, `--verbose` / `-q`, `--quiet` | See [Verbosity](#verbosity--v---q--config-default). |

**`--raw`:** for capturing an arbitrary byte stream that carries no serial
header at all — for example, a hand-written assembly program that just writes
bytes to the port. `--device` still selects baud rate and flow control, and the
per-device idle timeout (500 ms for PC-1600 family, 5000 ms for PC-1500 family)
that normally serves as a fallback end-of-transfer detector becomes the *only*
way the transfer is considered complete — no header/length parsing is
attempted, so header-shaped bytes inside the stream are never misinterpreted.
If a header matching the *same device family* as `--device` is found, it's
stripped from the saved bytes (verbose: "Stripping detected header"); a header
for the wrong family is left in place (verbose: "Not stripping `<flavor>`
header, as device is `<device>`"). After receiving, `sde` prints the byte count
and a 16-bit sum (mod 65536) of the saved bytes, for a manual cross-check
against a checksum the sender computes independently — printed even under
`--dry-run`, since it describes what was *received*, not whether it was saved.

### `put` — Send to Pocket Computer

```
sde put [options] <input-file>
```

Reads `<input-file>` and sends it to the Pocket Computer: sde decides what the file is,
which computer it is for, and the link and port (see [Manual §2](docs/Manual.md#2-how-sde-decides)),
and prints the decision line on stderr. Over the audio link (the PC-1403, or `-f wav`) the
file is played as a tape.

| Option | Description |
|---|---|
| `-d`, `--device <device>` | The computer. Default: a header or tape image decides; else the clues (keywords only one computer has, characters, the ports plugged in), then the setting `device`. `-d` that contradicts a header is an error. |
| `-p`, `--port <port>` | Serial port or audio output: a name or a part of one. Default: the setting for the computer, else the only free USB serial port / the default audio output. |
| `--no-flowcontrol` | `pc1600` only: disable RTS/CTS hardware flow control and pace the transfer byte-by-byte instead, like `pc1600emul`. By default a `pc1600` transfer is sent unpaced and the PC-1600's RTS throttles it. Use this when the cable has no working RTS/CTS lines (the transfer hangs); see [Sharp PC-1600](#sharp-pc-1600). |
| `-f`, `--format <format>` | For headerless ASCII BASIC input: `binary` (default when omitted) tokenizes it before sending; `ascii` sends it line-by-line, untokenized (slower; mirrors the device's `CLOADa`/ASCII load). On input detected as [text](#text), `binary` forces it to be tokenized as a BASIC listing — the override when a listing is not recognized as BASIC. Has no effect on machine language (always sent as raw binary) or on input that already has a header (always sent as-is). |
| `--start-address <hex>` | Load address for a **headerless** machine-language input (e.g. `38C5` or `0x38C5`). Required to send headerless machine code — see below. |
| `--run-address <hex>` | Auto-run address for a headerless machine-language input; requires `--start-address`. Defaults to `0xFFFF` (no auto-run) if `--start-address` is given without it. |
| `-I <dir>` | An `.asm` source: look for its includes in `<dir>` as well (repeatable); see [Assembly sources](#assembly-sources-asm). |
| `--raw` | Send a headerless machine-language file exactly as read, unmodified — even without `--start-address`. Overrides the error below. An `.asm` source is then sent as text, not assembled. |
| `--force` | Disk images and folders only: replace an existing file of the same name. |
| `--dry-run` | Decide, and report what would be sent (header present/added/omitted, size, addresses), without opening the port or the audio output. If the computer can't be reached now, says what is missing. |
| `-v`, `--verbose` / `-q`, `--quiet` | See [Verbosity](#verbosity--v---q--config-default). |

**Header handling:**
- A file that already carries a recognized CE-158/PC-1600 header is sent as-is.
- ASCII BASIC input is tokenized and wrapped in a freshly built header — unless
  `--format ascii` is given explicitly, in which case it's sent line-by-line,
  untokenized, with no header at all (see `-f`/`--format` above).
- Headerless machine-language input needs `--start-address` — `sde` builds a
  header from it (and `--run-address`, default `0xFFFF`). **Without** a header,
  `--start-address`, or `--raw`, `put` refuses rather than guessing what the
  bytes are.
- Plain text (see [Text](#text)) is converted to the Sharp character set with CRLF
  line ends and a trailing `1A` and sent without a header — PC-1600 family only.
  For the PC-1500, use `--raw`.
- An `.asm` source is assembled, and its loadable file is sent (see
  [Assembly sources](#assembly-sources-asm)).

### `dir`, `get`, `put`, `del` on a disk image

```
sde dir <image>.floppy.yaml[:<side>[:<pattern>]]
sde get [options] <image>.floppy.yaml:<side>:<NAME.EXT|pattern> [<output-file-or-dir>]
sde put [options] <file>... <image>.floppy.yaml:<side>:[<NAME.EXT>]
sde put [options] <file>... <directory>
sde del [--force] [--dry-run] <image>.floppy.yaml:<side>:<NAME.EXT|pattern>...
```

See [Disk images](#disk-images-calc-u-1600-calc-u-1403) for the addressing and the "eject first"
rule. `dir` lists name, size, date and time, attributes (`P` write-protected, `H`
hidden, `I` unknown) and the file's type, found from its content (the directory does
not record it), plus the free space. Without a side it lists both.

What `put` stores and `get` returns for the PC-1600, by what the file contains (the
PC-1403 follows below):

| Content | `put` stores (default) | `get` writes (default) | Options |
|---|---|---|---|
| BASIC listing | tokenized, 16-byte header, `NAME.BAS` | de-tokenized listing, `NAME.bas` | `put -f ascii`: store the listing as an ASCII program (what `SAVE "…",A` writes). `get -f binary`: keep it tokenized with its header (`NAME.bbas`); add `--skip-header` to drop the header. |
| BASIC saved as ASCII | — | the listing, `NAME.bas` | `--raw` for the stored bytes |
| Text (`.ASM`, `.CFG`, …) | Sharp character set, CRLF, trailing `1A` | UTF-8, `--eol` line ends, `1A` removed; name kept | `put -f binary`: tokenize it as BASIC after all (see below). `get -f binary` / `--raw`: the stored bytes |
| File with a PC-1600 header | unchanged | machine code: unchanged (header kept, `.bin` if no extension); BASIC: see above | `get --skip-header`: without the header. `put --start-address` with a header is an error. |
| Machine code without a header | **error** — give `--start-address` (24-bit: bank in the top byte, e.g. `1C000` = bank 1, `C000`) and optionally `--run-address` (default: no auto-start), which adds a header; or `--raw` | — | |
| File with a PC-1500 header, SDAR, SDAV | **error** (PC-1500 data) | — | `put --raw` stores it anyway |
| Anything else | **error**, as for headerless machine code | unchanged, with a warning | |

**BASIC or text?** A headerless file counts as a BASIC listing only if its lines look
like listing lines: at most 4 spaces, a line number, exactly one space or tab, then the
statement. The test is strict on purpose. Text taken for BASIC would be tokenized and
ruined — a data file such as a game's high-score list (`      50        1 MARTIN`)
must stay text — while a listing taken for text still works: it is stored as an ASCII
program, which the PC-1600 `LOAD`s. If a real listing is taken for text, `put -f binary`
forces tokenizing; it fails if the file has no numbered lines. Line numbers need not
increase (`#SEGMENT` restarts them).

`put` names the file on the disk after the host file (upper-cased; `BAS` for BASIC,
otherwise the host extension). A name after the side renames it (one input file only):
`sde put hello.bas disk.floppy.yaml:A:HI.BAS`. An existing file is only replaced with
`--force`. With a wildcard, `get` writes into a directory (default: the current one);
`--raw` writes every file exactly as stored. `--dry-run` never changes the image.
`--port`, `--no-flowcontrol` and `--device pc1500`/`pc1500a` don't apply to images.

**PC-1403 files** are stored as the PC-1403's ROM saves them on the CE-140F (checked byte
for byte against the ROM in Calc-U-1403): a listing tokenized as `SAVE` writes it (a 16-byte
header `FF 20 …`, then the program); `-f ascii` as `SAVE …,A` (CR LF, final `1A`); machine
code with `--start-address` / `--run-address` as `SAVE M` (the run address is where
`LOAD M` starts it); text in the PC-1403's characters; a `.tap` becomes the matching disk
file. They carry no time stamp: the CE-140F has no clock. `get` writes a listing (or with
`-f binary` the stored file, `.bbas` / `.bin`); `-d pc1403` reads a text file in the
PC-1403's characters (√, π, ♠ …).

**A folder as the disk.** With an existing directory as the last argument, `put`
stores the files there exactly as on a floppy side: same conversions, 8.3 names, BASIC
tokenized as `NAME.BAS`, `-f ascii` for an ASCII program, `--force` to replace,
`--dry-run`. New files are created upper-case; an existing file is matched ignoring
case and keeps its host spelling. A host file whose name isn't 8.3 is refused (rename
it first). This prepares a folder for Calc-U-1600's or Calc-U-1403's host drive, see
[below](#calc-u-1600-host-drive-s3). `get <folder>:<NAME|pattern>` takes files off it the
same way (`sde get ~/s3:'*.BAS' listings/`); `dir` and `del` don't take a folder.

### Cassette WAV files: `convert`, `put`, `info`

```
sde convert [options] <tape.wav>[:<NAME>] [<output-file-or-dir>]
sde put     [options] <tape.wav>[:<NAME>] [<image>.floppy.yaml:<side>:[<NAME.EXT>]]

sde convert [options] <input> [<output.wav>] -f wav
sde get     [options] -f wav [<output.wav>]
sde get     [options] -f wav <image>.floppy.yaml:<side>:<NAME.EXT|pattern> [<output-or-dir>]
sde put     [options] <input> -f wav
```

See [Cassette WAV files](#cassette-wav-files). A WAV source is found by content;
`-f wav` makes a WAV the target. Files taken off a tape are named after the file on the
tape (`LANDER.bas`). The input to `-f wav` is anything `put` could send: a BASIC listing
(tokenized for the computer sde decides on), tokenized BASIC or machine code with a
header, a PC-1403 `.tap`, headerless machine code with `--start-address`, a Reserve Area
(SDAR), or another WAV (re-encoded clean).

| Option (with `-f wav`) | Description |
|---|---|
| `--name <NAME>` | File name on the tape (at most 16 characters). Default: the name in the header, else the input file's name, upper-cased. `CLOAD "NAME"` looks for it. |
| `--leader <SECONDS\|rom>` | Lead-in tone before each file. Default about 2 s (PC-1500) / 3 s (PC-1600); `rom`: the ROMs' own length (about 8 s / 3.3 s). |
| `--sample-rate <HZ>` | Sample rate of a written WAV file, 16000–192000 (default 48000; below 16 kHz the PC-1600's `CLOAD` fails). Playback (`put`) uses the audio device's rate. |
| `--clean` | `put -f wav` of a WAV: decode it and play a freshly encoded tape instead of the recording. |

**Playing to the pocket computer (`put -f wav`).** Connect the computer's headphone
output to the cassette interface's tape input: the plug the CE-150 or CE-1600P
normally puts into the recorder's `EAR` socket. Turn the volume up (start high and
lower it if loading fails). `sde` prints the format, length and what to type,
then waits for Enter: type `CLOAD` (`CLOAD M` for machine code) on the pocket computer
first, then press Enter (`--no-hints` plays at once). A WAV input is played as
recorded (resampled to the device); `--clean` plays a re-encoded copy instead, which
helps with a noisy recording. `--dry-run` reports the length without touching the audio
device.

### `convert` — Tokenize / de-tokenize BASIC, add / strip a machine-code header, offline

```
sde convert [options] <infile> [<outfile>]
```

No Pocket Computer or serial connection involved. Direction is chosen from file
content:

* ASCII BASIC in → tokenized BASIC out (wrapped in a CE-158 or PC-1600 header, or a
  PC-1403 tape image, chosen by `--device`), so the result can be sent later with `put`
  or read back with `convert`. `-f img` writes the bare program lines instead, without
  a header (`.img`, as PocketTools' `bas2img` does).
* Tokenized BASIC in → ASCII BASIC out. The input **must** carry a CE-158 or
  PC-1600 header or be a PC-1403 tape image or disk file; a headerless tokenized payload
  is rejected, except bare program lines (`.img`), whose computer sde finds from their
  structure.
* Machine code **with** a CE-158 or PC-1600 header in → the bare machine code out,
  header stripped (`prog.bin` → `prog.pure.bin`). The load and run addresses are
  printed, since the output no longer records them. Bytes after the length the
  header records are dropped.
* Headerless input **with `--start-address`** → machine code behind a new MACHINE
  header, CE-158 or PC-1600 per `--device` (`prog.bin` → `prog.ce158.bin` /
  `prog.pc1600.bin`), or a PC-1403 `CSAVE M` tape image (`prog.tap`). `--start-address` is what marks the input as machine code,
  so it is required: headerless input that is not a BASIC listing is an error
  without it. An input that already has a header is an error too (strip it first).

Reserve Area and Variables are rejected.

`.bas` is the extension for ASCII listings, `.bbas` for tokenized BASIC, `.bin` for
machine code (see [What a file is](#what-a-file-is-extension-first-then-content)). An
extension that disagrees with the content is ignored, and the decision line says so. Tokenized BASIC named `PROG.bas` (as a PC-1600
disk names it) whose listing would get its own name is renamed to `PROG.bbas` first,
and the listing is written to `PROG.bas`; the summary line says so, `-v` says why. If
`PROG.bbas` exists, that is an error — give an `<outfile>`. A machine-code
output name drops a `.pure`/`.ce158`/`.pc1600` tag already in the input name
(`prog.ce158.bin` → `prog.pure.bin`, not `prog.ce158.pure.bin`); the CE-158 header's
filename field is that base name, upper-cased. An explicit `<outfile>` without an
extension gets `.bin`. `convert` never overwrites its input file: if the output name
would be the input (other than the rename above), it stops with an error — give an
`<outfile>`.

With no `<infile>` and data on stdin, `sde` reads stdin and writes the converted bytes
to stdout (in that mode, direction is always ASCII→tokenized, and `--start-address` is
not accepted).

#### Assembly sources (`.asm`)

An input named `.asm` is an assembly source for
[cuasm](https://github.com/tinue/Calc-U-Asm), the assembler of the Calc-U-SDK. sde
assembles it with the cuasm library, which writes the plain bytes, and makes the loadable
file of its `.machine` from them (the `cuasm` program writes no loadable files):

| `.machine` | File |
|---|---|
| `pc1401`, `pc1402`, `pc1403`, `pc1403h`, `pc1421` | `X.tap`: a `CSAVE M` tape image |
| `pc1500`, `pc1500a`, or `pc1600` with `.cpu lh5801` or `lh5803` | `X.ce158.bin`: CE-158 header + code |
| `pc1600` with `.cpu z80` | `X.pc1600.bin`: PC-1600 header + code |

A source may name several machines (`.machine pc1500, pc1500a`); they must all load the same file.

```
sde convert -I ~/Calc-U-SDK/machines/pc1403/include game.asm   # → game.tap
sde put -I ~/Calc-U-SDK/machines/pc1500/include game.asm       # assembled, then sent
```

- **`convert`** writes the file beside the source (a source with several outputs, one
  per bank, writes one file each), or to `<outfile>` when it has one output.
- **`put`** sends the loadable file to the computer without writing it. A source with
  several outputs is refused (write them with `convert` and put each). On a floppy image
  or a host drive, an `.asm` file is stored as it is: as text.
- **Options:** only `-I <dir>` (look for includes there too, after the including file's
  directory; repeatable) reaches the assembler, and `--name <NAME>` names the file (the
  name in the header; default: the source's name, upper case, cut to the format's
  length). The
  addresses come from the source's `.org` and `.entry`, so `-d`, `-f` and
  `--start-address` do not apply. Listings, symbols, debug info and the other options
  are the `cuasm` program's.
- **Starting it:** `put` names where the code is loaded (`loaded at &40C5`), and after
  the put shows the source's `.usage` lines, how to start the program, with values
  filled in (`.usage "X=[number of passes]: CALL &{ENTRY},X"` → `X=[number of passes]:
  CALL &40C5,X`). On a PC-1403 without `.usage`, `.entry` gives "CALL &XXXX".
- **Diagnostics** are printed as cuasm prints them (`game.asm:12:5: error: …`). On an
  error nothing is written or sent, and sde exits with 1. A source without `.machine`
  has no loadable file: assemble it with `cuasm` into plain bytes, and add a header
  with `convert --start-address`.

| Option | Description |
|---|---|
| `-d`, `--device <device>` | `pc1500`, `pc1500a`, `pc1600`, `pc1600emul`, `pc1500emul`, `pc1403`. Selects the keyword table + header flavor when tokenizing, and the header flavor for `--start-address`. Default: the clues (keywords, characters), then the setting `device`. Ignored when de-tokenizing or stripping (the device comes from the input). |
| `-f`, `--format <fmt>` | `wav`: write a cassette WAV. `img`: tokenize into bare program lines, no header (`.img`). |
| `--eol <eol>` | Line ending for a de-tokenized listing: `auto` (default; CRLF on Windows, LF elsewhere), `lf`, `crlf`, `cr`. Ignored when tokenizing — CR and CRLF input are always accepted. |
| `--start-address <hex>` | Add a machine-code header with this load address to a headerless input (e.g. `38C5` or `0x38C5`). PC-1500: 16-bit. PC-1600: 24-bit, bank in the top byte (e.g. `1C000` = bank 1, `C000`). |
| `--run-address <hex>` | Auto-run address for the added header; requires `--start-address`. Default: no auto-start (`FFFF`; on the PC-1600 in the load address's bank, as `BSAVE` writes it). A PC-1403 tape image has no run address. |
| `-v`, `--verbose` | Explain each step on stderr: bytes read, detected content, keyword table / header used, the header found or added (flavor, size, filename, load/run address, payload length), dropped trailing bytes, bytes written. |

```
sde convert myprogram.bas
    → myprogram.bbas  (CE-158 header + tokens)

sde convert -d pc1600 myprogram.bas out.bbas
    → out.bbas  (PC-1600 header + tokens)

sde convert myprogram.bbas
    → myprogram.bas  (readable listing)

sde convert S3/GAME.BAS
    → GAME.BAS renamed to GAME.bbas, listing in GAME.bas

cat myprogram.bas | sde convert > myprogram.bbas

sde convert prog.bin --start-address 38C5
    → prog.ce158.bin  (CE-158 MACHINE header, load 38C5, no auto-start)

sde convert -d pc1600 prog.bin --start-address 1C000 --run-address 1C000
    → prog.pc1600.bin  (PC-1600 MACHINE header, bank 1)

sde convert prog.ce158.bin
    → prog.pure.bin  (header stripped)

sde convert -d pc1403 game.bas
    → game.tap  (PC-1403 tape image, CSAVE "GAME")

sde convert game.tap
    → game.bas  (readable listing)

sde convert -d pc1403 -f img game.bas
    → game.img  (bare program lines, as the PC-1403 stores them)

sde convert game.img
    → game.bas  (the line structure says PC-1403)

sde convert -d pc1403 code.bin --start-address E030
    → code.tap  (CSAVE M tape image, start E030)
```

#### PC-1403

`--device pc1403` tokenizes as the PC-1403 ROM does when a line is typed, checked byte
for byte against the real ROM in an emulator: abbreviations by the ROM's table order
(`D.` is `DIM`, `DE.` is `DEGREE`, `AS.` is `ASN`), no longest match (`TOTAL` is `TO` +
`TAL`), spaces dropped outside strings and `REM` (`P R I N T` is `PRINT`), lower case
stored upper case, `DATA` tokenized, `√` and `π` as the characters FC and FB, one `:`
after the line number dropped, lines sorted, and a line number alone deleting its line.
A listing with a character the PC-1403 does not have is an error. This differs in places
from PocketTools' `bas2img`, which has its own abbreviation table and drops the space
after `REM`.

Its file header is a tape image, `.tap`: the bytes of a `CSAVE` / `CSAVE M` file with
all checksums, as PocketTools (`bin2wav --tap`) and SharpManager write them; sde writes
the same bytes as PocketTools. Read: BASIC (with or without password), machine code and
`PRINT#` data; written: BASIC and machine code. Cassette WAVs (CE-126P) are read and
written, and played with `put`; floppy images and host drives (CE-140F) hold its `SAVE`
files. `get -d pc1403` receives a `CSAVE` through the audio input, decoded live. The formats in circulation: [docs/PC-1403-File-Formats.md](docs/PC-1403-File-Formats.md).

With `-v`:

```
$ sde convert -v prog.bin --start-address 38C5
Read 7 bytes from prog.bin
Detected content: unrecognized content
No header; treating the input as machine code (--start-address)
Adding CE-158 MACHINE header (27 bytes): name=PROG load=0x38C5 run=0xFFFF (no auto-start), payload 7 bytes
Wrote 34 bytes to prog.ce158.bin
Converted prog.bin -> prog.ce158.bin (CE-158 header added, load=0x38C5)
```

### `info` — Describe a file

```
sde info [-v] <file>
```

Reads a local file and prints what it holds: a one-line verdict, then details. Nothing
is changed and no Pocket Computer is involved.

```
$ sde info prog.ce158.bin
LH5801 machine code, CE-158 header
  kind:         ml-lh5801
  file size:    34 bytes
  header:       CE-158, 27 bytes at offset 0
  name:         PROG
  load address: 0x38C5
  end address:  0x38CB
  run address:  none (0xFFFF, no auto-start)
  payload:      7 bytes
```

| Verdict | Details |
|---|---|
| `PC-1500 tokenized BASIC program, CE-158 header` / `PC-1600 tokenized BASIC program, PC-1600 header` | header, name (CE-158), payload size, line count, line-number range |
| `LH5801 machine code, CE-158 header` / `Z80 (SC7852) machine code, PC-1600 header` | header, name (CE-158), load / end / run address (PC-1600 with its bank), payload size |
| `PC-1403 tokenized BASIC program, PC-1403 tape image` / `SC61860 machine code, PC-1403 tape image (CSAVE M)` / `PC-1403 variables saved by PRINT#, PC-1403 tape image` | name, tape ID, password, payload size; line count and range (BASIC); load / end address and the four unsettled header bytes (machine code); the blocks (`PRINT#`). A checksum that does not match is a warning |
| `PC-1403 tokenized BASIC program, disk file (SAVE)` / `SC61860 machine code, PC-1403 disk file (SAVE M)` | payload size, line count and range; load / end / entry address |
| `ASCII BASIC listing` | line count, line-number range, line endings, `1A` end mark, which keyword tables (PC-1500, PC-1600, PC-1403) tokenize it |
| `Reserve Area, CE-158 header` / `Reserve Area, SDAR text` | name, number of assigned keys |
| `Variables, CE-158 header` / `Variables, SDAV text` | name, number of variables |
| `Plain text` | line count, line endings, `1A` end mark |
| `probably LH5801 machine code, no header (heuristic)` / `probably Z80 (SC7852) machine code, no header (heuristic)` / `binary data, no header; CPU not recognized` | size |
| `PC-1500 (CE-150) cassette WAV: …` / `PC-1600 (CE-1600P, MODE 0) cassette WAV: …` / `PC-1403 (CE-126P) cassette WAV: …` | sample rate, bits, channels, length, level; for one file on the tape its tape speed, save date (PC-1600) and the details of its content as above; for several, one line per file. Damaged or unsupported files appear as `warning:` lines with their position on the tape. |
| `WAV file, no tape signal found` | the audio facts |

Problems appear as `warning:` lines: a payload shorter than the header says, trailing
bytes after it, `00` noise before the header, a header cut short, a BASIC payload that
does not de-tokenize.

**Which CPU.** Headers don't record the CPU. A CE-158 header is reported as LH5801 code
(PC-1500 family), and a PC-1600 header as Z80 code, since the PC-1600's `BSAVE` runs on
its Z80. If the payload clearly looks like the other CPU, a `code looks like:` line
says so. For a **headerless** binary the CPU is a guess, and is labelled as one. The
bytes are decoded as both instruction sets, looking for undocumented opcodes,
relative branches that land on instruction boundaries, and typical instructions,
compared with what random bytes give. Files of 1 KB or more are judged in 512-byte
windows, so data tables don't drown out code. Tested on 35 Z80 programs and slices of
the PC-1500 ROM, no program got the wrong CPU; files under 16 bytes, and code too
short or too mixed with data, are reported as not recognized. `-v` prints the numbers
behind the guess on stderr.

The `kind:` line is the same one-word token the library returns from
`sde_file_kind` / `sde_file_info` (`ml-lh5801`, `basic-pc1600`, `raw-z80`, …) — see
[File kind (program loaders)](library.md#file-kind-program-loaders).

### `config` — Settings in `~/.sderc`

```
sde config                  # the setup: computers, links, ports, audio, a few preferences
sde config list
sde config get <key>
sde config set <key> <value>
sde config unset <key>
sde config pick <key>
```

See [Config file](#config-file) and [Manual §4](docs/Manual.md#4-configuration).

---

## Pocket Computer Commands

### Sharp PC-1500 / PC-1500A

#### One-time serial port setup

The PC-1500 uses the CE-158X's USB port (U1). Before each session, redirect
serial I/O to that port (must be re-entered after each power cycle or `NEW`):

```
SETDEV U1,CI,CO
```

#### Receive a program from the PC (`put`)

Issue the load command on the PC-1500 **before** starting `put`:

| To receive... | Command |
|---|---|
| Tokenized BASIC (binary, default) | `CLOAD` |
| ASCII BASIC | `CLOADa` |
| Machine language | `CLOADM` |

`sde` sends BASIC as tokenized binary by default for the fastest, most reliable
transfer. Machine language is always binary and always requires `CLOADM` —
`CLOAD`/`CLOADa` only load BASIC programs.

#### Send a program to the PC (`get`)

Start `sde get` **first**, then issue the save command on the PC-1500:

| To send... | Command |
|---|---|
| Tokenized BASIC (binary, default) | `CSAVE` or `CSAVE"filename"` |
| ASCII BASIC | `CSAVEa` |
| Machine language | `CSAVE M start,end[,run]` (or `CSAVEM`) |

Machine language is always saved with `CSAVE M`, giving the start/end addresses
of the memory block to send. See [`CSAVE M` in the CE-150
reference](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/CE-150-Reference.md#csave-m--save-machine-language)
for the full syntax.

### Sharp PC-1600

#### Serial port setup (after each power-on or reset)

```
SETCOM "COM1:",9600,8,N,1,N,N
INIT "COM1:",1024
OUTSTAT "COM1:"
RCVSTAT "COM1:",28,0
SNDSTAT "COM1:",24,0
```

These configure the port at 9600 baud, 8 data bits, no parity, 1 stop bit, and a
1024-byte buffer. `OUTSTAT "COM1:"` lets the PC-1600 drive its RTS line itself:
it drops RTS while its buffer is full. `sde put` uses RTS/CTS hardware flow
control by default and waits for that signal, so it sends at full speed without
overrunning the PC-1600.

RTS/CTS works in both directions. `SNDSTAT "COM1:",24,0` makes the PC-1600
check its CTS line, which carries the PC's RTS, before it sends each byte, so
`sde get` can hold it back. `RCVSTAT "COM1:",28,0` makes it accept every byte:
`RCVSTAT` only filters incoming bytes by the state of the input lines, it is not
flow control, so `28` (check nothing) is right with RTS/CTS too. The trailing
`0` means "no timeout". Always give both values: an omitted protocol or timeout is not "none"
but a ROM default (a timeout of about 30 seconds, after which `LOAD` stops with
`ERROR 142`).

Because there is no timeout, a broken handshake does not produce an error. The
transfer **hangs** instead. If that happens, check the RTS/CTS wiring of the
cable (see [Hardware notes](docs/HardwareNotes.md)), or pass `--no-flowcontrol`
to `sde`, which paces the transfer instead and needs no handshake lines. With
`--no-flowcontrol` also set `SNDSTAT "COM1:",28,0`: with `24` and no CTS line,
the PC-1600 waits forever when it sends.

#### Receive a program from the PC (`put`)

Issue the load command **before** starting `put`. The PC-1600 auto-detects
ASCII vs. binary:

```
LOAD "COM1:"          ' or LOAD "COM1:",R to auto-run after loading
```

#### Send a program to the PC (`get`)

Start `sde get` **first**, then on the PC-1600:

```
SAVE "COM1:"
```

#### PC-1600 serial command reference

| Command | Purpose |
|---|---|
| `SETCOM "COM1:",<baud>,<bits>,<parity>,<stop>,<xon>,<shift>` | Configure baud rate and protocol. |
| `INIT "COM1:",<buffer-size>` | Set receive buffer size (default after power-on is 40 bytes). |
| `OUTSTAT "COM1:"` | Enable dynamic RTS/DTR flow control. |
| `RCVSTAT "COM1:",<protocol>,<timeout>` | Input lines that must be on to accept a byte (bit 2 = CTS, 3 = CD, 4 = DSR; a `0` bit means "required"); others are discarded. `28` accepts everything (use this with `sde`). Timeout in 0.5 s units, `0` = none. |
| `SNDSTAT "COM1:",<protocol>,<timeout>` | Input lines that must be on before each byte is sent (same bits). `24` waits for CTS (use this with `sde`'s RTS/CTS default), `28` sends without waiting (use this with `--no-flowcontrol`). Timeout in 0.5 s units, `0` = none. |
| `SETDEV "COM1:"[,KI][,PO]` | Redirect `INPUT`/`LPRINT`/`LLIST` to the serial port. |
| `PCONSOLE "COM1:",<line-length>,<eol>` | Line length and EOL (`0`=CR, `1`=LF, `2`=CR/LF) for serial output. |

---

## Data Formats

### ASCII BASIC

Standard Sharp BASIC source code, one line per line number. De-tokenized listings
always spell keywords out in full; when tokenizing for the PC-1500, the dotted
abbreviations the PC-1500 accepts (`P.` for `PRINT`, `GOS.` for `GOSUB`) are expanded:

```
10 FOR I=1 TO 10
20 PRINT I
30 NEXT I
```

This is `get`'s default output for any BASIC program, whether the device sent
it as binary or ASCII.

### Binary (tokenized BASIC / machine language)

Raw binary format as used by the Pocket Computer's cassette/serial interface.
The PC-1500 family uses a 27-byte CE-158 header; the PC-1600 uses a 16-byte
header. Both carry a type field (BASIC or machine language), a payload length,
and — for machine language — load/run addresses.

Use `--format binary` with `get` to save the file in binary form (header
included by default, so the file can be sent straight back with `put`
unmodified). Machine language can only be saved in binary form: over serial,
where `get` defaults to `--format ascii`, give `--format binary`; from a disk image
or tape the format follows the content.

### Text

Any other UTF-8 text whose characters all exist in the Sharp character set (treated
as IBM code page 437) — assembler source, configuration files and the like. On the
PC-1600 (and on its disks) such a file is an "ASCII file": no header, CRLF line ends,
a final `1A` byte. `sde` converts in both directions; a character with no equivalent
in the Sharp set is an error naming its line and column.

### Reserve Area (SDAR)

PC-1500/1500A only (`CSAVEr`/`CLOADr`); not reachable through `convert`, only
`get`/`put`. The binary payload behind a CE-158 header is a fixed 188 bytes: three
26-byte key-layer labels, followed by a 110-byte key-content pool. The pool is a
sequence of `[key code][content bytes...]` entries terminated by `0x00`; each of the
three layers has six keys, with key codes `0x01`-`0x06` (layer 1), `0x11`-`0x16`
(layer 2), and `0x09`-`0x0E` (layer 3). A key with no assigned content has no entry.
Content bytes mix literal characters with 2-byte BASIC keyword tokens.

`get --format ascii` (the default) renders this as SDAR text:

```
; sde-reserve:1.0 pc1500
; Filename: MYAPP

[layer 1]
label: MENU
key 1: PRINT
key 2:
key 3:
key 4:
key 5:
key 6:

[layer 2]
...
[layer 3]
...
```

All three `[layer N]` sections and all six `key N:` lines are always present (content
may be empty). `put` accepts this text back and tokenizes it, erroring if the encoded
pool would exceed the 110-byte hardware limit. `.sdar` is the extension for this ASCII
form; `get -f binary` writes the tokenized form as `.bsdar`.

### Variables (SDAV)

PC-1500/1500A only; not reachable through `convert`, only `get`/`put`. The binary
payload behind a CE-158 header is a sequence of records with no fixed total length —
each record is a `0x00` separator, a 4-byte prefix (record length, array dimension,
reserved, type), then data. A `0x88` type byte marks numeric data (8-byte
PC-1500-hardware BCD floats — see `crates/sharpdx/src/bcd.rs`'s doc comment for the exact byte
layout); any other type byte is a string element's length in bytes. A `0` dimension
byte marks a scalar; a nonzero value `N` marks an array of `N + 1` elements (a
`DIM`'d variable).

`get --format ascii` (the default) renders this as SDAV text:

```
; sde-variables:1.0 pc1500
; Count: 3
; Filename: MYAPP
42
"Hi there!"
DIM (2)
1
2
3
```

`; Count:` is the number of top-level records (one per scalar or whole array); `put`
recomputes it from the parsed text and errors on a mismatch. A numeric array is a
`DIM (<dimMax>)` header followed by `dimMax + 1` decimal lines; a string array is a
`DIM $(<dimMax>)*<maxLen>` header followed by `dimMax + 1` double-quoted lines
(`\`, `"`, and non-printable bytes escaped as `\\`, `\"`, `\xHH`). `.sdav` is the
extension for this ASCII form; `get -f binary` writes the binary form as `.bsdav`.

Whether the PC-1600 protocol has equivalent header types for either format is
unresearched — `sde` recognizes Reserve Area/Variables only behind a CE-158 (PC-1500)
header.

---

## Common Workflows

### Transfer a BASIC program from the PC-1500 and keep it editable

```
sde get myprogram.bas
```

On the PC-1500: `SETDEV U1,CI,CO` then `CSAVE` — `sde` de-tokenizes the binary
and writes a readable ASCII listing.

### Send a modified program back

```
sde put myprogram.bas
```

On the PC-1500: `SETDEV U1,CI,CO` then `CLOAD`.

### Send as ASCII instead of binary (e.g. to diagnose a tokenization problem)

```
sde put --format ascii myprogram.bas
```

On the PC-1500: `SETDEV U1,CI,CO` then `CLOADa`.

### Load a machine-language program onto the PC-1500

```
sde put --start-address 38C5 --run-address 38C5 program.bin
```

On the PC-1500: `SETDEV U1,CI,CO` then `CLOADM`.

### Save a machine-language program from the PC-1500

Start `sde get` **first**, then on the PC-1500, e.g. `CSAVE M &38C5,&3A00`:

```
sde get program.bin --format binary
```

### Put programs on a Calc-U-1600 floppy

Eject the disk in Calc-U-1600 first, then:

```
sde dir  Progs.floppy.yaml
sde put  hello.bas notes.txt Progs.floppy.yaml:A:
sde put  monitor.bin Progs.floppy.yaml:A:MON.BIN --start-address C0C5
sde get  'Progs.floppy.yaml:A:*.BAS' listings/
sde del  Progs.floppy.yaml:A:OLD.BAS
```

On the PC-1600: `LOAD "X:HELLO.BAS"`, `OPEN "X:NOTES.TXT" FOR INPUT AS #1`,
`BLOAD "X:MON.BIN"`.

### Calc-U-1600 host drive (S3:)

Calc-U-1600's **File ▸ Mount Directory…** makes a folder the PC-1600 drive `S3:`, used
byte for byte like a RAM disk: `LOAD` expects tokenized BASIC named `NAME.BAS`. An
ASCII listing loads too, but only within the ROM's line-length limit, which many
programs from the internet exceed. Fill the folder with tokenized copies:

```
sde put -v *.bas ~/pc1600/s3/
```

Each listing is tokenized for its computer (PC-1600, or PC-1403 for Calc-U-1403's host
drive `X:`) and stored as `NAME.BAS`; `-v` notes that the file is binary despite the
`.BAS`. `sde get ~/pc1600/s3:'*.BAS' listings/` takes them back as listings. To compare an ASCII load with a binary one,
store the listing as well, under a second name:
`cp game.bas gamea.bas && sde put -f ascii gamea.bas ~/pc1600/s3/`. Names must be 8.3.
On the PC-1600: `LOAD "S3:GAME.BAS"`.

### Load a program without a CE-158 (through the audio output)

On the PC-1500 with CE-150: connect the computer's headphone output to the CE-150's
`EAR` plug (the one that normally goes into the recorder) and turn the volume up. Then:

```
sde put lander.bas -f wav       # prints what to type, waits for Enter
```

Type `CLOAD` on the PC-1500, then press Enter on the computer. For machine code,
`sde put mc.bin -f wav --start-address 7C01` and `CLOAD M`. A PC-1600 listing (one with
a PC-1600 keyword, or `-d pc1600`) becomes a CE-1600P tape; to make that the PC-1600's
default, `sde config set pc1600.link audio`. A PC-1403 program plays without `-f wav`.

### Digitize an old cassette

Record the tape with any audio program (mono or stereo, 44.1 or 48 kHz), then:

```
sde info tape.wav               # which files survived, and how fast the tape ran
sde convert tape.wav programs/  # every file on it
sde convert tape.wav clean.wav -f wav   # a clean copy for playing back later
```

### The emulator without `--port`

```
sde put myprogram.bas -d pc1600emul     # ~/Calc-U-1600/calcu1600-rs232c.serial
sde get -d pc1500emul                   # ~/Calc-U-1600/calcu1600-ce158.serial
```

The sockets are found in `~/Calc-U-1600`, Calc-U-1600's own folder. If yours are
elsewhere: `sde config set emulator.dir <folder>`.

### Preview a `put` without touching hardware

```
sde put --dry-run --start-address 38C5 program.bin
```

### Specify the serial port manually

```
sde get myprogram.bas --port /dev/cu.usbserial-A50285BI
```

---

## Troubleshooting

**`sde` exits immediately with a port error (`get`/`put`)**
The serial port wasn't found or auto-detection was ambiguous/unsupported on
your platform (see [Serial Ports](#serial-ports)).
Use `--port` to specify it explicitly.

**`ERROR 67` on the PC-1500 when loading ASCII**
A line in the program exceeds 80 characters. Load as binary instead (omit `a`
from `CLOADa`).

**`ERROR 61` on the PC-1500 when loading binary**
The binary file lacks a CE-158 header. `sde` adds the header automatically when
sending a recognized ASCII/machine-language input; this shouldn't occur with
files produced by `sde get`. For a third-party binary, supply `--start-address`
or check it already has a valid header.

**Machine-language program loads but reports a garbled/wrong header, or won't run**
`CLOAD` only loads BASIC programs — it doesn't understand a machine-language
payload even with a correct header. Use `CLOADM` on the PC-1500. Likewise, use
`CSAVE M start,end[,run]` (not plain `CSAVE`) to send machine language to `get`.

**`put` refuses a machine-language file with "needs --start-address"**
The input has no recognizable header and no `--start-address` was given. Either
supply `--start-address` (and optionally `--run-address`), or pass `--raw` if
the bytes are intentionally headerless and should be sent exactly as-is.

**"several pocket computers fit" / the program went to the wrong computer**
Nothing in the file tells the computers apart (a listing with only common keywords),
and the setting `device` couldn't decide among the ones left. The error names what would
decide: `-d`, or `sde config set device pc1600, pc1403` to prefer a computer. The
decision line always shows what sde chose and why; `-v` adds what each clue ruled out.

**The PC-1403 does not load the tape (`put` over audio)**
Check the cable goes into the CE-126P's tape input (the `EAR` plug), and turn the volume
up; start `CLOAD` before pressing Enter in sde. `sde config pick audio.output` chooses
the output when the system default is not the one the cable is on.

**`get -d pc1403` waits, warns about the level, or stops with a checksum error**
The CE-126P's `MIC` plug goes into the audio input (`sde config pick audio.input` if it isn't
the system default). Set that input's volume to its maximum (macOS: Audio MIDI Setup); the
CE-126P gives a microphone-level signal, and sde needs no gain of its own, but a hardware
volume near zero leaves only noise. `-v` prints the level sde measured on the leader. "clips":
turn the input volume down. A checksum error means the signal was disturbed: check the
plug, keep the cable away from power supplies, and try again.

**Data corruption or incomplete transfer (PC-1500)**
The PC-1500 requires paced transmission; `sde` applies a 1 ms delay between
bytes and a 300 ms pause after the header automatically. If problems persist,
check the USB cable and CE-158X connection.

**The PC-1600 serial port stops responding**
Re-enter the full setup sequence on the PC-1600:
```
SETCOM "COM1:",9600,8,N,1,N,N
INIT "COM1:",1024
OUTSTAT "COM1:"
RCVSTAT "COM1:",28,0
SNDSTAT "COM1:",24,0
```

**`put` hangs on the PC-1600, or `sde` reports "bytes not sent: the PC-1600 never raised CTS"**
`sde put` waits for the PC-1600's RTS signal, which reaches the PC as CTS. If
that signal never arrives, nothing is sent: the PC-1600 waits in `LOAD`
forever, and `sde` gives up after a few seconds without progress. Check that
the PC-1600 was set up with `OUTSTAT "COM1:"` and is waiting in `LOAD "COM1:"`,
and that RTS and CTS are wired crosswise and inverted (see [Hardware
notes](docs/HardwareNotes.md)). If your cable has no RTS/CTS lines, use
`sde put --no-flowcontrol`, which paces the transfer instead.

**`SAVE "COM1:"` hangs on the PC-1600 while `sde get` is waiting**
With `SNDSTAT "COM1:",24,0` the PC-1600 sends only while its CTS line is on,
and that line carries the PC's RTS. If it never comes on, the PC-1600 waits
forever. Check that RTS and CTS are wired crosswise and inverted. If your cable
has no RTS/CTS lines, press `BREAK`, set `SNDSTAT "COM1:",28,0` and use
`sde get --no-flowcontrol`.

**`ERROR 142` on the PC-1600**
On `LOAD` this is the `RCVSTAT` timeout: nothing arrived in time. It appears
when the timeout was left out (`RCVSTAT "COM1:",28` waits about 30 seconds),
typically because the RTS/CTS wiring keeps `sde` from sending (see above). Use
`RCVSTAT "COM1:",28,0` (no timeout), and fix the cable or use `--no-flowcontrol`.
`ERROR 142` also reports parity, framing or overrun errors, or a full receive
buffer.

---

## Scope / Known Limitations

Implemented: `convert` (offline tokenize/de-tokenize), `get`/`put` (serial
transfer) for **BASIC programs, machine-language programs, text, Reserve Area, and
Variables** (the latter two PC-1500/1500A-only, `get`/`put`-only), `dir`/`get`/`put`/
`del` on Calc-U floppy images, `get`/`put` on host drives (PC-1600 and PC-1403),
cassette WAV files (PC-1500 + CE-150, PC-1600 + CE-1600P in MODE 0, PC-1403 + CE-126P:
read, write, play), receiving a tape through the audio input (`get -d pc1403`, or any
computer whose link is audio; decoded live), and settings for every option.

Won't implement (permanent decisions, not just currently-undone work):

- **`terminal`** mode (interactive passive serial session) — the serial link isn't
  full-duplex-capable (only input or output can be redirected at a time), so an
  interactive terminal has little value here.
- **`--add-utils`** (serial utility BASIC sub-program injection on `put`).
- `convert --dry-run`.
- Windows serial-port auto-detection — Windows machines routinely enumerate many COM
  ports (Bluetooth, virtual devices, etc.), making auto-detection unreliable; always
  pass `--port` there.

Not implemented (may change):

- Cassette WAVs: PC-1500 `DAT` / `DEF` files and PC-1600 ASCII and data files are
  recognized but not converted; a PC-1600 in MODE 1 writes no tapes of its own (it reads
  PC-1500 tapes, which sde writes with `-d pc1500`). Big-endian (RIFX), RF64 and
  compressed WAV files are not read. Other Sharp pocket computers' tapes (PC-1261,
  PC-1401, …) are not recognized; a PC-1403 `PRINT#` tape is shown by `info`, not
  converted.
- Disk images: only Calc-U floppies (`.floppy.yaml`) and folders.
  PC-1600 RAM-disk card images, raw `.img` dumps, and formatting a side (`INIT`) are
  not supported; real 2.5″ disks can't be read at all.
- Whether the PC-1600 protocol has header types equivalent to Reserve Area/Variables
  at all is **unresearched** — `sde` does not recognize any PC-1600 header type byte
  beyond BASIC/machine language.
- Dotted keyword abbreviations (`P.`) are expanded for the PC-1500 only; the PC-1600's
  are not known yet.
- PC-1600-only BASIC token values are limited to what the Java
  `Pc1600Keywords.java` lists (no PC-1600 ROM source exists); unknown `>= 0xE0`
  byte pairs pass through opaquely during `convert`.

---

## Development

```
cargo test          # byte-parity, round-trip, unit, and C-ABI tests (whole workspace)
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

The tree is not kept rustfmt-clean (CI's `cargo fmt --check` is advisory); format only
the code you change, not the whole tree.

The byte-parity test compares `convert` output with the Java tool's fixtures. The
CE-158 header's filename field is the one difference (sde upper-cases it) and is
compared as "don't care"; payloads match exactly.

The BASIC keyword tables come from
[`Keyword-Tokens.md`](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/Keyword-Tokens.md)
in [Sharp-BASIC-Ref](https://github.com/tinue/Sharp-BASIC-Ref), included as a git
submodule at `external/Sharp-BASIC-Ref`. `crates/sharpdx/build.rs` (`build/keywords.rs`)
parses it and generates the tables that `crates/sharpdx/src/keywords.rs` includes, and the build fails with
file:line when a row breaks the format rules stated in that file. Clone with the
submodule:

```
git clone --recursive https://github.com/tinue/Sharp-Data-Exchange
git submodule update --init                 # in an existing clone
```

- **Edit the table** in Sharp-BASIC-Ref. To build against an unpushed checkout, set
  `SHARP_BASIC_REF=/path/to/Sharp-BASIC-Ref`.
- **Take a new table version:** `git -C external/Sharp-BASIC-Ref pull origin main`, run
  `cargo test`, then commit the new submodule pointer.
- **Add a BASIC dialect:** add a ``## Table `Id` `` section and a row in its Sets table
  in Sharp-BASIC-Ref, add a `Device` variant for the new set in `crates/sharpdx/src/registry.rs`, then
  update the submodule pointer.

`get`/`put`'s serial transport, config file, and pacing/receive logic are unit
tested against an in-memory transport double (no real hardware needed to run
`cargo test`). Manually verified: real serial transfers against a real PC-1600 on
macOS, and port auto-detection on macOS. Still untested: real PC-1500/CE-158X
transfers, and port auto-detection on Windows and Linux.

Releases are cut with the `release` command from
[ReleaseIt](https://github.com/tinue/ReleaseIt), configured in
[`release.yaml`](release.yaml); see also [`CHANGELOG.md`](CHANGELOG.md).

## License

Copyright 2026 Martin Erzberger. Free software under the
[GNU General Public License](LICENSE), version 3 or (at your option) any later version.

The keyword table (`external/Sharp-BASIC-Ref`) is part of Sharp-BASIC-Ref and is under
that project's MIT License.
