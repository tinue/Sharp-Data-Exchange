# Design: `sde put file.bas` with no options

Status: implemented in sde 0.4.0 (2026-12-04), `get` through the audio input included (§7).
[manual.md](manual.md) is the specification and wins where the two differ; this document keeps
the reasoning. Code: `crates/sharpdx/src/config.rs` (settings), `crates/sharpdx/src/decide/`
(steps ①–②, the decision line), `crates/sharpdx-io/src/link.rs` (steps ③–④),
`crates/sharpdx/src/pc1403/disk.rs` (CE-140F files).

Goal: the common case needs no options. Three tools get us there:

1. **Sensible defaults**, kept per device.
2. **Autodetection** that is explicit: named detectors, each one can be switched on or off.
3. **Settings**: every option can be made a permanent default.

Target examples:

```
sde put charset.bas   # ASCII listing → PC-1403 → tokenize → tape → played on "CalDigit Audio"
sde put globe.bas     # ASCII listing → PC-1600 → tokenize → USB serial, RTS/CTS
```

---

## 1. As-is

### 1.1 What is decided, and how

| Decision | How it is made today | Where |
|---|---|---|
| **Input kind** | Content only. File names are never used. Order: CE-158 / PC-1600 header → PC-1403 tape ID (`.tap`) → `; sde-reserve` / `; sde-variables` marker line → ASCII BASIC heuristic (strict: first 5 lines, `^[ \t]{0,4}\d+[ \t]+\S`) → text → unknown. WAV is detected by content; a disk image by the `<image>.floppy.yaml:<side>:` syntax; a folder target because it is a directory. | `detect.rs`, `wav_cmd::wav_source`, `disk_cmd::parse_image_addr` |
| Headerless tokenized BASIC (`.img`) | Not detected (`Unknown`). Read as PC-1403 only with `--device pc1403` (an earlier decision: "never guessed"). | `paths.rs` |
| Headerless machine code | `info` only: guesses LH5801 or Z80. The guess is shown but has no effect on anything. | `cpu_guess.rs`, `info.rs` |
| **Device** | A header decides it (`put`: a PC-1600 header overrides `-d pc1500` with a warning, and a CE-158 header plus `-d pc1600` is an error). Otherwise `-d`, else **`pc1500` is hard-wired** (`convert`, `get`, `put`, `put -f wav`). Disk images imply the PC-1600. `pc1403` works only with `convert` and `info`. | `put_cmd::resolve_effective_device`, `main.rs` |
| Real PC-1600 or emulator | Only `-d pc1600emul` says it. With a PC-1600 header, real hardware is assumed. | `pocket_device.rs` |
| **Output / link** | `convert`: direction from content; `-f wav` / `-f img` for the other outputs. `get`: `ascii` by default. `put`: tokenize (`binary`) by default, `-f ascii` sends the listing as text, `-f wav` plays through audio. The target's shape picks serial, disk image or folder. | `main.rs`, `transfer.rs` |
| **Port** | `--port` → for `pc1600emul`: `<pc1600emul.port dir>/calcu1600-rs232c.serial` (default `/tmp`) → autodetection: exactly one `cu.usb*` (macOS) / `ttyUSB*`/`ttyACM*` (Linux), otherwise an error. | `serial::resolve_port` |
| **Audio output** | Always the OS default output (`cpal` `default_output_device`). No choice. | `audio_out.rs` |

### 1.2 Settings today

`~/.sderc`, flat `key = value`, managed with `sde config get|set`. There are only **two keys**:
`verbose` and `pc1600emul.port`. There is no `list`, no `unset`, and keys are not checked (a
typo is stored silently).

### 1.3 Options today (`put` alone has 16)

| Option | Verbs | Settable as default? |
|---|---|---|
| `-d/--device` | convert, get, put | no |
| `-p/--port` | get, put | only `pc1600emul.port` (directory) |
| `-f/--format` | convert, get, put | no |
| `--eol` | convert, get | no |
| `--name`, `--sample-rate`, `--leader` | convert, get, put (`-f wav`) | no |
| `--no-flowcontrol` | get, put | no |
| `--skip-header`, `--raw` | get, put | no |
| `--clean`, `-y/--yes` | put `-f wav` | no |
| `--start-address`, `--run-address` | convert, put | no |
| `--force`, `--dry-run` | put, del, get | no |
| `-v/-q` | get, put, del | `verbose` |

### 1.4 Where the "no options" goal breaks today

1. **The default device is fixed to `pc1500`.** Someone who mostly uses a PC-1600 types `-d pc1600`
   every time. Leaving it out sends at 19200 baud and the PC-1600 shows ERROR 142 (this
   happened, see `todo.md` §6a).
2. **The PC-1403 always needs `-d pc1403`**, and there is no `put` for it yet. Once a PC-1403
   tape output exists, it would also need `-f wav` every time, because the link is chosen per
   call and not per device.
3. **`pc1600emul` mixes two things:** the machine (PC-1600) and the link (pseudo-terminal).
4. **`-f` mixes two things:** encoding (`ascii`/`binary`/`img`) and medium (`wav`). For `put`,
   `-f wav` means "play through audio". For `get` and `convert` it means "write a .wav file".
5. **The audio output cannot be chosen.**
6. **File extensions are ignored.** This is safe, but it has two costs. A `.txt` that looks like a
   listing gets tokenized. A `.bas` the strict heuristic rejects (for example, more than 4 spaces
   of indent) is sent as text.
7. **Almost nothing can be set as a default** (2 keys).

---

## 2. Proposed model

### 2.1 Five decisions, one pipeline

Every `put`/`get`/`convert` call resolves the same five things, in this order:

```
① input kind  →  ② device  →  ③ link  →  ④ endpoint  →  ⑤ encoding
 (listing,        (pc1500,      (serial,     (cu.usbserial-…,  (tokenized,
  tokenized,       pc1500a,      emulator,    /tmp/…serial,     ascii, tape)
  machine, …)      pc1600,       audio,       "CalDigit Audio",
                   pc1403)       disk, file)  image path)
```

The **link** is a separate axis. `pc1600emul` becomes `pc1600` with `link = emulator`. Keep
`-d pc1600emul` as an alias.

Each step has a set of candidates. **Detectors only remove candidates.** When one candidate is
left, the step is done. When several are left, a configured **preference** picks one. When none
are left, the evidence contradicts itself: stop with an error that names it.

Later steps can feed back into earlier ones, but only by removing candidates. Examples: the only
link available is the emulator socket, so the device must be PC-1600. The only USB serial port
present is the one configured for the PC-1500, so the device is a PC-1500.

**Precedence**, the same for every step:

1. an explicit CLI option
2. certain evidence (header, tape ID, disk-image target, `.wav` content). If this contradicts
   step 1: error, as today.
3. heuristic detectors (narrow the candidates)
4. the settings preference (picks among the candidates left)
5. the built-in default (same as today: `pc1500`, etc.)

### 2.2 Always show what was decided

Autodetection is only acceptable if it can be seen. Every `put`/`get` prints one decision line,
even without `-v`:

```
charset.bas: ASCII BASIC → PC-1403 (keywords: DECI) → tape via "CalDigit Audio"
globe.bas: ASCII BASIC → PC-1600 (keywords: PSET, LLINE) → serial /dev/cu.usbserial-A10K (RTS/CTS)
```

`-v` adds the detail: which detectors ran and what each one ruled out. `--dry-run` stops after the
decision line. That makes `sde put x --dry-run` the "what would you do?" command, with no extra
command needed.

---

## 3. Autodetection, step by step

### ① Input kind

Two detectors, both configurable: `detect.input = extension, content` (default: both).

- **content**: today's `detect.rs`, unchanged.
- **extension** (new): the extension **narrows** the allowed kinds, and content picks among them.
  Your `.bas` example is exactly this.

| Extension | Allowed kinds | What content decides |
|---|---|---|
| `.bas` | ASCII listing, tokenized BASIC (with or without header) | listing vs. tokenized. Under `.bas` the ASCII check may be **looser**: deep indent, few lines. |
| `.txt`, `.s` | text | nothing. A text file that looks like a listing is **not** tokenized any more. |
| `.asm` | an assembly source (since 0.4.6) | nothing: `convert` and `put` assemble it with cuasm; stored on a disk as text |
| `.tap` | PC-1403 tape | — |
| `.img` | headerless tokenized BASIC | the dialect (see ②) |
| `.bin`, `.ml` | machine code, with or without header | header or none |
| `.wav` | cassette tape | format (PC-1500/1600/1403) |
| (other/none) | everything | everything (today's behavior) |

Rules:
- **A header beats the extension** and gives a warning (`foo.bas` with a machine-code header is
  still machine code). This is certain evidence.
- If the extension and a *heuristic* content result disagree (for example, `.bas` that is
  binary garbage): error, not a guess.
- The extension table is a setting: `ext.<ext> = <kinds>` (for example, `ext.b16 = basic`).

Note: on PC-1600 disks, `.BAS` is also used for tokenized programs (`GLOBUS.BAS`). That is why
`.bas` allows *both* kinds, and does not mean "listing".

### ② Device

Detectors (`detect.device = header, keywords, charset, structure, port`, all on by default):

| Detector | Evidence | Strength |
|---|---|---|
| **header** | CE-158 → PC-1500 family, PC-1600 header → PC-1600, tape ID → PC-1403, WAV format → its machine | certain |
| **keywords** (ASCII listing) | Removes every device that lacks a keyword the listing uses, outside strings and `REM`. Data-driven from `Keyword-Tokens.md`, so new dialects work automatically. | strong |
| **charset** | Lower case *inside strings or `REM`* rules out the PC-1401/1402 (future): they have no SML key and no lower-case characters. `√`, `π`, `♠` and similar characters point to the PC-1403. | medium |
| **structure** (tokenized without header, `.img`) | Walk the line chain under each dialect: 1-byte tokens 80–E5 plus the `EF` prefix (PC-1403), or 2-byte `F0`/`F1`/`E6`… tokens (PC-1500/1600). Keep the dialects whose parse is clean. | strong |
| **cpu** (machine code without header) | The existing LH5801/Z80 guess: Z80 → PC-1600. LH5801 can be either a PC-1500 or a PC-1600 (LH5803). | weak, off by default |
| **port** | See ③/④: the endpoints that are actually present rule out devices. | strong |

**What the keyword table gives** (counted from `Keyword-Tokens.md` today):

| Set | Keywords | Only in this set |
|---|---|---|
| PC-1600 | 187 | **44** (`PSET`, `LLINE`, `ELSE`, `INSTR`, `HEX$`, `TIME$`, `KEY`, `MOD`, …) |
| PC-1403 | 114 | **17** (`DECI`, `HEX`, `FACT`, `POL`, `REC`, `HSN`, `AHS`, `TEN`, …) |
| PC-1500 | 122 | **1** (`POKE#`) |

PC-1500 keywords missing on the PC-1403: **47** (`CLS`, `CURSOR`, `GPRINT`, `LINE`, `COLOR`, `TAB`,
`ERL`, …). These rule out the PC-1403 for most PC-1500/1600 programs.

**Expected outcomes (to be honest about the limits):**
- PC-1600 programs that use any PC-1600 feature (graphics, `ELSE`, `INSTR`, date/time) → found.
- PC-1403 programs that use a PC-1403-only function (`DECI`, `HEX`, `FACT`, `POL`, …), or that
  use any of the 47 PC-1500 keywords the PC-1403 lacks (ruling it out) → found.
- **A PC-1500 program can never be confirmed against the PC-1600.** The PC-1500 set is almost a
  subset of the PC-1600 set. The best result is {pc1500, pc1600}, and the preference decides.
- A short `PRINT`/`GOTO` program fits all three devices → the preference decides.

That is why the preference matters as much as detection:
`device = pc1403` (single default) or `device.prefer = pc1600, pc1403, pc1500` (order used when
several fit).

Later refinement (not needed at first): instead of keyword sets, tokenize the listing with each
candidate dialect and score how cleanly it goes: unknown words, variable names that are too long,
`#SEGMENT`, and so on. This finds the same exclusions, and more.

### ③ Link

Each device has a **link list**. These are the built-in defaults, and each can be changed:

| Device | Built-in links (first available wins) |
|---|---|
| `pc1500`, `pc1500a` | `serial` |
| `pc1600` | `serial`, `emulator` |
| `pc1403` | `audio` |

`pc1600.link = audio` makes the PC-1600 use tape as well, which is the "set 1600 to wav" case.
A disk-image or folder target overrides the link, as it does today.

**How this relates to `-f`.** This keeps the rule that formats go into `-f`, with no new flags.
`-f wav` stays as the one-off override. What changes is the *default* of `-f`, which now comes
from the device's link: a `put` to the PC-1403 behaves like `-f wav` without being asked. For
`get` and `convert`, `-f wav` still means "write a .wav file". Encoding (`ascii`/`binary`) and
medium (`wav`) stay in one option, but each has its own default.

### ④ Endpoint (port, emulator socket, audio output)

- **serial**: today's autodetection, plus **binding a port to a device**:
  `pc1500.port = cu.usbserial-A10K`, `pc1600.port = cu.usbserial-FT3X`. USB-serial adapters carry
  a stable serial number in their name. If only one bound port is plugged in, it also decides the
  device (the feedback into ② above). If an unbound port is the only one present, it is used.
- **emulator**: `<dir>/calcu1600-rs232c.serial`. New: check that the socket is actually there. The
  socket being present (and no USB serial) makes the link `emulator`.
- **audio**: `audio.output = <name>`, matched by exact name, then by case-insensitive substring
  (`caldigit` is enough). If it is not present: error with the list of outputs (better than
  playing a 30 s tape into the laptop speakers). Unset: the OS default, as today. `cpal`
  can list outputs (`host.output_devices()`).

**Choosing from a list instead of typing names:**

```
$ sde config pick audio.output
  1  MacBook Pro Speakers        (OS default)
  2  CalDigit TS4 Audio - Rear
  3  BlackHole 2ch
Choose [1-3]: 2
Set audio.output = CalDigit TS4 Audio - Rear
```

Use the same for `serial.port`, `pc1500.port`, `device`, and every key with a fixed set of
values. The **name** is stored, not the number, because numbers change when devices come and go.

For a one-off choice, `--port` takes the audio output too (`--port caldigit`). `--port` means
"the endpoint of the link", whatever the link is. No new option.

**When more than one is left and nothing is configured:** stop with an error that lists the
candidates and names the setting that would decide it (for example `sde config pick serial.port`).
No interactive question, in a terminal or not (decision §6.3). Never guess silently between two
equally good candidates.

### ⑤ Encoding

This is derived almost entirely from ①–③, as it is today: a listing is tokenized, ASCII is sent
only with `-f ascii`, and the medium is tape when the link is audio. Defaults can be set per
device (`pc1600.format = ascii`).

---

## 4. Settings

### 4.1 One rule: every option is a key

- Every long option `--foo` has the key `foo`. A key can be scoped to a **device** (`pc1600.foo`).
  The more specific key wins: CLI > `device.key` > `key` > built-in. Verb scope (`put.foo`) is
  left out until a need shows up (decision §6.5).
- The keys are **generated from the clap definitions**, so a new option can never be forgotten,
  and keys are checked (no more typos stored silently).
- Extra keys with no option of their own: `device.prefer`, `detect.input`, `detect.device`,
  `ext.<ext>`, `<device>.link`, `audio.output`.
- Any key can be overridden for one call with `--set key=value`. That is one generic option
  instead of a `--no-detect-xyz` per detector. For example, `--set detect.device=header` turns
  off all device guessing for one call.

### 4.2 Keys that should *not* become defaults

You asked for "every possible option". I would exclude four, because a forgotten default here
does harm silently: `--force` (overwrites write-protected files), `--start-address` /
`--run-address` (file-specific), `--name` (file-specific), and `--raw` (stops all conversion). The
others, including `--yes`, `--dry-run`, `--eol`, `--leader`, `--sample-rate`, `--no-flowcontrol`
(per device!), `--clean` and `--skip-header`, are fine. Decision needed (§6).

### 4.3 The `config` command

| Command | Use |
|---|---|
| `sde config list` | every key with its value **and where it comes from** (built-in / `~/.sderc` / not set) |
| `sde config get/set` | as today, but keys are checked |
| `sde config unset <key>` | new |
| `sde config pick <key>` | numbered list (see ④) |

File format: keep the flat `key = value` lines (compatible, git-config style). Optionally also
accept `[pc1600]` section headers as shorthand for `pc1600.*`.
`pc1600emul.port` is still read (as `emulator.dir`).

### 4.4 Example `~/.sderc` for your two cases

```
device.prefer   = pc1600, pc1403, pc1500
audio.output    = CalDigit TS4 Audio - Rear
pc1600.port     = cu.usbserial-FT3X
yes             = true          # play the tape right away
```

With that:
- `sde put charset.bas`: `.bas` + content → listing. `DECI` → {pc1403}
  → link `audio` → "CalDigit…" → tokenize, tape, play.
- `sde put globe.bas`: listing. `PSET` → {pc1600} → link `serial` → `cu.usbserial-FT3X` (RTS/CTS).
- `sde put hello.bas` (only `PRINT`/`GOTO`): {pc1500, pc1600, pc1403} → `device.prefer` →
  pc1600. The decision line says "(preference)", so it is clear this was not detected.

---

## 5. Compatibility

- With an empty `~/.sderc`, the built-in defaults are today's, **except where detection adds a
  result**. The cases that change are the ones that fail today: a headerless PC-1600 listing sent
  at 19200 baud, or a PC-1403 file without `-d`.
- New: `.txt` files are no longer tokenized. This is a behavior change, but a correct one.
  `-f binary` still forces tokenization.
- `-d pc1600emul` stays as an alias.

---

## 6. Decisions

Taken 2026-12-02:

1. **Bare `.img`**: the `structure` detector replaces the earlier "never guessed, only with
   `-d pc1403`" rule. On by default.
2. **Excluded keys** (§4.2): agreed. `--force`, `--raw`, `--start-address`/`--run-address` and
   `--name` cannot be defaults.
3. **Ambiguity**: always stop with an error that lists the candidates. No question in a
   terminal, no "remember this?". `config pick` remains the way to set a preference.
4. **Configured audio output missing**: stop with an error that lists the outputs.
5. **Scoped keys**: start with `device.key` and `key` only. Add `verb.key` / `verb.device.key`
   when a real need shows up.
6. **Lower case is not a device signal**: BASIC keywords must be typed in upper case on every
   Sharp machine, so lower-case keywords in a host listing are only a file convention.
   Lower case inside strings or `REM` rules out the PC-1401/1402 (no SML key, no lower-case
   characters); that matters once those devices exist.

7. **Extensions** (second round): configurable (`detect.extension`, default on). The extension
   is a first pre-selection: `.bas` = BASIC, `.bin` = machine code, `.wav` = tape, `.sdar`/`.sdav`
   (and binary forms) = Reserve/Variables, plus `.bbas`, `.tap`, `.img`, `.txt`. Everywhere a
   file is read (`put`, `convert`, `info`, WAV sources): assume the extension, and if the
   content doesn't fit, retry without it. Under `.bas` the listing check is the relaxed one.
8. **The user manual is the spec**: [manual.md](manual.md). Where it and this document differ,
   the manual wins.

## 7. Still open

Done in 0.4.0: settings for every option (`config list/get/set/unset/pick`, `--set`, device
scope), the decision chain ①–④ with the decision line, links per computer, port assignment and
shortened names, audio-output selection, `.img` by structure, PC-1403 tapes (WAV read, write,
play), PC-1403 on floppy images and host drives (checked against the ROM's `SAVE`, `SAVE …,A`,
`SAVE M` in Calc-U-1403), `get <folder>:<pattern>`, `convert tape.wav` in place of `get`.
Choices made while building: a `ports` clue that would rule out every computer left is not
used (the link step then says what is missing); a dry run that can't reach the computer still
prints the decision line, with a warning.

`get` through the audio input (done 2026-12-04, `crates/sharpdx/src/wav/live.rs`, `crates/sharpdx-io/src/audio_in.rs`): the tape
is decoded *while it plays*, not recorded first. No gain or calibration setting (user decision):
the decoder is level independent, the leader lock (≥ 256 steady half periods in the format's
band) starts it, and the ROMs' long leaders give the level that the end (0.5 s of silence) is
measured against. Shorter dropouts don't end the signal, so a `PRINT#` file (no end mark) can't
be cut short. Each format's batch parser runs again on the bits so far; `TapeIssue.truncated`
tells "not yet complete" from "wrong". One file per `get`; `-f wav` writes a re-encoded tape.
Open: whether the CE-126P, CE-150 and CE-1600P outputs differ in level (`-v` shows it; only
for the warnings, decoding doesn't care).

1. **Order** (done in this order, 2026-12-04): (a) settings infrastructure (`list`/`unset`/`pick`,
   generated keys, device scope), (b) device profiles plus the link axis, (c) audio-output
   selection, (d) keyword device detection, (e) extension detector and `.img` structure
   detector, (f) port↔device binding. (a)+(b) alone already remove most of the `-d` options.
2. **PC-1403 tapes (WAV)**: built in this work, not in 0.3.x (decided 2026-12-02). Order:
   1. **Calc-U-1403 cassette deck** at signal level: Xout recorded to a WAV, a WAV played into
      Xin, timed by CPU cycles. It needs no sde code. With it, the real ROM makes the reference
      WAVs (`CSAVE` with and without password, `CSAVE M`, `PRINT#`, a 120-byte body) and
      settles the open label of a simple variable in `PRINT#` files. Done 2026-12-04: every
      one of these saves loads back by `CLOAD`, `CLOAD M` or `INPUT#` in the emulator, and the
      program bytes of a `CSAVE` equal sde's `.img` of the same listing. A simple variable
      has DIM 1 = DIM 2 = 0 (PC-1403-Ref `Shared/Tape-Format.md`).
   2. **The emulator is the source for every file type.** It runs the same ROM, so its tapes
      carry the bytes the real machine writes; no real recording per file type is needed.
   3. **The real PC-1403H and CE-126P check the raw audio only**, because the physics of the
      CE-126P's filters is not known: wave shape, edges, level, how the tones come out. A
      real recording may be amplified for this. One `CSAVE` (ID 70) is recorded from MIC
      (2026-12-04, line input, about −26 dBFS; loads in the emulator only when amplified, as
      such a recording would on the machine); `CLOAD` of an emulator-recorded WAV through EAR
      (level and polarity) is still to do.
   4. **WAV codec here** (done, 0.4.0), on top of the existing `.tap` bytes (`crates/sharpdx/src/pc1403/tape.rs`): written
      WAVs checked by `CLOAD` in the emulator, the reader by the emulator recordings and, for
      tolerance to real audio, the real one. Once `sde get` and `sde put` play and record
      PC-1403 tapes, the real machine validates them.

   What it rests on: PC-1403-Ref `Shared/Tape-Format.md` (physical layer, stop bits, file
   layouts and the ROM reader's timing, all ROM-verified) and `PC-1403-ROM/dumper/sharpdec.py`
   (72 KB of real `CSAVE M` decoded with every checksum correct; real recordings need a
   high-pass filter against clicks). Scope: IDs 70/71/74/76. The PC-1401/1402, added later,
   use the same tape format (the reader takes any number of stop bits; PocketTools claims 1/1
   for the first PC-1401 ROM). Not needed: old-series tapes (20/21/24/26) and PC-1211 tapes
   (80/8F), although the PC-1403 ROM loads them.
