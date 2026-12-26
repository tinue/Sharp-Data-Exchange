# Transfer: one screen for Convert, Put and Get

The GUI has one screen, Transfer, in place of Convert and Put · Get (D35). This text describes it; the
decisions are in [Specification.md](Specification.md) (D34 to D37) and win where the two differ. The look,
the components and the three-panel layout stay as in the other screens ([README.md](README.md), `tokens.css`).

The sources are in `source/transfer/`, one clickable prototype opened in different states: changing a
place on either side, Swap, clicking files, the channel, the form, the machine, the addresses and the main
button all update the panels. Read them as a specification: the behaviour is the `class Component` script at
the end of each file (all files share it; only the start state differs). The live canvas, section "One
screen: Transfer (From · Channel · To)": https://claude.ai/artifact/SdgZtNi6suswjHkqnMrttE (private to its
owner). No screenshots are exported for these screens yet.

| File | Shows |
|---|---|
| `transfer-a-folder-to-folder-light` | Three PC-1600 listings selected, tokenized into `~/sharp/out`, one refused because it exists |
| `transfer-b-folder-to-pocket-light`, `-dark` | `globe.bas` to a PC-1600 over the serial cable |
| `transfer-b-minimum-size-light` | B at the minimum window size, 1060 × 660 |
| `transfer-c-pocket-to-folder-light` | Receiving from a PC-1500 over cassette, before it starts; the PC-1500 on the left |
| `transfer-d-folder-to-emulator-light`, `-dark` | `mon.asm` loaded directly into Calc-U-1600, the load address changed |
| `transfer-e-bytes-to-emulator-light` | `prog.bin`, bytes without a header, PC-1600 chosen, load address missing, button off |
| `transfer-f-drive-x-serving-light` | Drive X: serving `~/sharp/progs` to a PC-1403, running |
| `transfer-g-folder-to-floppy-light` | `mon.asm` assembled onto a floppy image |
| `transfer-i-floppy-to-folder-light` | Two files of a floppy image selected, to a folder |
| `transfer-h-bottom-panel-states-light` | The bottom panel running, receiving a tape, finished, loaded into the emulator, cancelled, failed |

File lists, sizes, ports, addresses and commands are sample data; what can be done with a file and what the
command line is come from the library and `sde` (D24), not from the GUI.

## The window

- No mode toolbar; its height goes to the panels. The menu bar stays; its Transfer menu holds the main
  action, Swap and Dry run. The status bar shows each link's state: Serial, Emulator, Audio, Pocket Interface.
- Three panels, **From**, **Channel**, **To**, and under them the bottom panel, **Transfer**. Data always
  flows from left to right; the places change sides, the arrow does not. The words Put, Get and mode
  appear nowhere; the main button names the action.
- From has the brown edge (the band colour) whatever place it shows, To the orange edge. Orange marks the
  main action, the selection and the To side.
- At first start From is the last folder, To a folder.

## The places

Both sides have the same selector: **Folder | Floppy image | Pocket computer | Emulator**.

| From | Channel | To | Was |
|---|---|---|---|
| Folder or floppy image | this computer converts | Folder or floppy image | Convert |
| Folder | cable, cassette or drive X: | Pocket computer | Put |
| Pocket computer | cable or cassette | Folder | Get |
| Folder | Load directly, or its serial port | Emulator | new |
| Emulator (Calc-U-1600) | its serial port | Folder | Get |
| Folder or floppy image | SDE Manager | a drive of the PC-1600, also in the emulator | new |
| A drive of the PC-1600, also in the emulator | SDE Manager | Folder or floppy image | new |

- **Folder:** the location picker and the listing (Name, Holds, Size, For). The row under the picker is
  kept for the catalog's "Programs | Files" switch (see Catalog-Handover.md); today it shows the count.
  From also lists the files of subfolders, up to a limit, and has the field "Show" under the list, for a filter such as `DWX.*` (D38, D41).
  In To: the files there plus the results to come (new, replaces, refused, unreadable) and "Host drive
  rules" (D26). When receiving, the arriving file is on top, with a File name field.
- **Floppy image:** the image, its side, its files. As From it selects files like a folder (D36); between
  two disk sides files are copied as stored.
- **Pocket computer:** real hardware only. Faceplate, the machine (a drop-down when several fit, else fixed
  with the reason), the numbered steps to type. On the left the steps are about saving, on the right about
  loading. The PC-1600 also has the row Memory, S1:, S2:, X:, Y: (D39); with a drive chosen, its files and
  "Read again" take the place of the steps, and in a low window that of the faceplate.
- **Emulator:** Calc-U-1600, which runs every model: its faceplate, that it is running and with which
  model, and what to do before and after.

**Pairs that do not work** are disabled in the selector, with the reason as tooltip: a device on both
sides; the emulator when it is not running, or runs another model than the file needs ("Calc-U-1600 runs a
PC-1600: switch it to the PC-1403 first"); a floppy image
with a pocket computer or an emulated one, except served as drive X: or with the drives of a PC-1600; a floppy image, and Host drive
rules, in To for files of a computer without a disk drive (PC-1500, PC-1401, PC-1402, PC-1421). If picking a
place makes the other side impossible, that side falls back to Folder; its earlier choice returns once it
is possible again. The channel never changes a side (D36).
Only picking a place (or Swap) moves the other side. When a file is clicked that the chosen target cannot take, both sides
stay as they are; the reason is shown and the main button is off.


**Swap** sits on the Channel panel's top edge, between the sides, and exchanges From and To; with a folder
and a pocket computer it turns sending into receiving.

## The Channel panel

Always the same order, top to bottom, and only what applies to this pair and file:

1. What goes where, two pills and an arrow: "BASIC listing → PC-1600".
2. **Carried by:** always there, same place and style. With a pocket computer: Serial cable, Cassette
   (audio), Disk drive X: and, for the PC-1600, SDE Manager, each with its state and a DEFAULT tag on the one the settings give for the
   machine, then the chosen one's settings (port and RTS/CTS, audio device, the Pocket Interface). A channel
   the machine lacks is disabled with the reason. Files to files: "This computer converts the files", nothing
   to set. Each is one line, with the explanation in its tooltip. A cable is "Plugged in" or "Not plugged in"; a channel that is
   switched on is "Off", "Connecting…" or "On" (D40). Emulator: "Load directly" (default), "Through its serial port" (PC-1500 and PC-1600 models only) or
   "SDE Manager" (PC-1600 only).
3. Only for drive X: "Transfer one file" or "Serve the whole folder". Only for a channel that is switched on (D40): what to do
   before, the button, and how it stands.
4. The form, as cards (one to five, from the library): Convert to, Send as (tokenized or as text), Load as,
   Write as (editable listing, as received, cassette recording).
5. Load address and Run address.
6. When writing files: "Replace existing files" (off by default).

With one channel and computer nothing jumps when another file is clicked: the form area keeps room for the pair's most
cards, and the addresses stay in place, disabled with the reason ("A BASIC listing has no addresses").

**Addresses:** an assembly source's come from the source and can be changed; a changed load address is
marked, with a note naming the source's value, and when load and run address were equal in the source a
button offers to move the run address too (D37). Machine code with a header: from the header, editable when
sending or loading, shown only when converting. Bytes without a header: empty, the load address required,
the main button off until it is given. A target without room for a run address (a PC-1403 tape): that
field is off, with the reason.

## The emulator

"Load directly" puts the file into the running machine's memory, as dropping it on the emulator's window
does. The GUI does not prepare the machine or start a BASIC program. The steps say what to prepare (NEW0
in PRO mode before a BASIC program) and what comes next (type RUN; machine code whose header names a run
address is started by Calc-U-1600 by itself). "Through its serial port" works like real hardware and exists only for
the PC-1500 and PC-1600 models; with the emulator on the left it is the only channel beside SDE Manager, so only
those models can send from there.

## Disk drive X:

For the PC-1403 and PC-1360, through the Sharp Pocket Interface. With files on the left: "Transfer one
file" or "Serve the whole folder". Serving makes the From folder or floppy image drive X: until Stop;
nothing is selected in the list, names that are not 8.3 are marked unreadable, files the pocket computer
saves appear marked as saved, and what it prints appears beside the log. The button is in the Channel panel, "Start drive X:",
then "Stop drive X:" (D40). The bottom panel has no button then; the examples for the pocket computer stay at the right. Its command is `sde drive <folder>`; one file needs `sde drive` generalized (O21).

## The drives of the PC-1600

With SDE Manager under Channel (D39). The channel panel lists what to type on the PC-1600, up to `BLOAD "COM1:"`;
none of it is needed if the display shows SDE MANAGER. The button "Connect to SDE Manager" is below that, because the
PC-1600 has to wait first: it doesn't hold back what arrives earlier, and that is lost. Under the button is how it stands. While it connects the button is Cancel. Once connected it is "Disconnect", which
leaves the program running on the PC-1600, and the form and the addresses take the place
of the steps. After BREAK, or if the PC-1600 falls silent, it connects again. The main button is only for the files: "Send 3
files" or "Fetch 3 files". The progress counts over all files. Cancel shows "Stopping…"
until the PC-1600 has closed its file and deleted it if it is incomplete. The command is `sde put … S2:` or one
`sde get` per file; from a drive onto a floppy image or host drive there is none, and the row says so.

## Selecting files

To a folder, a floppy image or a drive of the PC-1600: several files, with checkboxes; a click toggles, Shift-click adds a range.
To a pocket computer or the emulator: one file, no checkboxes, a click picks the row. Coming from several
files, the last one clicked stays; back to a folder, the earlier selection returns. The checkbox column
keeps its width, so the text columns do not move.

## The bottom panel

Always there, always the same layout:

- Left: the green LCD with one line per file before, the log during, the result after (each line cut with
  "…", whole in its tooltip). Under it "Same as" with the command and Copy; where there is none (loading
  directly) the same row says why. For one file on drive X: it is `sde put`, which lends the file as drive X:.
- Right: progress and the outcome, then the main button, always in this place: "Convert 3 files", "Send
  1,104 bytes", "Play tape", "Load into Calc-U-1600", "Receive". Beside it Dry run, for
  sending and loading, else disabled with the reason.
- While something runs the main button is Cancel; the panels above are disabled but
  readable, as the user still needs the steps.

## Guidance

As D34: every panel usable from the start; Tab goes From, To, Channel, main button; with no file selected
the channel and the bottom panel say so; a change the GUI made by itself (a channel or form reset to the
target's default) is named in one line in the Channel panel.

## Not covered by these screens

- The catalog (Catalog-Handover.md): another view of a folder, the switch in the row kept for it; its
  instructions would open over Channel and To, keeping From and the bottom panel.
- At the minimum width the Holds column is cut, down to its coloured square, so that the names stay
  readable, and Channel scrolls. If that is not acceptable,
  the place selector could become a drop-down below about 1150 px.
