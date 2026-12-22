# Handover: the program catalog

Parked on 2026-12-22: the GUI is redesigned first, with one Transfer page in place of Convert, Put and Get. The
catalog comes back as one more source on its left side. The idea is in [todo.md](../../todo.md), section 12, "A program catalog as
another source for Put and Convert". Delete this file once its content is in the specification.

## To resume

1. Take the redesigned Transfer page as the base.
2. Rewrite the prompt below for it. Still valid: the entry's fields, the list and details, the reader, the states and the sample
   data. Outdated: everything that names Put, Convert, their panels or the mode toolbar.
3. Settle the open points, then give the prompt to Claude Design.

## The first collection

`~/Development/sharp/PC-1600/PC-1600-Material/Basic`, looked at on 2026-12-22:

- 252 program files, about 250 programs: 7 packages (238 entries in their tables) and 8 standalone programs. Nearly all are BASIC
  listings; 10 `.BIN` have a PC-1600 header, 3 `.BBIN` are tokenized.
- Almost every program has a one-line purpose, often nothing more. Only `atlantis/atlantis.md` has real instructions. No screenshots.
- A first catalog can be generated from `programs.md` and the packages' tables. `Anwender.md` has other columns than the rest.
- Requirements ("needs 80KB RAM", "CE-1600P") are inside the descriptions.
- Programs of several files: SPLAT (`SPLATMLC.BAS` first), CEBIT87, CHKRAM (several `.BIN` variants).
- `4CONNECT` is listed but missing, `comm.bas` is there but not listed. Atlantis is there twice, original and translated.
- `PC-1600/PC-1500-Material/Basic` shows full entries: `globe/globe.md` (parameters, examples, requirements, pictures),
  `snake/snake.md` (two screenshots; its `.bin` has no header, the load address is only in the text). Display screenshots
  there are 318 x 20 pixels.

## What `sde` makes of it

Checked with `sde put --dry-run` on all 252 files:

- 20 fail without `-d`. With `-d pc1600`, 14 of them pass: the catalog should name the computer.
- The other 6 are listings with control bytes in strings, taken for bytes without a header: `Sonstig/DWPC.BAS`,
  `running/running.bas`, `bz-range/bz-range.bas`, `brueche/brueche.bas`, `calcgame/calcgame.bas`, `beep/beep.bas`. Either `sde` learns to
  recognise them or the catalog states the kind of a file.

## Open points

- The catalog's format (YAML, XML or Markdown) and file name; whether the CLI gets it too; how a `.asm` is assembled.
- Proposals not yet confirmed by the user: the instructions open over the middle and right panels; the files of a program are sent one by one.

## Parked idea: launch instructions and presets

The emulator as a target only loads a file into the running machine (user, 2026-12-22), because most programs aren't analyzed and
nobody knows how to start them. Once a program is analyzed, its catalog entry could have formal launch instructions: computer,
modules, mode, files in order, what to type. The GUI could then write a Calc-U preset from them, which builds that
machine, loads the program and starts it. Calc-U's presets have what this needs (`model:`, `slot-1:`, `program:`, `keys:`), see
`products/calc-u-1600/help/10-preset-sections.md` in Calc-U. A preset replaces the running machine.

## The prompt for Claude Design, as written before the redesign

```text
Extend the Sharp-Data-Exchange GUI design with a program catalog as another source for Put and Convert. Keep the existing window, components, colours and fonts (tokens.css). This is an addition, not a redesign.

BACKGROUND
Sharp-Data-Exchange is a desktop app (Qt 6 Widgets; macOS, Windows, Linux) that moves programs between a computer and Sharp pocket computers from the 1980s, such as the PC-1500, PC-1600 and PC-1403. Put sends one file. Convert converts one or several files from a source to a target. Both start from a folder listing with Name, Holds, Size and For.

Users have collections of hundreds of old programs. File names like SCHIFFEV.BAS say little, so a plain listing is a poor way to find something. If a folder has a catalog file at its top level, the source panel offers a catalog view: browse the programs, pick one, send it, then read how to use it while sitting at the pocket computer.

THE MAIN TASK FLOW (Put)
1. The user picks a folder. It has a catalog, so the source panel shows programs instead of files.
2. They browse by category or search, and select a program.
3. They see what it is and what it needs, and decide.
4. They send it. Channel, Pocket computer and Transfer work as they do today.
5. They read its full instructions, during the transfer and after it.

WHAT A CATALOG ENTRY HOLDS
Always: title, category, one-line purpose, one or more files.
Often missing: computer it is for, requirements (memory, plotter, disk drive), full instructions (a Markdown file), screenshots, author and source, notes such as "untested", load and run address for machine code without a header.
Most entries have only the first group. The design must look right for these, with no empty boxes or rows of "unknown".

SCREENS TO DRAW, at 1240 x 880
A. Put, catalog view, light and dark. TETRIS selected: an entry with only a one-line purpose.
B. Put, the full instructions open after Atlantis was sent successfully, light and dark.
C. Put, a program with several files (SPLAT), light.
D. Convert, catalog view as the source, with three programs selected, light.
E. The states listed below, light, as separate source panels on one sheet.
Also show A at the minimum window size, 1060 x 660.
Make A to C clickable: category, search, select, open and close the instructions, switch between Programs and Files.

LAYOUT
- The source panel keeps its folder picker. Under it, a switch "Programs | Files" appears only if the folder has a catalog. It opens on Programs; Files is today's listing, unchanged.
- Programs view: a search field, a category filter with counts, and the program list. Under the list, a details area for the selected program: title, purpose, requirements, files, screenshot if there is one, and a button "Instructions" if there are any.
- The list must work with 250 programs. Show the title and purpose first; the file name is secondary. Decide which columns fit the narrow panel.
- Instructions: my preferred direction is a reader that covers the Channel and Pocket computer panels, with the source list and the Transfer row still visible, and an obvious way back. During a transfer the other panels are disabled, but the reader must still open, scroll and close.
- For the instructions only, also sketch one alternative: a separate, resizable window that can stay open beside the app. Say which you recommend and why.
- The reader renders Markdown: headings, paragraphs, lists, tables, key names, code, images, and links to other programs in the catalog and to the web. BASIC commands to type use the green LCD style.
- Screenshots of these displays are very wide and flat (318 x 20 pixels on a PC-1500). Photos and plotter drawings have ordinary proportions. Handle both, and scale display screenshots up in whole steps without smoothing.

BEHAVIOUR
- Put picks one program with a click on its row, without checkboxes. Convert selects several: a click toggles a row, Shift-click adds a range, with checkboxes as in today's source.
- Put sends one file at a time. A program with several files lists them in order, each with its role. The user sends them one after the other; show which one is next and which are done. In Convert, selecting a program selects all its files.
- Channel, Pocket computer, conversions, decision line and commands keep working on the actual file. The catalog may supply the computer and the addresses; the panel then says so, for example "From the catalog" where it now says "Found from keywords".
- Requirements are information, not a check: the app cannot know what is plugged into the pocket computer. Do not block Send because of them.
- The catalog is read-only here: no editing, ratings, favourites or downloads.
- The catalog is only a source. Get and Convert's target panel do not change.
- Everything works by keyboard, including search, list, details and reader, and is labelled for screen readers.

STATES (sheet E)
1. Search without a match, with a way to clear it.
2. A program whose file is missing from the folder: listed, marked, cannot be sent.
3. A catalog that cannot be read: the panel falls back to Files and says why.
4. A folder without a catalog: exactly today's panel, no switch.
5. A folder with files the catalog does not list: a quiet hint that they are under Files.

SAMPLE DATA (real, from a PC-1600 collection; use it as it is)
Categories: All, User programs 56, Statistics 5, Demos 18, Math, finance, engineering 25, Games 67, Graphics 44, Miscellaneous 23, Standalone 8. "All" is their sum, 246.

Games:
- TETRIS, falling-blocks puzzle game, TETRIS.BAS, 5.3 KB
- PAC-MAN, maze chase game against a ghost, PAC-MAN.BAS, 3.7 KB
- HANOY, Tower of Hanoi, HANOY.BAS, 5.4 KB
- HELON, helicopter shooter game, HELON.BAS, 14.7 KB
- MEER, Mediterranean-journey graphic adventure, needs 80 KB RAM, MEER.BAS, 57.6 KB
- SCHIFFEV, Battleship-style naval combat game, SCHIFFEV.BAS, 7.1 KB
- VIERGEW, Connect-four-style game for 2 players, VIERGEW.BAS, 3.8 KB
- ATLANTIS, single-screen platforming game with 15 levels, the original version, ATLANTIS.BAS, 15.1 KB
- SPLAT, jump-and-run with 4 levels, two files: first SPLATMLC.BAS (machine code for the game, 33.9 KB), then SPLAT.BAS (the game, 10.2 KB)

Other categories:
- TORTE, displays data as a pie chart, Statistics, TORTE.BAS, 1.9 KB
- BEZIER, fast spline-based figure drawing, Graphics, BEZIER.BIN, machine code, 1.1 KB
- RAYTEST, 3D-maze demo, Demos, RAYTEST.BIN, machine code, 14.4 KB
- 4CONNECT, 3D connect-four in 4 layers, Graphics: use this for the missing file
- Atlantis, the fixed and English-translated version, Standalone, atlantis.bas, 13.6 KB, needs an additional RAM card, has full instructions
The list has two programs named Atlantis; make it possible to tell them apart.

Instructions for screen B:
# Atlantis
A single-screen platforming game with 15 levels, translated into English. Requires an additional RAM card to run.
## Goal
You control a small vehicle as you navigate through a 30-column by 6-row underwater/cave map. Move from left to right and reach the exit at the end of each of the 15 levels.
## Controls (a table: Key, Action)
6 Move right / 4 Move left / 8 Move up / 2 Move down / D Drop a stick of dynamite: blows up the field directly in front of you, uses 1 stick
## Source
Posted by Patrick Zumstein on Facebook. Untested so far.

This collection has no screenshots. Where you show one, use a neutral placeholder labelled "Screenshot, 318 x 20". Do not invent a game picture.

LOOK AND LIMITS
- Only what a Qt style sheet or a simple painted widget can draw: flat colours, linear gradients, borders, radii. No shadows, blur, texture or animation. The Markdown is shown in a QTextBrowser, so keep its styling to simple rich text.
- Search fields, drop-downs, checkboxes, scroll bars and menus are the platform's own.
- No control moves because another appears or disappears. What does not apply is disabled, with the reason as its tooltip. The "Programs | Files" switch is the one exception.
- The orange accent stays reserved for the main action, the selection and the target side.
- English, short plain labels, no marketing tone.

The app has moved on since the current drawings. In the new screens:
- The fourth channel is called "Disk drive X:" and uses the "Sharp Pocket Interface". Drop the name SharpManager and the "v2" badges.
- Leave out the function-key bar at the bottom.
- "Replace existing files" is off by default.
- A running transfer has a Cancel button.

DELIVER
The screens, then a short list: the decisions you made, which catalog fields the design relies on and which of them are optional, and open questions for me. Do not design the catalog's file format; that is decided separately.
```
