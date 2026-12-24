# Sharp-Data-Exchange GUI design

A design for a desktop GUI around `sde` and the `sharpdx` library, made in Claude Design.
It has two screens, Convert and Put · Get, each in a light and a dark version, and in light
only so far the Settings dialog and Put · Get's transfer states. The GUI is built with Qt 6 Widgets. The look follows the Calc-U-1600 site (calc-u.org/1600).

**Next step: one screen.** [Transfer.md](Transfer.md) describes the Transfer screen (From · Channel · To,
D35 to D37) that replaces Convert and Put · Get; its sources are in `source/transfer/` (no screenshots
yet). The sections below on Convert and Put · Get still hold for what Transfer takes over from them:
the conversions offered, the addresses, the target list, the transfer states, Settings and SharpManager.

[Specification.md](Specification.md) holds the decisions (D1, D2, …) and wins where the two
differ. This text follows them; the screenshots and the sources (2026-12-19, with D25 to D30) still show:

- the key bar always (D1)
- file names on the conversions (D32)
- "Replace existing files" switched on (D10)
- no run address for any tape (D18), and "Add header" for the PC-1401 and PC-1421 (D19)
- `cp …` as the command of "Copy unchanged" (D17)
- no Cancel button in Put · Get (D14)
- the line "Uses a temporary drive folder, emptied after Stop" in Put · Get, which the GUI does not
  show (see SharpManager)
- in `put-get-dark.png` and `put-get-dark.dc.html`, the earlier layout of Put · Get; `put-get-light` has
  the one of D33

The live canvas, clickable in Play: https://claude.ai/artifact/SdgZtNi6suswjHkqnMrttE
(private to its owner).

## What is here

| Path | What it is |
|---|---|
| `screenshots/convert-light.png`, `convert-dark.png` | Convert: `mon.asm` assembled into `~/pc1600/s3` with host drive rules on, `invaders-v2.bas` marked unreadable |
| `screenshots/convert-sharpmanager-light.png`, `-dark.png` | Convert, SharpManager drive: `~/sharp/progs` served as drive X: with "Convert on the fly", two files saved by the PC-1403 |
| `screenshots/put-get-light.png` | Put · Get (D33): `globe.bas` picked in `~/sharp/progs`, sent tokenized to a PC-1600 over serial |
| `screenshots/put-get-dark.png` | Put · Get in its earlier layout: `hello.bas` to a PC-1403 through SharpManager's floppy drive |
| `screenshots/settings-light.png` | Settings, page Machines: order of preference, links and port per machine, detection |
| `screenshots/put-get-states-light.png` | Put · Get's Transfer box running, receiving a tape, finished, cancelled, and failed twice |
| `source/*.dc.html` | The screens as Claude Design components. Markup, and the behaviour as plain JavaScript in the `class Component` script at the end of each file. They need the Design runtime (`support.js`, not included) to render; read them as a specification |
| `tokens.css` | Colours (light and dark), fonts, buttons, keycaps, the LCD panel |
| `images/pc*.webp` | Faceplates, 900 px wide, made from Calc-U's faceplates (`calc-u-1403/faceplate/`, `calc-u-1600/frontends/qt6/resources/faceplates/`) |

`convert-light.png` is half size. The file lists, sizes, ports and
addresses in the sources are sample data. The real decisions belong to the library
(`crates/sharpdx`) and the rules in `docs/manual.md`, "How Sharp-Data-Exchange decides". The GUI
should ask the library, not repeat its rules.

## Look

- The window (D25): menu bar, a mode toolbar (Convert, Put, Get) in the band colour, group boxes, a
  status bar with the state of each link. Only what a Qt style sheet can draw: no texture, no shadows.
- Light: an aluminium ground, panels in a lighter grey, the brown display band for
  the header, the column heads and the key bar (shown only with Norton Commander keys on).
- Dark: the ground and panels take the band's dark brown. Only colours change; the
  orange accent, the green LCD panels, the keycaps and the band stay. Follow the system
  setting (`prefers-color-scheme` in `tokens.css`).
- Type: Archivo for text, upper case and letter-spaced for headings and buttons; IBM Plex
  Mono for file names, commands and LCD text; Barlow Condensed for keycaps.
- The orange accent marks the main action, the selection and the target side. Your
  computer's side has a brown top edge, the pocket computer's side an orange one.
- Decision lines, commands, setup lines and logs are shown in green LCD panels.
- No control moves because another came or went: what does not apply is shown disabled,
  with the reason as its tooltip.
- Menus, file pickers, message dialogs, text fields, drop-downs, checkboxes and scroll bars
  are the platform's own (D6).

## Convert: source, converter, target

Three panels. The **source** and the **target** each choose a location: Folder or Floppy image (one
side), the folder from a drop-down of recent folders. A target folder has the checkbox **Host drive
rules**: files are stored as the pocket computer saves them, and the command uses `host:<folder>:`.
Picking the folder named in `host.ce1600f` or `host.ce140f` ticks it; a floppy image always uses
these rules (D26). The source has no such checkbox: its files are read by content (D28). The
**converter** between them shows only what fits the files selected in the source. A click toggles
a file and leaves the others selected, Shift-click adds a range (D9).

**Swap** (button on the converter's frame, Ctrl+U) exchanges source and target and clears the
selection. A host-drive target becomes a plain source folder; the new target gets the checkbox
ticked if it is the host-drive folder.

The converter's first row chooses the method: **Convert files** (below) or **SharpManager drive**
(version 2, see SharpManager).

### Conversions offered

Examples: the library reports what can be done with each file, including kinds not listed here (D24).

From the first selected file's kind and the two locations; with several files selected,
only the conversions that fit all of them, then the copy entry, always last.

| Source → target | File kind | Conversions |
|---|---|---|
| folder → folder | BASIC listing | Tokenize, Make tape, Tape image, Bare lines |
| | tokenized program | List, Make tape, Tape image |
| | assembly source | Assemble (PC-1401, PC-1402, PC-1421: a `.tap`), Make tape |
| | bytes without header | Add header (not for the PC-1401, PC-1402, PC-1421), Make tape, Tape image |
| | cassette WAV | Decode tape, Re-encode, Tape image |
| | text | (only the copy) |
| | last entry | Copy unchanged |
| folder → disk | BASIC listing | Store as SAVE (tokenized `NAME.BAS`), Store as SAVE …,A (text) |
| | assembly source | Assemble (`NAME.BIN`, as BSAVE / SAVE M writes it), Store as Sharp text |
| | bytes without header | Store as BSAVE |
| | cassette WAV | Decode onto the disk |
| | text | Store as Sharp text (CR LF, final `1A`) |
| | last entry | Copy bytes as they are (`--raw`) |
| folder → folder | disk-form files: tokenized program with header | List, Make tape, Tape image |
| | Sharp text (CR LF, `1A`) | Your computer's text |
| | machine code with header | Strip header (`.pure.bin`), Make tape |
| folder → host drive | disk-form files | Store unchanged |
| disk → folder | tokenized program | List, Keep as stored |
| | Sharp text | Your computer's text (own line ends, no `1A`) |
| | machine code | Keep as stored |
| | last entry | Copy bytes as they are (`--raw`) |
| disk → disk | any | Copy as stored |

A bar above the boxes shows the source format → the target format. Each box names its
result (`.bas`, `.wav`, `NAME.BIN`, …).

### The pocket computer in the converter

- It shows the faceplate of the machine that decides the conversion and why: a header, a
  tape signal, `.machine`, a keyword (`PSET`), "setting device" or "your choice".
- The drop-down is enabled only when the files fit several machines (a listing with only
  common keywords, bare bytes). It lists only those machines. A machine picked there adds
  `-d` to the command.
- A file that fits several machines follows a selected file whose machine is fixed.
  Files for different machines show one faceplate each (up to three) and say which file
  goes where.
- The machine does not depend on the target. The target depends on the machine: if any
  selected file is for a machine without a disk drive (PC-1500, PC-1401, PC-1402, PC-1421), the
  target's Floppy image and Host drive are disabled, with "The PC-1500 has no disk drive"
  as the tooltip. A disk target chosen earlier falls back to Folder and comes back when
  the selection allows it.

### Load address and run address

Two fields, `--start-address` (load) and `--run-address` (run), always present:

| Target format | Load | Run |
|---|---|---|
| header file (Assemble, Add header, BSAVE, Assemble onto a disk) | on | on |
| tape of a PC-1500 or PC-1600 | on | on |
| tape of any other machine, and Assemble to a `.tap` | on | off: its tape holds no run address |
| anything else | off | off |

The library gives this rule; the GUI does not hold it (D18).

- For an `.asm` source both are pre-filled from `.org` and `.entry` and can be changed. Only the
  target's header changes, not the source and not the code. A changed field stands out as a
  warning, and the note under it says "Overrides passes.asm (…)" (D12).
- For bytes without a header the load address is required, the run address optional.
- With several machine-code files selected both are off ("each keeps its own").

### Target list and summary

- The target lists its files plus the results to come, marked **new**, **replaces** or
  **refused** (a name that is not 8.3 on a disk, or an existing file while "Replace existing
  files" is off, the default).
- An LCD note above the list states the target's form (your computer's form, or "as the
  ROM saves them") or why the disk targets are off.
- With host drive rules on, a file already there whose name is not 8.3 is marked **unreadable**,
  with a warning box under the list: the pocket computer cannot see it (D27).
- "What will happen" ("What happened" after the conversion) shows one decision line per file, in `sde`'s wording, and the
  equivalent `sde convert …` command with a Copy button. The command leaves out refused files.
  "Copy unchanged" has no command.
- Shortcuts are the platform's own. With Norton Commander keys on, the key bar appears: Space
  select, F3 info, F5 convert, Ctrl+U swap, F6 rename, F8 delete, Tab source / target, F9
  settings (D1).

## Put · Get

Put (send) and Get (receive) are a toggle in the toolbar. Three panels side by side, the Transfer row
under them (D33):

- **File to send (Put) / Save to (Get):** a folder picker and the folder's listing with Name, Holds,
  Size and For, like the source in Convert. Put picks one file with a click: a selected row, no
  checkboxes (D23). Get lists the folder it saves to, the arriving file on top ("LANDER.bas, arrives
  here"), and a File name field (empty: the name in the header).
- **Channel:** the conversion and the link together, like the converter in Convert.
  - At the top what goes where: "BASIC listing → PC-1600" (Get: "PC-1600 ← listing").
  - The links, two by two: serial cable, Calc-U-1600, cassette (audio), SharpManager (version 2), each
    with its state. A link the machine does not have is disabled, the reason as its tooltip. Under
    them the link's settings (a QStackedWidget page): port and RTS/CTS, socket folder, audio device, or
    SharpManager's mode.
  - **Send as** (Put), boxes that depend on the file, as the library offers them (D24):

    | The file is | Send as |
    |---|---|
    | a BASIC listing | **Tokenized** (default), or As text (`-f ascii`: serial and emulator only; off on a tape) |
    | a tokenized program, a tape image | As it is |
    | an assembly source | Assemble, with load and run address from the source, editable (D12) |
    | machine code with a header | As it is, addresses from the header, editable |
    | bytes without a header | Add a header (needs the load address; Send is off until it is given), or Bytes as they are (`--raw`; not on a tape or a disk) |
    | a cassette WAV | Decode, then send (over audio: play a fresh tape) |
    | text | Sharp text (PC-1600, serial or emulator only) |

    On SharpManager's drive, a listing is stored tokenized (as SAVE writes it) or as text (as SAVE …,A
    writes it).
  - **Write as** (Get): listing you can edit (`.bas`; machine code always keeps its header, `.bin`), as
    received with header (`.bbas`, `.tap` for the PC-1403 and PC-1360), or cassette recording
    (`.wav`). Over SharpManager's printer: the printout as text.
- **Pocket computer:** the faceplate, the machine (a drop-down where the file fits several machines,
  or for Get over audio; else fixed, with how it was found), and the steps to type on it. The load or
  save command follows machine, link and form: `LOAD "COM1:"`, `BLOAD "COM1:"` (PC-1600), `CLOAD`,
  `CLOADa`, `CLOADM` (PC-1500 over the CE-158), `CLOAD`, `CLOAD M` (tape), `LOAD "X:NAME.BAS"`
  (SharpManager's drive).
- **Transfer:** the decision line, which names the form ("… → tokenized → serial (cu.usbserial-…)"),
  the progress bar, and Send / Dry run / Show command. The button reads "Send 1,104 bytes", "Play
  tape", "Serve drive X:", "Start listening" or "Capture printer".
- A running transfer has a Cancel button. A cancelled Get writes no file (D14).

### Transfer states

`put-get-states-light.png` shows only the Transfer box; the rest of the window stays as drawn.
While a transfer runs, the File, Channel and Pocket computer boxes and the mode toolbar are
disabled, and closing the window asks first. Each state ends with its status bar line.

- **Running:** log, progress in bytes, Cancel (D14).
- **Receiving a tape:** three phases (lead-in, header, data blocks), the input level, then decoding.
- **Finished:** the result; for machine code the line to start it (`CALL &…`) with Copy.
- **Send cancelled:** a warning that the pocket computer may still be waiting (press BREAK).
- **Failed:** the cause and what to check, for example no CTS from the PC-1600, or a checksum
  error on a tape. Nothing half-received is saved.

## Settings

A Qt dialog with a sidebar: General, Machines, Links and devices, Folders, Keyboard (all five are
in the source; the screenshot shows Machines). Every value is marked with where it comes from:

- **SDERC:** in `~/.sderc`, shared with `sde` (`sde config list` shows the same origin)
- **a machine's name:** stored for that machine only (`pc1600.port`, `pc1600.link`); also an orange edge
- **BUILT-IN:** the default, not stored
- **GUI:** this app only (appearance, recent folders, keys)

A changed value has a reset button. The pages:

- **Machines:** the order of preference (`device`), a list to drag with faceplates, where an
  unticked machine is never picked by itself; links in order, serial port and RTS/CTS per machine;
  the detection clues.
- **Links and devices:** the serial ports plugged in and the machine each belongs to; audio output
  (with a test tone) and input (with its level); the Calc-U-1600 socket folder; SharpManager's
  interface and the drive folder for Put · Get (temporary by default).
- **Folders:** the host-drive folders for the CE-1600F and the CE-140F (choosing one as a target
  ticks "Host drive rules"), and recent folders.
- **Keyboard:** the platform's own shortcuts or the Norton Commander keys (D1).

Which links, ports and drives a machine has comes from `sde`, not from the GUI: the rows in the
mock are sample data (the PC-1360, for one, can have a floppy drive).

## SharpManager (version 2)

[SharpManager](https://github.com/codaris/SharpManager) is an Arduino interface for the PC-1401 and
PC-1403 with a Windows app: it emulates the CE-140F floppy drive (a folder as the disk) and the CE-126P
cassette and printer. `sde` and this GUI are to replace the Windows app. The design shows it as a mock,
marked "v2 preview"; neither `sde` nor the library can use it yet.

- **Put · Get:** a fourth channel, with the modes Floppy drive (CE-140F), Cassette (CE-126P, sends a
  `.tap`) and Printer (CE-126P, Get only). The pocket computer, the file and the steps follow it
  (`LOAD "X:HELLO.BAS"`, `CLOAD`, `LLIST`); "Show command" is off.
- **Convert:** a second method, "SharpManager drive". The source folder (or floppy image) is served as
  drive X: until Stop; the target shows a PC-1403. Names that are not 8.3 are marked unreadable in the
  source. "Convert on the fly" serves files under their own names in the form the PC-1403 loads
  (listings tokenized, text in the Sharp form) and converts files it saves back once it has closed
  them; when exactly that happens is still open (O19). It is off for a floppy image.

The line "Uses a temporary drive folder, emptied after Stop" in Put · Get is not to be taken literally:
the GUI does not show it. It is a note for the implementer. Put and Get through the drive need a folder
that holds the one file being sent or receives the file being saved; think about where it lives (a
setting, by default a new folder in the system's temporary directory), that Stop empties it, and that a
folder left over after a crash is removed at the next start.

## Not in `sde` today

These are in the design but `sde` 1.2.0 does not do them yet. The other conversions in the table
above worked in a trial with PC-1500 and PC-1600 files, folders and host drives; floppy images were not tried.

1. **Overriding an `.asm` source's addresses.** `--start-address` with an `.asm` input is
   an error (D12, D17).
2. **A tape from an `.asm` source.** `sde convert X.asm -f wav` is an error; only `put`
   can play one (D17).
3. **Assembling onto a floppy side or host drive.** An `.asm` file is stored there as text,
   and `-f binary` is an error (D17).
4. **A preview of convert.** There is no `sde convert --dry-run` (D5).
5. **Progress and cancel for transfers** (D14).
6. **No header file for the PC-1401, PC-1402 and PC-1421.** `sde` still writes a `.ce140f.bin`
   for them (D19, D21).
7. **SharpManager,** as a channel of Put · Get and as drive X: in Convert (version 2).
