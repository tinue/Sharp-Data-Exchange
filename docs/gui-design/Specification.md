# Sharp-Data-Exchange GUI: specification

Status: 2026-12-26, five open items (O19 to O23). The one place for decisions and open items. [README.md](README.md)
describes the screens and follows these decisions; where the two differ, this document wins.

A new question goes under "Open items" and moves up to "Decisions" once it is settled. "(was O…)"
gives the number an item had while it was open.

## Decisions

### D1. Shortcuts follow the platform; Norton Commander keys are an option

- Default: a modern GUI adapted to the platform, with that platform's own shortcuts.
- Optional: a setting turns on the Norton Commander style keys (F3 info, F5 convert, F6
  rename, F8 delete, F9 settings).

### D2. Qt 6, on macOS, Windows and Linux (was O1)

One GUI for all three platforms, built with Qt 6. The HTML/CSS of the design is a specification, not
code to reuse.

### D3. Qt Widgets (was O1)

As in the Calc-U apps; no QML. The design's own parts (conversion cards, LCD panels, chips) are styled
or painted widgets.

### D4. One shared library, reached through the existing C binding (was O2)

The GUI is an alternative to the `sde` command line, on the same library. It repeats no rules.

- Today serial, audio, port and link choice, put/get, reading and writing files, and the steps on the
  pocket computer are in the `sde` crate. They move into a Rust library layer on top of `sharpdx`
  (the transfer layer). `sde` keeps its arguments, prompts and text output.
- The existing C binding (`sharpdx-ffi`) gets that layer as an optional feature, off by default, as
  cuasm is with the feature `asm`. The GUI builds with it.
- The emulators build without it and get no serial or audio code.

### D5. Converting is a plan, then its execution (was O3)

The shared layer splits convert into a plan (structured data) and its execution. The GUI shows the plan
as "What will happen" and as new / replaces / refused; `sde convert --dry-run` (new) prints it.

### D6. Calc-U look, native dialogs and fields (was O8)

Panels, headers, conversion cards, LCD panels and the main button follow the design, light and dark.
Menus, file pickers, message dialogs, text fields, drop-downs, checkboxes and scroll bars are native.

### D7. This repository, one release with `sde` (was O12)

Same version number as `sde` and the library. Qt parts wanted from Calc-U are copied.

### D8. First version: Convert and Put · Get (was O12)

Build order: 1. move the shared layer out of `sde`, whose behaviour stays the same; 2. Convert between
folders; 3. floppy images and host drives; 4. Put · Get. No GUI is published before step 4. The changes
to `sde`'s behaviour (D5, D17, D19) are made separately, after step 1.

### D9. A click toggles a file (was O7)

A click anywhere on a file, or Space, toggles it and leaves the others selected; Shift-click adds a range.
Changed by the user on 2026-12-19; before, a click selected one file only. Info and Rename are for the file clicked
last, Delete for all selected, and it asks when there are several. The key bar
shows only with Norton Commander keys on. Every action is in the menu bar, file actions also in a
context menu.

### D10. Replacing files is off by default (was O5)

An existing file in the target is then marked "refused", and "Same as" names only the files that will be
converted. With the option on it is marked "replaces", and the command gets `--force` for floppy images
and host drives. The behaviour of `sde convert` stays: into a folder it replaces without asking, on
disks only with `--force`.

### D11. Rename and delete work in all three locations (was O5)

In a folder or host drive, delete moves the file to the system trash. On a floppy image the GUI asks
first. `sde` gets no rename command; the shared layer is enough.

### D12. Both addresses of an `.asm` source can be changed (was O6)

Some code is relocatable or runs in another bank. A changed load or run address goes only into the
target's header: the source file is not modified and the code is not assembled for the new address.
A field that differs from the source stands out visually as a warning, and the note under it names
the source's value. Where the target holds no run address, that field stays off; which targets do is a rule of the library,
by machine and format (D18), not of the GUI.

The addresses in a file's own header are shown but can't be changed. The note under them says what becomes of them in the
chosen conversion: copied, stripped, or only the load address copied (user, 2026-12-19).

### D13. Settings are shared with `sde` (was O10)

The GUI reads and writes `~/.sderc`. Settings that only concern the GUI (window size, last folders,
Norton Commander keys) are stored separately.

### D14. Every transfer can be cancelled (was O4)

The shared layer reports progress events and takes a cancel signal. Send and Get have a Cancel button. It is
there to stop a transfer that hangs or is no longer wanted; an orderly end mid-transfer is not needed. A
cancelled Get writes no file. After a cancelled Send the GUI says that the pocket computer may still be
waiting or hold an incomplete program, and how to stop it there.

### D15. One window layout, usable by keyboard (was O11)

A fixed minimum size that fits a 1280 × 800 screen; the file lists scroll, the panels can be resized, and
"What will happen" can be collapsed. Everything works by keyboard and is labelled for screen readers.

### D16. Name and language (was O13)

"Sharp-Data-Exchange", in English only for now.

### D17. `.asm` sources get the missing options in `sde` (was O6)

So that "Same as" always shows a command that works: `--start-address` and `--run-address` change the target's
header (D12); `-f wav` makes a tape from the source; `-f binary` assembles it onto a floppy image or host
drive, where the default stays text. "Copy unchanged" shows no command.

### D18. The library says which target holds a run address (was O14)

| Machine | Tape (WAV, `.tap`) | File with header |
|---|---|---|
| PC-1500, PC-1600 | load and run | load and run |
| PC-1403, PC-1360 | load only | load and run |
| PC-1401, PC-1402, PC-1421 | load only | load and run, not the default (D19) |

The GUI asks the library and holds no such rule. The design as drawn (no tape holds one) is wrong for the
PC-1500 and PC-1600.

### D19. The file with a full header is not the default for the PC-1401, PC-1402 and PC-1421 (was O14)

These machines have no drive and no serial link, so a real one can never load such a file: the default is the tape
image (D21). An emulator loads the `.ce140f.bin` and takes the run address from it, so Convert offers it as well, and
the library's loadable file for an `.asm` source, which an emulator gets when one is dropped on it, is this file.

### D20. Screens to draw: Settings and the transfer states (was O9)

Drawn before programming: Settings (ports, default machine, Norton Commander keys) and a transfer running,
finished and failed. Described in this document only: file info, errors, first start, empty folder or image, a new
floppy image, playing and recording a tape.

Drawn on 2026-12-19, light only (dark follows once the design is settled): `screenshots/settings-light.png`,
`screenshots/put-get-states-light.png`, with their sources.

### D21. `sde` writes a `.tap` for the PC-1401 family (was O15)

For the PC-1401, PC-1402 and PC-1421, `sde convert` writes a `.tap` from an `.asm` source and from bytes with
`--start-address`; `--run-address` is an error that names `-f binary`, which writes the `.ce140f.bin` with the run
address. The setting `machine-file` changes the default. Convert offers both files for these computers. A source that
also names a machine with a drive (`.machine pc1401, pc1403`) keeps the `.ce140f.bin`. Machine code decoded from a tape stays
`.ce140f.bin`, as the tape does not say which machine it is for, unless `-d` names one of the three: then a WAV
gives the `.tap`, and a `.tap`, which is already their file, gives the bare bytes (`.pure.bin`).

### D22. Packaged as the Calc-U apps (was O16)

`.dmg` (Apple Silicon), Windows setup (x86_64, arm64), AppImage (x86_64, aarch64), separate from today's `sde`
archives and `.pkg`. The app works without `sde` and does not install it.

### D23. Put sends one file at a time (was O17)

Convert handles several files at once.

### D24. The library says what can be done with a file (was O18)

The converter offers what the plan (D5) reports for each file, not a fixed table in the GUI. This also covers
tape images (`.tap`), bare program lines (`.img`), machine code with its header (`.ce158.bin`, `.pc1600.bin`,
`.ce140f.bin`), and PC-1500 Reserve Area and variables files, which the design does not show. The
README's table gives examples.

### D25. The window as drawn for Qt

The mode toolbar and the separate screens are superseded by D35.

A QMainWindow: the menu bar (at the top of the screen on macOS, in the window on Windows and Linux), a
mode toolbar with Convert, Put and Get, the central widget and a status bar. The status bar shows the
current action and the state of each link: serial port and its machine, emulator, audio device,
and the Sharp Pocket Interface while one is plugged in. Panels are QGroupBoxes with the title on the frame; file lists are QTreeViews with
checkboxes and a coloured square as each kind's icon. The design draws only what a Qt style sheet can
draw: flat colours, gradients, borders and radii, no shadows and no texture (`tokens.css`).

### D26. A location is a folder or a floppy image; host drive rules are a checkbox

Source and target each choose Folder or Floppy image. "…" takes either, whichever is active: on the Mac in
one dialog, elsewhere after a menu with both. A target folder has the checkbox "Host drive
rules": files are stored as the pocket computer saves them (8.3 names, tokenized `NAME.BAS`, text with
CR LF and `1A`), and the command uses `host:<folder>:`. Picking the folder named in `host.ce1600f` or
`host.ce140f` ticks it; it can be unticked. A floppy image always uses these rules, so the checkbox shows
ticked and disabled there. For a machine without a drive (PC-1500, PC-1401, PC-1402, PC-1421), Floppy image
and the checkbox are disabled with the reason. The source has no such checkbox: its files are read by content.

### D32. Every name in the target can be changed, and an 8.3 name is proposed

The name of a planned file is edited in the target list: by its pencil, a double-click or Rename. It belongs to the source
file and the conversion; empty brings the usual name back. Files that are there are not part of the plan: they have no
pencil, and only Rename, with its dialog, changes them at once. The conversions show no name. Where a drive
needs an 8.3 name, the library proposes one (`CHANGER1360.tap` becomes `CHANGER1.BIN`, a second one `CHANGER2.BIN`);
`sde` still refuses and asks for a name. The command shown has the name at the end of its target.

### D27. Names a pocket computer cannot read are marked

With host drive rules on, a file already in the target folder whose name is not 8.3 is marked
"unreadable", with the reason as its tooltip, a count in the footer and a warning box: the pocket
computer cannot see it with FILES or LOAD. The same holds for the source while it is served as drive X:
(D29). This matters most when an existing folder is turned into a host drive.

### D28. Disk-form files in a folder are read by content

A tokenized program with its header, Sharp text (CR LF, `1A`) or machine code with its header in an
ordinary folder is recognised as such: it can be listed, turned into your computer's text, or stripped
of its header; onto a host drive it is stored unchanged. Swap turns a host-drive target into a plain
source folder, and ticks the checkbox for the new target if it is the host-drive folder.

### D29. SharpManager is version 2, mocked in both screens

[SharpManager](https://github.com/codaris/SharpManager) (an Arduino on the 11-pin port, emulating the
CE-140F and the CE-126P cassette and printer) is to be driven by `sde` and the GUI, which replace its
Windows app. Until the library supports it, the design shows it marked "v2 preview":

- Put · Get: a fourth channel with the modes Floppy drive (CE-140F), Cassette (CE-126P, a `.tap`) and
  Printer (Get only). Each channel has its own settings row (a QStackedWidget page). The pocket
  computer, file and steps follow the channel; "Show command" is disabled.
- Convert: the method "SharpManager drive". The source folder or floppy image is served as drive X:
  until Stop; the target is a static PC-1403. Selection is off, since the whole folder is served.
- The temporary drive folder behind Put and Get through the drive is not shown in the GUI; see the
  README's note.

### D30. "Convert on the fly" for a served drive

Off by default: files are served byte for byte and files the pocket computer saves are stored as
written. On: files keep their names but are served in the form the pocket computer loads (listings
tokenized if they fit the machine, text in the Sharp form), and files it saves are converted back. A
column "Served as" shows the result per file. Disabled for a floppy image, which already holds the disk
form.

### D31. The libraries report codes, one table has the texts

Errors, notes, warnings and status lines of `sharpdx` and `sharpdx-io` are codes with values (`file.read` with the
path and the reason), never text. `messages/messages.txt` has the wording: a neutral one for the GUI and the
emulators, and one for `sde` where it names options. The GUI gets its text from the library
(`sde_message_text`) and has no second table. What it does about a code (a button, a marked field) is the GUI's
code. [library.md](../../library.md#converting-files-feature-io) has the form of a message.

### D33. Put · Get: a folder listing, and the form in the channel

The mode toolbar and the separate screens are superseded by D35.

The panel of the file is a folder listing like Convert's source; Put picks one file by selecting its row,
without checkboxes. The channel panel holds the link and the form together: "Send as" in Put, "Write as"
in Get, with the choices the library offers for the file, machine and link. A listing is sent tokenized
unless "As text" is picked. The pocket computer's steps and the decision line follow the form. Drawn in
`put-get-light`; the dark version still shows the earlier layout.

### D34. Guided by defaults and keyboard order, not by locking panels

Every panel is usable from the start: the source, the target and the channel always hold a choice (the last
folder, a folder, the default the settings give for the pair), so no panel waits for another to be filled in
first. Grey stays for what cannot be done, with the reason as tooltip; nothing is greyed out only because it
comes later. Three things guide instead:

- **Keyboard order follows the decisions.** Tab goes source, target, channel, then the main button
  (`QWidget::setTabOrder`), while the panels keep their order on screen: the channel stays in the middle.
- **Only what has nothing to decide on says so.** With no file selected, the channel and the bottom panel
  say "Select files on the left" instead of offering choices.
- **A change the GUI made by itself is named.** When a change of the source or target resets the channel or
  the form, one line in the channel panel says what it now is and why ("Carried by: Serial cable, the default
  for the PC-1600"). The line stays until the next click there; no animation. A screen reader hears the
  bottom panel's decision line after such a change.

### D35. One screen, Transfer, in place of Convert and Put · Get

The window has one screen, Transfer: three panels, **From**, **Channel** and **To**, and the bottom
panel under them. It replaces Convert, Put and Get, so there is no mode toolbar; the menu bar gets a
Transfer menu (send, dry run, show command, swap). From and To each choose a place: Folder, Floppy
image, Pocket computer or Emulator (Calc-U-1600). The pair decides what happens: folder to folder or
floppy converts, to the pocket computer or the emulator sends, from them receives. A pair that is not
possible is disabled, the reason as its tooltip; Swap exchanges the sides. From has a brown top edge,
To an orange one. The channel lists, top to bottom: what goes where, Carried by (the link, or "This
computer" for a conversion), its settings, then the form (Send as, Convert to, Write as) and the
addresses. The bottom panel holds the decision lines, the command with Copy, the progress, and the main
button with Dry run. [Transfer.md](Transfer.md) describes the screen; this decision wins where they
differ. It supersedes D25's mode toolbar and the two screens of D33; their panels live on in From,
Channel and To.

### D36. Selecting files on a floppy; the channel never changes a side

- A floppy image as From lists its files, and they are selected like a folder's (a click toggles,
  Shift-click adds a range).
- The channel never changes From or To. When the target changes, the channel goes back to that
  target's default, which comes from the settings through `sde` (the machine's links in order); the
  default link is tagged DEFAULT. A link the target does not have is disabled with its reason.
  Only SDE Manager is left out where a computer has no drives of its own (D39).

### D37. A changed load address offers to move the run address

For an `.asm` source whose run address equals its load address, changing the load address offers,
in one line under the field, to move the run address with it ("Move the run address too"). Nothing
moves by itself; with different addresses there is no offer.

### D38. The list at the left shows the subfolders, too

A folder in From lists its files and those of its subfolders, each with its path from the folder
(`games/MAZE.BAS`). To, floppy images and a folder served as drive X: show only their own files, all of them.

- **Two limits,** in Settings, Folders: 5 levels of subfolders below the folder, and 20 files. The list is
  filled level by level, so the folder's own files come first and the deepest level is the one cut. The line
  under the list says when files are left out.
- **Only files with a known ending:** the extension table of `sde` with the user's own `ext.*`, and `.asm`. The
  library names them (`sde_io_settings`, `extensions`). Another filter can be typed (D41); the limits stay.
- A selected file, and one that was dropped on the window, stays in the list whatever the limits say.
- Links to folders, hidden folders and macOS bundles are not searched, and never more than 1000 folders. From the home folder, or
  one above it, only its own files are listed: the application starts there, and macOS would ask for each
  private folder.
- A file of a subfolder is written to the target itself, without its path.

### D39. The drives of a PC-1600 are places, the SDE Manager is a channel

The PC-1600 has drives of its own, S1:, S2:, X: and Y:, reached through a program that runs on it, the SDE
Manager ([formats.md](../formats.md), §8).

- **The computer decides.** One with such drives gets a row under its name, Memory, S1:, S2:, X:, Y:, in Pocket
  computer and in Emulator. For the others nothing changes. The library says which have them (`sde_io_links`, `drives`).
- **The channel panel manages the program.** "SDE Manager" is one more entry under Carried by, never the default.
  Selecting it does nothing yet. Its button there, "Connect to SDE Manager", looks for the running program, sends it
  if there is none, and reads all drives. What to do on the PC-1600 before, the state and how far it is are there, too.
  The main button at the bottom only sends and fetches files. Until then the drives are off; after it, those that don't answer, with the reason.
- **A drive is a source or a target like any other.** Its files take the place of the steps; the other side is a
  folder, a host drive or a floppy image, as before. As a target it works like a floppy image (D26, D32).
- What a file on a drive holds is known only once it is fetched, so Holds stays empty there. Into a folder it is
  converted, kept tokenized or kept as stored; onto a disk it is kept as stored.
- While it is connected the application keeps the port, and both sides hear from each other: the program reports every
  half second, and is answered every two seconds. **BREAK** makes it say goodbye. Then, or after 1.5 s of silence, the
  application lets go of the port, and the button connects again. Another channel or place frees the port as well.
  `sde` in a terminal can't use the port meanwhile.
- "Read again" is for a changed disk.
- Delete asks first, as on a floppy image. Rename is off, as the program can't do it.
- **Disconnect** gives the port back at once. The program goes on running there, and the next connection finds it.
- A floppy image goes to a computer with such drives only this way, to the others as drive X:. If a Pocket Interface
  is plugged in, a computer that uses it is chosen first.

### D40. A channel that has to be switched on is switched on in the Channel panel

The SDE Manager and the folder as drive X: are alike: something runs until it is ended. Both are used the same way.

- In the middle, from top to bottom: what to do on the pocket computer before, the button, how it stands. The button is
  "Connect to SDE Manager" and "Disconnect", or "Start drive X:" and "Stop drive X:". It is orange only to switch on, so
  that there is never more than one orange button that can be pressed.
- The main button at the bottom only moves files. With the folder as drive X: there is none; Ctrl+Return and the
  Transfer menu still start and stop it.
- The switch "Transfer one file", "Serve the whole folder" is only there for drive X:. "Convert on the fly" (D30) is
  left out until it works.
- Every channel is one line, also with the emulator. What a channel doesn't need isn't there, and no room is kept for
  a channel the computer doesn't have. So another channel or computer may move what is below; another file does not.

### D41. Which files are listed is typed

The field "Show", under the list in From, takes the place of the checkbox "All files".

- **Patterns** with `*` and `?`, separated by commas: `DWX.*` or `*.BAS, *.BIN`. Upper and lower case are the same, and
  `*.*` is every file, as in `sde`. A word without them is looked for anywhere in the name. The name counts, not its folder.
- **Empty** is the usual: in a folder the files with a known ending (D38), on a floppy image and on a drive of the
  PC-1600 all files. The menu beside the field has these, all files, and the last five filters.
- The list follows while it is typed. Only what matches counts for the limit of files. Under the list: "2 of 14 files".
- A selected file that isn't listed any more is not selected either: nothing is sent that can't be seen. While it is
  being typed the selection waits; it is settled with Return or when the field is left. Escape empties the field.
- Another folder keeps the filter; a start of the application doesn't, as files would seem to be missing.
- It is off for a folder served as drive X:, which has all files. To always shows everything.

## Open items

### O19. When is a saved file converted back?

With "Convert on the fly" (D30), a file the pocket computer saves is converted back into your
computer's form. To settle: when (probably once the pocket computer has closed the file), what happens
if the folder already holds a file of that name, and what happens with a file that does not convert.

### O20. What the Holds column says in the result list

The To list shows, for each result, what it will hold (Tokenized program, Cassette recording, …). To
settle after a look at the screens: the wording, and whether a conversion's result needs more than its
kind (the machine, the form on a disk).

### O21. `sde drive` for one file

Disk drive X: (a served host drive) sends or receives one file through a folder that holds only it.
`sde drive <folder>` serves a whole folder. To settle: whether `sde drive` takes a single file (and a
folder to save into), or the GUI keeps a temporary folder as in "SharpManager" in the README.

As built (2026-12-24): sending one file runs `sde put`, which lends that file as drive X: until it has been read.
`sde drive` is unchanged, and receiving one file over drive X: is off, with its reason.

### O22. What "Load directly" can know

The file is handed to Calc-U-1600 with macOS's `open`, as if dropped on its window. To settle:

- Windows and Linux, where it is off with the reason, as there is no such way yet.
- Calc-U-1600 reports nothing back, so the screen says "Handed … to Calc-U-1600", not "loaded".
- Which model it runs is known only from its open serial port. With that closed, the computer is taken from the
  file and the settings, and a wrong one is not noticed.

### O23. The computer a conversion is for

The Convert screen let the user choose the computer when a file fits several. The design of Transfer has no place for
it. As built, the row under "Carried by: This computer" holds it, named "For". To settle: whether it stays there.
