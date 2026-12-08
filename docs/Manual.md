# sde User Manual

> This manual describes sde 0.4.0. [Appendix B](#appendix-b-changes-from-03x) lists what
> changed from 0.3.x.

sde moves programs between your computer and a Sharp pocket computer: PC-1500, PC-1500A,
PC-1600 and PC-1403. Most of the time you only name a file:

```
sde put lander.bas
```

sde works out what the file is, which pocket computer it is for, and how to get it there. It
prints one line saying what it decided. Options exist for the cases where it can't tell, or
where you want something else. Every option can also be stored as a setting, so you never have
to type it again.

This manual has three parts:

1. [**Getting started**](#1-getting-started): the commands, used without options.
2. [**How sde decides**](#2-how-sde-decides) and [**Options**](#3-options): what sde does by
   itself, and how to change it for a single command.
3. [**Configuration**](#4-configuration): how to change it for good.

---

## 1. Getting started

### 1.1 What sde does

```mermaid
flowchart LR
    host["Files on your computer<br/>.bas .bin .tap .wav …"]
    serial["Pocket computer<br/>USB serial cable"]
    emu["Calc-U-1600 emulator<br/>(serial socket)"]
    audio["Pocket computer<br/>cassette interface<br/>(audio output and input)"]
    floppy["Floppy image<br/>(PC-1600, PC-1403)<br/>disk.floppy.yaml:A:"]
    folder["Host drive<br/>(a folder the emulator<br/>uses as a drive)"]

    host -- put --> serial
    serial -- get --> host
    host -- put --> emu
    emu -- get --> host
    host -- put --> audio
    audio -- get --> host
    host -- put --> floppy
    floppy -- get --> host
    host -- put --> folder
    folder -- get --> host
```

| Command | What it does |
|---|---|
| `sde put <file>` | send a file to the pocket computer, or store it on a floppy image or a host drive |
| `sde get [<file>]` | receive a file from the pocket computer (over serial, or from the PC-1403 through the audio input), or take one off a floppy image or a host drive |
| `sde convert <file>` | convert a file on your computer: tokenize or de-tokenize BASIC, add or strip a machine-code header, write a tape WAV or take the files off one |
| `sde info <file>` | say what a file holds |
| `sde dir`, `sde del` | list or delete files on a floppy image |
| `sde config` | show and change settings; alone, a setup that asks about your computers |

`get` and `put` are seen from your computer: **put** sends a file *to* the pocket computer,
**get** takes one *from* it. They move files, and on the way they bring a file into the form
needed at the other end: `put` tokenizes a listing or plays it as a tape, `get` de-tokenizes
it or writes it as a tape WAV (`-f wav`). Changing a file from one form into another,
without a pocket computer, is the job of **convert**. The host drive is the one place where
`put`/`get` do what `convert` could do too: they are kept there because they handle many files
and wildcards in one go, and name the files as the pocket computer expects.

### 1.2 Connecting a pocket computer

| Pocket computer | Connection | What sde uses by default |
|---|---|---|
| PC-1500, PC-1500A | CE-158X, USB port U1 | USB serial, 19200 baud |
| PC-1600 | FTDI USB/UART cable (inverted) on the 15-pin port | USB serial, 9600 baud, RTS/CTS |
| PC-1600 in Calc-U-1600 | the emulated RS-232C | `~/Calc-U-1600/calcu1600-rs232c.serial` |
| PC-1500 in Calc-U-1600 (or a PC-1600 there with its CE-158, as a PC-1500) | the emulated CE-158 | `~/Calc-U-1600/calcu1600-ce158.serial` |
| PC-1403, PC-1403H | cassette interface (for example CE-126P), connected to your computer's audio output and input | audio output (`put`), audio input (`get`) |

Wiring and adapter notes: [HardwareNotes.md](HardwareNotes.md). The commands to type on the
pocket computer are in [Appendix A](#appendix-a-the-pocket-computer-side).

### 1.3 Send a program

sde says what to do on the pocket computer, then waits until it is ready to load:

```
$ sde put globe.bas
globe.bas: BASIC listing → PC-1600 (keywords: PSET, LLINE) → serial cu.usbserial-FTD4RJIR (RTS/CTS)
On the PC-1600:
  Connect: the USB/UART cable to the PC-1600's 15-pin serial port
  Set up (after each power-on):
    SETCOM "COM1:",9600,8,N,1,N,N
    INIT "COM1:",1024
    OUTSTAT "COM1:"
    RCVSTAT "COM1:",28,0
  Type: LOAD "COM1:"
Press Enter here when it is waiting (--no-hints skips this)…
Sent 4711 bytes.
```

```
$ sde put charset.bas
charset.bas: BASIC listing → PC-1403 (keywords: DECI) → tape via "CalDigit TS4 Audio"
Playing "CHARSET" (BASIC program, 563 bytes): PC-1403 (CE-126P) tape, 23.0 s, on CalDigit TS4 Audio.
On the PC-1403:
  Connect: the audio output to the CE-126P's tape input (the plug for the recorder's EAR socket); volume high
  Type: CLOAD
Press Enter here when it is waiting (--no-hints skips this)…
```

The first line is the **decision line**. sde always prints it. It shows what sde found, and
why. If it is wrong, an option corrects it for this command ([section 3](#3-options)) and a
setting corrects it for good ([section 4](#4-configuration)).

What sde did with no options:

- It read `globe.bas`. The extension says BASIC, and the content is a listing.
- It found PC-1600-only keywords, so the program is for the PC-1600.
- The PC-1600 is reached over USB serial, and exactly one USB serial port was plugged in.
- It tokenized the listing and sent it with the PC-1600 header.

### 1.4 Receive a program

Start sde first, then save on the pocket computer (`CSAVE`, or `SAVE "COM1:"`).

`get` works the other way round from `put`. There is no file yet, so sde first finds the
**port**: the one you named (`--port`, or a setting), else the only USB serial port that is
plugged in. If there is no serial port, or more than one and none is assigned, sde stops. It
never falls back to listening on the audio input. The port also decides the computer when it
is assigned to one ([4.4](#44-settings-for-one-pocket-computer)); otherwise the setting `device`
does. Then sde waits for the data, and the **received file** is detected like any other: its
header says what it is and which computer sent it.

The audio input is used only when you ask for a computer whose link is audio, such as the
PC-1403: `sde get -d pc1403` listens on the audio input and decodes the tape while it
plays. Start it, then type `CSAVE` on the PC-1403. sde writes the file as soon as it has been
received completely, and stops at once if a checksum fails.

```
$ sde get -d pc1403
Waiting for the tape on "CalDigit Thunderbolt 3 Audio" (PC-1403) …
On the PC-1403:
  Connect: the CE-126P's tape output (the plug for the recorder's MIC socket) to the audio input; input volume at maximum
  Then type: CSAVE (CSAVE M <start>,<end> for machine code, PRINT# for data)
"CAL" (BASIC program, 563 bytes) -> CAL.bas (tokenized BASIC (PC-1403), 684 bytes)
```

```
$ sde get
Waiting on cu.usbserial-D30IUOSH (PC-1500, 19200 baud) …
Received LANDER (BASIC, 2048 bytes) → LANDER.bas
```

The file is named after the name in the header. BASIC is written as a listing you can edit.
Machine code is written as a binary file (`.bin`) with its header, so it can be sent back
unchanged. Name the file yourself with `sde get myfile.bas`.

### 1.5 Work offline

```
sde convert lander.bas      # listing → tokenized program (lander.bbas)
sde convert lander.bbas     # tokenized program → listing
sde convert game.tap        # PC-1403 tape image → listing
sde convert lander.bas -f wav   # → lander.wav, a tape you can play later
sde convert game.asm        # assembly source → its loadable file (game.tap, game.ce158.bin, …)
sde info mystery.bin        # what is this file?
```

### 1.6 Floppy images, host drives and tapes

```
sde dir     Progs.floppy.yaml                  # list both sides of a floppy image
sde put     hello.bas notes.txt Progs.floppy.yaml:A:
sde get     'Progs.floppy.yaml:A:*.BAS' listings/
sde del     Progs.floppy.yaml:A:OLD.BAS
sde put     *.bas ~/pc1600/s3/                 # a host drive
sde get     ~/pc1600/s3:'*.BAS' listings/      # take files off a host drive
sde info    tape.wav                           # what is on a recorded cassette
sde convert tape.wav programs/                 # every file on it
```

A **floppy image** is the disk of the floppy drive in the Calc-U-1600 and Calc-U-1403
emulators, and the same image works in both. A **host drive** is a folder on your computer
that the emulator uses as a drive (`S3:` on the PC-1600). Both are plain storage: any file can
be put on them, and `FILES "X:"` lists it on either computer, but a file only loads on the
computer it was made for. A program tokenized for the PC-1600 is visible on the PC-1403, and
won't load there. sde therefore stores each file for the computer found in step ②, and the
PC-1500 (which has no disk drive) is ruled out.

**Eject the disk in the emulator** before changing a floppy image: the emulator would
otherwise write its own copy back.

---

## 2. How sde decides

### 2.1 The decision chain

For every file it reads, sde settles five questions, always in this order:

```mermaid
flowchart LR
    A["① What is it?<br/>BASIC listing, tokenized BASIC,<br/>machine code, tape …"] --> B["② For which<br/>pocket computer?"]
    B --> C["③ Over which link?<br/>serial · emulator · audio<br/>floppy image · host drive"]
    C --> D["④ Which port<br/>or output?"]
    D --> E["⑤ In which form?<br/>tokenized · ASCII · tape"]
```

At each step sde starts with all possible answers and **rules answers out**, using evidence
from the file and from what is connected. Then:

```mermaid
flowchart LR
    S["All possible answers"] --> R["Rule out what the evidence excludes"]
    R --> N{"How many<br/>are left?"}
    N -- one --> OK["Use it"]
    N -- several --> P{"Does a setting<br/>pick one of them?"}
    P -- yes --> OK
    P -- no --> ERR1["Stop: list the answers<br/>and the setting that would decide"]
    N -- none --> ERR2["Stop: the evidence contradicts itself<br/>(for example a PC-1600 header and -d pc1500)"]
```

sde never guesses between two answers that fit equally well. It stops, and tells you which
option or setting would decide.

What counts, strongest first:

1. **What you type**: an option such as `-d pc1600`. Always wins. If it contradicts certain
   evidence (a PC-1500 header with `-d pc1600`), sde stops with an error.
2. **Certain evidence**: a file header, a PC-1403 tape image, a tape signal in a WAV, a floppy
   image or host drive target.
3. **Clues**: file extension, keywords in a listing, the shape of the data, the connected
   ports. Clues only rule answers out.
4. **Your settings**: pick among the answers that are left.
5. **Built-in defaults**: what sde does when nothing else decides.

### 2.2 What is the file?

sde first trusts the **file extension**, then checks the content. If the content doesn't match
what the extension promises, sde **tries again without the extension** and decides from the
content alone. This happens with every command that reads a file: `put`, `convert` and
`info`.

```mermaid
flowchart LR
    F["File"] --> X{"Known extension?<br/>(and extension<br/>detection on)"}
    X -- no --> C["Decide from content alone"]
    X -- yes --> A["Assume the kind the extension names"]
    A --> K{"Content fits<br/>that kind?"}
    K -- yes --> D["Decide the details within that kind"]
    K -- no --> W["Note: extension ignored"] --> C
```

| Extension | Assumed kind | What the content then decides | Does not fit when… |
|---|---|---|---|
| `.bas` | BASIC program | listing, or tokenized (with or without header) | it has a machine-code header, or it is binary that is not tokenized BASIC |
| `.bbas` | BASIC program, tokenized | which header | it is a listing, text or machine code |
| `.bin` | machine code (an assembled program) | with or without header | it is a listing, text, or has a BASIC header |
| `.tap` | PC-1403 tape image | BASIC or machine code | it has no valid tape header |
| `.img` | tokenized BASIC lines, no header | which dialect (see ②) | the lines don't parse in any dialect |
| `.wav` | cassette recording | tape format and the files on it | there is no tape signal |
| `.sdar`, `.bsdar` | Reserve Area (PC-1500) | text or binary form | no marker line, and no Reserve header |
| `.sdav`, `.bsdav` | Variables (PC-1500) | text or binary form | no marker line, and no Variables header |
| `.txt` | text | — | it isn't text |
| anything else, or none | — | everything, from content | — |

Two results of trusting the extension:

- **A `.bas` file is a listing when its lines start with line numbers.** Without the
  extension, sde is stricter: it also wants the line format of a real listing (at most 4
  spaces before the number, line numbers going up when statements are padded). Without
  that check, a data file such as a high-score list could be mistaken for BASIC.
- **A `.txt` file stays text**, even when its lines look like a listing. `-f binary`
  tokenizes it anyway.

`.BAS` on a PC-1600 disk usually holds a *tokenized* program (that is how the PC-1600 saves).
That fits `.bas`, so nothing is ignored.

The decision line mentions an extension only when it was ignored:

```
prog.bas: machine code, CE-158 header (extension .bas ignored) → PC-1500 → serial …
```

`sde info` shows both steps:

```
$ sde info prog.bas
LH5801 machine code, CE-158 header
  kind:       ml-lh5801
  extension:  .bas suggests BASIC; content is machine code, so it was ignored
  …
```

The extension table can be changed, and extension detection can be switched off
([4.6](#46-detection-settings)).

### 2.3 For which pocket computer?

The candidates are **PC-1500**, **PC-1600** and **PC-1403**. The PC-1500A is a PC-1500 for
sde: the two are never told apart, and `-d pc1500a` is accepted as a name.

```mermaid
flowchart LR
    all["PC-1500 · PC-1600 · PC-1403"] --> h{"Header or<br/>tape format?"}
    h -- "CE-158 header" --> p15["PC-1500"]
    h -- "PC-1600 header" --> p16["PC-1600"]
    h -- ".tap / PC-1403 tape" --> p14["PC-1403"]
    h -- none --> clues["Clues rule computers out:<br/>keywords · characters ·<br/>line structure · connected ports"]
    clues --> left{"Left?"}
    left -- one --> use["that computer"]
    left -- several --> pref["setting device<br/>(first one in its list that is left)"]
```

**Clues** (each can be switched off, see [4.6](#46-detection-settings)):

| Clue | Applies to | What it rules out |
|---|---|---|
| **keywords** | BASIC listings | every computer that doesn't know a keyword the listing uses. Strings, `REM` and `DATA` are skipped. Only upper-case words count: keywords are typed in upper case on every Sharp computer. |
| **characters** | BASIC listings | characters a computer can't show. For example `√`, `π` and `♠` exist only on the PC-1403. |
| **structure** | tokenized BASIC without a header (`.img`) | every dialect whose token format the lines don't follow: one-byte tokens (PC-1403) or two-byte tokens (PC-1500/1600) |
| **ports** | `put` and `get` | computers whose link isn't there. Calc-U-1600's sockets count too: if only its RS-232C socket exists, it must be the PC-1600; if only its CE-158 socket exists, the PC-1500. If the only USB port plugged in is the one you assigned to the PC-1500, it is the PC-1500 ([4.4](#44-settings-for-one-pocket-computer)). |
| **cpu** (off by default) | machine code without a header | Z80 code rules out the PC-1500. This is a heuristic, so it is off unless you switch it on. |

What the keywords can show:

| Listing uses… | Result |
|---|---|
| a PC-1600-only keyword (`PSET`, `LLINE`, `ELSE`, `INSTR`, `HEX$`, `TIME$`, `KEY`, `MOD`, … 44 in all) | PC-1600 |
| a PC-1403-only keyword (`DECI`, `HEX`, `FACT`, `POL`, `REC`, `TEN`, … 17 in all) | PC-1403 |
| a keyword the PC-1403 lacks (`CLS`, `CURSOR`, `GPRINT`, `LINE`, `TAB`, … 47 in all) | PC-1500 or PC-1600 |
| only common keywords (`PRINT`, `GOTO`, `FOR`, …) | any of the three |

**A PC-1500 program can't be told from a PC-1600 program** by its keywords, because the
PC-1600 knows almost all PC-1500 keywords. When several computers are left, the setting
`device` decides. Its built-in value is `pc1500, pc1600, pc1403`: the first one in that list
that is still a candidate wins. If you mostly use a PC-1600:

```
sde config set device pc1600, pc1500, pc1403
```

The decision line shows how the computer was found: `(header)`, `(keywords: PSET)`,
`(port)`, `(-d)`, or `(setting device)` when the setting broke a tie.

### 2.4 Which link, and which port?

Each pocket computer has a list of **links**. sde uses the first link in the list that is
available:

| Computer | Links, in order | Available when |
|---|---|---|
| PC-1500, PC-1500A | serial, emulator | serial: a USB serial port is there. emulator: Calc-U-1600's CE-158 socket exists (the CE-158 is powered) |
| PC-1600 | serial, emulator | serial: a USB serial port is there. emulator: Calc-U-1600's RS-232C socket exists (the PC-1600 is the running model) |
| PC-1403 | audio | always (an audio output is always there) |

A target on the command line overrides the list: a floppy image (`disk.floppy.yaml:A:`) or a
host drive. Only the PC-1600 and the PC-1403 have a disk drive, so such a target rules out the
PC-1500. `-f wav` overrides the list too, and plays the file as a tape for any of the computers.

```mermaid
flowchart LR
    d["pocket computer"] --> l{"first available<br/>link in its list"}
    l -- serial --> s{"USB serial ports"}
    s -- "one assigned to this computer" --> sp["that port"]
    s -- "exactly one, unassigned" --> sp
    s -- "several, none assigned" --> e1["stop: name one<br/>(--port or setting port)"]
    l -- emulator --> ep["(emulator.dir)/<br/>calcu1600-rs232c.serial (PC-1600)<br/>calcu1600-ce158.serial (PC-1500)"]
    l -- audio --> a{"setting audio.output"}
    a -- "not set" --> ad["the system's default output"]
    a -- "set, connected" --> an["that output"]
    a -- "set, not connected" --> e2["stop: list the outputs"]
```

- **Serial ports** are found automatically on macOS (`cu.usb*`) and Linux (`ttyUSB*`,
  `ttyACM*`). On Windows, give the port with `--port` or the setting `port`.
- **Ports can be assigned to a computer**: `sde config pick pc1600.port`. On macOS the port
  name ends in the adapter's own serial number (`cu.usbserial-FTD4RJIR` for an FTDI cable), so
  it usually stays the same in any USB socket. With one cable for each computer, plugging in a
  cable is enough.
- **The audio output** is chosen with `sde config pick audio.output` from a numbered list.
  If the chosen output isn't connected, sde stops rather than play the tape through the
  wrong speakers. `get` uses `audio.input` in the same way.
- Port and output names may be shortened: `--port D30IUOSH`, `--port caldigit`. A short name
  must match exactly one port or output. Upper or lower case doesn't matter.

### 2.5 In which form?

| The file is… | `put` sends / stores | `get` writes |
|---|---|---|
| a BASIC listing | tokenized, with the computer's header | — |
| tokenized BASIC | as it is | a listing (`.bas`) |
| machine code with a header | as it is | the file with its header (`.bin`) |
| machine code without a header | needs `--start-address` (sde adds the header), or `--raw` | — |
| Reserve Area / Variables (PC-1500) | tokenized | the text form (`.sdar` / `.sdav`) |
| text | in the Sharp character set, CRLF, final `1A` (PC-1600 only) | UTF-8 text (`.txt`) |
| a cassette WAV | the file on the tape | the files on the tape |

Over the **audio** link, `put` turns this into a tape and plays it. Before playing, sde
says what to type (`CLOAD`, `CLOAD M`) and waits for Enter (`--no-hints` skips both).

On a floppy image or host drive, files are stored as the pocket computer itself saves them,
and the PC-1600 and PC-1403 behave the same: BASIC is `NAME.BAS`, tokenized for the computer
found in step ② (`SAVE`); `-f ascii` stores the listing as text instead (`SAVE …,A`); machine
code is stored with its header (`SAVE M`).

---

## 3. Options

Options change one command. Each of them can also be made permanent as a setting
([section 4](#4-configuration)), except the five marked *not a setting*, which only make
sense for one file.

### 3.1 Options for every command

| Option | Meaning |
|---|---|
| `-d`, `--device <computer>` | `pc1500`, `pc1500a`, `pc1600`, `pc1403`. Skips step ②. `pc1600emul` is short for `-d pc1600` plus the emulator link, `pc1500emul` for `-d pc1500` plus the emulator link (the emulated CE-158; a PC-1600 in Calc-U-1600 with its CE-158 is reached this way, as a PC-1500). |
| `-p`, `--port <name>` | the serial port, the emulator socket, or the audio output, depending on the link. May be shortened. |
| `-f`, `--format <form>` | `ascii`, `binary`, `wav`, `img`, see the commands below |
| `-v`, `--verbose` | explain every decision on stderr: which clues ruled out what, which setting decided |
| `-q`, `--quiet` | no explanations, even if the setting `verbose` is on |
| `--dry-run` | decide everything and print the decision line, but send, play or write nothing |
| `--hints`, `--no-hints` | `put` and `get` to the pocket computer: say what to set up, connect and type on it (`put`: then wait for Enter), or not. See [Appendix A](#appendix-a-the-pocket-computer-side). Default: the setting `hints`, on. |
| `--set <key>=<value>` | use a setting for this command only, for example `--set detect.extension=off` |

Help is a word, not an option: `sde help` lists the commands, `sde put help` explains `put`,
`sde config pick help` one of `config`'s actions (`sde help config pick` works as well). A file
named `help` is still a file: `sde put help` asks for help, `sde put ./help` sends it.

`--dry-run` is the way to ask "what would you do?":

```
$ sde put hello.bas --dry-run
hello.bas: BASIC listing → PC-1500 (setting device) → serial cu.usbserial-D30IUOSH
Dry run: would send 312 bytes; nothing sent.
```

### 3.2 `put`

```
sde put [options] <file>                         # to the pocket computer
sde put [options] <file>... <image>.floppy.yaml:<A|B>:[NAME.EXT]
sde put [options] <file>... <host drive folder>[:]
```

| Option | Meaning |
|---|---|
| `-f ascii` | send a listing as text, untokenized (`CLOADa`; the PC-1600 `LOAD` detects it). On a floppy image or host drive: store it as an ASCII program. |
| `-f binary` | tokenize a file even though it was found to be text |
| `-f wav` | play the file as a tape through the audio output, whatever the link |
| `--start-address <hex>` | *not a setting.* Load address for machine code without a header (PC-1600: 24 bits, bank in the top byte, for example `1C000`) |
| `--run-address <hex>` | *not a setting.* Start address after loading. Default: no auto-start. |
| `-I <dir>` | *not a setting.* An `.asm` source: look for its includes in `<dir>` as well (repeatable). See [3.8](#38-assembly-sources-asm). |
| `--raw` | *not a setting.* Send or store the file exactly as it is: no header, no conversion (an `.asm` source is sent as text) |
| `--force` | *not a setting.* Floppy image or host drive: replace a file of the same name, even a write-protected one |
| `--no-flowcontrol` | PC-1600 over serial: no RTS/CTS, pace the bytes instead (for a cable without handshake lines) |
| `--clean` | tape from a WAV file: play a freshly encoded copy instead of the recording |
| `--name`, `--leader`, `--sample-rate` | tape options, see [3.6](#36-tape-options) |

### 3.3 `get`

```
sde get [options] [<file>]                                   # from the pocket computer
sde get [options] <image>.floppy.yaml:<A|B>:<NAME|pattern> [<file or folder>]
sde get [options] <host drive folder>:<NAME|pattern> [<file or folder>]
```

To take the files off a tape WAV, use `convert` ([3.4](#34-convert)).

Start `sde get` **before** the pocket computer saves: it sends at once, without waiting for
the other side.

When receiving from the pocket computer, sde has no file to look at, so the order is reversed
([1.4](#14-receive-a-program)):

1. **Port**: `--port`, else the setting, else the only USB serial port plugged in. None, or
   several and none assigned: stop. Without `-d`, sde never falls back to the audio input.
2. **Computer**: the one the port is assigned to, else `-d`, else the first entry of the
   setting `device` that can use a serial port. This sets the baud rate.
3. **File**: when the data arrives, it is detected like any file. Its header says what it is
   and which computer sent it. If that is not the computer sde expected, the file is still
   written correctly, and sde warns that the baud rate may have been wrong.

With `-d` for a computer whose first link is audio (the PC-1403, or for example the PC-1600
with `pc1600.link = audio`), `get` records from the audio input instead: `--port`, else the
setting `audio.input`, else the system's default input. The tape is decoded while it plays:

- **Start**: sde waits for the tape's leader, the long tone before the file. Noise, speech or
  another computer's tape don't start it. After 15 s of a signal without the right leader, sde
  stops and says so (wrong `-d`?).
- **Level**: there is nothing to set. The cassette interface gives a microphone-level signal,
  much quieter than what a line input expects. sde reads it at any level and measures it on
  the leader. It warns when the signal clips, is very quiet, or is close to the noise; `-v`
  prints the level.
- **End**: the file is written as soon as its last byte has arrived. A data file (`PRINT#`),
  which has no end mark, is complete when the tone has stopped for half a second.
- **Errors**: a checksum that fails, or a signal that stops inside the file, stops sde at
  once with the position. Nothing is written.

The file is written like any received file: a listing for BASIC, `-f binary` for the tape
image (`.tap`), `-f wav` for a cleanly re-encoded tape. To keep the recording itself, record it
with any audio program and `sde convert` the WAV.

| Option | Meaning |
|---|---|
| `-f ascii` | BASIC, Reserve Area and Variables as text. This is the default; machine code is always binary. |
| `-f binary` | keep everything as received, tokenized with its header (`.bbas`, `.bin`, …) |
| `-f wav` | write what was received as a tape WAV file |
| `--skip-header` | with `-f binary`: leave the header out (sde can't identify the file later) |
| `--eol auto\|lf\|crlf\|cr` | line ends of listings and text. `auto`: CRLF on Windows, LF elsewhere |
| `--raw` | *not a setting.* Write the bytes exactly as received. Serial: needs a file name, and the transfer ends when the line goes quiet. |
| `--no-flowcontrol` | as for `put` |

Wildcards (`*.BAS`) work on floppy images and host drives. Quote them so the shell leaves them
alone.

### 3.4 `convert`

```
sde convert [options] <file> [<output>]
sde convert [options] < listing.bas > program.bbas
```

Nothing is sent. Without an `<output>`, the result is written next to the input with the
right extension (`.bbas`, `.bas`, `.bin`, `.tap`, `.wav`). An input file is never
overwritten.

| The input is… | `convert` writes |
|---|---|
| a BASIC listing | the tokenized program for the computer from step ② (CE-158 header, PC-1600 header, or PC-1403 `.tap`) |
| tokenized BASIC (header, `.tap`, or `.img`) | the listing |
| machine code with a header | the bare machine code (`prog.pure.bin`); the addresses are printed |
| machine code without a header, with `--start-address` | machine code with a header (`prog.ce158.bin`, `prog.pc1600.bin`, `prog.tap`) |
| a cassette WAV | the files on the tape |
| an assembly source (`.asm`) | its loadable file, as `cuasm -f load` writes it; see [3.8](#38-assembly-sources-asm) |

| Option | Meaning |
|---|---|
| `-f wav` | write a tape WAV file instead (a listing is tokenized first) |
| `-f img` | tokenize a listing into bare program lines without a header (`.img`) |
| `--eol` | line ends of a written listing |
| `--start-address`, `--run-address` | *not settings.* As for `put`. |
| `-I <dir>` | *not a setting.* As for `put`. |

### 3.5 `info`

```
sde info [-v] <file>
```

Prints what the file holds, in one line, then the details: header, name, addresses, size,
lines, and for a listing the computers it fits and why. For a tape WAV: the format and every
file on it. Problems (bad checksum, missing bytes) are `warning:` lines. `-v` adds how the
kind and the computer were found, including a CPU guess for machine code without a header.

### 3.6 Tape options

These apply whenever sde writes or plays a tape (`-f wav`, or the audio link).

| Option | Meaning |
|---|---|
| `--name <NAME>` | *not a setting.* The file name on the tape (default: from the header, else from the file name). `CLOAD "NAME"` looks for it. For an `.asm` source: the name in its loadable file's header. |
| `--leader <seconds>\|rom\|default` | length of the tone before each file. `default`: about 2 s (PC-1500), 3 s (PC-1600). `rom`: as long as the computer's own (about 8 s / 3.3 s). |
| `--sample-rate <Hz>` | for a written WAV file: 16000–192000, default 48000. Playback uses the output's own rate. |

### 3.7 `dir` and `del`

```
sde dir <image>.floppy.yaml[:<A|B>[:<pattern>]]
sde del [--force] [--dry-run] <image>.floppy.yaml:<A|B>:<NAME|pattern>...
```

`dir` lists name, size, date, attributes and the kind of each file, and the free space. `del`
deletes files, write-protected ones only with `--force`.

### 3.8 Assembly sources (`.asm`)

```
sde convert [-I <dir>]... [--name <NAME>] <source>.asm [<output>]
sde put     [-I <dir>]... [--name <NAME>] <source>.asm
```

A file named `.asm` is an assembly source for cuasm, the assembler of the Calc-U-SDK. sde
assembles it with the cuasm library into the loadable file of its `.machine`, the same bytes
as `cuasm -f load`: `X.tap` (`pc1403`), `X.ce158.bin` (`pc1500`, and `pc1600` with
`.cpu lh5803`), `X.pc1600.bin` (`pc1600` with `.cpu z80`). `convert` writes it beside the
source (one file per output) or to `<output>`; `put` sends it without writing it (one output
only). On a floppy image or a host drive an `.asm` file is stored as text, and `put --raw`
sends it as text.

Only `-I` (includes are looked for there too, after the including file's directory) and
`--name` (the name in the header) reach the assembler; the addresses come from `.org` and
`.entry`, so `-d`, `-f` and `--start-address` do not apply. Listings, debug info and the
other options are the `cuasm` program's. Diagnostics are printed as cuasm prints them; on an
error nothing is written or sent.

---

## 4. Configuration

### 4.1 Every option is a setting

Settings live in one file, `~/.sderc` (`%USERPROFILE%\.sderc` on Windows), and are changed
with `sde config`. **Every option is a setting with the same name** (`--eol` → `eol`,
`--no-flowcontrol` → `no-flowcontrol`). The five options marked *not a setting* are the
exceptions. A few settings have no option, because they control detection itself
([4.5](#45-all-settings)).

A setting can apply to **all computers** (`eol = crlf`) or to **one computer**
(`pc1600.eol = crlf`). The more specific one wins:

```mermaid
flowchart LR
    o["option on the command line<br/>--eol cr"] --> s["--set eol=cr"]
    s --> dk["setting for this computer<br/>pc1600.eol"]
    dk --> k["setting for all computers<br/>eol"]
    k --> b["built-in default"]
    style o fill:#e8f0ff
    style b fill:#f2f2f2
```

The first one that is set wins.

Options and settings play different roles towards evidence. An option that contradicts
certain evidence is an error: `-d pc1500` with a file that has a PC-1600 header stops sde
([2.1](#21-the-decision-chain)). The setting `device` can't contradict anything, because it
only puts the computers that are still possible in order.

### 4.2 The `config` command

| Command | What it does |
|---|---|
| `sde config` | the setup: a walk through the settings most setups need (below) |
| `sde config list` | every setting: its value, and where the value comes from |
| `sde config get <key>` | one value |
| `sde config set <key> <value>` | store a value. Unknown keys and invalid values are refused. |
| `sde config unset <key>` | remove a value (the built-in default applies again) |
| `sde config pick <key>` | choose from a numbered list, for every setting with a fixed choice |

```
$ sde config list
device            pc1600, pc1500, pc1403      ~/.sderc
audio.output      CalDigit TS4 Audio - Rear   ~/.sderc
pc1600.port       cu.usbserial-FTD4RJIR           ~/.sderc
port              (automatic)                 built-in
emulator.dir      ~/Calc-U-1600               built-in
eol               auto                        built-in
yes               false                       built-in
detect.extension  on                          built-in
…
```

**The setup.** Plug in your cables and turn on the CE-158 first: the setup lists the ports
and audio devices connected at that moment. `sde config` alone then asks which pocket computers you use, most used
first, and then only about those: how each is connected (serial cable, emulator, tape), its
serial port, for the PC-1600 whether the cable has RTS/CTS, whether tapes play at once; then
the audio output and input (once for all computers), the format of listings and whether sde
explains its decisions. Every question shows the current value in brackets, and Enter keeps
it, so running it again later only changes what you change. Nothing is written before the
summary at the end; an answer equal to the built-in default removes the key instead of
storing it.

```
$ sde config
sde setup: the settings most setups need. The value in [brackets] is the current one;
Enter keeps it. Nothing is written before the summary at the end.

First connect everything you use with your pocket computers: the USB serial cables, the
audio interface, and turn on the CE-158. sde can only list what is connected now.
Press Enter to start (Ctrl-C quits):

── Pocket computers ──
  1  pc1500  PC-1500 / PC-1500A
  2  pc1600  PC-1600 (also Calc-U-1600)
  3  pc1403  PC-1403 / PC-1403H
Which do you use? Most used first (one or more, in order, e.g. 2,1) [pc1500, pc1600, pc1403]: 3,1

── PC-1403 ──
Tapes, through the audio output and input (CE-126P).
Play tapes at once, without waiting for Enter? [y/N]: y

── PC-1500 ──
  1  serial    USB serial cable (CE-158 / CE-158X)
  2  emulator  Calc-U-1600, its CE-158
  3  audio     tapes, through the audio output (CE-150)
How is it connected? Preferred first (one or more, in order, e.g. 2,1) [serial, emulator]:
  1  cu.usbserial-D30IUOSH
  2  automatic              the only port plugged in
Serial port of the PC-1500 (1–2) [automatic]: 1
…
── Summary ──
  device       = pc1403, pc1500
  pc1500.port  = cu.usbserial-D30IUOSH
  audio.output = CalDigit TS4 Audio - Rear
Write to /Users/you/.sderc? [Y/n]:
```

The setup leaves out what few setups need (`eol`, `leader`, `sample-rate`, `detect.*`,
`ext.*`, …): `sde config set` and `sde config pick` change those.

### 4.3 Choosing from a list

Names of ports and audio outputs are long and easy to mistype. `pick` lists what is
connected right now:

```
$ sde config pick audio.output
  1  MacBook Pro Speakers           (system default)
  2  CalDigit TS4 Audio - Rear
  3  BlackHole 2ch
Choose 1–3: 2
audio.output = CalDigit TS4 Audio - Rear
```

```
$ sde config pick pc1600.port
  1  /dev/cu.usbserial-D30IUOSH
  2  /dev/cu.usbserial-FTD4RJIR
Choose 1–2: 2
pc1600.port = cu.usbserial-FTD4RJIR
```

sde stores the name, not the number: numbers change when devices come and go. Enter keeps the
current value. `pick` works
for every setting with a fixed choice: `device`, `eol`, `format`, `detect.*`, and so on.

### 4.4 Settings for one pocket computer

Put the computer's name in front of the key. These are the most useful ones:

| Setting | Effect |
|---|---|
| `pc1600.port = cu.usbserial-FTD4RJIR` | this port belongs to the PC-1600. When it is the only one plugged in, it also tells sde the computer is a PC-1600. |
| `pc1500.port = cu.usbserial-D30IUOSH` | the same for the PC-1500 |
| `pc1600.link = audio` | send to the PC-1600 as a tape (CE-1600P) instead of over serial |
| `pc1600.link = emulator, serial` | prefer the emulator when it is running |
| `pc1403.leader = rom` | the long original lead-in tone, for the PC-1403 only |
| `pc1600.no-flowcontrol = true` | the PC-1600 cable has no handshake lines |
| `pc1600.format = ascii` | send PC-1600 listings as text |

### 4.5 All settings

| Setting | Values | Built-in default | Per computer |
|---|---|---|---|
| `device` | list of `pc1500`, `pc1500a`, `pc1600`, `pc1403` | `pc1500, pc1600, pc1403` | — |
| `link` | list of `serial`, `emulator`, `audio` | see [2.4](#24-which-link-and-which-port) | yes |
| `port` | serial port name (may be shortened) | automatic | yes (assigns the port) |
| `emulator.dir` | folder holding Calc-U-1600's sockets (`calcu1600-rs232c.serial`, `calcu1600-ce158.serial`) | `~/Calc-U-1600` | — |
| `audio.output` | output name (may be shortened) | the system default | yes |
| `audio.input` | input name for `get` (may be shortened) | the system default | yes |
| `format` | `ascii`, `binary` | `put`: `binary`; `get`: `ascii` | yes |
| `eol` | `auto`, `lf`, `crlf`, `cr` | `auto` | yes |
| `no-flowcontrol` | `true`, `false` | `false` | yes |
| `skip-header` | `true`, `false` | `false` | yes |
| `leader` | seconds, `default`, `rom` | `default` | yes |
| `sample-rate` | 16000–192000 | 48000 | yes |
| `hints` | `true`, `false` | `true` | yes |
| `clean` | `true`, `false` | `false` | yes |
| `dry-run` | `true`, `false` | `false` | yes |
| `verbose` | `true`, `false` | `false` | — |
| `detect.extension` | `on`, `off` | `on` | — |
| `detect.device` | list of `keywords`, `characters`, `structure`, `ports`, `cpu` | all but `cpu` | — |
| `ext.<extension>` | a kind, see [4.7](#47-the-extension-table) | see [2.2](#22-what-is-the-file) | — |

Not settings: `--start-address`, `--run-address`, `--raw`, `--force`, `--name`. Each of them
belongs to one file, and as a forgotten default it would do damage without any warning.

`format` is shared by `put` and `get`. Each command's built-in default is the other value,
so setting `format = binary` makes `get` keep tokenized files without changing `put`, and
`format = ascii` makes `put` send text without changing `get`.

### 4.6 Detection settings

| Setting | Use it when… |
|---|---|
| `detect.extension = off` | your file names don't follow the usual extensions. sde then decides from content alone, with the strict listing check. |
| `detect.device = keywords, structure` | you want fewer clues, for example no port-based detection |
| `detect.device =` (empty) | the computer should come only from headers, `-d` and the setting `device` |
| `detect.device = keywords, characters, structure, ports, cpu` | you also want the CPU guess for machine code without a header |

The header is not on this list: it is certain, so it always counts.

### 4.7 The extension table

`ext.<extension>` maps an extension to one of these kinds: `basic`, `basic-tokenized`,
`machine`, `tape-image`, `bare-basic`, `wav`, `reserve`, `variables`, `text`, or `none`
(no assumption).

```
sde config set ext.b16 basic          # my PC-1600 listings are called *.b16
sde config set ext.txt none           # decide .txt files by their content
```

### 4.8 The file

`~/.sderc` is plain text, one `key = value` per line. `#` starts a comment. Use `sde config`
to change it, which checks every key and value, or edit it by hand:

```
# Mostly PC-1600, sometimes the PC-1403.
device        = pc1600, pc1403, pc1500
pc1600.port   = cu.usbserial-FTD4RJIR
audio.output  = CalDigit TS4 Audio - Rear
yes           = true
```

The old key `pc1600emul.port` is still read, as `emulator.dir`.

### 4.9 Example setups

**One PC-1500 and a CE-158X.** No settings needed.

**Mostly a PC-1600, sometimes the emulator.**

```
device       = pc1600, pc1500, pc1403
pc1600.link  = serial, emulator
```

With the cable plugged in, programs go to the hardware. With the cable unplugged and
Calc-U-1600 running, they go to the emulator.

**PC-1500 and PC-1600, one cable each.**

```
pc1500.port = cu.usbserial-D30IUOSH
pc1600.port = cu.usbserial-FTD4RJIR
```

Plug in the cable of the computer you're using. `sde get` and `sde put hello.bas` then go to
the right computer, even when the program itself doesn't show which one it is for.

**PC-1403 over a docking station's audio.**

```
audio.output = CalDigit
pc1403.hints = false
```

`sde put charset.bas` tokenizes for the PC-1403 (if the keywords show it) and plays the tape
at once, without saying what to type or waiting for Enter.

---

## Appendix A: the pocket computer side

`put` and `get` say all of this themselves, for the computer, link and file at hand: what to
set up (only the side the transfer uses: a `put` never asks for `SNDSTAT`, a `get` never for
`RCVSTAT`), what to connect, and what to type. A `put` then waits for Enter, so the pocket
computer can be made ready first. For PC-1403 machine code, which a tape can't start by itself,
`put` also says how to start it, but only when the start address is known.
`--no-hints` (or `hints = false`) turns all of this off, and then nothing waits.

**PC-1500 / PC-1500A** (CE-158X): `SETDEV U1,CI,CO` after each power-on.

| | Load (before `sde put`) | Save (after `sde get`) |
|---|---|---|
| BASIC | `CLOAD` (`CLOADa` for `-f ascii`) | `CSAVE` (`CSAVEa` as text) |
| Machine code | `CLOADM` | `CSAVE M start,end[,run]` |

**PC-1600**: after each power-on or reset:

```
SETCOM "COM1:",9600,8,N,1,N,N
INIT "COM1:",1024
OUTSTAT "COM1:"
RCVSTAT "COM1:",28,0
SNDSTAT "COM1:",24,0
```

Load: `LOAD "COM1:"` (detects text or tokenized). Save:
`SAVE "COM1:"`. With `no-flowcontrol`, use `SNDSTAT "COM1:",28,0`.

**Tape (all computers)**: connect the audio output to the cassette interface's tape input
(the plug that normally goes into the recorder's `EAR` socket). Start with the volume high.
Type `CLOAD` (`CLOAD M` for machine code) on the pocket computer, then press Enter in sde.
To receive from the PC-1403, connect the cassette interface's tape output (the `MIC` plug) to
the audio input, start `sde get -d pc1403`, then type `CSAVE` (`CSAVE M` for machine code,
`PRINT#` for data). Set the input's volume to its maximum (on macOS in Audio MIDI Setup); a
stereo input may take the plug on either side.

Troubleshooting for these connections: [README](../README.md#troubleshooting).

---

## Appendix B: changes from 0.3.x

Everything not listed here works as it did in 0.3.x.

| Area | 0.3.x | 0.4.0 |
|---|---|---|
| File extension | ignored | assumed first; the file is checked again without it if the content doesn't fit ([2.2](#22-what-is-the-file)) |
| `.bas` listing check | always strict | relaxed under `.bas` (lines start with line numbers) |
| `.txt` that looks like a listing | tokenized by `put` | stays text |
| Bare `.img` | only with `-d pc1403` | dialect found from the line structure |
| Device without a header | `-d`, else `pc1500` | clues, then the setting `device` (built-in `pc1500, pc1600, pc1403`, so with no settings the result only changes where a clue rules the PC-1500 out) |
| PC-1403 | `convert` and `info` only | `put` over audio. Tapes read and written (`.wav`). Floppy images and host drives. |
| Floppy images, host drives | PC-1600 only; CE-158 files refused | for the PC-1600 and the PC-1403; each file stored for the computer found in step ②; the PC-1500 is ruled out |
| `get` from a host drive | not possible (`convert` per file) | `get <folder>:<NAME\|pattern>`, with wildcards |
| `get` from a tape WAV | `get tape.wav` | `convert tape.wav`; `get` only moves files |
| `get` over serial | `-d`, else PC-1500; port found automatically | port first (none or several: stop, no fallback to the audio input), then the computer from the port or `device`, then the file from its header |
| `get` through audio | not possible | `get -d pc1403` (or any computer whose link is audio) decodes the tape from the audio input while it plays |
| Links | `-f wav` per command; `pc1600emul` as a device | a list of links per computer; `pc1600emul` is short for the PC-1600 plus the emulator link |
| Emulator | always assumed present for `pc1600emul`; `/tmp` | used when its socket file exists; one socket per interface (RS-232C: PC-1600, CE-158: PC-1500, `pc1500emul`) in `~/Calc-U-1600` |
| Audio output | the system default only | `audio.output`, `--port`, `config pick` |
| Ports | automatic, or `--port` | also assigned per computer, which identifies the computer too |
| Decision line | only with `-v` | always printed |
| Ambiguity | default `pc1500`, or error for ports | error that names the deciding option and setting |
| `get` of machine code over serial | error unless `-f binary` | written as binary automatically |
| Settings | `verbose`, `pc1600emul.port` | every option except five; per computer; `list`, `unset`, `pick`; keys checked |
| One-off settings | — | `--set key=value` |
