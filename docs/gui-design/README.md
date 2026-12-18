# Sharp-Data-Exchange GUI design

A design for a desktop GUI around `sde` and the `sharpdx` library, made in Claude Design.
It has two screens, Convert and Put · Get, each in a light and a dark version. The GUI
is built with Qt 6 Widgets. The look follows the Calc-U-1600 site (calc-u.org/1600).

[Specification.md](Specification.md) holds the decisions (D1, D2, …) and wins where the two
differ. This text follows them; the screenshots and the sources are older and still show:

- the key bar always, and a click that toggles a file (D1, D9)
- "Replace existing files" switched on (D10)
- no run address for any tape (D18), and "Add header" for the PC-1401 and PC-1421 (D19)
- `cp …` as the command of "Copy unchanged" (D17)
- no Cancel button in Put · Get (D14)

The live canvas, clickable in Play: https://claude.ai/artifact/SdgZtNi6suswjHkqnMrttE
(private to its owner).

## What is here

| Path | What it is |
|---|---|
| `screenshots/convert-light.png`, `convert-dark.png` | Convert with `lander.bbas` selected, "Make tape", a folder target |
| `screenshots/put-get-light.png`, `put-get-dark.png` | Put · Get, sending `globe.bas` to a PC-1600 over serial |
| `source/*.dc.html` | The screens as Claude Design components. Markup, and the behaviour as plain JavaScript in the `class Component` script at the end of each file. They need the Design runtime (`support.js`, not included) to render; read them as a specification |
| `tokens.css` | Colours (light and dark), fonts, buttons, keycaps, the LCD panel |
| `images/pc*.webp` | Faceplates, 900 px wide, made from Calc-U's faceplates (`calc-u-1403/faceplate/`, `calc-u-1600/frontends/qt6/resources/faceplates/`) |

The file lists, sizes, ports and addresses in the sources are sample data. The real
decisions belong to the library (`crates/sharpdx`) and the rules in `docs/manual.md`,
"How Sharp-Data-Exchange decides". The GUI should ask the library, not repeat its rules.

## Look

- Light: a brushed-aluminium ground, panels in a lighter grey, the brown display band for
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

Three panels. The **source** and the **target** each choose a location: Folder, Floppy
image (one side) or Host drive. The **converter** between them shows only what fits the
files selected in the source. Click selects one file, Shift-click a range, Cmd/Ctrl-click or
the checkbox adds one (D9).

**Swap** (button at the top of the converter, Ctrl+U) exchanges source and target and
clears the selection.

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
- "What will happen" shows one decision line per file, in `sde`'s wording, and the
  equivalent `sde convert …` command with a Copy button. The command leaves out refused files.
  "Copy unchanged" has no command.
- Shortcuts are the platform's own. With Norton Commander keys on, the key bar appears: Space
  select, F3 info, F5 convert, Ctrl+U swap, F6 rename, F8 delete, Tab source / target, F9
  settings (D1).

## Put · Get

- Put (send) and Get (receive) are a toggle in the header. Put sends one file at a time.
- Three panels: the file on your computer (Put) or where to save it (Get); the channel;
  the pocket computer.
- The channel is a choice of serial cable, Calc-U-1600 emulator or cassette audio, each
  with its state ("Plugged in", "Not running", "Available"), port or socket and a line on
  what it needs. Under them: the port picker and the RTS/CTS checkbox.
- The pocket computer shows its faceplate, a drop-down, and how it was found ("Found from
  keywords: CLS, PSET, LLINE").
- Below: the steps to type on the pocket computer (connect, set up with the five
  `SETCOM`… lines in an LCD panel, the load or save command, press Send), and the
  transfer panel with the decision line and log, a progress bar, and Send / Dry run /
  Show command. In Get the button reads "Start listening" and the save options are
  listing, as received, or WAV.
- A running transfer has a Cancel button. A cancelled Get writes no file (D14).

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
