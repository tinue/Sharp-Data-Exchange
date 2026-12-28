# Sharp-Data-Exchange Manual

<!-- version -->

Sharp-Data-Exchange moves programs and files between your computer and a Sharp pocket computer: the PC-1500,
PC-1500A and PC-1600, the PC-1401 to PC-1475, the PC-1245 to PC-1262, the PC-1350, PC-1360 and PC-1365, and the
PC-2500 ([all machines](#261---device)). It sends a program over a USB serial cable, to the
Calc-U-1600 emulator or as a cassette tape through your audio output, and it receives one the same ways. Without any
pocket computer attached, it converts files on your computer: BASIC listings, machine code, cassette recordings, and
the floppy images and host drives of the Calc-U emulators.

The command is `sde`. Most of the time you name a file and nothing else:

```sh
sde put lander.bas
```

Sharp-Data-Exchange works out what the file is, which pocket computer it is for and how to reach it, and prints
its decision on one line. Options exist for the cases where it can't tell or where you want something else, and
every option can also be stored as a setting.

This manual covers the `sde` program. Related material lives elsewhere:

- The C library `libsharpdx`, for embedding the same conversions in your own program, has its own
  [library guide](https://github.com/tinue/Sharp-Data-Exchange/blob/main/library.md).
- [Calc-U-Asm](https://github.com/tinue/Calc-U-Asm/blob/main/docs/manual.md) is the assembler. Sharp-Data-Exchange
  assembles `.asm` sources with it, and its manual describes the language.
- The cables and adapters are described, with photos, in the
  [hardware notes](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/HardwareNotes.md).
- The BASIC keywords this manual names are explained in the
  [Sharp BASIC reference](https://github.com/tinue/Sharp-BASIC-Ref).

## Contents

- Part I: Getting started.
  [1 Install](#1-install) ·
  [2 Quick start](#2-quick-start) ·
  [3 Tutorial: take a program through every form](#3-tutorial-take-a-program-through-every-form)
- Part II: How-to guides.
  [4 Connect a PC-1500 or PC-1500A](#4-connect-a-pc-1500-or-pc-1500a) ·
  [5 Connect a PC-1600](#5-connect-a-pc-1600) ·
  [6 Connect a PC-1403 or a PC-1360](#6-connect-a-pc-1403-or-a-pc-1360) ·
  [7 Connect the Calc-U-1600 emulator](#7-connect-the-calc-u-1600-emulator) ·
  [8 Send a program to the pocket computer](#8-send-a-program-to-the-pocket-computer) ·
  [9 Receive a program from the pocket computer](#9-receive-a-program-from-the-pocket-computer) ·
  [10 Move machine code](#10-move-machine-code) ·
  [11 Assemble a source and send it](#11-assemble-a-source-and-send-it) ·
  [12 Store files on a floppy image](#12-store-files-on-a-floppy-image) ·
  [13 Fill a host drive](#13-fill-a-host-drive) ·
  [14 Manage files on the PC-1600's drives](#14-manage-files-on-the-pc-1600s-drives) ·
  [15 Load a program through the cassette interface](#15-load-a-program-through-the-cassette-interface) ·
  [16 Digitize an old cassette](#16-digitize-an-old-cassette) ·
  [17 Set Sharp-Data-Exchange up for your computers](#17-set-sharp-data-exchange-up-for-your-computers) ·
  [18 See what Sharp-Data-Exchange decides](#18-see-what-sharp-data-exchange-decides)
- Part III: Reference.
  [19 The command line](#19-the-command-line) ·
  [20 `sde put`](#20-sde-put) ·
  [21 `sde get`](#21-sde-get) ·
  [22 `sde convert`](#22-sde-convert) ·
  [23 `sde info`](#23-sde-info) ·
  [24 `sde dir` and `sde del`](#24-sde-dir-and-sde-del) ·
  [25 `sde config`](#25-sde-config) ·
  [26 Options](#26-options) ·
  [27 Settings](#27-settings) ·
  [28 How Sharp-Data-Exchange decides](#28-how-sharp-data-exchange-decides) ·
  [29 Files](#29-files) ·
  [30 File formats](#30-file-formats) ·
  [31 Cassette WAV files](#31-cassette-wav-files) ·
  [32 The pocket computer side](#32-the-pocket-computer-side) ·
  [33 Limits](#33-limits)
- Part IV: Explanation.
  [34 Why Sharp-Data-Exchange needs no options](#34-why-sharp-data-exchange-needs-no-options) ·
  [35 Why some options are not settings](#35-why-some-options-are-not-settings) ·
  [36 Why put and get send and convert converts](#36-why-put-and-get-send-and-convert-converts) ·
  [37 Why the PC-1600 transfer waits for RTS/CTS](#37-why-the-pc-1600-transfer-waits-for-rtscts) ·
  [38 Why the extension doesn't say what a file holds](#38-why-the-extension-doesnt-say-what-a-file-holds)
- Appendices.
  [A Troubleshooting](#a-troubleshooting) ·
  [B Coming from another tool](#b-coming-from-another-tool) ·
  [C Words used in this manual](#c-words-used-in-this-manual)

---

## Part I: Getting started

### 1 Install

Sharp-Data-Exchange is one program, `sde`, with no runtime to install. Pick one way:

- **macOS installer.** Download `SharpDataExchange-<version>.pkg` from the
  [releases page](https://github.com/tinue/Sharp-Data-Exchange/releases) and open it. It is signed and notarized.
  It asks where to install: **for all users** puts `sde` in `/usr/local/bin`, which is already on your `PATH`;
  **for me only** puts it in `~/.local/bin` and adds that folder to `~/.zshrc` if needed. In the second case, open
  a new terminal afterwards.
- **Archive.** Download the archive for your platform from the
  [releases page](https://github.com/tinue/Sharp-Data-Exchange/releases), unpack it and put `bin/sde` on your
  `PATH`. Each archive also holds the C library, its header, the license, this manual and the library guide.

  | Archive | Platform |
  |---|---|
  | `sharpdx-macos-arm64.tar.gz` | macOS 15.8 or later, Apple Silicon |
  | `sharpdx-linux-x86_64.tar.gz` | Linux x86-64, glibc 2.35 or later |
  | `sharpdx-linux-aarch64.tar.gz` | Linux arm64, glibc 2.35 or later |
  | `sharpdx-windows-x86_64.zip` | Windows 10 or later, x64 |
  | `sharpdx-windows-aarch64.zip` | Windows 11, arm64 |

  On macOS, `sde` in the archive is signed and notarized; macOS checks it online the first time it runs.
- **From source.** Install Rust, clone the repository with its submodule and build:

  ```sh
  git clone --recursive https://github.com/tinue/Sharp-Data-Exchange
  cd Sharp-Data-Exchange
  cargo build --release -p sde
  ```

  The program is `target/release/sde`. On Linux the build needs the ALSA and libudev development packages
  (`libasound2-dev` and `libudev-dev` on Debian and Ubuntu, `alsa-lib-devel` and `systemd-devel` on Fedora).

To check the installation, ask for the version:

```sh
sde --version
```

```text
sde 1.1.0
```

On Linux, opening a USB serial port needs membership in the group that owns it: `dialout` on Debian, Ubuntu and
Fedora, `uucp` on Arch. Add yourself with `sudo usermod -aG dialout $USER` and log in again.

### 2 Quick start

This needs no pocket computer: you turn a BASIC listing into the file a PC-1500 loads, and back.

1. **Write a listing.** Save these three lines as `hello.bas`:

   ```text
   10 FOR I=1 TO 5
   20 PRINT "HELLO ";I
   30 NEXT I
   ```

2. **Tokenize it.** Run `sde convert hello.bas`. Sharp-Data-Exchange writes `hello.bbas` to the current folder:

   ```text
   Converted hello.bas -> hello.bbas (tokenized, Pc1500)
   ```

3. **Look at the result.** Run `sde info hello.bbas`:

   ```text
   PC-1500 tokenized BASIC program, CE-158 header
     kind:         basic-pc1500
     file size:    62 bytes
     header:       CE-158, 27 bytes at offset 0
     name:         HELLO
     payload:      35 bytes
     lines:        3
     line numbers: 10–30
   ```

   This is the file a PC-1500 receives with `CLOAD`. To send it to a real machine, see
   [Send a program to the pocket computer](#8-send-a-program-to-the-pocket-computer).

### 3 Tutorial: take a program through every form

In this tutorial you take one BASIC program through the forms Sharp-Data-Exchange handles: a listing, a tokenized
program, a cassette recording and a file on a floppy image. On the way you learn to read what `sde info` says about
a file and the decision line that Sharp-Data-Exchange prints, and you meet one error on purpose. You need `sde`
([Install](#1-install)) and a terminal. No pocket computer is needed: the last step shows what `sde put` would send,
without sending it.

Each arrow below is one step, with the command that takes the program from one form to the next:

```mermaid
flowchart LR
    bas["hello.bas<br/>listing"] -- "convert" --> bbas["hello.bbas<br/>PC-1500 program"]
    bas -- "convert -d pc1403" --> tap["hello.tap<br/>PC-1403 tape image"]
    bbas -- "convert" --> bas
    bas -- "convert -f wav" --> wav["hello.wav<br/>cassette recording"]
    bas -- "convert" --> fl["Progs.floppy.yaml<br/>floppy image"]
```

#### Step 1: write a listing

Make an empty folder, and save this listing in it as `hello.bas`:

```text
10 FOR I=1 TO 5
20 PRINT "HELLO ";I
30 NEXT I
```

Ask Sharp-Data-Exchange what the file is:

```sh
sde info hello.bas
```

```text
ASCII BASIC listing
  kind:          basic-ascii
  file size:     46 bytes
  lines:         3
  line numbers:  10–30
  line endings:  LF
  tokenizes for: PC-1500, PC-1600, PC-1403, PC-1360, PC-1401, PC-1460, PC-1261, …
  computer:      PC-1500 (setting device)
```

The program uses only keywords that every machine knows, so it tokenizes for all of them. Nothing in it says which
machine it is for. The last line shows how Sharp-Data-Exchange settles that: the setting `device` lists the
machines in order of preference, and its built-in order starts with the PC-1500
([Which pocket computer](#283-which-pocket-computer)).

#### Step 2: tokenize it for two machines

A pocket computer stores BASIC as tokens: one or two bytes per keyword instead of its letters. Tokenize the listing:

```sh
sde convert hello.bas
```

```text
Converted hello.bas -> hello.bbas (tokenized, Pc1500)
```

Now tokenize it for the PC-1403 instead, with `-d`:

```sh
sde convert -d pc1403 hello.bas
```

```text
Converted hello.bas -> hello.tap (tokenized, Pc1403)
```

The PC-1500 file is `hello.bbas`, with the 27-byte header the PC-1500 sends over its serial interface. The PC-1403
file is `hello.tap`, a tape image: the bytes the PC-1403 writes to tape with `CSAVE`. Ask `sde info hello.tap` and
it names the format: `PC-1403 tokenized BASIC program, PC-1403 tape image`.

#### Step 3: turn a tokenized program back into a listing

Delete the listing, then convert the tokenized program:

```sh
rm hello.bas
sde convert hello.bbas
cat hello.bas
```

```text
Converted hello.bbas -> hello.bas (ASCII, Pc1500)
10 FOR I=1TO 5
20 PRINT "HELLO ";I
30 NEXT I
```

The listing is back, with one change: `1 TO` is now `1TO`. A tokenized program holds no spaces outside strings,
and a listing made from it writes each keyword with one space after it and none before it.

#### Step 4: make a cassette recording

`-f wav` writes the program as the sound of a cassette tape:

```sh
sde convert hello.bas -f wav
sde info hello.wav
```

```text
"HELLO" (BASIC program, 35 bytes) -> hello.wav (PC-1500 (CE-150) tape, 9.5 s, 48000 Hz)
PC-1500 (CE-150) cassette WAV: BASIC program "HELLO", 35 bytes
  kind:         wav-pc1500
  file size:    910740 bytes
  audio:        48000 Hz, 16-bit PCM, mono, 9.5 s
  level:        -3.0 dBFS
  tape speed:   -0.0 %
  content:      PC-1500 tokenized BASIC program
  name:         HELLO
  payload:      35 bytes
  lines:        3
  line numbers: 10–30
```

`sde info` decoded the recording that `convert` wrote. Play `hello.wav` into the cassette interface of a PC-1500 and
`CLOAD` loads it; [Load a program through the cassette interface](#15-load-a-program-through-the-cassette-interface)
shows how.

#### Step 5: store it on a floppy image

The Calc-U-1600 and Calc-U-1403 emulators keep a floppy disk in a file named `<name>.floppy.yaml`. Copy an empty
image from the emulator into your folder as `Progs.floppy.yaml`, then list it:

```sh
sde dir Progs.floppy.yaml
```

```text
Disk "Formatted" (Progs.floppy.yaml), side 0
  0 files, 62464 bytes free

Disk "Formatted" (Progs.floppy.yaml), side 1
  0 files, 62464 bytes free
```

Convert the listing onto side 0. The location `Progs.floppy.yaml:0:` is the image, a side and a colon:

```sh
sde convert hello.bas Progs.floppy.yaml:0:
```

```text
hello.bas: BASIC listing → PC-1600 (setting device) → floppy Progs.floppy.yaml:0:
hello.bas -> HELLO.BAS (tokenized BASIC, 51 bytes)
Progs.floppy.yaml side 0: 61952 bytes free
```

The first line is the **decision line**. Read it from left to right: the file is a BASIC listing; it is for the
PC-1600; it is stored on side 0 of the image. The PC-1500 has no disk drive, so the floppy image ruled it out, and
the setting `device` picked the PC-1600 from the machines that were left. Sharp-Data-Exchange tokenized the listing
and named it `HELLO.BAS`, because that is how the PC-1600's `SAVE` writes a program on a disk.

#### Step 6: send it, and read an error

`--dry-run` decides everything and sends nothing. Ask what `sde put` would do with the PC-1500 file of step 2, for
a PC-1600:

```sh
sde put hello.bbas -d pc1600 --dry-run
```

```text
error: the file is for the PC-1500 (tokenized BASIC, CE-158 header), but -d says PC-1600
```

The header of `hello.bbas` says PC-1500, and that is certain. `-d` contradicts it, so Sharp-Data-Exchange stops
rather than send a PC-1500 program to a PC-1600. Leave `-d` out:

```sh
sde put hello.bbas --dry-run --no-hints
```

```text
hello.bbas: tokenized BASIC, CE-158 header → PC-1500 → serial (no port)
WARNING: the PC-1500 can't be reached: serial: no USB serial port is plugged in; emulator: …
Dry run: would send 62 bytes to hello.bbas (header_len=27, device=pc1500); nothing transmitted
```

The decision line now says PC-1500, found from the header. The warning names what is missing to reach it: a USB
serial cable or the emulator. With a CE-158X plugged in, the same command without `--dry-run` sends the program.

#### Next steps

- To send programs to your own machine, start with the guide for it:
  [PC-1500](#4-connect-a-pc-1500-or-pc-1500a), [PC-1600](#5-connect-a-pc-1600),
  [PC-1403](#6-connect-a-pc-1403-or-a-pc-1360) or [the emulator](#7-connect-the-calc-u-1600-emulator).
- To make Sharp-Data-Exchange prefer your machine, see
  [Set Sharp-Data-Exchange up for your computers](#17-set-sharp-data-exchange-up-for-your-computers).
- To understand each part of the decision line, see
  [How Sharp-Data-Exchange decides](#28-how-sharp-data-exchange-decides).

---

## Part II: How-to guides

### 4 Connect a PC-1500 or PC-1500A

The PC-1500 has no serial port of its own. Sharp-Data-Exchange reaches it through the CE-158X, a modern serial and
USB interface by Jeff Birt (soigeneris.com). The original Sharp CE-158 isn't supported: its port is RS-232 only, and
it would most likely need a lower baud rate than the 19200 baud Sharp-Data-Exchange uses.

1. Plug the CE-158X onto the PC-1500 and turn it on.
2. Connect its USB port **U1** to your computer. No driver is needed: the port appears as a USB serial port, on
   macOS as `/dev/cu.usbserial-…`.
3. On the PC-1500, route the cassette commands to the CE-158X. Type this after each power-on:

   ```text
   SETDEV U1,CI,CO
   ```

4. If you also use a PC-1600, assign the port to the PC-1500, so that the cable alone tells Sharp-Data-Exchange
   which machine is connected: `sde config pick pc1500.port` ([Settings for one computer](#273-settings-for-one-computer)).

Without a cable, a PC-1500 still loads programs through its CE-150 cassette interface: see
[Load a program through the cassette interface](#15-load-a-program-through-the-cassette-interface).

### 5 Connect a PC-1600

The PC-1600 has a 5 V serial port on its 15-pin connector. Connect it with an FTDI USB/UART cable such as the
TTL-232R-5V-WE. Its signals must be inverted first: that is a one-time change with FTDI's configuration utility, on
a Windows computer.

1. Wire the cable to the 15-pin connector. Pin 1 is the rightmost pin. Leave the red 5 V wire unconnected.

   | PC-1600 pin | Signal | Cable wire |
   |---|---|---|
   | 2 | TX | RX (yellow) |
   | 3 | RX | TX (orange) |
   | 4 | RTS | CTS (brown) |
   | 5 | CTS | RTS (green) |
   | 7 | Ground | Ground (black) |

2. Plug the cable into your computer. On macOS the port is `/dev/cu.usbserial-` followed by the cable's own serial
   number, for example `cu.usbserial-FTD4RJIR`; that name stays the same in any USB socket.
3. On the PC-1600, set up the port after each power-on or reset:

   ```text
   SETCOM "COM1:",9600,8,N,1,N,N
   INIT "COM1:",1024
   OUTSTAT "COM1:"
   RCVSTAT "COM1:",28,0
   SNDSTAT "COM1:",24,0
   ```

   `sde put` and `sde get` print the lines they need before each transfer, so you don't have to remember them.
4. If you also use a PC-1500, assign the port: `sde config pick pc1600.port`.

If your cable has no RTS and CTS wires, use `--no-flowcontrol` on every transfer (or the setting
`pc1600.no-flowcontrol = true`) and type `SNDSTAT "COM1:",28,0` instead of the last line. The reason is in
[Why the PC-1600 transfer waits for RTS/CTS](#37-why-the-pc-1600-transfer-waits-for-rtscts).

### 6 Connect a PC-1403 or a PC-1360

The PC-1403, the PC-1360 and their relatives have no serial interface that Sharp-Data-Exchange can use. They load and
save programs on tape, through the CE-126P printer and cassette interface, and Sharp-Data-Exchange plays and records
that tape through your computer's audio output and input.

Three of these machines stand for the others in this manual, unless it names one separately:

| This manual says | It also holds for |
|---|---|
| PC-1403: tape and disk drive | PC-1403H, PC-1425, PC-1460 |
| PC-1360: tape and disk drive, two-byte keywords | PC-1365, PC-1475 |
| PC-1401: tape only | PC-1402, PC-1421, PC-1260, PC-1261, PC-1262, PC-1350, PC-1450, PC-2500, PC-1245, PC-1250, PC-1251, PC-1252, PC-1253, PC-1255 |

1. **To send:** connect your headphone output to the CE-126P's tape input, the plug that normally goes into the
   recorder's `EAR` socket. Start with the volume high.
2. **To receive:** connect the CE-126P's tape output, the plug for the recorder's `MIC` socket, to your audio input.
   Set that input's volume to its maximum (on macOS in Audio MIDI Setup). A stereo input takes the plug on either
   side.
3. If the cable isn't on the system's default output or input, choose the right one once:

   ```sh
   sde config pick audio.output
   sde config pick audio.input
   ```

On Linux, Sharp-Data-Exchange plays and records through the sound server, PulseAudio or PipeWire, and lists the
devices by the names the sound settings show. A "Monitor of …" input is the sound of an output, not a microphone.
Without a sound server it uses ALSA and lists the ALSA device descriptions. On Windows the devices have the names
of the sound settings.

**With the Sharp Pocket Interface.** This device sits between the 11-pin port and a USB port, and is a CE-140F floppy
drive to the pocket computer ([a prototype](https://github.com/tinue/Sharp-Data-Exchange-Hardware)). While it is
plugged in, `put` and `get` use it for the PC-1403, PC-1425, PC-1460, PC-1360 and PC-1475 and their variants, in place
of a tape. It has not been tried with a PC-1425, PC-1460 or PC-1475 yet. The other machines can't use a disk drive, so
their programs still go over tape.

1. Run `sde put -d pc1403 sum.bas`. Sharp-Data-Exchange puts the converted program on a temporary disk in drive `X:`:

   ```text
   sum.bas: BASIC listing → PC-1403 (-d) → disk drive X: of the Sharp Pocket Interface
   On the PC-1403:
     Connect: the Sharp Pocket Interface to the 11-pin port, then its USB cable to the computer
     Then type: LOAD "X:SUM"
   ```

2. On the pocket computer, type the `LOAD` command. `sde` ends once the program is loaded.

For tapes the interface is a sound card, "Calc-U Audio", and needs no audio cable. Choose it once for each computer
(`pc1401` also stands for the PC-1402):

```sh
sde config set pc1401.audio.output "Calc-U Audio"
sde config set pc1401.audio.input "Calc-U Audio"
```

To send a tape where the drive would be used, add `-f wav`. To give the pocket computer a whole folder or floppy image as its drive, use
[`sde drive`](#192-sde-drive).

Both machines also read and write floppy disks with the CE-140F. In the Calc-U-1403 emulator those are floppy
images: see [Store files on a floppy image](#12-store-files-on-a-floppy-image).

### 7 Connect the Calc-U-1600 emulator

Calc-U-1600 offers each emulated serial interface as a socket file in its folder, `~/Calc-U-1600`. A socket exists
only while its interface is there:

| Socket | Interface | There while | Reached with |
|---|---|---|---|
| `calcu1600-rs232c.serial` | the PC-1600's RS-232C | the PC-1600 is the running model | `-d pc1600emul` |
| `calcu1600-ce158.serial` | the emulated CE-158 | the CE-158 is powered | `-d pc1500emul` |

1. Start Calc-U-1600 with the machine you want.
2. On a PC-1500 with the CE-158, type this after each power-on:

   ```text
   SETCOM 2400
   SETDEV CI,CO
   ```

3. Send with `-d pc1600emul` or `-d pc1500emul`:

   ```sh
   sde put globe.bas -d pc1600emul
   sde get -d pc1500emul
   ```

4. If the sockets are in another folder, tell Sharp-Data-Exchange once: `sde config set emulator.dir <folder>`.

You often don't need `-d` at all. With no USB serial cable plugged in, a PC-1500 or PC-1600 program goes to the
emulator when its socket exists, and when only one of the two sockets exists, that also rules out the other
machine. A PC-1600 in the emulator with its CE-158 attached is reached
through the CE-158 socket, as a PC-1500.

A socket has no handshake lines, so `pc1600emul` never uses RTS/CTS and paces the bytes like the PC-1500. The data is
the same as for a real PC-1600.

Sharp-Data-Exchange sends to the emulated CE-158 at 2400 baud, the most a CE-158 can do. Without `SETCOM 2400` the
CE-158 reads at 300 baud: the program still loads completely, but long after `sde put` has finished.

### 8 Send a program to the pocket computer

1. Run `sde put` with the file:

   ```sh
   sde put globe.bas
   ```

   Sharp-Data-Exchange prints the decision line, then what to set up, connect and type on the pocket computer.
   For a PC-1600 listing with no cable plugged in, `--dry-run` shows:

   ```text
   globe.bas: BASIC listing → PC-1600 (keywords: CLS, PSET, LLINE) → serial (no port) (RTS/CTS)
   WARNING: the PC-1600 can't be reached: serial: no USB serial port is plugged in; emulator: …
   On the PC-1600:
     Connect: the USB/UART cable to the PC-1600's 15-pin serial port
     Set up (after each power-on):
       SETCOM "COM1:",9600,8,N,1,N,N
       INIT "COM1:",1024
       OUTSTAT "COM1:"
       RCVSTAT "COM1:",28,0
     Type: LOAD "COM1:"
   ```

2. Type the load command on the pocket computer. It waits for data.
3. Press Enter in the terminal. Sharp-Data-Exchange sends the file and reports `Sent <n> bytes to <port>`.

The load command depends on the machine and the file:

| Machine | BASIC | BASIC as text (`-f ascii`) | Machine code |
|---|---|---|---|
| PC-1500, CE-158X | `CLOAD` | `CLOADa` | `CLOADM` |
| PC-1600, serial | `LOAD "COM1:"` | `LOAD "COM1:"` | `BLOAD "COM1:"` |
| every other machine, tape | `CLOAD` | — | `CLOAD M` |

If the decision line names the wrong machine, add `-d` for this command
(`sde put hello.bas -d pc1600`), or change the setting `device` for good
([Set Sharp-Data-Exchange up for your computers](#17-set-sharp-data-exchange-up-for-your-computers)).
For a script, `--no-hints` sends at once without printing the hints or waiting for Enter.

A listing is tokenized before it is sent. To send it as text instead, for example to see whether a tokenizing
problem is the cause of an error, use `-f ascii` and type `CLOADa` on the PC-1500.

### 9 Receive a program from the pocket computer

The pocket computer sends as soon as you start its save command, and nothing buffers the data. Start
Sharp-Data-Exchange first.

1. Run `sde get`, with a file name or without one:

   ```sh
   sde get
   ```

   Sharp-Data-Exchange picks the port: the one assigned to a machine, else the only USB serial port plugged in.
   It prints `Waiting on <port> (<machine> (<how>), <baud> baud) …` and the commands to type.
2. On the pocket computer, start the save:

   | Machine | BASIC | BASIC as text | Machine code |
   |---|---|---|---|
   | PC-1500, CE-158X | `CSAVE` | `CSAVEa` | `CSAVE M <start>,<end>[,<run>]` |
   | PC-1600, serial | `SAVE "COM1:"` | `SAVE "COM1:",A` | `BSAVE "COM1:",#<bank>,<start>,<end>[,<run>]` |

3. Sharp-Data-Exchange writes the file and prints `Saving to <file>`.

Without a file name, the file is named after the name in the header: a BASIC program `LANDER` becomes `LANDER.bas`,
a listing you can edit. Machine code is written as `.bin` with its header, so it can be sent back unchanged. If the
header has no name, the file is `unnamed.<ext>` and a warning says so.

With two USB serial ports plugged in and none assigned to a machine, `sde get` stops and asks for `--port`. It
never falls back to the audio input.

**From a PC-1403 or a PC-1360:** name the machine, so that Sharp-Data-Exchange listens on the audio input.

1. Run `sde get -d pc1403` (or `-d pc1360`). It prints `Waiting for the tape on "<input>" (PC-1403) …`.
2. On the pocket computer, type `CSAVE` (`CSAVE M <start>,<end>` for machine code, `PRINT#` for data).
3. Sharp-Data-Exchange decodes the tape while it plays and writes the file as soon as the last byte has arrived.

While a Sharp Pocket Interface is plugged in, `sde get -d pc1403` lends the pocket computer an empty disk instead. Type
`SAVE "X:SUM"`, and Sharp-Data-Exchange converts the file to `SUM.bas` once the pocket computer has closed it.

There is no level to set: Sharp-Data-Exchange measures the signal on the tape's lead-in tone. It warns when the
signal clips or is close to the noise, and `-v` prints the level. A checksum that fails stops it at once, and
nothing is written. To keep the recording itself, record the tape with any audio program and convert the WAV
([Digitize an old cassette](#16-digitize-an-old-cassette)).

### 10 Move machine code

A machine-code file with a header carries its own load address, and often a run address, the address where the
program starts after loading. `sde put` sends it as it is. A file of bare bytes has no address, and
Sharp-Data-Exchange refuses to guess one.

Bare bytes are what you usually get from an assembler: it writes the program's bytes and nothing else, because the
load address is in the source, not in the file. Before you give such a file to other people or archive it, add a
header with `sde convert`. The file then says where it goes and where it starts, on every machine and for every
tool that reads it.

**Add a header and keep the file.** `sde convert` writes the file with the header, for the machine `-d` names:

```sh
sde convert prog.bin --start-address 38C5
sde convert -d pc1600 prog.bin --start-address 1C000 --run-address 1C000
sde convert -d pc1403 prog.bin --start-address E030 --run-address E030
```

```text
Converted prog.bin -> prog.ce158.bin (CE-158 header added, load=0x38C5)
Converted prog.bin -> prog.pc1600.bin (PC-1600 header added, load=0x01C000)
Converted prog.bin -> prog.ce140f.bin (CE-140F header added, load=0xE030 run=0xE030)
```

For the PC-1600 the address has 24 bits, with the bank in the top byte: `--start-address 1C000` is address `C000`
in bank 1. The PC-1403 and the PC-1360 have no serial header, so their file gets the header their ROM writes to a
CE-140F floppy with `SAVE M`, run address included. The same `prog.ce140f.bin` loads with `LOAD M` from a floppy
image or a host drive, where `LOAD M` starts it at the run address, and `sde put` plays it as a tape. The PC-1460
works like the PC-1403. The PC-1401 and the other machines without a drive load tapes only: their file is the tape image
`prog.tap`, which has no run address. `-f binary` writes `prog.ce140f.bin` for them too, which keeps the run address, for Calc-U-1403 for
example. The setting [`machine-file`](#272-all-settings) changes which of the two files `convert` writes.

**Send it.** Send the file with its header, and type the load command before you press Enter: `CLOADM` on the
PC-1500, `BLOAD "COM1:"` on the PC-1600, `CLOAD M` on the PC-1403 and the PC-1360:

```sh
sde put prog.ce158.bin
```

A PC-1403 or PC-1360 tape holds no run address, so the program doesn't start by itself. When the file's header has
one, `sde put` prints the line that starts it: `To start it, type CALL &E030`.

**Send bare bytes.** `sde put` also takes the addresses itself, for a file you don't want to keep:

```sh
sde put program.bin --start-address 38C5 --run-address 38C5
```

`--run-address` is an error for the PC-1403 and the PC-1360 here, and with `-f tap` or `-f wav`, because their
tape has no place for it. Add the header with `convert` first; for the PC-1401 and the other machines without a drive
that takes `-f binary`.

**Strip the header.** Convert a file with a header to get the bare bytes; the addresses are printed, because the
new file no longer holds them:

```sh
sde convert prog.ce158.bin
```

```text
Converted prog.ce158.bin -> prog.pure.bin (CE-158 header stripped, load=0x38C5 run=0xFFFF)
```

**Receive machine code.** Start `sde get program.bin`, then type `CSAVE M <start>,<end>` on the PC-1500, for
example `CSAVE M &38C5,&3A00`. The file keeps its header.

**Send bytes exactly as they are.** `--raw` sends a file without a header and without any conversion. The
pocket computer gets the bytes and nothing that tells it what they are.

### 11 Assemble a source and send it

Sharp-Data-Exchange assembles a Calc-U-Asm source (`.asm`) with the assembler built into it and makes the file the
machine loads, from the source's `.machine`. You don't need the `cuasm` program for this.

1. Name the machines in the source, and give the program's start with `.entry`:

   ```text
   ENTRY   =       0x40C5          ; PC-1500 stock, no module
           .cpu    lh5801
           .machine pc1500, pc1500a
           .entry  ENTRY
           .usage  "X=[number of passes]: CALL &{ENTRY},X"
           .org    ENTRY
           rtn
   ```

2. Write the loadable file, or send it without writing it:

   ```sh
   sde convert passes.asm
   sde put passes.asm
   ```

   ```text
   Assembled passes.asm -> passes.ce158.bin (28 bytes)
   ```

   `sde put` prints the hints for the machine, sends the file, and then says how to start the program.

This is the end of `sde put passes.asm --dry-run`:

```text
Dry run: would send 28 bytes to passes.ce158.bin (header_len=27, device=pc1500), loaded at &40C5; …
To start it:
  X=[number of passes]: CALL &40C5,X
```

The `.usage` line says how to start the program, with values filled in from the source: `{expr}` in hex,
`{expr:d}` in decimal. Without `.usage`, a PC-1403 program gets `To start it, type CALL &XXXX` from its `.entry`.

To get a tape instead, add `-f wav` or `-f tap`. To put the program on a floppy image or a host drive, add
`-f binary`; without it, the source is stored there as text:

```sh
sde convert -f wav passes.asm
sde convert -f binary game.asm Progs.floppy.yaml:0:
```

If the source includes files from another folder, add it with `-I`:

```sh
sde convert -I ~/Calc-U-SDK/machines/pc1403/include game.asm
```

An error in the source is printed as the assembler prints it, and nothing is written or sent:

```text
bad.asm:4:9: error: unknown instruction `lda` for cpu sc61860
    4 | start:  lda     #3
      |         ^~~
error: bad.asm: 1 error; nothing written
```

For listings, symbol files and debug info, run `cuasm` itself; see the
[Calc-U-Asm manual](https://github.com/tinue/Calc-U-Asm/blob/main/docs/manual.md). The full rules are in
[Assembly sources](#225-assembly-sources).

### 12 Store files on a floppy image

A floppy image is the disk of the floppy drive in the Calc-U-1600 (CE-1600F) and Calc-U-1403 (CE-140F) emulators,
a file named `<name>.floppy.yaml`. The same image works in both. Each side, `0` or `1`, is a disk of its own.

1. **Eject the disk in the emulator**, or quit it. The emulator keeps an inserted disk in memory and writes it back
   after every disk access, which would undo your changes.
2. Convert the files onto a side. Name them, then the side as the last argument:

   ```sh
   sde convert hello.bas notes.txt Progs.floppy.yaml:0:
   ```

   ```text
   hello.bas: BASIC listing → PC-1600 (setting device) → floppy Progs.floppy.yaml:0:
   notes.txt: text → PC-1600 (setting device) → floppy Progs.floppy.yaml:0:
   hello.bas -> HELLO.BAS (tokenized BASIC, 51 bytes)
   notes.txt -> NOTES.TXT (text, 25 bytes)
   Progs.floppy.yaml side 0: 61440 bytes free
   ```

3. Check the side with `sde dir Progs.floppy.yaml:0:`.
4. Insert the disk in the emulator and load the program: `LOAD "X:HELLO.BAS"` on the PC-1600.

Each file is stored as its machine's ROM saves it by default: a listing tokenized as `NAME.BAS`, text with CR LF
line ends and a final `1A`. A listing with a PC-1403 keyword is tokenized for the PC-1403, one with a PC-1360 keyword
for the PC-1360; one with only common keywords goes to the machine the setting `device` prefers among the PC-1600,
the PC-1403 and the PC-1360. A file only loads on the machine it was made for.

To store under another name, give it after the side: `sde convert hello.bas Progs.floppy.yaml:0:HI.BAS`. That works
for a single file only. To replace a file, add `--force`. To store a listing as text, as `SAVE …,A` writes it, add
`-f ascii`. Machine code without a header needs `--start-address`, as in [Move machine code](#10-move-machine-code).

To take files off the image, quote a pattern, so that the shell leaves it to Sharp-Data-Exchange:

```sh
sde convert 'Progs.floppy.yaml:0:*.BAS' listings/
```

```text
HELLO.BAS -> listings/HELLO.bas (tokenized BASIC (PC-1600 header), 45 bytes)
GLOBE.BAS -> listings/GLOBE.bas (tokenized BASIC (PC-1600 header), 46 bytes)
HELLOA.BAS -> listings/HELLOA.bas (ASCII BASIC, 46 bytes)
```

Each file comes off as `get` would write it after receiving it: a program as a listing you can edit, text with your
computer's line ends and without the `1A`. Without `listings/`, the files go to the current folder.

To delete, use `sde del Progs.floppy.yaml:0:OLD.BAS`. A write-protected file needs `--force`.

### 13 Fill a host drive

Calc-U-1600 can mount a folder of your computer as the drive `S3:` (**File ▸ Mount Directory…**), and Calc-U-1403
has a host drive `X:`. The emulator reads such a folder byte for byte, like a disk: `LOAD` expects a tokenized program
named `NAME.BAS`. An ASCII listing loads too, but only within the ROM's limit on line length, which many programs
exceed.

1. Convert your listings into the folder. Write it as `host:<folder>:`, so that Sharp-Data-Exchange stores the files
   as the pocket computer saves them, not as files of your computer:

   ```sh
   sde convert -v globe.bas hello.bas host:~/pc1600/s3:
   ```

   ```text
   globe.bas: BASIC listing → PC-1600 (keywords: CLS, PSET, LLINE) → host drive ~/pc1600/s3:
     keywords: CLS, PSET, LLINE rules out PC-1403, PC-1360 (the listing uses CLS, PSET, LLINE, …)
   GLOBE.BAS holds tokenized BASIC; BASIC is .BAS in both forms
   …
   globe.bas -> GLOBE.BAS (tokenized BASIC, 62 bytes)
   hello.bas -> HELLO.BAS (tokenized BASIC, 51 bytes)
   ```

2. On the PC-1600, type `LOAD "S3:GLOBE.BAS"`.

If you always use the same folder, store it once, and `host:` alone stands for it:

```sh
sde config set host.ce1600f ~/pc1600/s3
sde convert globe.bas hello.bas host:
```

`host.ce1600f` is the host drive of the PC-1600, and `host.ce140f` that of the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475, so each
machine's files land in its own emulator's folder. Think of it as the large floppy disk your computer holds for
that drive.

Names must be 8.3. A file such as `toolongname.bas` is refused; rename it first, or give a single file its name on
the drive: `host:~/pc1600/s3:LONGNAME.BAS`. To take the files back as listings:
`sde convert 'host:~/pc1600/s3:*.BAS' listings/`. To compare an ASCII load with a tokenized one, store the listing a
second time under another name with `-f ascii`.

A data file the PC-1600 wrote, such as `SCORES.DAT`, comes off a host drive as plain text with your computer's line
ends, and goes back with CR LF and a final `1A`.

### 14 Manage files on the PC-1600's drives

`sde` stores, fetches, lists and deletes files on the RAM disks `S1:` and `S2:` and the floppy drives `X:` and `Y:` of
a PC-1600, over the serial port. It does so through the *sde manager*, a small program that Sharp-Data-Exchange sends
to the PC-1600 when it isn't running there. The port must be connected
([Connect a PC-1600](#5-connect-a-pc-1600)), and the drive formatted: `INIT "S2:","F"` makes a RAM disk of the module in
slot 2 and erases what is on it.

The manager reserves its own memory and gives it back when it ends. Your BASIC program and its variables stay, unless
they reach into `&D000` to `&D7FF`, where the manager loads. Save a program longer than about 3800 bytes first.

1. Name the files, then the drive as the last argument:

   ```sh
   sde put hello.bas notes.txt S2:
   ```

2. Type the lines `sde` shows on the PC-1600. The last one is `BLOAD "COM1:"`. Then press Enter in the terminal.
   The manager starts by itself and shows `SDE MANAGER` on the PC-1600's display, and the files follow.
3. Look at the drive with the next command. The manager is still running, so there is nothing to type on the PC-1600:

   ```sh
   sde dir S2:
   ```

4. When you are done, press **BREAK** on the PC-1600 to return to BASIC. `LOAD "S2:HELLO.BAS"` loads the program.

To fetch files, name them after the drive, and give a folder to write to. This saves a whole module:

```sh
sde get --raw 'S2:*.*' backup/
```

`--raw` keeps every file exactly as it is stored; `sde put --raw backup/* S2:` brings them all back. Without `--raw`,
programs come off as listings and text with your computer's line ends.

To replace a file, add `--force` to `put`. To delete one, use `sde del S2:OLD.BAS`.

### 15 Load a program through the cassette interface

A PC-1500 with a CE-150, or a PC-1600 with a CE-1600P, loads programs from tape. Sharp-Data-Exchange plays the tape
through your audio output, so these machines need no serial cable.

1. Connect your headphone output to the cassette interface's tape input: the plug that normally goes into the
   recorder's `EAR` socket. Start with the volume high.
2. Play the program as a tape:

   ```sh
   sde put lander.bas -f wav
   ```

3. Type `CLOAD` on the pocket computer (`CLOAD M` for machine code), then press Enter in the terminal.

If loading fails, lower the volume a little and try again. A PC-1600 listing (one with a PC-1600 keyword, or with
`-d pc1600`) becomes a CE-1600P tape. To make tape the PC-1600's normal link:
`sde config set pc1600.link audio`. A PC-1403 or PC-1360 program plays as a tape without `-f wav`, because tape is
the only link of these machines.

To keep the tape as a file instead, use `sde convert lander.bas -f wav`. The tape options (`--leader`, `--name`,
`--sample-rate`) are in [Options](#26-options).

### 16 Digitize an old cassette

1. Record the tape with any audio program, mono or stereo, at 44.1 or 48 kHz, and save it as a WAV file.
2. See which files survived:

   ```sh
   sde info tape.wav
   ```

   ```text
   PC-1403 (CE-126P) cassette WAV, 2 files
     kind:      wav-pc1403
     file size: 171940 bytes
     audio:     24000 Hz, 16-bit PCM, mono, 3.6 s
     level:     -6.6 dBFS
     file 1:    BASIC program "P1", 6 bytes, at 1.0 s
     file 2:    machine code "M1", 2 bytes, at 2.7 s
   ```

3. Take every file off the tape:

   ```sh
   sde convert tape.wav
   ```

   ```text
   "P1" (BASIC program, 6 bytes) -> P1.bas (tokenized BASIC (PC-1403), 11 bytes)
   "M1" (machine code, 2 bytes, at &8100) -> M1.ce140f.bin (machine language (PC-1403), 18 bytes)
   ```

4. For a clean copy to play back later, re-encode the tape: `sde convert tape.wav clean.wav -f wav`.
   Without an output name it is `tape-clean.wav`.

To take one file of several, name it after the WAV: `sde convert tape.wav:P1`. A damaged file shows up as a
`warning:` line with its position on the tape; Sharp-Data-Exchange never writes a half-read file.

### 17 Set Sharp-Data-Exchange up for your computers

1. Plug in every cable you use and turn on the CE-158X: the setup lists only what is connected now.
2. Run the setup:

   ```sh
   sde config
   ```

   It asks which pocket computers you use, most used first, and then only about those: how each one is connected,
   its serial port, for the PC-1600 whether the cable has RTS/CTS, the emulator's folder, the audio output and input,
   the format of listings and whether to explain every decision. Each question shows the current value in brackets,
   and Enter keeps it.
3. Check the summary at the end and answer `Y`. Nothing is written before that.

These are typical results, as they appear in `~/.sderc`:

- **One PC-1500 and a CE-158X.** No settings are needed.
- **Mostly a PC-1600, sometimes the emulator.** With the cable plugged in, programs go to the hardware; with the
  cable unplugged and Calc-U-1600 running, to the emulator.

  ```text
  device       = pc1600, pc1500, pc1403
  pc1600.link  = serial, emulator
  ```

- **A PC-1500 and a PC-1600, one cable each.** Plug in the cable of the machine you use. `sde get` and
  `sde put hello.bas` go to that machine, even when the program doesn't show which one it is for.

  ```text
  pc1500.port = cu.usbserial-D30IUOSH
  pc1600.port = cu.usbserial-FTD4RJIR
  ```

- **A PC-1403 on a docking station's audio, no prompts.** `sde put charset.bas` plays the tape at once.

  ```text
  audio.output = CalDigit
  pc1403.hints = false
  ```

To change one setting without the setup, use `sde config set` or `sde config pick`
([`sde config`](#25-sde-config)).

### 18 See what Sharp-Data-Exchange decides

- **Before a transfer:** add `--dry-run`. `put` decides everything, prints the decision line and the hints, and
  sends, plays or writes nothing. If the machine can't be reached now, a warning says what is missing.
- **Before a conversion:** `sde convert --dry-run` names every file it would write and says which it would replace.
- **About a file:** `sde info <file>` says what the file holds and, for a listing, which machines it fits and why.
- **About the settings:** `sde config list` shows every setting, its value and where the value comes from.
- **About each decision:** add `-v`. Sharp-Data-Exchange explains on stderr which clue ruled out which machine and
  which setting decided.

```sh
sde convert -v prog.bin p2.bin --start-address 38C5
```

```text
prog.bin: binary data, no header → PC-1500 (setting device)
  PC-1500, PC-1600, PC-1403, … fit; the setting device (pc1500, pc1600, …) picks PC-1500
Read 7 bytes from prog.bin
Detected content: unrecognized content
No header; treating the input as machine code (--start-address)
Adding CE-158 MACHINE header (27 bytes): name=PROG load=0x38C5 run=0xFFFF (no auto-start), payload …
Wrote 34 bytes to p2.bin
Converted prog.bin -> p2.bin (CE-158 header added, load=0x38C5)
```

---

## Part III: Reference

### 19 The command line

```text
sde [--set KEY=VALUE]... <command> [options] [arguments]
sde help
sde <command> help
sde config <action> help
sde --version
```

| Command | What it does |
|---|---|
| [`sde put`](#20-sde-put) | send one file to the pocket computer, or several onto a drive of the PC-1600 |
| [`sde get`](#21-sde-get) | receive one file from the pocket computer, or fetch files off a drive of the PC-1600 |
| [`sde convert`](#22-sde-convert) | convert files on your computer, also onto and off floppy images and host drives |
| [`sde info`](#23-sde-info) | say what a file holds |
| [`sde dir`, `sde del`](#24-sde-dir-and-sde-del) | list or delete the files on a floppy image, a host drive or a drive of the PC-1600 |
| [`sde printer`](#191-sde-printer) | show what a Sharp prints, through the Sharp Pocket Interface |
| [`sde drive`](#192-sde-drive) | give a Sharp a host drive or a floppy image as its disk drive, through the Sharp Pocket Interface |
| [`sde config`](#25-sde-config) | show and change the settings; alone, the setup |

**Help is a word, not an option.** `sde help` lists the commands, `sde put help` explains `put`, and
`sde config pick help` explains one action of `config`. `sde help config pick` works too. There is no `-h` and no
`--help`; typing one prints `error: there is no --help: help is a word. Try 'sde help'.` A file named `help` is
still a file when it isn't the only word: `sde put ./help` sends it.

**Version.** `sde --version` (or `-V`) prints `sde <version>`.

**Output.** The decision line, hints, warnings, errors and the `-v` narration go to stderr. The result line of a
command (`Converted …`, `Sent …`, `Saving to …`) and the output of `info`, `dir` and `config` go to stdout. Warnings
start with `WARNING:`, errors with `error:`.

**Exit status.** 0 when the command succeeded. 1 when it stopped with an `error:` line; then nothing was written,
sent or changed, except the part of a transfer that was already sent and the files already written before the
error to a folder or a host drive. 2 for a command line that doesn't parse (an unknown option, a missing argument).

**`--set KEY=VALUE`** works with every command. It uses a setting for this command only, as if it were in
`~/.sderc`, and may be given more than once: `sde put prog.bas --set eol=crlf --set pc1600.link=emulator`. A bad
key or value is an error. See [Settings](#27-settings).

#### 19.1 `sde printer`

```text
sde printer [-p <name>]
```

Shows what the pocket computer prints with `LPRINT`, `LLIST` and `LFILES`, line by line, until you press **Ctrl-C**. It needs
the [Sharp Pocket Interface](https://github.com/tinue/Sharp-Data-Exchange-Hardware), a device between the 11-pin port
of a PC-1403, PC-1401 or PC-1402 and a USB port, which is a CE-126P to the pocket computer. That device is a prototype.
From firmware 0.4.0 on, it also takes what a PC-1245 to PC-1262 prints; of these, only the PC-1261 has been tried.

The printed lines go to stdout, everything else to stderr, so `sde printer > listing.txt` writes them to a file. The
characters are the CE-126P's as Unicode; one that has no Unicode character is shown as `�`. Spaces at the end of a line
are left out.

The interface keeps the last 32 KB printed while `sde printer` isn't running, and they come first. If it had to drop
older ones, a warning says how many characters.

`-p` is needed only with several interfaces plugged in; a part of the port's name is enough. One program at a time can
use the interface. What is printed during a `put` or `get` stays in it for the next `sde printer`.

#### 19.2 `sde drive`

```text
sde drive [-p <name>] [-v] [<location> [<location>]]
```

Gives a PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 the disk drive `X:`, through the Sharp Pocket Interface, until you press **Ctrl-C**. With a
second location there is a drive `Y:` too.

| Location | The disk |
|---|---|
| `host:<folder>:` | a host drive, such as the one Calc-U-1403 uses |
| `host:` (the default) | the host drive of the setting `host.ce140f`, else the current folder |
| `<image>.floppy.yaml:<side>:` | one side of a floppy image |

- It names the disk it serves, as in `Serving /Users/me/sharp/ce140f on X:`.
- Every byte passes as it is stored; nothing is converted. `sde convert` brings files onto such a disk and off it
  ([Floppy images and host drives](#223-floppy-images-and-host-drives)).
- A file that the pocket computer writes appears once it is complete: at the end of `SAVE`, or at `CLOSE`. Until then an
  old file of that name stays.
- **Ctrl-C** closes the data files that are still open. If the interface is unplugged, data files keep what was written
  until then, and an unfinished `SAVE` is dropped.
- With one drive, a `COPY` from `X:` to `Y:` asks for the other disk. Type its location into the terminal where
  `sde drive` runs, press Enter, then press **ENTER** on the pocket computer.
- What the pocket computer prints meanwhile goes to stdout, as with `sde printer`. Everything else goes to stderr.
- On a host drive, only files with an 8.3 name are visible, `DSKF` shows 16777215 free bytes, and `SET` with `"P"` makes
  a file read-only.
- A file that the pocket computer asks for and that isn't on the disk is reported as `Not found: FILETEST.DAT`. The
  pocket computer shows `ERROR 8`, as for every error of the drive.
- While `sde drive` runs, the interface's LED is lit from an access to the disk until three seconds after the last one,
  like the CE-140F's busy lamp.
- From firmware 0.6.0 on, the interface can have an SD card. The card is drive `X:` only while `sde` serves no disk:
  `sde drive`, `put` and `get` take `X:` over and give it back when they end. See
  [Without `sde`: the SD card](https://github.com/tinue/Sharp-Data-Exchange-Hardware/blob/main/Specification.md#51-without-sde-the-sd-card).
- `INIT` is refused. `-v` names each file that is read, written, renamed or deleted.

### 20 `sde put`

```text
sde put [options] <file>
sde put [options] <file>... <drive>:[<NAME>]
```

`put` sends one file to the pocket computer, over the link Sharp-Data-Exchange decides on: serial, the emulator's
socket or a tape played through the audio output. It converts the file into the form the link carries, then sends
it. With a drive of the PC-1600 as the last argument, it stores files there
([Onto a drive of the PC-1600](#201-onto-a-drive-of-the-pc-1600)). Without one, a pattern that the shell expands to
several files is an error (`put takes one file; 3 were given`); a pattern that matches one file works. To store files
on a floppy image or a host drive, use [`sde convert`](#22-sde-convert).

It prints the decision line ([How Sharp-Data-Exchange decides](#28-how-sharp-data-exchange-decides)), then the hints:
what to set up, connect and type on the pocket computer. Then it waits for Enter
([The pocket computer side](#32-the-pocket-computer-side)). `--no-hints`, or the setting `hints = false`, skips both.

What `put` sends, by what the file holds:

| The file is | `put` sends |
|---|---|
| a BASIC listing | the tokenized program with the machine's header; `-f ascii`: the listing as text |
| tokenized BASIC with a header, a tape image | the program it holds, with the link's header |
| machine code with a header | the program, with the link's header; the result line adds `loaded at &XXXX` |
| machine code without a header | with a header made from `--start-address`; without it, an error, unless `--raw` |
| PC-1500 Reserve Area or Variables, as text or binary | tokenized, with the CE-158 header |
| text | in the Sharp character set, CR LF line ends and a final `1A`; to the PC-1600, or over the Sharp Pocket Interface |
| a cassette WAV (`<tape.wav>[:NAME]`) | the file on the tape, decoded first; with several files, name one |
| an assembly source (`.asm`) | its loadable file ([Assembly sources](#225-assembly-sources)) |

A cassette WAV and a tape image are always decoded into the file they hold, and that file is sent like any other.
A PC-1600 tape from the internet therefore goes to a PC-1600 over serial, with the serial header. Over the audio
link, the PC-1403's and the PC-1360's, or with `-f wav`, the file is encoded again as a fresh tape and played. A
recording is never played as it is: a WAV that doesn't decode is an error that names the damaged place.

**Over the Sharp Pocket Interface**, the file is converted as [`convert`](#223-floppy-images-and-host-drives) stores it on a
floppy side, and lies alone on a temporary disk in drive `X:`. A name that isn't 8.3 is shortened. `put` doesn't wait for Enter: the file is there as soon as the command is shown. It ends when
the pocket computer has read a program to its end, or has closed a data file, and prints
`The pocket computer has loaded SUM.BAS (34 bytes)`.

**Options:** [`-d`](#261---device), [`-p`](#2611---port), [`-f`](#265---format) (`ascii`, `binary`, `wav`),
[`--start-address`](#2617---start-address), [`--run-address`](#2613---run-address), [`-I`](#267--i),
[`--raw`](#2612---raw), [`--dry-run`](#262---dry-run), [`--no-flowcontrol`](#2610---no-flowcontrol),
[`--hints`, `--no-hints`](#266---hints---no-hints), [`--name`](#269---name), [`--leader`](#268---leader),
[`--sample-rate`](#2614---sample-rate), [`-v`, `-q`](#2618---verbose---quiet).

#### 20.1 Onto a drive of the PC-1600

`sde put <file>... S2:` stores the files on a drive of the PC-1600: `S1:`, `S2:`, `X:` or `Y:`. With a single file, a
name may follow the drive: `sde put hello.bas S2:HI.BAS`. The machine is always the PC-1600 and the link serial or the
emulator's socket.

1. `sde` listens for 1.5 s whether the manager is running. If it isn't, `sde` shows the hints, waits for Enter and
   sends it. `--no-hints` sends it at once, so `BLOAD "COM1:"` must already be waiting.
2. It reads which of the names are on the drive and how much space is free. A name that is taken without `--force`, or
   too little space for all the files, is an error, and nothing is written.
3. It sends the files one after the other. Every block is checked, and sent again if it arrived damaged.

The files are stored as [`convert`](#223-floppy-images-and-host-drives) stores them on a floppy side: a listing
tokenized, or as text with `-f ascii`; text with CR LF and a final `1A`; a file with a PC-1600 header as it is; machine
code without a header with `--start-address`; an `.asm` source as text, or assembled with `-f binary`. `--raw` stores
any file as its bytes. Names must be 8.3. An input may also be a file on a floppy side or a host drive:
`sde put 'Progs.floppy.yaml:0:*.BAS' S2:`.

If the transfer stops in the middle of a file (**BREAK**, Ctrl-C, or the cable is unplugged for 10 s), the manager
deletes the incomplete file. The files before it stay. With `--force`, the old file of that name is gone too.

`-f wav`, `--skip-header` and the tape options don't apply.

### 21 `sde get`

```text
sde get [options] [<file or folder>]
sde get [options] <drive>:<NAME|pattern> [<file or folder>]
```

`get` receives one file from the pocket computer, converts it and writes it. To take files off a floppy image, a
host drive or a cassette WAV, use [`sde convert`](#22-sde-convert): `sde get tape.wav` stops with an error that says
so.

**From the pocket computer over serial**, the order is reversed from `put`, because there is no file to look at
yet:

1. **The port:** `--port`; else the port assigned to a machine with a setting (`pc1600.port`); else the only USB
   serial port plugged in. None plugged in, several with none assigned, or several assigned: an error.
2. **The machine:** `-d`; else the machine the port is assigned to; else the first machine of the setting `device`
   that has a serial link. This sets the baud rate and the flow control.
3. **The file:** when the data has arrived, its header says what it is and which machine sent it. If that isn't the
   machine the port was opened for, the file is still written correctly, with a warning that the baud rate may have
   been wrong.

`get` prints `Waiting on <port> (<machine> (<how>), <baud> baud) …` and, unless hints are off, the commands to type
on the pocket computer. With `-d pc1600emul` or `-d pc1500emul` it waits on the emulator's socket instead.

**From the audio input:** with `-d` for a machine whose first link is audio (the PC-1403, or a PC-1600 with the
setting `pc1600.link = audio`), `get` records from the audio input: `--port`, else the setting `audio.input`, else
the system's default input. It decodes the tape while it plays:

- It starts at the tape's lead-in tone. Noise, speech or another machine's tape don't start it. After 15 s of a
  signal without the right lead-in, it stops and says so.
- It needs no level setting. It measures the signal on the lead-in, warns when it clips, is very quiet or is close
  to the noise, and `-v` prints the level.
- It writes the file as soon as the last byte has arrived. A `PRINT#` data file, which has no end mark, is
  complete when the tone has stopped for half a second.
- A checksum that fails, or a signal that stops inside the file, stops it at once with the position. Nothing is
  written.

**From the Sharp Pocket Interface:** with `-d` for a PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 while the interface is plugged in, or without `-d`
when no USB serial port is. `get` puts an empty temporary disk into drive `X:` and waits until the pocket computer has
saved a file there, under any name. The file is then converted as [`convert`](#223-floppy-images-and-host-drives) takes it
off a floppy side, so machine code becomes `.bin` with its CE-140F header. `--skip-header` doesn't apply.

**What `get` writes** from serial and audio:

| Received | Default | `-f binary` | `-f wav` |
|---|---|---|---|
| tokenized BASIC | the listing, `.bas` | as received, with its header, `.bbas` (PC-1403: `.tap`) | a tape |
| machine code | as received, with its header, `.bin` (PC-1403, PC-1360: `.tap`) | the same | a tape |
| Reserve Area (PC-1500) | SDAR text, `.sdar` | `.bsdar` | a tape |
| Variables (PC-1500) | SDAV text, `.sdav` | `.bsdav` | — |
| `PRINT#` data (PC-1403) | the tape image, `.tap` | the same | a tape |

A program saved as text (`CSAVEa`, `SAVE "COM1:",A`) is written as a listing too. `-f ascii` on machine code
is an error.

**Where `get` writes.** The argument is a file name or a folder, with the shell's rules: an existing folder, or a
name ending in `/`, is a folder; anything else is a file name, in a folder that must exist. Without it, the file
goes to the current folder. In a folder, the file is named after the name in the header; without one there,
`unnamed` with a warning. A file name without an extension gets the one from the table. `--skip-header` with
`-f binary` leaves the header out; then Sharp-Data-Exchange can't identify the file later. `--raw` writes the bytes
exactly as received ([`--raw`](#2612---raw)).

**Options:** [`-d`](#261---device), [`-p`](#2611---port), [`-f`](#265---format) (`ascii`, `binary`, `wav`),
[`--skip-header`](#2616---skip-header), [`--eol`](#263---eol), [`--raw`](#2612---raw),
[`--dry-run`](#262---dry-run), [`--no-flowcontrol`](#2610---no-flowcontrol),
[`--hints`, `--no-hints`](#266---hints---no-hints), [`--name`](#269---name), [`--leader`](#268---leader),
[`--sample-rate`](#2614---sample-rate), [`-v`, `-q`](#2618---verbose---quiet).

#### 21.1 Off a drive of the PC-1600

`sde get S2:SCORES.DAT` fetches a file off a drive of the PC-1600 (`S1:`, `S2:`, `X:`, `Y:`) through the sde manager,
which is sent first if it isn't running. A quoted pattern fetches several: `sde get 'S2:*.*' backup/`. The files are
converted as [`convert`](#223-floppy-images-and-host-drives) takes them off a floppy side: a program becomes a listing,
text gets your computer's line ends. `-f binary` keeps programs tokenized, and `--raw` keeps every file as it is
stored. An existing file on your computer is replaced.

### 22 `sde convert`

```text
sde convert [options] <input>                         to the current folder
sde convert [options] <input> <file>                  to a file of your choice
sde convert [options] <input>... <location>           to a folder, a floppy side or a host drive
sde convert [options] < <input> > <output>
```

`convert` works on files alone. It never connects to a pocket computer: it reads files and writes files. It decides
the direction from what each input holds and from where the result goes.

#### 22.1 Inputs and the location

An **input** is one of these:

- a file on your computer: `hello.bas`, `~/tapes/*.wav` (the shell expands the pattern);
- a file on a cassette WAV: `tape.wav:NAME`; the WAV alone stands for every file on it;
- a file on a floppy side: `Progs.floppy.yaml:0:HELLO.BAS`, or every file that matches a quoted pattern,
  `'Progs.floppy.yaml:0:*.BAS'`;
- a file on a host drive: `host:~/pc1600/s3:HELLO.BAS`, or a quoted pattern, `'host:~/pc1600/s3:*.BAS'`.

The result always goes to a **location**, and each result file gets a **name**:

| Location | Written as | Names |
|---|---|---|
| none given | the current folder | from the input |
| a folder: an existing one, or a name ending in `/` | a folder on your computer | from the input |
| `<image>.floppy.yaml:<side>:` | side `0` or `1` of a floppy image | 8.3, upper case |
| `host:<folder>:` | a host drive | 8.3, upper case |
| `host:` | the host drive of the file's machine, from the setting `host.ce1600f` or `host.ce140f` | 8.3, upper case |

- **One input.** The last argument may also name the file: `out/hi.bbas`, `Progs.floppy.yaml:0:HI.BAS`,
  `host:~/s3:HI.BAS`. With the shell's rules, an argument that isn't an existing folder and doesn't end in `/` is a
  file name, and its folder must exist.
- **Several inputs**, or a pattern that matches several files: the last argument must be a location, and
  Sharp-Data-Exchange names every file itself. A file name there is an error, so that a mistyped command can't
  overwrite a file.
- A floppy side and a host drive always end with `:`, on every platform. The path of a host drive runs from
  `host:` to the last `:` before the name, so `host:C:\pc\s3:` works on Windows.

The addresses and patterns are described in [Addresses](#307-addresses).

#### 22.2 What `convert` writes

Between files on your computer, `convert` turns each input into its other form:

| The input is | `convert` writes |
|---|---|
| a BASIC listing | the tokenized program for the machine Sharp-Data-Exchange decides on: `.bbas` with a CE-158 or PC-1600 header, or for every other machine a tape image `.tap` |
| a BASIC listing, with `-f img` | the bare program lines without a header, `.img` |
| any program or a cassette WAV, with `-f tap` | a tape image `.tap` for each file, for the machine Sharp-Data-Exchange decides on |
| tokenized BASIC with a header, a `.tap` with BASIC, a PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 disk file, bare lines (`.img`) | the listing, `.bas` |
| a `.tap` with machine code | the machine code with its header: `.bin` (PC-1500, PC-1600), `.ce140f.bin` (PC-1403, PC-1425, PC-1460, PC-1360, PC-1475, no run address); with `-d` for a machine without a drive (`pc1401`) the bare bytes, `NAME.pure.bin`, or with `-f binary` `.ce140f.bin` |
| machine code with a header | the bare bytes, `NAME.pure.bin`; the load and run addresses are printed |
| bytes without a header, with `--start-address` | machine code with a header: `NAME.ce158.bin`, `NAME.pc1600.bin` or, for the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475, `NAME.ce140f.bin`; for the machines without a drive (PC-1401), and with `-f tap`: `NAME.tap`; `-f binary` writes `NAME.ce140f.bin` for them too |
| text in the Sharp form (CR LF, a final `1A`) | text in your computer's form: its own line ends, no `1A`; the name kept |
| a cassette WAV | every file on the tape, as `get` writes a received file, except PC-1403 and PC-1360 machine code: `.ce140f.bin`, no run address (with `-d` for a machine without a drive, and from a PC-1250 tape: `.tap`) |
| an assembly source (`.asm`) | its loadable file ([Assembly sources](#225-assembly-sources)) |
| anything, with `-f wav` | a cassette WAV of what `put` would send |

Text that is already in your computer's form has no other form on your computer: `convert notes.txt` alone is an
error that says so. When Sharp-Data-Exchange can't tell whether a file is text or bytes without a header, it stops
and asks for `-f ascii` (text) or `-f binary` (bytes).

Reserve Area and Variables files are refused, and so is a `.tap` with `PRINT#` data, except with `-f wav`. A
machine-code header that records a shorter length than the file has drops the bytes after it. The input is the file
you name: `sde convert hello` reads `hello`, not `hello.bas`.

Each result file is named after its input, with the extension from [Files](#29-files). An existing file of that name
is replaced. A file name you give is taken as given, with two exceptions: `.bas` and `.bbas` are refused when the
conversion writes something else (`hello.bas hello.bas`:
`output hello.bas has extension .bas but this conversion produces .bbas`), and a name without an extension gets
one, except for an `.asm` source. An `.asm` with several outputs takes no file name. A WAV re-encoded with `-f wav`
is written to `NAME-clean.wav`.

`convert` never overwrites its input. One case is handled for you: tokenized BASIC named `PROG.bas`, as a PC-1600
disk names it, whose listing would be `PROG.bas` too. The input is renamed to `PROG.bbas` first, the listing is
written to `PROG.bas`, and the result line says so. If `PROG.bbas` exists, that is an error; give a file name.

A machine-code output drops a `.pure`, `.ce158`, `.pc1600` or `.ce140f` tag already in the input's name, so
`prog.ce158.bin` becomes `prog.pure.bin`. The CE-158 header's name field is the base name in upper case.

#### 22.3 Floppy images and host drives

A floppy side and a host drive hold files as the pocket computer saves them. `convert` brings each file into that
form on the way in, and back into your computer's form on the way out. Before it stores anything, it prints the
decision line for each file, because the machine decides how the file is stored.

**Onto a floppy side or a host drive**, each file is stored as its machine's ROM saves it, for the machine found from
the file (the PC-1600, the PC-1403, the PC-1425, the PC-1460, the PC-1360 or the PC-1475; the others have
no disk drive):

| The input is | Stored as |
|---|---|
| a BASIC listing | `NAME.BAS`, tokenized, as `SAVE` writes it; `-f ascii`: the listing, as `SAVE …,A` writes it |
| text (`.ASM`, `.DAT`, …) | in the Sharp character set, CR LF line ends and a final `1A`; the name kept |
| a file with a PC-1600 header | unchanged |
| machine code without a header | with a header from `--start-address` and `--run-address`, as `SAVE M` (PC-1403, PC-1425, PC-1460, PC-1360, PC-1475) or `BSAVE` (PC-1600) writes it |
| machine code with a CE-140F header (`.ce140f.bin`) | unchanged, for the machine its header names; the PC-1403, PC-1425 and PC-1460 have the same header, and so do the PC-1360 and PC-1475 |
| a tape image, a file on a cassette WAV | the matching disk file (PC-1600, PC-1403, PC-1425, PC-1460, PC-1360, PC-1475) |
| a PC-1500 file, Reserve Area, Variables | an error; `--raw` stores the bytes anyway |
| an `.asm` source | text; `-f binary`: the assembled program, `NAME.BIN`, as `SAVE M` or `BSAVE` writes it |

The name on the disk comes from the input: upper case, `BAS` for BASIC, else the input's extension. A name that
doesn't fit 8.3, such as `toolongname.bas`, is refused. An existing file is replaced only with `--force`, which also
replaces a write-protected one. On a host drive, a new file is created upper case, and an existing file is matched
without regard to case and keeps its spelling. A floppy image is rewritten as a whole, and only if every file of the
command succeeded: when one of three files fails, none is stored. PC-1403 and PC-1360 files carry no time stamp,
because the CE-140F has no clock.

**Off a floppy side or a host drive**, to a folder or a file of your computer, each file is written as `get` writes a
received file ([`sde get`](#21-sde-get)): a program as a listing, `-f binary` as stored; machine code with its header
(`.bin` if the name on the disk has no extension); text with your computer's line ends and without the `1A`.
`-d pc1403` reads text in the PC-1403's characters (√, π, ♠ …), `-d pc1360` in the PC-1360's. `--raw` writes the
file exactly as stored.

**From one floppy side or host drive to another**, a file is copied as stored.

#### 22.4 Standard input

With no input file and data on stdin, `convert` reads stdin and writes the result to stdout, in either direction:
a listing becomes the tokenized program, a tokenized program the listing. `-f`, `--start-address` and the other
file options don't apply.

```sh
sde convert < hello.bas > hello.bbas
```

#### 22.5 Assembly sources

A file named `.asm` is a Calc-U-Asm source. `convert` and `put` assemble it with the built-in assembler, which
writes the program's bytes, and make the loadable file of its `.machine` from them:

| `.machine` | Loadable file |
|---|---|
| `pc1403`, `pc1403h`, `pc1460` | `X.ce140f.bin`, the PC-1403's CE-140F header and code, `.entry` as the run address |
| `pc1401`, `pc1402`, `pc1421`, `pc1261`, `pc1260`, `pc1262` | `X.tap`, a `CSAVE M` tape image, no run address; `X.ce140f.bin` with `-f binary`, or if the source also names a machine with a drive |
| `pc1360`, `pc1360k`, `pc1365`, `pc1365k` | `X.ce140f.bin`, the PC-1360's CE-140F header and code, `.entry` as the run address |
| `pc1500`, `pc1500a`; `pc1600` with `.cpu lh5801` or `lh5803` | `X.ce158.bin`, CE-158 header and code |
| `pc1600` with `.cpu z80` or `z80u` | `X.pc1600.bin`, PC-1600 header and code |

- A source may name several machines (`.machine pc1500, pc1500a`). They must all load the same file.
- `convert` writes the file to the location, the current folder by default, one per output for a source with
  several outputs (one per bank), or to the file you name when there is one output. `put` sends the file without
  writing it, and refuses a source with several outputs: write them with `convert` and put each one. To the PC-1403
  and the PC-1360, `put` plays a `CSAVE M` tape, which has no run address, and prints the `CALL` from `.entry`.
- The addresses come from `.org` and `.entry`. `--start-address` and `--run-address`, each on its own, replace them in
  the header, for code that is relocatable or runs in another bank. The code is not assembled for the new address. A
  source with several outputs takes neither, and a tape of the PC-1403 or the PC-1360 no run address.
- `convert -f wav` and `-f tap` write a tape of the program. `-d` is an error for `convert`, because the source names
  its machine. `put` takes `-d`, which must match the `.machine`, and `-f wav`, which plays the file as a tape.
- `-I <dir>` adds an include folder, searched after the including file's folder; `--name` sets the name in the
  header (default: the source's name in upper case, cut to the format's length).
- An include that names the machine's ROM routines (`.include "PC1500.inc"`, `PC1403.inc`, …) assembles without
  `-I`: the assembler holds those files. A file of the same name beside the source wins.
- After a `put`, the source's `.usage` lines say how to start the program, with values filled in: `{expr}` in hex,
  `{expr:d}` in decimal. Without `.usage`, a PC-1403 or PC-1360 program gets `To start it, type CALL &XXXX` from
  `.entry`.
- Diagnostics are printed as the assembler prints them. On an error nothing is written or sent, and the exit status
  is 1. A source without `.machine` is an error, because it has no loadable file: assemble it with `cuasm` and add
  a header with `sde convert --start-address`.
- On a floppy image or a host drive, an `.asm` file is stored as text. `-f binary` assembles it and stores the program;
  `-d` then picks one of several machines in the source. The PC-1600 takes only `.cpu z80` code from a disk.
  `put --raw` sends the source as text.

The language is described in the [Calc-U-Asm manual](https://github.com/tinue/Calc-U-Asm/blob/main/docs/manual.md).

#### 22.6 The PC-1403 tokenizer

`-d pc1403` tokenizes as the PC-1403's ROM does when you type a line, checked byte for byte against the ROM in an
emulator:

- Abbreviations follow the ROM's table order: `D.` is `DIM`, `DE.` is `DEGREE`, `AS.` is `ASN`.
- There is no longest match: `TOTAL` is `TO` and `TAL`.
- Spaces outside strings and `REM` are dropped: `P R I N T` is `PRINT`. Lower case is stored as upper case.
- `DATA` is tokenized. `√` and `π` become the characters `FC` and `FB`.
- One `:` after the line number is dropped. Lines are sorted, and a line number alone deletes its line.
- A character the PC-1403 doesn't have is an error.

#### 22.7 The PC-1360 tokenizer

`-d pc1360` tokenizes as the PC-1360's ROM does when you type a line, checked byte for byte against the ROM in
Calc-U-1403. Every keyword is two bytes, `FE` and a code: `PRINT` is `FE 60`.

- Abbreviations follow the ROM's table order, and there is no longest match, as on the PC-1403.
- Spaces outside strings are dropped, those inside a keyword too: `P R I N T` is `PRINT`, `OPEN $` is `OPEN$`.
  Every space after `REM` is dropped as well.
- Lower case is never a keyword and stays lower case: `print` is five letters.
- A line number after `GOTO`, `GOSUB`, `THEN`, `RESTORE`, `ARUN` and `AUTOGOTO` is stored as a number (`1F`, then
  two bytes), and after `GOTO` and `GOSUB` also each one after a `,` (`ON A GOTO 10,20`). It must be 1 to 65279 and
  end the statement or stand before a `,`; `GOTO 10+1` and `GOTO 0` stay digits. A listing shows the number in
  decimal again.
- A line holds at most 78 bytes after tokenizing; a longer one is an error, as on the ROM (`ERROR 3`).
- The kanji words (`KLEN`, `KMID$`, `KLEFT$`, `KRIGHT$`, `JIS$`, `AKCNV$`, `KACNV$`, `WIDTH`) become keywords only
  with `-d pc1360k` or `-d pc1365k`. With `-d pc1360`, `KLEN` is the letter `K` and `LEN`. A listing always names them.
- `√` and `π` become the characters `FC` and `FB`. One `:` after the line number is dropped; lines are sorted, and a
  line number alone deletes its line. A character the PC-1360 doesn't have is an error.

#### 22.8 The PC-1401 and PC-1421 tokenizers

`-d pc1401` (and `-d pc1402`) and `-d pc1421` tokenize as these machines' ROMs do when you type a line, checked byte
for byte against the ROMs in Calc-U-1403. The rules are the PC-1403's; the keywords and characters differ.

- **PC-1401, PC-1402:** the PC-1403's one-byte keywords without `MDF`, `MERGE`, `OPEN`, `CLOSE`, `SAVE`, `LOAD`,
  `CHAIN` and the PC-1403's second table. Characters are ASCII up to `_`, `¥` for `\`, `√` and `π`; lower case is
  stored as upper case, and lower case in a string is an error.
- **PC-1421:** 118 keywords of one byte, the financial ones included (`PV`, `FV`, `PMT`, `NPV`, `IRR`, `AMRT`, …).
  As on the ROM, a dot after `SIN` or `INT` is an abbreviation: `SIN .5` is `SINTE 5`, so write `SIN 0.5`. `AMU`
  is `A` and `MU`.
- **`n` and `i`** are the PC-1421's number of periods and interest rate, the keys n and i. In a listing they are
  a lower-case `n` or `i` with no letter right before or after it: `PRINT n*i`. `N` and `I` are the ordinary
  variables, and lower case inside a word is a keyword or letters as usual (`ni(1)` is `NI(1)`). A listing writes
  them with a space between them and a letter, as the PC-1421 lists them.
- **`DAYSI` and `DAYSII`** end in the Roman numerals Ⅰ and Ⅱ on the PC-1421, which its printer shows. A listing
  writes them with the letter I; `DAYSⅠ` and `DAYSⅡ` are read too. On the machine the words come from their keys:
  typed letter by letter, `DAYSI` stays five letters.

#### 22.9 The PC-1460 and PC-1261 tokenizers

`-d pc1460` and `-d pc1261` (and `-d pc1260`, `-d pc1262`) tokenize as these machines' ROMs do when you type a line,
checked byte for byte against the ROMs in the Calc-U emulator. The rules are the PC-1403's, with two exceptions below;
the keywords and characters differ.

- **PC-1460:** the PC-1403's 114 keywords and 17 more, among them `OPEN$`, `CONSOLE`, `TEXT`, `GRAPH`, `CIRCLE` and
  `CONVERT`. The characters are the PC-1403's. `TEN` has no abbreviation: `TE.` is `TEXT`.
- **PC-1261:** 80 keywords of one byte, among them `MEM#`, `EQU#`, `CLS` and `CURSOR`. Characters are ASCII up to `_`,
  small letters, `¥` for `\`, `√` and `π`.
- **`OPEN$` and `MEM#`** are the shorter word and the character after it: `OPEN$` and `OP.$` are one token on the
  PC-1460, `MEM#` and `M.#` one on the PC-1261. Spaces before the `$` or `#` are skipped only after the whole word:
  `OPEN $` is `OPEN$`, but `OP. $` is `OPEN` and a `$`.
- **Small letters** stay as they are in strings and after `REM`. Outside them they become capitals. The PC-1261 itself
  keeps them as typed and then stops with `ERROR 9` when it runs the line.

#### 22.10 The PC-1450, PC-1350, PC-2500 and PC-1425 tokenizers

`-d pc1450`, `-d pc1350`, `-d pc2500` and `-d pc1425` tokenize as these machines' ROMs do, checked byte for byte by
running the ROMs' own tokenizers. The rules and characters are the PC-1403's; the keywords differ. `OPEN$` is one
token on all four, as on the PC-1460.

- **PC-1450:** 100 keywords, each with the PC-1460's code.
- **PC-1350:** 92 keywords, among them `GCURSOR`, `GPRINT`, `LINE`, `POINT`, `PSET` and `PRESET`. Only capitals make a
  keyword: `print` stays five small letters.
- **PC-2500:** the PC-1350's 92 keywords and `TEST`.
- **PC-1425:** 128 keywords. Some have two bytes, `EF` and a code, among them `NCR`, `NPR`, `PND`, `BDS` and
  `ERASE`.

#### 22.11 The PC-1475 tokenizer

`-d pc1475` follows the PC-1360's rules ([22.7](#227-the-pc-1360-tokenizer)) with 152 keywords of its own, among them
`HEX$`, `XOR`, `DEFDBL`, `DEFSNG`, `AUTO`, `FIELD`, `GET` and `PUT`. Checked by running the ROM's own tokenizer, it
differs from the PC-1360 in these points:

- Small letters count as capitals outside strings: `print` is `PRINT`.
- A line holds at most 80 bytes, the digits of its line number and the end mark included.
- **`W OR`** is stored as written. When you type `W OR 1` on the PC-1475 itself, its ROM stores `XOR 1`.
  Sharp-Data-Exchange warns about such a line, because it changes when you type or edit it there. `(W) OR 1` is safe.

#### 22.12 The PC-1250, PC-1245 and PC-1253 tokenizers

`-d pc1250` (also `pc1250a`, `pc1251`, `pc1255`), `-d pc1245` and `-d pc1253` (also `pc1252`) write the older format of
these machines, checked byte for byte by running the ROM tokenizers of the PC-1250 and the PC-1245. The PC-1252 and
PC-1253 only run programs and have no tokenizer; they get the PC-1250's rules.

- **Keywords** have one byte: 85 on the PC-1250, 84 on the PC-1245 (no `SETCOM`) and on the PC-1253 (no `ERROR`).
- **Line numbers** go from 1 to 999; a higher one is an error, as on the machine (`ERROR 4`).
- **Characters** have codes of their own, not ASCII. There are capitals only: a small letter becomes a capital outside
  strings, and is an error in a string or after `REM`. `\` is read as `¥`.
- **`>=`, `<=` and `<>`** are one byte each when no space stands between the two signs. `> =` stays two characters.
- **`1E5`** typed with the letter E is stored with the letter, as the machine stores it, and Sharp-Data-Exchange warns.
  The exponent sign of the EXP key is `ᴇ` in a listing: `1ᴇ5`.
- One `:` after the line number stays, unlike on the PC-1403.

#### 22.13 Abbreviations on the PC-1500 and the PC-1600

`-d pc1500` and `-d pc1600` expand the dotted abbreviations the machine accepts: `P.` is `PRINT`, `GOS.` is `GOSUB`.
Each machine has its own list, so the same abbreviation can mean two things:

| Abbreviation | PC-1500 | PC-1600 |
|---|---|---|
| `S.` | `STOP` | `SAVE` |
| `TI.` | `TIME` | `TIME$` |
| `PO.` | `POKE#` | `POKE` |

- On the PC-1600, `STOP` is `ST.`, and `PEEK`, `XPEEK`, `XPOKE` and `TIME` have no abbreviation. `PE.` is `PEEK#`, `XP.` is
  `XPEEK#` and `XPO.` is `XPOKE#`.
- Only capitals are expanded. Text in quotes, after `REM` and after `'` stays as it is.
- A dot after a whole keyword is a decimal point: `STEP.1` is `STEP .1`.
- A listing always shows the whole keyword. The full lists are in
  [Keyword-Tokens.md](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/Keyword-Tokens.md).

**Options:** [`-d`](#261---device), [`-f`](#265---format) (`ascii`, `binary`, `wav`, `img`, `tap`),
[`--eol`](#263---eol), [`--start-address`](#2617---start-address), [`--run-address`](#2613---run-address),
[`-I`](#267--i), [`--force`](#264---force), [`--raw`](#2612---raw), [`--name`](#269---name),
[`--leader`](#268---leader), [`--sample-rate`](#2614---sample-rate), [`--dry-run`](#262---dry-run),
[`-v`, `-q`](#2618---verbose---quiet).

### 23 `sde info`

```text
sde info [-v] <file>
```

`info` reads a file and prints what it holds: a verdict on the first line, then the details. It changes nothing.

| Verdict | Details |
|---|---|
| `PC-1500 tokenized BASIC program, CE-158 header`, `PC-1600 tokenized BASIC program, PC-1600 header` | header, name (CE-158), payload size, number of lines, line numbers |
| `LH5801 machine code, CE-158 header`, `Z80 (SC7852) machine code, PC-1600 header` | header, name (CE-158), load, end and run address (PC-1600 with the bank), payload size |
| `PC-1403 tokenized BASIC program, PC-1403 tape image`, `SC61860 machine code, PC-1403 tape image (CSAVE M)`, `PC-1403 variables saved by PRINT#, PC-1403 tape image` | name, tape ID, password, payload size; lines (BASIC); load and end address and the four header bytes whose meaning isn't settled (machine code); the blocks (`PRINT#`) |
| `PC-1360 tokenized BASIC program, PC-1360 tape image` | as for the PC-1403; a PC-1360 `CSAVE M` or `PRINT#` tape is the PC-1403's and is named so. A PC-1475 program is named a PC-1360's too: the line `for:` says which of the two it fits |
| `PC-1250 tokenized BASIC program, PC-1250 tape image`, and the same for machine code and `PRINT#` data | as for the PC-1403, and the machines it is for |
| `PC-1403 tokenized BASIC program, disk file (SAVE)`, `SC61860 machine code, PC-1403 disk file (SAVE M)`, and the same with PC-1360 | payload size, lines; load, end and entry address |
| `ASCII BASIC listing` | lines, line numbers, line endings, `1A` end mark, the machines it tokenizes for, the machine Sharp-Data-Exchange decides on and how |
| `Reserve Area, CE-158 header`, `Reserve Area, SDAR text` | name, number of assigned keys |
| `Variables, CE-158 header`, `Variables, SDAV text` | name, number of variables |
| `Plain text` | lines, line endings, `1A` end mark |
| `probably LH5801 machine code, no header (heuristic)`, `probably Z80 (SC7852) machine code, no header (heuristic)`, `binary data, no header; CPU not recognized` | size |
| `PC-1500 (CE-150) cassette WAV: …`, `PC-1600 (CE-1600P, MODE 0) cassette WAV: …`, `PC-1403 (CE-126P) cassette WAV: …`, `PC-1360 (CE-126P) cassette WAV: …` (a PC-1360 BASIC file first) | sample rate, bits, channels, length, level; for one file, the tape speed, the save date (PC-1600) and the details of its content; for several, one line per file |
| `PC-1500 (CE-150) tape image: …`, `PC-1600 (CE-1600P, MODE 0) tape image: …` | size; for one file, the save date (PC-1600) and the details of its content; for several, one line per file |
| `WAV file, no PC-1500 / PC-1600 tape signal found` (no PC-1403 signal either), `… cassette WAV, no file decoded safely` | the audio facts |
| `WAV file, not readable` | the reason, as a `warning:` |

The `kind:` line is the one-word kind the C library returns (`ml-lh5801`, `basic-pc1600`, `raw`, `wav-pc1403`, …).

Problems are `warning:` lines: a payload shorter than the header says, bytes after it, `00` bytes before the header,
a header cut short, a BASIC payload that doesn't de-tokenize, a checksum that doesn't match, a damaged file on a
tape with its position.

**Which CPU.** A header doesn't record the CPU. A CE-158 header is reported as LH5801 code and a PC-1600 header as
Z80 code, because the PC-1600's `BSAVE` runs on its Z80. If the bytes clearly look like the other CPU, a
`code looks like:` line says so. For a file without a header the CPU is a guess, and is labelled as one: the bytes
are decoded as both instruction sets and compared with what random bytes give. A file under 16 bytes, or code too
short or too mixed with data, is reported as not recognized. `-v` prints the numbers behind the guess.

### 24 `sde dir` and `sde del`

```text
sde dir <image>.floppy.yaml[:<side>:[<pattern>]]
sde dir host:<folder>:[<pattern>]
sde dir [-p <port>] <drive>:[<pattern>]
sde del [--force] [--dry-run] [-v] <image>.floppy.yaml:<side>:<NAME|pattern>...
sde del [--force] [--dry-run] [-v] host:<folder>:<NAME|pattern>...
sde del [--force] [--dry-run] [-v] [-p <port>] <drive>:<NAME|pattern>...
```

`dir` lists the files of a floppy image or a host drive: both sides of an image, one side, a host drive, or the
files that match a pattern. Each line shows the name, the size, the date and time, the attributes (`P`
write-protected, `H` hidden, `I` unknown) and the kind of file, found from its content, because the directory doesn't
record it. The list of a floppy side ends with its free space. On a host drive, the date is the file's modification time, and
only 8.3 names are listed.

```text
Disk "Formatted" (Progs.floppy.yaml), side 0
  HELLO.BAS        51  12-11 06:23:32  ---  BASIC
  NOTES.TXT        25  12-11 06:23:32  ---  text
  HELLOA.BAS       50  12-11 06:23:32  ---  BASIC (ASCII)
  MON.BIN          23  12-11 06:23:32  ---  machine, load 00C0C5
  4 files, 60416 bytes free
```

`del` deletes the named files, a write-protected one only with `--force`. `--dry-run` lists what it would delete and
changes nothing. `host:` alone is the default host drive ([The default host drive](#308-the-default-host-drive)).
`S1:`, `S2:`, `X:` and `Y:` are the drives of a PC-1600, reached through the sde manager
([Manage files on the PC-1600's drives](#14-manage-files-on-the-pc-1600s-drives)). `dir` doesn't show the kind of these
files, because it would have to fetch each one. Both commands take [`-d`](#261---device), [`-p`](#2611---port),
[`--no-flowcontrol`](#2610---no-flowcontrol) and [`--hints`, `--no-hints`](#266---hints---no-hints) for them. All
addresses of one `del` must be on drives of the PC-1600, or none.

Addresses and patterns are described in [Addresses](#307-addresses).

### 25 `sde config`

| Command | What it does |
|---|---|
| `sde config` | the setup: the settings most setups need, one question at a time |
| `sde config list` | every setting, its value and where the value comes from |
| `sde config get <key>` | one value and where it comes from |
| `sde config set <key> <value>` | store a value; a list may be given as several words |
| `sde config unset <key>` | remove a value, so the built-in default applies again |
| `sde config pick <key>` | choose a value from a numbered list |

```sh
sde config set device pc1600 pc1403
sde config get device
```

```text
device = pc1600, pc1403
pc1600, pc1403    (~/.sderc (device))
```

`set` refuses an unknown key (``unknown setting "foo" (`sde config list` shows them all)``) and a value the key
doesn't take (`eol: "unix" is not one of auto, lf, crlf, cr`).

`pick` lists the choices: the words a setting takes, the serial ports plugged in, or the audio devices connected
now. It stores the name, not the number, because numbers change as devices come and go. Enter keeps the current
value.

```text
  1  EV2785
  2  Studio Display-Lautsprecher   (system default)
  3  CalDigit Thunderbolt 3 Audio
Choose one (1–3):
```

**The setup**, `sde config` alone, needs a terminal. It asks which pocket computers you use, most used first, and
then only about those:

- how each one is connected (serial, emulator, audio), preferred link first;
- the serial port of each serial machine, from the ports plugged in, or `automatic`;
- for the PC-1600, whether the cable has working RTS/CTS lines;
- the folder of Calc-U-1600's sockets, once;
- the audio output and the audio input, once for all machines;
- the format of listings, and whether to explain every decision as with `-v`.

Each question shows the current value in brackets, and Enter keeps it. Nothing is written before the summary at
the end, and an answer equal to the built-in default removes the key instead of storing it. The setup leaves out
the settings few setups need (`eol`, `leader`, `sample-rate`, `host.*`, `detect.*`, `ext.*`, …).

### 26 Options

The options, in alphabetical order of their long names. Every option is also a [setting](#27-settings) of the same
name, unless its entry says otherwise. An option typed on the command line wins over every setting.

#### 26.1 `--device`

`-d`, `--device <machine>`, for `put`, `get` and `convert`. The pocket computer; it replaces the detection of the
machine.

| Value | Machine |
|---|---|
| `pc1500` | PC-1500 |
| `pc1500a` | PC-1500A, treated as a PC-1500 |
| `pc1600` | PC-1600 |
| `pc1403`, `pc1403h`, `el5500iii` | PC-1403, PC-1403H and EL-5500III |
| `pc1401`, `pc1402`, `el5500ii` | PC-1401, PC-1402 and EL-5500II |
| `pc1421`, `el5510` | PC-1421 and EL-5510 |
| `pc1460` | PC-1460 |
| `pc1261`, `pc1260`, `pc1262` | PC-1261, PC-1260 and PC-1262 |
| `pc1450`, `el5520` | PC-1450 and EL-5520 |
| `pc1425` | PC-1425 |
| `pc1475` | PC-1475 |
| `pc1350` | PC-1350 |
| `pc2500` | PC-2500 |
| `pc1250`, `pc1250a`, `pc1251`, `pc1255` | PC-1250, PC-1250A, PC-1251 and PC-1255 |
| `pc1245` | PC-1245 |
| `pc1253`, `pc1252` | PC-1253 and PC-1252 |
| `pc1360` | PC-1360 |
| `pc1365` | PC-1365, treated as a PC-1360 |
| `pc1360k`, `pc1365k` | PC-1360K and PC-1365K: a PC-1360 whose tokenizer also knows the kanji words (`KLEN`, `KMID$`, `JIS$`, …) |
| `pc1600emul` | the PC-1600 in Calc-U-1600, through its RS-232C socket |
| `pc1500emul` | the PC-1500 in Calc-U-1600, through the CE-158 socket; also a PC-1600 there with its CE-158 |

`-d` that contradicts a header is an error. `put` and `convert` use it for the keyword table and the header when
they tokenize or add a header; `convert` also reads bare program lines (`.img`) with it. `get` uses it for the
baud rate, and, for a machine whose first link is audio, to listen on the audio input. Off a floppy side or a host
drive, `convert -d pc1403` and `convert -d pc1360` read text in that machine's characters. Default: found from the file
([Which pocket computer](#283-which-pocket-computer)). The setting `device` is not the same thing: it is the order
of preference among the machines the file leaves possible.

#### 26.2 `--dry-run`

`put`, `get`, `convert` and `del`. Decides everything and reports what would happen, without changing anything:

- `put` never opens the serial port or the audio output. If the machine can't be reached now, a warning says what
  is missing.
- `get` over serial still receives for real: it opens the port, waits for the data and detects it, but writes no
  file.
- `convert` names every file it would write, its size and whether it replaces one. Onto a floppy side or a host
  drive it checks as the real run does: a name that is taken without `--force`, or too little space, is an error. It
  needs an input file, not stdin.
- `put` onto a drive of the PC-1600 converts the files and lists them, but doesn't connect: whether a name is taken
  and the space suffices stays unchecked. `get` and `del` connect and list the files they would fetch or delete.
- `del` lists what it would delete.

Default: off. Setting: `dry-run` (for `put` and `get`).

#### 26.3 `--eol`

`--eol auto|lf|crlf|cr`, for `get` and `convert`. The line ends of a listing or text file that Sharp-Data-Exchange
writes on your computer. `auto` is CR LF on Windows and LF elsewhere; `cr` is the PC-1500's own line end. When
reading, LF, CR LF and CR are all accepted. Text on a floppy side or a host drive always has CR LF. Default: `auto`. Setting: `eol`.

#### 26.4 `--force`

`convert` onto a floppy side or a host drive, `put` onto a drive of the PC-1600, and `del`. `convert` and `put`
replace a file of the same name, even a write-protected one; `del` deletes a write-protected file. Default: off. Not a
setting.

#### 26.5 `--format`

`-f`, `--format ascii|binary|wav|img|tap`.

- `put`: `binary` (the default) tokenizes a listing; `ascii` sends or stores it as text. On a file found to be
  text, `binary` tokenizes it as a listing anyway, and fails if it has no numbered lines. `wav` plays the file as a
  tape, for any machine.
- `get`: `ascii` writes BASIC, Reserve Area and Variables as text (the default; machine code is always binary, and
  `-f ascii` on it is an error); `binary` keeps everything as received; `wav` writes what was received as a tape
  WAV.
- `convert`: `wav` writes a tape WAV; `tap` writes a tape image ([Tape images](#303-tape-images)): of each file on a
  WAV its recorded bytes, of anything else the bytes `-f wav` would record; `img` tokenizes a listing into bare
  program lines without a header. Onto a floppy side or a host drive, `binary` (the default) tokenizes a listing
  and `ascii` stores it as text, as `SAVE …,A` writes it. Off one, `ascii` (the default) writes a program as a
  listing and `binary` keeps it as stored. For machine code of the PC-1403 and its relatives and of the
  PC-1360, `tap` writes the tape image and `binary` the `.ce140f.bin`. For a file that could be text or bytes without a header, `ascii` reads
  it as text and `binary` as bytes.

Setting: `format`, with `ascii` or `binary`. Its built-in value is `binary` for `put` and `ascii` for `get`, so
`format = binary` makes `get` keep tokenized files without changing `put`, and `format = ascii` makes `put` send
text without changing `get`.

#### 26.6 `--hints`, `--no-hints`

`put` and `get` with the pocket computer, and `dir` and `del` of a drive of the PC-1600. `--hints` prints what to set up, connect and type on the pocket computer,
makes `put` wait for Enter before it sends, and after a `put` of machine code says how to start it. `--no-hints`
does none of this. Default: on. Setting: `hints`.

#### 26.7 `-I`

`-I <dir>`, for `put` and `convert` of an `.asm` source. Looks for included files in `<dir>` as well, after the
including file's folder. May be given more than once. With any other input it is an error. Not a setting.

#### 26.8 `--leader`

`--leader <seconds>|default|rom`, whenever a tape is written or played. The length of the tone before each file.
`default` is about 2 s on the PC-1500 and 3 s on the PC-1600; `rom` is the length the machine's own ROM writes,
about 8 s and 3.3 s. Seconds may go up to 600. Default: `default`. Setting: `leader`.

#### 26.9 `--name`

`--name <NAME>`, whenever a tape or a tape image is written or played: the file name on the tape, at most 16
characters (PC-1403: 7).
`CLOAD "NAME"` looks for it. For an `.asm` source: the name in its loadable file's header. Default: the name in the
header, else the input's file name in upper case. Not a setting.

#### 26.10 `--no-flowcontrol`

`put` and `get` with the PC-1600 over serial. Opens the port without RTS/CTS and paces the bytes instead, as for
the emulator. Use it with a cable that has no RTS and CTS wires, and type `SNDSTAT "COM1:",28,0` on the PC-1600.
With any other machine it is an error. Default: off. Setting: `no-flowcontrol`.

#### 26.11 `--port`

`-p`, `--port <name>`, for `put` and `get`, and for `dir` and `del` of a drive of the PC-1600. The serial port, the emulator's socket or the audio device, depending on
the link. A part of a name is enough when it matches one port or device (`--port FTD4`, `--port caldigit`), in upper
or lower case. A name that matches no port Sharp-Data-Exchange can list, such as a Windows COM port or a
pseudo-terminal, is used as given. Default: see [Which link and which port](#284-which-link-and-which-port).
Settings: `port`, `audio.output`, `audio.input`.

#### 26.12 `--raw`

- `put`: sends or stores the file exactly as read, without a header and without conversion. An `.asm` source is
  sent as text. It doesn't apply to a tape.
- `get` over serial: writes the received bytes as they came, without detecting anything. It needs an output file
  name. The transfer ends when the line has been quiet for 500 ms (PC-1600) or 5000 ms (PC-1500). A header of the
  family `-d` names is still stripped; one of the other family is left in place. Afterwards `get` prints the byte
  count and a 16-bit sum of the bytes, to compare with a checksum the sender computes.
- `convert` off a floppy side or a host drive: writes the file exactly as stored. Onto one: stores a file that
  has no disk form, such as a PC-1500 program, as its bytes.

Not a setting.

#### 26.13 `--run-address`

`--run-address <hex>`, for `put` and `convert`, with `--start-address`, or alone for an `.asm` source, where it replaces
`.entry`. The address where the program starts after
loading, written into the header. `0x` is optional; on the PC-1600 it has 24 bits, like the start address.
Default: no start (`FFFF`; on the PC-1600 in the bank of the load address, as `BSAVE` writes it; `0000` in a CE-140F
header). For the PC-1403 and the PC-1360 it goes into the CE-140F header that `convert` writes (`.ce140f.bin`, or a
file on a floppy side or a host drive), where `LOAD M` starts the program; `put` to these machines, `-f tap` and
`-f wav` refuse it, because their tape has no place for it. For the PC-1401 and the other machines without a drive `convert`
writes a tape image, so it takes `-f binary` there, or the setting `machine-file = ce140f`. Not a setting.

#### 26.14 `--sample-rate`

`--sample-rate <Hz>`, when a WAV file is written: 16000 to 192000. Below 16 kHz the PC-1600's `CLOAD` fails.
Playback always uses the output's own rate. Default: 48000. Setting: `sample-rate`.

#### 26.15 `--set`

`--set KEY=VALUE`, for every command. Uses a setting for this command only; may be given more than once. See
[The command line](#19-the-command-line). Not a setting.

#### 26.16 `--skip-header`

`get` with `-f binary`. Writes the file without its header. Sharp-Data-Exchange can't identify the file afterwards,
and a warning says so. Default: off. Setting: `skip-header`, which applies only with `-f binary`.

#### 26.17 `--start-address`

`--start-address <hex>`, for `put` and `convert`. The load address of machine code without a header; with it,
Sharp-Data-Exchange adds a header. `0x` is optional. PC-1500 and PC-1403: 16 bits. PC-1600: 24 bits, with the bank
in the top byte (`1C000` is `C000` in bank 1). For an `.asm` source it replaces `.org` in the header. `put` also
accepts it for a file that has a PC-1500 or PC-1600 header: the file is sent with the new addresses, and without
`--run-address` it no longer starts by itself. Not a setting.

#### 26.18 `--verbose`, `--quiet`

`-v`, `--verbose` explains every decision on stderr: which clue ruled out which machine, which setting decided,
which header was found or added. `-q`, `--quiet` turns that off for one command when the setting `verbose` has
turned it on. Default: off. Setting: `verbose`.

#### 26.19 `--version`

`-V`, `--version`. Prints `sde <version>`. Not a setting.

### 27 Settings

#### 27.1 Where settings live and which value wins

Settings live in `~/.sderc` (`%USERPROFILE%\.sderc` on Windows). The file need not exist. A setting applies to all
machines (`eol = crlf`) or to one (`pc1600.eol = crlf`). For each value, the first of these that is set wins:

1. the option typed on the command line (`--eol cr`);
2. `--set` for this machine (`--set pc1600.eol=cr`);
3. `--set` (`--set eol=cr`);
4. the file's key for this machine (`pc1600.eol`);
5. the file's key for all machines (`eol`);
6. the built-in default.

Some machines have other names:

| Other names | Stand for |
|---|---|
| `pc1500a` | `pc1500` |
| `pc1403h`, `el5500iii` | `pc1403` |
| `pc1402`, `el5500ii` | `pc1401` |
| `el5510` | `pc1421` |
| `pc1260`, `pc1262` | `pc1261` |
| `pc1365`, `pc1365k` | `pc1360`, `pc1360k` |
| `el5520` | `pc1450` |
| `pc1250a`, `pc1251`, `pc1255` | `pc1250` |
| `pc1252` | `pc1253` |

`-d` and the setting `device` take them. The `.machine` of a source takes only the names Calc-U-Asm knows
([Assembly sources](#225-assembly-sources)). But a key for one machine needs the machine's own name: `pc1402.leader` is an
error that names `pc1401.leader`.

#### 27.2 All settings

| Setting | Values | Built-in | Per machine |
|---|---|---|---|
| `device` | a list of `pc1500`, `pc1600`, `pc1403`, `pc1360`, `pc1360k`, `pc1401`, `pc1460`, `pc1261`, `pc1450`, `pc1425`, `pc1350`, `pc2500`, `pc1475`, `pc1250`, `pc1245`, `pc1253`, `pc1421` and their [other names](#271-where-settings-live-and-which-value-wins) | `pc1500, pc1600, pc1403, pc1360, pc1401, pc1460, pc1261, pc1450, pc1425, pc1350, pc2500, pc1475, pc1250, pc1245, pc1253, pc1421` | no |
| `link` | a list of `serial`, `emulator`, `audio`, `interface` | per machine | yes |
| `port` | a serial port name, or a part of one | automatic | yes |
| `emulator.dir` | the folder of Calc-U-1600's sockets | `~/Calc-U-1600` | no |
| `host.ce1600f` | the PC-1600's default host drive, a folder | the current folder | no |
| `host.ce140f` | the default host drive of the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475, a folder | the current folder | no |
| `audio.output` | an output name, or a part of one | the system default | yes |
| `audio.input` | an input name, or a part of one | the system default | yes |
| `format` | `ascii`, `binary` | `put`: `binary`, `get`: `ascii` | yes |
| `machine-file` | `tap`, `ce140f` | machines without a disk drive (PC-1401): `tap`; PC-1403, PC-1425, PC-1460, PC-1360, PC-1475: `ce140f` | yes |
| `eol` | `auto`, `lf`, `crlf`, `cr` | `auto` | yes |
| `no-flowcontrol` | `true`, `false` | `false` | yes |
| `skip-header` | `true`, `false` | `false` | yes |
| `leader` | seconds (at most 600), `default`, `rom` | `default` | yes |
| `sample-rate` | 16000 to 192000 | 48000 | yes |
| `hints` | `true`, `false` | `true` | yes |
| `dry-run` | `true`, `false` | `false` | yes |
| `verbose` | `true`, `false` | `false` | no |
| `detect.extension` | `on`, `off` | `on` | no |
| `detect.device` | a list of `keywords`, `characters`, `structure`, `ports`, `cpu` | all but `cpu` | no |
| `ext.<extension>` | a kind ([The extension table](#275-the-extension-table)) | [What the file is](#282-what-the-file-is) | no |

- `device` is the order of preference: when several machines fit a file, the first one in this list that is
  still possible wins. It never contradicts a file.
- `link` is the order of links for a machine. The built-in order is `serial, emulator` for the PC-1500 and the
  PC-1600, `interface, audio` for the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475, and `audio` for every other machine. A setting for one machine takes only the links it has
  ([Which link and which port](#284-which-link-and-which-port)).
- `machine-file` is the file `convert` writes for machine code: the tape image `.tap`, which has no run address, or
  the `.ce140f.bin`, which keeps it. `-f tap` and `-f binary` go before it. The PC-1500 and the PC-1600 have one kind of
  file only, so it does nothing for them, and `pc1500.machine-file` is refused.
- `true` and `false` may also be written `yes`/`no`, `on`/`off` or `1`/`0`. Words are stored in lower case, and lists
  as `a, b, c`.
- These options are not settings: `--start-address`, `--run-address`, `--raw`, `--force`, `--name`, `-I`
  ([Why some options are not settings](#35-why-some-options-are-not-settings)).

#### 27.3 Settings for one computer

Put the machine's name in front of a key marked "per machine". The most useful ones:

| Setting | Effect |
|---|---|
| `pc1600.port = cu.usbserial-FTD4RJIR` | this port belongs to the PC-1600; when it is the only one plugged in, it rules out the PC-1500 |
| `pc1500.port = cu.usbserial-D30IUOSH` | the same for the PC-1500 |
| `pc1600.link = audio` | send to the PC-1600 as a tape (CE-1600P) instead of over serial |
| `pc1600.link = emulator, serial` | prefer the emulator when it is running |
| `pc1403.link = audio` | always use tapes, also while a Sharp Pocket Interface is plugged in |
| `pc1403.leader = rom` | the long lead-in tone of the ROM, for the PC-1403 only |
| `pc1401.machine-file = ce140f` | machine code for the PC-1401 and the PC-1402 becomes a `.ce140f.bin`, with its run address |
| `pc1600.no-flowcontrol = true` | the PC-1600 cable has no handshake lines |
| `pc1600.format = ascii` | send PC-1600 listings as text |

#### 27.4 Detection settings

| Setting | Effect |
|---|---|
| `detect.extension = off` | the file's kind comes from its content alone, with the strict test for a listing ([What the file is](#282-what-the-file-is)) |
| `detect.device = keywords, structure` | only these clues rule machines out; here, not the characters and the ports |
| `detect.device =` (empty) | the machine comes only from a header, `-d` and the setting `device` |
| `detect.device = keywords, characters, structure, ports, cpu` | adds the guess of the CPU for machine code without a header |

A header isn't a clue and can't be switched off: it is certain.

#### 27.5 The extension table

`ext.<extension>` maps an extension to a kind: `basic`, `basic-tokenized`, `machine`, `tape-image`, `bare-basic`,
`wav`, `reserve`, `variables`, `text`, or `none` (no assumption; the content decides). The extension may contain
letters, digits, `_` and `-`.

```sh
sde config set ext.b16 basic          # my PC-1600 listings are called *.b16
sde config set ext.txt none           # decide .txt files by their content
```

#### 27.6 The settings file

`~/.sderc` is plain text with one `key = value` per line; `#` starts a comment. `sde config` checks every key and
value as it writes them. You can also edit the file by hand:

```text
# Mostly PC-1600, sometimes the PC-1403.
device        = pc1600, pc1403, pc1500
pc1600.port   = cu.usbserial-FTD4RJIR
audio.output  = CalDigit TS4 Audio - Rear
```

A line with an unknown key or a bad value is ignored, and every command prints a warning about it, such as
``WARNING: ~/.sderc: eol: "unix" is not one of auto, lf, crlf, cr; ignored (`sde config unset eol` removes it)``. Two old keys are still read:
`pc1600emul.port` as `emulator.dir`, and `yes` as the reverse of `hints` (`yes = true` is read as `hints = false`,
with a warning).

### 28 How Sharp-Data-Exchange decides

#### 28.1 The decision line

For every file it sends, `put` settles five questions in this order and prints the answers on one line. `convert`
does the same for every file it stores on a floppy side or a host drive, and with `-v` for every file:

```mermaid
flowchart LR
    A["1 What is it?"] --> B["2 For which<br/>pocket computer?"]
    B --> C["3 Over which link?"]
    C --> D["4 Which port<br/>or output?"]
    D --> E["5 In which form?"]
```

```text
globe.bas: BASIC listing → PC-1600 (keywords: CLS, PSET, LLINE) → serial (no port) (RTS/CTS)
```

The part after the machine says how it was found:

| Shown | Found from |
|---|---|
| (nothing) | a header, a tape image or a tape signal |
| `(-d)` | the option `-d` |
| `(keywords: …)`, `(characters: …)`, `(structure)`, `(port)`, `(cpu: …)` | the clues that were left with one machine |
| `(setting device)` | the setting `device`, among several machines that fit |

The decision line mentions the extension only when it was ignored:
`prog.bas: machine code, CE-158 header (extension .bas ignored) → PC-1500 → serial …`.

At each step Sharp-Data-Exchange starts with every possible answer and rules out those the evidence excludes:

```mermaid
flowchart TD
    S["All possible answers"] --> R["Rule out what<br/>the evidence excludes"]
    R --> N{"How many<br/>are left?"}
    N -- one --> OK["Use it"]
    N -- several --> P{"Does a setting<br/>pick one?"}
    P -- yes --> OK
    P -- no --> E1["Stop: name the answers<br/>and what would decide"]
    N -- none --> E2["Stop: the evidence<br/>contradicts itself"]
```

What counts, strongest first:

1. **What you type**: an option such as `-d pc1600`. It always wins, but if it contradicts certain evidence, such
   as a PC-1500 header with `-d pc1600`, Sharp-Data-Exchange stops with an error.
2. **Certain evidence**: a header, a tape image, a tape signal in a WAV, a floppy image or host drive as the
   target.
3. **Clues**: the extension, the keywords and characters in a listing, the structure of bare program lines, the
   ports connected. Clues only rule answers out.
4. **Your settings**: pick among the answers that are left.
5. **Built-in defaults**: what happens when nothing else decides.

#### 28.2 What the file is

Sharp-Data-Exchange takes the file's extension as the first guess and checks the content. If the content doesn't
fit, it decides again from the content alone. This holds for `put`, `convert` and `info`, and for every file read
from a disk.

| Extension | Assumed kind | The content then decides | Doesn't fit when |
|---|---|---|---|
| `.bas` | BASIC | listing, or tokenized with or without header | it has a machine-code header, is text without line numbers, or is binary but not tokenized BASIC |
| `.bbas` | tokenized BASIC | which header, or none | it is a listing, text or machine code |
| `.bin` | machine code | with or without header | it is a listing or text, or has a BASIC header |
| `.tap` | tape image | the machine; BASIC, machine code or `PRINT#` data | it has no valid tape header or checksum |
| `.img` | bare tokenized lines | which dialect | the lines don't parse in any dialect |
| `.wav` | cassette recording | the tape format and its files | it isn't a WAV file |
| `.sdar`, `.bsdar` | Reserve Area | text or binary | no marker line and no Reserve header |
| `.sdav`, `.bsdav` | Variables | text or binary | no marker line and no Variables header |
| `.txt` | text | — | it isn't text |
| `.asm` | assembly source | — | — |
| other, or none | — | everything | — |

A `.bas` file is a listing when its lines start with line numbers. Without the extension the test is stricter: at
most 4 spaces before the number, a number, exactly one space or tab, then the statement, and the numbers going up
when statements are padded. This keeps a data file, such as a high-score list (`      50        1 MARTIN`), from
being tokenized. A `.txt` file stays text even when it looks like a listing; `-f binary` tokenizes it anyway. A
`.BAS` from a PC-1600 disk usually holds a tokenized program, which fits `.bas`.

#### 28.3 Which pocket computer

Sharp-Data-Exchange chooses among sixteen machines, the ones in the built-in order of the setting
[`device`](#272-all-settings). Every other name stands for one of these, the PC-1402 for the PC-1401 for example
([the list](#271-where-settings-live-and-which-value-wins)). The PC-1360K and PC-1365K differ from the PC-1360 only in the
kanji keywords their tokenizer knows: Sharp-Data-Exchange uses them only when `-d` names them.

```mermaid
flowchart TD
    all["the sixteen machines"] --> h{"Header or<br/>tape ID?"}
    h -- "CE-158 header" --> p15["PC-1500"]
    h -- "PC-1600 header" --> p16["PC-1600"]
    h -- "tape ID 70, 71" --> p14["the PC-1403 family:<br/>those with all the tokens"]
    p14 --> left
    h -- "tape ID 72, 73<br/>disk header FF 30" --> p13["PC-1360 or PC-1475:<br/>those with all the tokens"]
    p13 --> left
    h -- "tape ID 20 to 26" --> p12["PC-1250, PC-1245 or PC-1253:<br/>those with all the tokens"]
    p12 --> left
    h -- "tape ID 74, 76" --> both["the PC-1403 family,<br/>PC-1360 or PC-1475"]
    both --> left
    h -- none --> clues["Clues rule<br/>machines out"]
    clues --> left{"How many<br/>are left?"}
    left -- one --> use["that machine"]
    left -- several --> pref["the first of the<br/>setting device"]
```

The PC-1403 family is the PC-1403, PC-1401, PC-1421, PC-1425, PC-1450, PC-1460, PC-1261, PC-1350 and PC-2500. A tape
doesn't say which of them wrote it, and it is the same with the PC-1360 and PC-1475, and with the PC-1250, PC-1245 and
PC-1253. Sharp-Data-Exchange keeps every machine that has all the tokens of the program. `sde info` lists them, and `put` and `convert` take the first of them in the setting
`device`: by default the PC-1403. `-d` picks another one of them; one that doesn't fit is an error. A program with
`CLS` from a PC-1261, for example, also fits the PC-1421, where the same byte is `BGNON`.

The clues, each of which can be switched off with `detect.device`:

| Clue | Applies to | Rules out |
|---|---|---|
| `keywords` | listings | every machine that doesn't know a keyword the listing uses; strings, `REM` and `DATA` are skipped, only upper-case words count, and a word of two letters (the PC-1421's `PV`, `FV`, `MU`, `NI`) doesn't, because it is a variable on the other machines |
| `characters` | listings | every machine that can't show a character; `√` and `π` exist only on the PC-1403 family and the PC-1360, PC-1475 and PC-1250 (the PC-1421 has no `π`), `♠` only on the PC-1403, PC-1425, PC-1450, PC-1460, PC-1350, PC-2500 and PC-1475 |
| `structure` | bare program lines (`.img`) | every dialect whose token format the lines don't follow: one-byte tokens (the PC-1403 family, each machine with its own), `FE` and a code (PC-1360, PC-1475), two-byte tokens (PC-1500, PC-1600), or lines that end in `00` (PC-1250, PC-1245, PC-1253) |
| `ports` | `put`, `get` | every machine whose link isn't there: no serial port and no socket rules out the PC-1500 and PC-1600; one socket alone, or a port assigned to one of the two, rules out the other. The PC-1403 family and the PC-1360 always stay, because an audio output is always there |
| `cpu` (off by default) | machine code without a header | Z80 code rules out every machine but the PC-1600, LH5801 code the PC-1403 family and the PC-1360; a guess, so it is off unless you turn it on |

What the keywords show:

| The listing uses | Result |
|---|---|
| a PC-1600-only keyword (`ELSE`, `INSTR`, `TIME$`, `MOD`, …) | PC-1600 |
| a PC-1475-only keyword (`DEFDBL`, `DEFSNG`, `FIELD`, …) | PC-1475 |
| `HEX$`, `AUTO` | PC-1600 or PC-1475 |
| `KEY` | PC-1600, PC-1250, PC-1245 or PC-1253 |
| `AUTOGOTO` | PC-1360 |
| `CONVERT` | PC-1460, PC-1425 or PC-1475 |
| `NCR`, `NPR` | PC-1425 or PC-1475 |
| `MEM#`, `EQU#` | PC-1261 |
| `CIRCLE`, `PAINT` | PC-1360, PC-1460 or PC-1475 |
| `CROTATE`, `LTEXT` | PC-1360, PC-1460, PC-1425 or PC-1475 |
| `OPEN$` | PC-1360, PC-1460, PC-1450, PC-1425, PC-1350, PC-2500 or PC-1475 |
| `PSET`, `PRESET` | PC-1600, PC-1360, PC-1350 or PC-2500 |
| `LLINE` | PC-1600, PC-1360, PC-1460, PC-1425 or PC-1475 |
| `ERASE` | PC-1600, PC-1360, PC-1425, PC-1475 or PC-1421 |
| a scientific keyword of the PC-1403 family (`DECI`, `HEX`, `POL`, `REC`, …) | PC-1403, PC-1401, PC-1460, PC-1450, PC-1475 or PC-1421 |
| `FACT`, `TEN` | the same and the PC-1425 |
| a PC-1421 financial keyword (`PMT`, `NPV`, `IRR`, `AMRT`, `DAYSI`, …) | PC-1421 |
| `CLS`, `CURSOR` | PC-1500, PC-1600, PC-1360, PC-1261, PC-1350, PC-2500 or PC-1475 |
| `LINE`, `GCURSOR` | PC-1500, PC-1600, PC-1360, PC-1350 or PC-2500 |
| `GPRINT` | the same and the PC-1475 |
| `COLOR`, `CSIZE`, `GRAPH` | PC-1500, PC-1600, PC-1360, PC-1460, PC-1425 or PC-1475 |
| `CONSOLE`, `TEXT` | the same and the PC-1450, PC-1350 and PC-2500 |
| `ERROR` | PC-1500, PC-1600, PC-1475, PC-1250 or PC-1245 |
| a keyword only the PC-1500 and the PC-1600 have (`TAB`, `TIME`, `ROTATE`, …) | PC-1500 or PC-1600 |
| only common keywords (`PRINT`, `GOTO`, `FOR`, …) | any of the sixteen |

Keywords can't tell a PC-1500 program from a PC-1600 program, because the PC-1600 knows almost every PC-1500 keyword.
Then the setting `device` decides. If it names none of the machines left, Sharp-Data-Exchange stops:
`several pocket computers fit (…), and the setting device (…) names none of them`. A tape or disk file that only the
PC-1360 and PC-1475, or only the PC-1250, PC-1245 and PC-1253, can read goes to the first of them instead.

The `ports` clue explains a result that surprises at first: with no USB serial cable plugged in and no emulator
running, only the tape machines (the PC-1403 family and the PC-1360) are reachable, because an audio output is
always there. A listing with common keywords then goes to the first of them in the setting `device`, the PC-1403 by default, and the decision
line says `PC-1403 (setting device)`.

#### 28.4 Which link and which port

Each machine has a list of links, and Sharp-Data-Exchange uses the first one that is available:

| Machine | Links, in order | Also possible | Available when |
|---|---|---|---|
| PC-1500, PC-1500A | serial, emulator | audio | serial: a USB serial port is plugged in; emulator: Calc-U-1600's CE-158 socket exists |
| PC-1600 | serial, emulator | audio | serial: a USB serial port is plugged in; emulator: Calc-U-1600's RS-232C socket exists |
| PC-1403, PC-1425, PC-1460, PC-1360, PC-1475 | interface, audio | – | interface: a Sharp Pocket Interface is plugged in; audio: always |
| every other machine | audio | – | always |

The setting `link` changes the list for a machine. With `link` for all machines, each one skips the links it doesn't
have; if none is left (`link = serial` and a PC-1403), `put` and `get` stop with an error. `-f wav` replaces the list: it plays a tape for any machine.
`convert` onto a floppy side or a host drive uses no link; the decision line names the location instead.

- **Serial port:** `--port`; else the port the setting `<machine>.port` names; else the only port plugged in that
  isn't assigned to another machine. Several unassigned ports: an error that asks for `--port` or
  `sde config pick <machine>.port`.
- **Serial ports found:** on macOS the USB serial devices by their `cu.` name; on Linux by their stable name in
  `/dev/serial/by-id`, which holds the cable's serial number, so `pc1600.port = FTD4RJIR` names the same cable on
  macOS and Linux; on Windows the COM ports of USB serial devices.
- **Emulator socket:** `emulator.dir`/`calcu1600-rs232c.serial` for the PC-1600, `calcu1600-ce158.serial` for the
  PC-1500.
- **Audio output:** `--port`; else the setting `audio.output`; else the system's default output. A named output
  that isn't connected stops Sharp-Data-Exchange with the list of what is connected, so a tape never plays through
  the wrong speakers. `get` uses `audio.input` the same way.

The serial settings per machine: PC-1500 19200 baud, with a 1 ms pause between bytes and 300 ms after the header;
PC-1600 9600 baud with RTS/CTS, or paced with `--no-flowcontrol`; the emulator paced, without RTS/CTS:
the PC-1600 like a PC-1600 with `--no-flowcontrol`, the CE-158 at 2400 baud (240 bytes per second).

#### 28.5 In which form

| The file is | `put` sends or stores | `get` writes |
|---|---|---|
| a BASIC listing | tokenized, with the machine's header | — |
| tokenized BASIC | as it is | a listing (`.bas`) |
| machine code with a header | as it is | the file with its header (`.bin`) |
| machine code without a header | with a header from `--start-address`, or as it is with `--raw` | — |
| Reserve Area, Variables (PC-1500) | tokenized | the text form (`.sdar`, `.sdav`) |
| text | Sharp character set, CR LF, a final `1A` (PC-1600 only) | — |
| a cassette WAV, a tape image | the file on the tape, decoded first | — |

Over the audio link, `put` turns this into a tape and plays it. On a floppy side or a host drive, `convert` stores
files as the machine saves them ([Floppy images and host drives](#223-floppy-images-and-host-drives)).

### 29 Files

Sharp-Data-Exchange tells files apart by their content, not by their extension
([What the file is](#282-what-the-file-is)). The tables below list every kind it knows, with the extension it gives
a file of that kind when it names one itself, on a `get` or a `convert`. The columns say what each command does with
the kind:

- **`put`**: whether it can be sent to the pocket computer, and how.
- **`get`**: whether `get` writes it after receiving a file.
- **On a disk**: how `convert` stores it on a floppy side or a host drive.

Every kind can be an input of `convert` ([What `convert` writes](#222-what-convert-writes)).

**Text.** Characters, in UTF-8 on your computer ([Text files](#304-text-files)).

| Kind | Extension | `put` | `get` | On a disk |
|---|---|---|---|---|
| BASIC listing | `.bas` | tokenized; `-f ascii`: as text | from tokenized BASIC | `NAME.BAS`, tokenized; `-f ascii`: as text |
| assembly source | `.asm` | assembled | — | text |
| Reserve Area, SDAR | `.sdar` | PC-1500 | PC-1500 | — |
| Variables, SDAV | `.sdav` | PC-1500 | PC-1500 | — |
| any other text, such as a list of high scores | `.txt` | PC-1600 | — | text |

**Binary, without a header.** Only the bytes; you give the machine and the address.

| Kind | Extension | `put` | `get` | On a disk |
|---|---|---|---|---|
| bytes: machine code, a font, a table | `.bin`; `.pure.bin` with the header stripped | `--start-address`, or `--raw` | — | `--start-address`, or `--raw` |
| bare program lines | `.img` | — | — | — |

**Binary, with a header.** The header names the kind, the length and, for machine code, the load address and an
optional run address ([Headers](#302-headers)).

| Kind | Extension | `put` | `get` | On a disk |
|---|---|---|---|---|
| tokenized BASIC | `.bbas` | yes | `-f binary` | PC-1600: as it is |
| machine code | `.bin`; `.ce158.bin`, `.pc1600.bin`, `.ce140f.bin` with a header added | yes | yes | yes |
| Reserve Area, Variables | `.bsdar`, `.bsdav` | PC-1500 | `-f binary` | — |

**Cassette.** A tape, as bytes or as sound ([Tape images](#303-tape-images),
[Cassette WAV files](#31-cassette-wav-files)).

| Kind | Extension | `put` | `get` | On a disk |
|---|---|---|---|---|
| tape image | `.tap` | decoded, sent | PC-1403, PC-1360 | the disk file |
| cassette WAV | `.wav` | decoded, sent | `-f wav` | each file, as a disk file |

**Floppy and host drive.** Locations that hold files of the kinds above
([Floppy images and host drives](#223-floppy-images-and-host-drives)).

| Kind | Extension | `put` | `get` | On a disk |
|---|---|---|---|---|
| floppy image | `.floppy.yaml` | — | — | a location: `<image>.floppy.yaml:<side>:` |
| a file on a floppy side | `NAME.BAS`, `NAME.BIN`, else the input's | — | — | as the ROM saves it |
| a file on a host drive | `NAME.BAS`, `NAME.BIN`, else the input's | — | — | as the ROM saves it |

On a floppy side or a host drive, names are 8.3 and upper case, and BASIC is `NAME.BAS` in both forms, because that
is how the PC-1600, the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475 save it. Machine code is `NAME.BIN`, and any other file keeps the
extension of its input. A file you take off a disk keeps its name; only a program that becomes a listing gets
`.bas`.

### 30 File formats

The programs with a header, the tape images and the disk files hold the same program in different wrappers, and
Sharp-Data-Exchange turns one into another without loss. Why the extension doesn't decide the kind:
[Why the extension doesn't say what a file holds](#38-why-the-extension-doesnt-say-what-a-file-holds). How each
machine writes a program to tape, serial and floppy, byte by byte: the
[Formats Manual](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/formats.md).

#### 30.1 BASIC listings

A listing is Sharp BASIC as text, one line per line number, in UTF-8. Line ends may be LF, CR LF or CR. A listing
that Sharp-Data-Exchange writes spells every keyword out in full, with one space after it. Line numbers need not go
up when a `#SEGMENT` line restarts them.

#### 30.2 Headers

A program the PC-1500 or PC-1600 sends over serial, and a file on a PC-1600, PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 disk, starts with a
header. The PC-1403 and the PC-1360 have no serial header; the header of their machine code is the one their ROM
writes to a floppy:

- **CE-158 header**, 27 bytes, PC-1500 and PC-1500A. It holds the type (BASIC, machine code, Reserve Area,
  Variables), a name of up to 16 characters, the payload length and, for machine code, the load and run addresses.
- **PC-1600 header**, 16 bytes. It holds the type (BASIC or machine code), the payload length and, for machine code,
  the load and run addresses with their bank. It has no name.

- **CE-140F header**, 16 bytes, as the PC-1403's ROM saves a file on the CE-140F floppy drive (checked byte for
  byte against the ROM in Calc-U-1403). `SAVE` writes `FF 20 …` and the tokenized program; `SAVE …,A` the listing
  with CR LF and a final `1A`; `SAVE M` the machine code with its header, which holds the load address and, at
  offset `0B`, the optional run address: `LOAD M` starts the program there when it isn't `0000`
  ([SAVE M](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1403-BASIC-Reference.md#save-m)). On your
  computer, machine code with this header is `NAME.ce140f.bin`.
- **CE-140F header of the PC-1360**, the PC-1403's with `30` in its second byte: `SAVE` writes `FF 30 …`. The PC-1360 loads
  only these (`LOAD` stops a PC-1403 file with `ERROR 9`), and the PC-1403 only its own, so each disk file loads only
  on the machine that wrote it (checked against the PC-1360's ROM in Calc-U-1403). The PC-1475 has the PC-1360's
  header, the PC-1425 and the PC-1460 the PC-1403's.

`get` keeps the header in a binary file, so the file can be sent back unchanged. A PC-1600 file on a disk is the
file the serial port sends, header included.

Two forms have no header:

- **Machine code without a header** (`.pure.bin`): the bytes alone. `--start-address` gives the address.
- **Bare program lines** (`.img`): the tokenized lines without a header or end mark, as PocketTools' `bas2img`
  writes them. `-d` gives the machine when the lines fit several.

#### 30.3 Tape images

A tape image (`.tap`) holds what a cassette holds, as bytes instead of sound: the bytes of one file in the order
they are recorded, from the file's first byte to its last, with the ID or header, the name, the end mark and every
checksum. The lead-in, the pauses and the single bits that mark a block's start and end are left out. It is the
format PocketTools defines (`bin2wav --tap`, `wav2bin --type=tap`), for every machine:

| Machine | One file byte holds | The image |
|---|---|---|
| PC-1500 | one nibble as `F0`–`FF` (`F0` + the nibble), as recorded: the low nibble of a byte first | the ID nibble `A`, the 40-byte header and its checksum, the data with its checksums, the end byte `55` |
| PC-1600 | one byte | the 48-byte header and its checksum, then the data and its checksum |
| PC-1403, PC-1360 | one byte, the nibble recorded first in the high half | the ID, the name, the password or address block, the data with its checksums, `FF FF` and the last checksum |
| PC-1250, PC-1245, PC-1253 | as the PC-1403 | the ID, the name, the password or address block, the data with a checksum after every 8 bytes, `F0` |

A tape image is a complete program: it holds a header like the other files, and its checksums besides.
Sharp-Data-Exchange reads BASIC and machine code from every machine's image, and the `PRINT#` data of the PC-1403
and the PC-1360; `convert -f tap` writes one. The PC-1360 writes the PC-1403's tapes with its own IDs for BASIC, `72`
(`70` on the PC-1403) and `73` with a password (`71`); its `CSAVE M` (`76`) and `PRINT#` (`74`) tapes are the
PC-1403's, byte for byte, and load on either machine. The PC-1250, PC-1245 and PC-1253 have an older format with the IDs
`20` (BASIC), `21` (BASIC with a password), `24` (`PRINT#`) and `26` (machine code). `CSAVE "TEST"` of `10 PRINT "HELLO"` / `20 GOTO 10` on a PC-1500 begins and ends:

```text
FA F0 F1 F1 F1 F2 F1 F3 F1 F4 F1 F5 F1 F6 F1 F7 F1 F1 F0 F4 F5 ...
... F0 F3 FD F0 FF FF F6 F0 F9 F6 F5 F5
```

The PC-1403 formats in circulation are compared in
[PC-1403 file formats](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/PC-1403-File-Formats.md).

#### 30.4 Text files

Text is UTF-8 whose characters all exist in the Sharp character set, which Sharp-Data-Exchange treats as IBM code
page 437: an assembler source, a configuration file. On the PC-1600 and its disks such a file is an "ASCII file":
no header, CR LF line ends and a final `1A`. A character with no counterpart in the Sharp set is an error that names
its line and column. On the PC-1403, text uses the PC-1403's characters (√, π, ♠ …); on the PC-1360, ASCII and √
and π.

A text file has two forms, and `convert`, `put` and `get` turn one into the other on the way:

| Where the text is | Characters | Line ends | End |
|---|---|---|---|
| on your computer | UTF-8 | your computer's own: LF, or CR LF on Windows (`--eol`) | nothing |
| on a floppy side, a host drive or the pocket computer | the Sharp set | CR LF | `1A` |

A data file the PC-1600 wrote to a host drive, such as `EOFT4.DAT` (` 0.`, ` 1.`, ` 2.`, each line ending in CR LF,
then `1A`), comes off as three lines with your computer's line ends and no `1A`, and goes back as it was.
`sde info` reports both forms as `Plain text`, with the line ends and the `1A` it found.

#### 30.5 Reserve Area (SDAR)

The PC-1500's Reserve Area holds the labels and contents of its programmable keys (`CSAVEr`, `CLOADr`). Behind the
CE-158 header it is a fixed 188 bytes: three 26-byte labels, one per layer, then a 110-byte pool of key contents.
The pool is a list of `[key code][content bytes]` entries ending with `00`; the key codes are `01`–`06` (layer 1),
`11`–`16` (layer 2) and `09`–`0E` (layer 3). A key without content has no entry. Contents mix characters with
two-byte keyword tokens.

The text form, `.sdar`, always has all three layers and all six keys:

```text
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
```

`put` tokenizes the text and refuses it if the pool would exceed 110 bytes. `convert` doesn't take Reserve Area
files.

#### 30.6 Variables (SDAV)

PC-1500 variables saved with `PRINT#` over the CE-158. Behind the CE-158 header is a list of records, each a `00`
separator, a 4-byte prefix (record length, array dimension, reserved, type) and the data. Type `88` marks a number,
8 bytes of BCD; any other type byte is the length of a string element. Dimension 0 marks a single variable; `N`
marks an array of `N + 1` elements.

The text form, `.sdav`:

```text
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

`; Count:` is the number of records, one per variable or whole array; `put` counts again and refuses a mismatch. A
number array is `DIM (<max>)` followed by `max + 1` numbers; a string array is `DIM $(<max>)*<length>` followed by
`max + 1` quoted strings, with `\`, `"` and other bytes escaped as `\\`, `\"` and `\xHH`. `convert` doesn't take
Variables files.

#### 30.7 Addresses

A file on a floppy image or a host drive is addressed by its location, a colon and its name:

| Address | Means |
|---|---|
| `Progs.floppy.yaml:0:` | side 0 of the floppy image `Progs.floppy.yaml` |
| `Progs.floppy.yaml:1:HELLO.BAS` | the file `HELLO.BAS` on side 1 |
| `host:~/pc1600/s3:` | the folder `~/pc1600/s3` as a host drive |
| `host:~/pc1600/s3:HELLO.BAS` | the file `HELLO.BAS` on that host drive |
| `'host:~/pc1600/s3:*.BAS'` | every `.BAS` file on that host drive |
| `host:` | the host drive from the settings ([The default host drive](#308-the-default-host-drive)) |
| `host:HELLO.BAS` | the file `HELLO.BAS` on that host drive |

- The side is `0` or `1`. The CE-1600F and CE-140F drives are single-sided and the disk is turned by hand, so each
  side is a volume with its own files.
- A location always ends with `:`, on every platform. The image's name must end in `.floppy.yaml`. The path of a
  host drive runs from `host:` to the last `:`, so a Windows path with a drive letter works:
  `host:C:\pc1600\s3:HELLO.BAS`.
- After `host:`, a part without a `:` is a name on the default host drive: `host:HELLO.BAS`. A path without its
  closing `:`, such as `host:~/s3`, is an error that says the `:` is missing.
- Sharp-Data-Exchange expands a leading `~` after `host:` to your home folder, because the shell leaves it alone
  there. `$HOME` works too, because the shell expands it anywhere.
- Names are 8.3 and upper case on the disk: `prog.bas` is stored as `PROG.BAS`. On a host drive, a name is matched
  without regard to case.

**Drives of the PC-1600.** `put`, `get`, `dir` and `del` also take these addresses, in upper or lower case:

| Address | Means |
|---|---|
| `S1:`, `S2:` | the RAM disk in slot 1 or 2 |
| `X:`, `Y:` | the floppy drives |
| `S2:HELLO.BAS` | the file `HELLO.BAS` on that drive |
| `'S2:*.BAS'` | every `.BAS` file on it |

`put` looks for a drive only in its last argument. On Windows, `X:` and `Y:` are also drive letters: with a `\` or `/`
after the colon, `X:\listings\hello.bas`, the address is a path of your computer. `convert` works with files on your computer only: it
refuses a drive of the PC-1600 and names the `put` or `get` command instead. On Windows it takes `X:` and `Y:` for drive
letters. A file on your computer that is really called `S2:` is `./S2:`.

**Patterns.** `*` and `?` work with DOS rules on a floppy side, a host drive and a drive of the PC-1600: `*.BAS`, `G*.*`, `*`; `*.*` also
matches a name without an extension. Sharp-Data-Exchange expands these patterns itself, because the shell can't see
inside a floppy image. Quote them: unquoted, zsh stops with `no matches found` before Sharp-Data-Exchange runs, and
bash passes the pattern on only when no file of your computer matches it. A name to write to takes no pattern.

For files on your computer, the shell expands the pattern: `sde convert ~/tapes/*.wav listings/` gets every WAV as
an input. On Windows, where the command prompt doesn't expand patterns, Sharp-Data-Exchange expands them itself.

The container format is specified in Calc-U-1600's `docs/Floppy-Image-Format.md`; the file system inside a side is
Sharp's.

#### 30.8 The default host drive

`host:` without a path is the host drive of a drive type, from a setting:

| Setting | Drive | Machines |
|---|---|---|
| `host.ce1600f` | CE-1600F | PC-1600 |
| `host.ce140f` | CE-140F | PC-1403, PC-1425, PC-1460, PC-1360, PC-1475 |

- **Which of the two.** When `convert` writes to `host:`, the machine of each file decides, as on the decision
  line. When it reads from `host:`, and for `dir` and `del`, `-d` decides; without it, the only one of the two
  settings that is set, else the first machine of the setting `device` that has a drive.
- **When it applies.** Without the setting, `host:` is the current folder, as a host drive. With the setting, the
  folder must exist; if it doesn't, for example because it is on a disk that isn't mounted, Sharp-Data-Exchange
  stops and writes nothing: `host.ce1600f: ~/pc1600/s3 doesn't exist`.
- A `~` in the value is your home folder.

### 31 Cassette WAV files

The CE-150 (PC-1500, PC-1500A), the CE-1600P (PC-1600 in `MODE 0`) and the CE-126P (PC-1403, PC-1360) save programs to
cassette, and a recording of such a tape is a WAV file. Sharp-Data-Exchange recognizes one by its content wherever it
reads a file, whatever its name. It writes one only with `-f wav`.

**Reading** accepts a recording:

- at any sample rate from 5 kHz, with 8 to 32 bits or floating point, mono or stereo (the louder channel is used);
- quiet, down to about −40 dBFS, noisy, or with its polarity inverted;
- played up to 25 % too fast or too slow, with several percent of wow and flutter.

A file is accepted only when every checksum on the tape matches. A damaged file is reported as a `warning:` with
its position on the tape, never half read.

**Reading supports** BASIC programs and machine code from every machine, the PC-1500's Reserve Area, and the
`PRINT#` data of the PC-1403 and the PC-1360 (kept as a `.tap` tape image). PC-1500 `DAT` and `DEF` files and PC-1600 ASCII and data
files are recognized and reported, not converted.

**Writing** produces phase-continuous tones at the nominal frequencies, with the ROM's own framing, as 16-bit mono
at 48 kHz (`--sample-rate`). The ROMs write a long lead-in tone, about 8 s on the PC-1500; Sharp-Data-Exchange
writes about 2 s (PC-1500, PC-1403, PC-1360) or 3 s (PC-1600), enough for `CLOAD` with the recorder on remote control. `--leader`
sets any length, and `--leader rom` the original one. The tape format follows the machine Sharp-Data-Exchange
decides on. A PC-1600 in `MODE 1` reads PC-1500 tapes, which Sharp-Data-Exchange writes with `-d pc1500`.

### 32 The pocket computer side

`put` and `get` print these commands themselves, for the machine, link and file at hand, unless hints are off. A
`put` only asks for the receiving side of the setup and a `get` only for the sending side.

**PC-1500, PC-1500A with CE-158X.** After each power-on, type `SETDEV U1,CI,CO`
([SETDEV](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#setdev)). Through
Calc-U-1600's emulated CE-158, type `SETCOM 2400` ([SETCOM](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#setcom)) and `SETDEV CI,CO`: it
starts at 300 baud, and 2400 is its maximum.

| | Load, before `sde put` | Save, after `sde get` |
|---|---|---|
| BASIC | [CLOAD](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#cload-rs-232c) | [CSAVE](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#csave-rs-232c) |
| BASIC as text | [CLOADa](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#cloada) | [CSAVEa](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#csavea) |
| Reserve Area | [CLOADr](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#cloadr) | [CSAVEr](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1500-BASIC-Reference.md#csaver) |
| Machine code | `CLOADM` | `CSAVE M <start>,<end>[,<run>]` |
| Variables | `INPUT#` with the variables to load | `PRINT#` |

`CLOADa` takes at most 80 bytes per line once tokenized; a longer line stops it with `ERROR 67`.

**PC-1600, serial.** After each power-on or reset:

```text
SETCOM "COM1:",9600,8,N,1,N,N
INIT "COM1:",1024
OUTSTAT "COM1:"
RCVSTAT "COM1:",28,0
SNDSTAT "COM1:",24,0
```

| | Load, before `sde put` | Save, after `sde get` |
|---|---|---|
| BASIC, tokenized or text | [LOAD](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#load--load) `"COM1:"` | [SAVE](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#save--save) `"COM1:"`, or `SAVE "COM1:",A` as text |
| Machine code | [BLOAD](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#bload--pc-1600) `"COM1:"` | [BSAVE](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#bsave--pc-1600) `"COM1:",#<bank>,<start>,<end>[,<run>]` |

`LOAD "COM1:"` detects whether it gets text or a tokenized program. `LOAD "COM1:",R` runs it afterwards.

What the setup commands do:

| Command | Purpose |
|---|---|
| [SETCOM](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#setcom--pc-1600) `"COM1:",9600,8,N,1,N,N` | 9600 baud, 8 data bits, no parity, 1 stop bit |
| [INIT](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#init--pc-1600) `"COM1:",1024` | a 1024-byte receive buffer (40 bytes after power-on) |
| [OUTSTAT](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#outstat--pc-1600) `"COM1:"` | the PC-1600 drives RTS itself and drops it while its buffer is full |
| [RCVSTAT](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#rcvstat--pc-1600) `"COM1:",28,0` | accept every byte, no timeout |
| [SNDSTAT](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-BASIC-Reference.md#sndstat--pc-1600) `"COM1:",24,0` | send only while CTS is on, no timeout; `28` with `--no-flowcontrol` |

Give both values to `RCVSTAT` and `SNDSTAT`. An omitted value is not "none" but a ROM default: a timeout of about
30 s, after which `LOAD` stops with `ERROR 142`.

**The sde manager.** `BLOAD "COM1:"` loads it into `&D000` to `&D7FF` and starts it. It then reserves 3328 bytes at the
top of the internal RAM, `&E300` to `&EFFF`, through the PC-1600's own allocator for ROM module 3 (`EXROM3`), and moves
there. It accepts commands from `sde` until you press **BREAK**, and it writes files only through the PC-1600's own file
routines. When it ends, it gives the memory back: `MEM` is what it was before.

- BASIC's variables stay. Two-letter variables and arrays that take so much memory that the manager doesn't fit beside
  them are cleared.
- A BASIC program that ends below `&D000` stays. A longer one is damaged, and the manager says so when it starts: type
  `NEW` before you load another.
- If something else has reserved that memory, the manager shows `SDE MANAGER: EXROM3 in use` and ends. To release the
  memory, type `A=0`, then `CALL &02DD,A`. If too many file buffers are in the way, it shows
  `SDE MANAGER: MAXFILES=0`: type that command, then load it again.
- After the start, the manager doesn't use RTS and CTS.

**Tape, any machine.** Connect the audio output to the cassette interface's tape input (the `EAR` plug) and start
with the volume high. Type `CLOAD` (`CLOAD M` for machine code), then press Enter in the terminal. To receive from
the PC-1403 or the PC-1360, connect the `MIC` plug to the audio input, start `sde get -d pc1403` (or `-d pc1360`),
then type
[CSAVE](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1403-BASIC-Reference.md#csave)
([CSAVE M](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1403-BASIC-Reference.md#csave-m) for machine
code, [PRINT#](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1403-BASIC-Reference.md#print-1) for data).

**Starting machine code.** A PC-1500 or PC-1600 program with a run address in its header starts by itself. A tape
can't start a PC-1403 or PC-1360 program, so after a `put` the hints say `To start it, type CALL &XXXX`
([CALL](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1403-BASIC-Reference.md#call)) when the start is
known: from the run address in a `.ce140f.bin` file's header, or from the `.entry` of an `.asm` source. An `.asm` source's `.usage` lines replace that
line on every machine.

### 33 Limits

- **Machines.** The ones [`--device`](#261---device) lists. Those not named as having a disk drive in
  [Connect a PC-1403 or a PC-1360](#6-connect-a-pc-1403-or-a-pc-1360) load tapes only; their machine code is a `CSAVE M` tape image (`.tap`), without a run address, unless you ask for a `.ce140f.bin`. The 15-pin serial ports
  of the PC-1360 and the PC-1460 are not used.
- **Assembly sources** for the PC-1450, PC-1425, PC-1350, PC-2500, PC-1475 and PC-1245 to PC-1255 can't be assembled:
  Calc-U-Asm has no `.machine` for them. Machine code from another assembler converts with `--start-address`.
- **PC-1250, PC-1245 and PC-1253 `PRINT#` tapes** follow the ROM listing; no recording of one was available to check.
- **Windows.** Only the COM ports of USB serial devices are found automatically. For another COM port, give `--port`
  or the setting `port`. Sharp-Data-Exchange expands `*` and `?` in file names itself, because the command prompt
  doesn't.
- **Cassette WAVs.** PC-1500 `DAT` and `DEF` files and PC-1600 ASCII and data files are recognized but not
  converted. A PC-1403 `PRINT#` tape becomes a `.tap` tape image; its values aren't converted to text.
  Big-endian (RIFX), RF64 and compressed WAV files aren't read. A PC-1600 in `MODE 1` writes no tapes of its own.
- **Drives of the PC-1600.** Only over serial and in the emulator, at 9600 baud: about 700 bytes per second on a RAM
  disk; on a floppy, about 180 when storing and 340 when fetching. The drive `S3:`, renaming and formatting aren't
  supported.
- **Disks.** Only Calc-U floppy images (`.floppy.yaml`) and folders. PC-1600 RAM disk card images, raw disk dumps
  and formatting a side (`INIT`) aren't supported, and real 2.5″ disks can't be read.
- **Reserve Area and Variables** exist only behind a CE-158 header, for the PC-1500. Whether the PC-1600 has
  equivalent header types is unknown.
- **PC-1600 tokens.** Unknown two-byte tokens from `E0` up pass through `convert` unchanged.
- **Not planned:** a `terminal` mode, `--add-utils`.

---

## Part IV: Explanation

### 34 Why Sharp-Data-Exchange needs no options

A transfer tool for these machines could ask for everything: the machine, the port, the baud rate, the format, the
header. Most of those answers are already in the file or on the desk. A tokenized program
carries a header that names its machine, a listing that uses `PSET` can only be for the PC-1600, and with one USB
serial cable plugged in there is only one port to use. Asking you to type what the computer can see is a source of
mistakes, not of control.

So Sharp-Data-Exchange decides, and it decides in a way you can follow. Every question starts with all possible
answers, and each piece of evidence may only rule answers out. Evidence never picks an answer by itself; it narrows
the field. This makes the decision order-independent and easy to explain: the decision line names the evidence that
was left standing, and `-v` names what each clue ruled out.

Two rules keep this safe:

- **It never guesses between two answers that fit equally well.** When several machines are left, your setting
  `device` picks one, because that is a statement of your preference, not a guess. If the setting names none of
  them, Sharp-Data-Exchange stops and tells you what would decide. A wrong guess sends a program to a machine that
  can't load it, or plays a tape through the wrong speakers; an error costs you one more word on the command line.
- **What you type wins, but it can't overrule a fact.** `-d pc1600` beats every clue. It doesn't beat a PC-1500
  header, because then one of the two is wrong, and sending the file would only move the error to the pocket
  computer, where it is harder to read.

Clues are weaker than they look, and that shapes which ones count. Lower case, for example, says nothing about the
machine: keywords are typed in upper case on every Sharp machine, and lower case in a string only rules out machines
that can't show it. The CPU guess for bare machine code is a heuristic, which is why it is off by default. The
keyword clue is strong in one direction only: a PC-1600 keyword proves PC-1600, but the absence of one proves
nothing, because the PC-1600 knows almost every PC-1500 keyword.

The result is a tool that does the right thing with no options for one machine and one cable, and that needs one
setting, `device` or a port assigned to each machine, for a desk with several.

### 35 Why some options are not settings

Every option can be stored as a setting, so that a setup with a cable without handshake lines, or a liking for
CR LF line ends, never has to be typed again. Six options are the exception: `--start-address`, `--run-address`,
`--raw`, `--force`, `--name` and `-I`.

Each of them describes one file, not your setup. A load address is right for one program and wrong for every other.
`--raw` sends bytes without a header, which is what you want for an odd file and harmful for the next listing.
`--force` replaces a file on a disk; as a default, it would replace files without asking, every time. A forgotten
setting of this kind would do damage silently, long after you set it. An option on the command line does its work
once and is gone.

### 36 Why put and get send and convert converts

`put` and `get` are named from your computer's side: **put** sends a file to the pocket computer, **get** takes one
from it. On the pocket computer, `put` pairs with a load command (`CLOAD`, `LOAD`) and `get` with a save command
(`CSAVE`, `SAVE`).

Each of them attaches to a data stream: the bytes on a serial line with their header, or the sound of a tape on an
audio cable. `put` takes a file, converts it into the stream the chosen machine and link expect, and sends it. `get`
reads the stream, takes it apart and converts it into a file. Every conversion that `convert` knows is available on
the way, which is why `put` tokenizes a listing, decodes a tape it is given, and why `get -f wav` belongs to `get`.

```mermaid
flowchart LR
    F["file"] -- "convert" --> S["data stream:<br/>serial bytes or<br/>tape sound"]
    S -- "sent by put" --> P["the other end"]
    P -- "received by get" --> S2["data stream"]
    S2 -- "convert" --> G["file"]
```

What sits at the other end doesn't matter to the stream: a pocket computer, the Calc-U-1600 emulator, or a
microcontroller that answers like one. The hints still name a machine, because someone has to type the right load
or save command on it, and that command depends on the machine and the link.

`convert` attaches to no stream. It reads files and writes files, and that includes the files inside a floppy image
or a host drive. Those were once the job of `put` and `get` as well, because a disk is where a pocket computer keeps
its files. But nothing is sent there: the emulator reads the folder or the image later, on its own. Treating a disk
as a location of `convert` gives one rule. A plain folder takes the files in your computer's form. `host:` and a
floppy side take them in the form the pocket computer's ROM writes, with its 8.3 names, its tokenized `NAME.BAS`
and its `1A` at the end of a text file.

The same reasoning makes `sde get tape.wav` an error that points to `sde convert tape.wav`. A recording on your disk
isn't something to receive; it is a file, and getting the programs out of it is a conversion.

### 37 Why the PC-1600 transfer waits for RTS/CTS

The PC-1600 receives into a buffer and digests the data while more arrives. If the sender is faster than `LOAD`,
the buffer overflows and bytes are lost. There are two ways to prevent that: send slowly enough that the PC-1600
always keeps up, or let the PC-1600 say when it is ready.

Sharp-Data-Exchange uses the second way by default. With `OUTSTAT "COM1:"`, the PC-1600 drives its RTS line itself
and drops it while its buffer is full. The cable crosses RTS to your computer's CTS, and Sharp-Data-Exchange sends
only while CTS is on. The transfer runs at the full 9600 baud and never overruns. The same works the other way:
`SNDSTAT "COM1:",24,0` makes the PC-1600 send only while its CTS, which carries your computer's RTS, is on.

The cost is that a broken handshake doesn't produce an error. With no timeout (`RCVSTAT "COM1:",28,0`), a PC-1600
that never sees the data waits in `LOAD` forever, and Sharp-Data-Exchange, seeing CTS never come on, gives up after
5 s without progress and says so. The timeout is left out so that `LOAD` waits as long as you need before you press
Enter. With the ROM's default of about 30 s, a slow start ends in `ERROR 142`.

The handshake only says that the PC-1600's buffer has room, not that a program is reading it. If the PC-1600 isn't in
`LOAD`, `put` can send the whole file and report `Sent …`, although nothing was loaded.

A cable without RTS and CTS wires, or the emulator's socket, which has no handshake lines, gets the first way:
`--no-flowcontrol` paces the bytes so that the PC-1600 keeps up without help. That is slower. The PC-1500 is
always paced, in Calc-U-1600 at the 2400 baud of its CE-158.

### 38 Why the extension doesn't say what a file holds

A cassette has no extension. One tape can hold a BASIC program, then machine code, then a Reserve Area, and the
label on the box says nothing reliable about any of them. A Sharp floppy is no different: `SAVE "X:GAME.BAS"`
writes a tokenized program, `SAVE "X:GAME.BAS",A` a listing, and `BSAVE` puts machine code under any name you like.
The pocket computer doesn't care. `LOAD` reads the file's first byte: `FF` starts a header, and the header says
what follows; anything else is text.

Files on your computer inherit this. The same program travels under different names, and the same name covers
different contents:

- **A complete program** carries everything a machine needs to load it: what it is, how long it is and, for machine
  code, where it goes. Tokenized BASIC with a header (`.bbas`), machine code with a header (`.bin`), a tape image
  (`.tap`) and a disk file are such programs. They are equivalent: each wraps the same payload, and
  Sharp-Data-Exchange turns one into another without loss. The tape image adds the name and the checksums the tape
  carried.
- **A bare payload** carries only the bytes. A `.bin` without a header may be machine code, a font, a ROM dump or a
  table of numbers; only you know which, and where it goes. That is why `--start-address` exists.
- **`.bas` is two things.** A listing is text, and a PC-1600 or PC-1403 disk saves tokenized BASIC as `NAME.BAS`
  too, so a `.bas` copied off a disk is a complete program behind a header, not text.

So the extension is a guess, and the content decides. Sharp-Data-Exchange reads every file the way the pocket
computer does: it looks for a header, a tape signal or numbered lines, and takes the extension only as the first
thing to check ([What the file is](#282-what-the-file-is)). When the content contradicts the name, the content
wins, and the decision line says so. A tool that trusted the extension would tokenize a tokenized program, or send
a listing as machine code; the pocket computer would load it without complaint and crash.

When Sharp-Data-Exchange names a file itself, it uses one extension per kind ([Files](#29-files)), so
that the files it writes say what they hold. It can't make the files you bring do the same.

---

## Appendices

### A Troubleshooting

| Problem | What to do |
|---|---|
| `no USB serial port is plugged in (get never listens on the audio input without -d)` | No cable found: plug it in, or give `--port`. For a PC-1403, use `sde get -d pc1403`. |
| `2 serial ports are plugged in (…), and none is assigned to the PC-1600. Name one: …` | Several cables, none assigned: give `--port`, or assign them once with `sde config pick pc1600.port` ([Settings for one computer](#273-settings-for-one-computer)). |
| `the PC-1600 can't be reached: serial: no USB serial port is plugged in; emulator: … doesn't exist …` | Neither link is there: plug in the cable, or start Calc-U-1600 with the machine running ([Connect the Calc-U-1600 emulator](#7-connect-the-calc-u-1600-emulator)). |
| `several pocket computers fit (…), and the setting device (…) names none of them` | Nothing in the file tells the machines apart: give `-d`, or add the machines to `device` ([Which pocket computer](#283-which-pocket-computer)). |
| The program went to the wrong machine | The file fits several machines and `device` preferred another: give `-d`, or change `device`. `-v` shows what each clue ruled out. |
| A listing goes to the PC-1403 with `(setting device)` | No serial cable or emulator is there, so only the audio link is left, which the PC-1403 and the PC-1360 share: plug in the cable, start the emulator, or give `-d`. |
| `--run-address doesn't fit a PC-1403 tape: add the header with sde convert -d pc1403 -f binary first` | A tape of the PC-1403, the PC-1360 or the PC-1401 has no run address: write a `.ce140f.bin` with `convert` ([Move machine code](#10-move-machine-code)), then put that. |
| `the file is for the PC-1500 (…), but -d says PC-1600` | `-d` contradicts the header: leave `-d` out, or convert the listing for the other machine. |
| `no pocket computer fits: …` | The clues rule out every machine, for example a PC-1403 character in a PC-1600 program: give `-d`, or fix the listing. |
| `the audio output "…" (setting audio.output) is not connected. Connected: …` | The chosen output is unplugged: connect it, or choose again with `sde config pick audio.output`. |
| `headerless machine-language input needs --start-address (or --raw to send it completely unmodified)` | The file has no header: give `--start-address` ([Move machine code](#10-move-machine-code)), or `--raw` to send the bytes as they are. |
| `… can't be put on a PC-1403 tape (machine code needs --start-address)` | The same, for the PC-1403: give `--start-address`. |
| `… has no header and is not a BASIC listing (unrecognized content). To add a machine-language header, …` | `convert` got bare bytes: give `--start-address`. |
| `<n> bytes not sent: the PC-1600 never raised CTS. …` | The handshake never came: check `OUTSTAT "COM1:"`, that the PC-1600 waits in `LOAD "COM1:"`, and the RTS and CTS wires (crossed and inverted), or use `--no-flowcontrol`. |
| `SAVE "COM1:"` hangs on the PC-1600 while `sde get` waits | CTS never comes on: check the RTS and CTS wires. Without them, press **BREAK**, type `SNDSTAT "COM1:",28,0` and use `sde get --no-flowcontrol`. |
| `ERROR 112` on the PC-1600 during `LOAD "COM1:"`, with a program that is fine | Bytes were lost on the way. Unplug the USB/UART adapter from your computer, plug it in again, repeat the set-up lines and `LOAD "COM1:"`, and send the file again. |
| `ERROR 142` on the PC-1600 | A receive error, or the `RCVSTAT` timeout: type `RCVSTAT "COM1:",28,0` (no timeout), and fix the cable or use `--no-flowcontrol` ([Why the PC-1600 transfer waits for RTS/CTS](#37-why-the-pc-1600-transfer-waits-for-rtscts)). |
| The PC-1600 serial port stops responding | Its setup is gone: type the five setup lines again ([The pocket computer side](#32-the-pocket-computer-side)). |
| `ERROR 67` on the PC-1500 with `CLOADa` | A line is longer than 80 bytes tokenized: send it tokenized, without `-f ascii`, and type `CLOAD`. |
| `ERROR 61` on the PC-1500 | The header doesn't match: the file has no CE-158 header, or `CLOAD "NAME"` names another file. Send files with `sde put`, which adds the header. |
| Machine code loads with `CLOAD` but doesn't run | `CLOAD` loads only BASIC: use `CLOADM`. To receive machine code, save it with `CSAVE M <start>,<end>`. |
| Data is garbled or incomplete from a PC-1500 | Sharp-Data-Exchange already paces the bytes (1 ms each, 300 ms after the header): check the USB cable and the CE-158X. |
| `WARNING: the file came from a PC-1600 (…), but the port was opened for the PC-1500 (19200 baud); if it is garbled, give -d` | The port isn't assigned to the machine that sent: give `-d`, or assign the port. |
| `no Sharp Pocket Interface is plugged in` | `sde printer` or `sde drive` found no interface: plug it in. A cable for a PC-1600 is not one. |
| `the sde manager didn't start on the PC-1600. …` | Its display says why: `EXROM3 in use` or `MAXFILES=0` ([The pocket computer side](#32-the-pocket-computer-side)). If it says nothing, `BLOAD "COM1:"` wasn't waiting: type it before you press Enter. |
| `the sde manager on the PC-1600 doesn't answer` | The connection broke, or the PC-1600 is off: check the cable and repeat the command. |
| `the connection to the PC-1600 was interrupted for too long, …` | Nothing reached the manager for 10 s, so it closed the file, and deleted it if it was being stored: repeat the command. |
| `the sde manager was ended with BREAK on the PC-1600` | The incomplete file is deleted. Repeat the command; `sde` sends the manager again. |
| `S2: has no module or disk, or it isn't formatted` | Format it: `INIT "S2:","F"` for a RAM disk. This erases what is on it. |
| `S2: has 1024 bytes free, but the files need 31232` | Nothing was stored. Delete files with `sde del`, or send fewer. |
| `S2: is full, or its directory is` | A RAM disk holds a limited number of files, however small they are: delete some. |
| `S1:, S2:, X: and Y: are drives of the PC-1600, not of the PC-1403` | `-d` names another machine: leave it out. |
| `ERROR 8` on the PC-1403 with `sde drive`, and `Not found: …` in the terminal | The file isn't on the disk named in `Serving … on X:`. Serve the right one, for example `sde drive host:.:` for the current folder. |
| `the firmware of the Sharp Pocket Interface (0.1.0) has no disk drive yet: update it` | The interface can only print: load its current firmware, or use a tape with `--set pc1403.link=audio`. |
| The PC-1403 doesn't load the tape | Check that the cable is in the CE-126P's tape input (the `EAR` plug), raise the volume, and start `CLOAD` before you press Enter. Choose the output with `sde config pick audio.output`. |
| `sde get -d pc1403` waits, warns about the level, or stops with a checksum error | Check the `MIC` plug is in the audio input and that input's volume is at its maximum. If the signal clips, lower it. A checksum error means a disturbed signal: check the plug, keep the cable away from power supplies, and try again. `-v` prints the level. |
| ``… is a tape recording: `get` moves files from the pocket computer. …`` | A WAV file is converted, not received: use `sde convert tape.wav`. |
| `the PC-1500 has no disk drive: floppy images and host drives are for the PC-1600, the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475` | The file or `-d` is for the PC-1500 (or another machine without a drive, which the message names then): give `-d pc1600`, `-d pc1403` or `-d pc1360` for a listing; PC-1500 machine code can't go on a disk. |
| `… already exists (use --force to replace it)` | A file of that name is on the disk: add `--force`, or give another name after the side. |
| `put takes one file; 3 were given` | The shell expanded a pattern to several files: send them one at a time, or name a drive of the PC-1600 as the last argument ([Manage files on the PC-1600's drives](#14-manage-files-on-the-pc-1600s-drives)). To store several files on a disk, use `sde convert` ([Store files on a floppy image](#12-store-files-on-a-floppy-image)). |
| `floppy images and host drives are written with convert: sde convert …` | `put` and `get` only talk to the pocket computer: type the `sde convert` command the message names. |
| `S2: is a drive of the PC-1600, and convert only works with files on your computer: …` | `convert` never connects to a pocket computer: type the `sde put` or `sde get` command the message names. |
| `zsh: no matches found: Progs.floppy.yaml:0:*.BAS` | The shell tried to expand the pattern: quote it, `'Progs.floppy.yaml:0:*.BAS'` ([Addresses](#307-addresses)). |
| `… could be text or bytes without a header: give -f ascii or -f binary` | Sharp-Data-Exchange can't tell: say which it is. |
| `… is already text in your computer's form; nothing to convert` | `convert` of a text file to your computer: give a floppy side or a host drive as the location instead. |
| `put` stops with a decoding error on a WAV | The recording is damaged where the message says: record it again, or take the files that survived with `sde convert tape.wav` ([Digitize an old cassette](#16-digitize-an-old-cassette)). |
| `invalid file name "…": name longer than 8 characters; rename it to an 8.3 name (NAME.EXT) first` | Disks take 8.3 names: rename the file. |
| Changes to a floppy image are gone | The emulator wrote its copy back: eject the disk in the emulator before you change the image. |
| ``the source has no `.machine`, so there is no loadable file to write; nothing written`` | Add `.machine` to the source, or assemble it with `cuasm` and add a header with `sde convert --start-address`. |
| `-d does not apply to an assembly source (its .machine decides)` | Remove the option; change the source instead. |
| `an assembly source is stored as text; add -f binary to assemble it` | `--start-address` and `--run-address` change the program's header: on a floppy side or a host drive they need `-f binary`. |
| `` `sde config` asks questions and needs a terminal `` | The setup can't run in a script: use `sde config set`. |
| `host.ce1600f: ~/pc1600/s3 doesn't exist` | The default host drive in the setting isn't there: mount the disk it is on, create the folder, or change the setting with `sde config set host.ce1600f <folder>` ([The default host drive](#308-the-default-host-drive)). |
| `-y/--yes is gone: --no-hints sends at once, …` | Use `--no-hints`, or `sde config set hints false` for good. |
| `WARNING: ~/.sderc: yes is now hints (the reverse): …` | The file has the old key: run the two commands the warning names. |
| `there is no --help: help is a word. Try 'sde help'.` | Type `sde help`, or `sde <command> help`. |
| `output hello.bas has extension .bas but this conversion produces .bbas` | The output's extension doesn't fit: leave the output out, or give a name with the right extension. |
| `machine language cannot be converted to ASCII; use --format binary` | `-f ascii` with machine code: leave it out. |
| `--raw requires an explicit output file` | Give a file name to `sde get --raw`. |
| `--no-flowcontrol only applies to --device pc1600` | Only the PC-1600 uses RTS/CTS: leave it out. |
| `--name, --sample-rate and --leader only apply with -f wav` | Add `-f wav`, or leave the tape options out. |

### B Coming from another tool

**SharpDataExchangeJava.** Sharp-Data-Exchange replaces the Java tool and needs no Java runtime. `convert` writes the
same bytes as the Java tool on its test files, except the CE-158 header's name field, which Sharp-Data-Exchange
writes in upper case. Sharp-Data-Exchange finds the machine and the port by itself; `-d` and `--port` remain for
when it can't. Its settings are in `~/.sderc`.

**PocketTools.** Sharp-Data-Exchange's tape image (`.tap`) holds the same bytes as `bin2wav --tap`, and its bare
program lines (`.img`) are what `bas2img` writes. The tokenizer differs in places:
Sharp-Data-Exchange follows the PC-1403's ROM, while `bas2img` has its own abbreviation table and drops the space
after `REM`. `sde convert -f wav` takes the place of `bin2wav`, and
`sde convert tape.wav` the place of `wav2bin` (`sde convert -f tap tape.wav` of `wav2bin --type=tap`).

### C Words used in this manual

| Word | Meaning |
|---|---|
| bare program lines | tokenized BASIC lines without a header, as the PC-1403 or PC-1360 stores them in memory (`.img`) |
| CE-126P | the printer and cassette interface of the PC-1403, the PC-1360 and their relatives |
| CE-140F | the floppy drive of the PC-1403, the PC-1425, the PC-1460, the PC-1360 and the PC-1475; in Calc-U-1403 it uses floppy images |
| CE-150 | the PC-1500's printer and cassette interface |
| CE-158, CE-158X | the PC-1500's serial interface; the CE-158X is a modern one with a USB port |
| CE-1600F | the PC-1600's floppy drive; in Calc-U-1600 it uses floppy images |
| CE-1600P | the PC-1600's printer and cassette interface |
| clue | evidence that can only rule machines out: keywords, characters, structure, ports, CPU |
| data stream | what travels between your computer and the pocket computer: serial bytes with a header, or the sound of a tape |
| decision line | the line `put` prints for each file, and `convert` for each file it stores on a disk: what it is, for which machine, how it was found, and where it goes |
| emulator socket | a file in Calc-U-1600's folder through which Sharp-Data-Exchange talks to an emulated serial interface |
| floppy image | a file `<name>.floppy.yaml` that holds the disk of the Calc-U emulators' floppy drive, sides `0` and `1` |
| header | the bytes in front of a program that name its type, length and, for machine code, its addresses |
| hints | what `put` and `get` print about setting up, connecting and typing on the pocket computer |
| host drive | a folder on your computer that an emulator uses as a drive; written `host:<folder>:`, or `host:` for the one in the settings |
| lead-in | the steady tone at the start of each file on a tape |
| link | the way to a machine: serial, emulator, audio or the Sharp Pocket Interface |
| listing | a BASIC program as text, one numbered line per line |
| loadable file | the file a machine loads: the program's bytes with the header or tape framing of its `.machine` |
| location | where `convert` writes: a folder, a floppy side or a host drive |
| sde manager | the program Sharp-Data-Exchange sends to a PC-1600 to reach the files on its drives |
| Reserve Area | the PC-1500's programmable keys and their labels (SDAR) |
| tape image | a file's bytes as the machine records them on tape, checksums included, without the sound (`.tap`) |
| tokenize | turn a listing into the form the machine stores: keywords as one- or two-byte tokens |
