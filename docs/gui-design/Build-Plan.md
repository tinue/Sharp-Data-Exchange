# Build plan

Step 1 of the build order in [Specification.md](Specification.md) (D8): the code the GUI and `sde` share moves out
of the `sde` crate (D4). `sde` behaves exactly as before: same files, same text, same exit codes.

Status: approved 2026-12-19. All milestones done and committed on `dev-1.2.0`, not pushed.

## Where it stands (2026-12-19)

Step 1 is done. What came after it:

1. **Hardware checks: passed** (the user, 2026-12-19, `sde` of commit 8985b47). PC-1600 over RTS/CTS and PC-1403 over
   audio, `put` and `get` each. With a PC-1600 that isn't in `LOAD`, `put` sends everything and reports success, and
   Ctrl-C stops it: the PC-1600 only uses the handshake while it receives, so `sde` can't tell. Not a bug.
2. **Errors and messages are codes** (D31, was O20): done. O19 is open, and only concerns the served drive.
3. **"After step 1"** below. Its first item, the changes to `sde`, is done.
4. **Steps 2 to 4, Convert between folders, floppy images and host drives, and Put · Get:** built, in `gui/` (below).
   Open for Put · Get: transfers with real hardware, which the tests can't do.
5. **Settings:** built (below). Open: the test tone and the input level with a real audio device. 
6. **Packages (D22):** built (below), and published with the pre-release `v1.2.0-pre` on 2026-12-19. Open: a real
   installation on Windows and on a Linux desktop, and the verdict on the icon.

Checked after the change to codes: 495 tests with all features, 357 with none, and 34215 cases of the old and the new
`sde`, which differ only in three reworded messages. Calc-U-1403's and Calc-U-1600's core tests pass with the new library.

`sde` itself has no cancel besides Ctrl-C. Cancelling through the `Monitor` is tested in memory and on a
pseudo-terminal that nobody reads, not on a real cable; that comes with the GUI's Put.

## The GUI so far (`gui/`)

Qt 6 Widgets, C++20, its own CMake project; [development.md](../development.md#the-gui) has the commands.

- **The library says what can be done:** `sde_io_examine` (D18, D24) plans each conversion on the file and reports those
  that work, with the addresses their targets hold. The GUI has no table of conversions.
- **A conversion is planned again when it runs,** so an edited file is converted as it is then. A file that has appeared
  in the target since the preview is not replaced unless "Replace existing files" is on.
- **One command per set of options:** files that need different options give several `sde convert`, joined with `&&`.
- **A location is an address for the library** (`Place`): a folder, `<image>:<side>:` or `host:<folder>:`, as `sde`
  writes them. `sde_io_examine` gets the target drive too, since it decides the computer and the conversions.
- **A floppy image is written once per file.** `sde convert` with several files stores all or none; the GUI stores those
  that work and reports the others. What doesn't fit on the side any more is refused in the preview.
- **A computer without a disk drive** (D26): the target falls back to its folder while such files are selected.
- **Names in the target** are edited in the list (D32); the request then has the name in `drive` or `file`.
- "New Floppy Image…" makes one with both sides formatted. Rename and Delete work on an image; Delete asks first (D11).
- Left out: SharpManager in Settings.
- The Sharp Pocket Interface has SharpManager's place as the fourth channel of Put and Get ("Disk drive X:").
- **Convert's second method, "Disk drive X:"** (D29), serves the source through `sde_io_serve`, as `sde drive` does, until
  Stop. Stop waits until the pocket computer's open files are written, and so does closing the window. Meanwhile the modes, the
  settings and the source are locked. "What will happen" becomes "What happened", the log: what is read, written and not found; what the
  pocket computer prints is in a panel of its own beside it.
  Every byte passes as it is stored: "Convert on the fly" (D30, O19) isn't built. Other than drawn, there is no column
  "Served as", and one drive only; `sde drive` also has `Y:` and changes the disk while it runs.

Put and Get are one page class, used once for each direction:

- **The library decides and the page shows it:** `sde_io_transfer_plan` gives the computer and why, the link, the port and
  the steps to type, and the forms a file can be sent in (D33; `send_as.rs`) with the reason why one is refused.
  A Put is tried as a dry run as soon as a file is chosen, so what can't be sent shows before Send.
- **The choice of a form belongs to its file.** Another file starts with its usual form; going back finds the choice again.
- **A file's own addresses** stand in the fields. Changed, both are sent, and the library writes a new header.
- **The file list is Convert's** (`FileTree`), for a Put with one file to pick, for a Get with the row of the file to come.
  It leaves out devices and pipes: looking into an emulator's serial port took bytes from it.
- **The last choice wins:** a channel the computer doesn't have picks another computer the file fits, and the other way
  round. What runs is exactly what is shown, even if a cable was unplugged since.
- **What is connected** is asked every 2.5 seconds while the application is in front (`Links`), not during a transfer.
- **A Get receives into a temporary folder.** Only a complete file moves to the user's; if its name is taken, the GUI asks
  whether to replace the file or keep both.
- "Show command" writes the command to the log and copies it. `sde get` has no option for the link: a tape from a computer
  that also has a serial port needs `--set pc1500.link=audio`, which the command then has.
- Differs from the drawings: no block count of a tape (the decoder reports bytes), and no "Save recording…" after a
  failed tape (the library keeps none).
- macOS asks for the microphone before the first tape is received; `gui/Info.plist.in` has the reason it shows.
- **Tested** with a pseudo-terminal in place of the emulator's socket and made-up ports and audio devices: no test opens a
  real port or plays a sound.

Settings (`Settings.cpp`) has the five pages of the drawing:

- **The library tries each change and the dialog shows the answer** (`sde_io_settings` with `dry_run`): which value is in
  effect, where it comes from, which links a computer has. A change it refuses is not made, and the reason shows.
- **Nothing is stored before OK.** Then only the keys that were changed are written; comments and all other lines stay.
  A `~/.sderc` that can't be read is not written over: OK is off.
- **Ports and the emulator's socket** are looked up with the settings as they stand in the dialog, not as stored.
- After OK, Convert, Put and Get decide again with the new settings.
- "Restore defaults" is for the page shown. "Clear lists" keeps the places in use.
- Differs from the drawing: no "When a target file exists" (D10 settles it: "Replace existing files" is in Convert and
  off at each start; a Get asks). A single deleted file can be made to ask; several, and files on a floppy image, always
  do (D9, D11). The input level shows after "Show level", since listening needs the microphone permission. A computer's
  own `audio.output` or `audio.input` is named, not edited.
- **Tested** with settings given as text and made-up devices: `~/.sderc` is neither read nor written by a test.

Faceplates and fonts (Archivo, IBM Plex Mono, Barlow Condensed, all OFL) are compiled in.

Packages (`gui/packaging/`, [development.md](../development.md#the-gui)):

- **macOS:** the bundle starts with its own Qt only. Signed and notarized on GitHub; the pre-release's
  app is installed and accepted by macOS.
- **Linux:** built, tested and started on GitHub for x86_64 and aarch64, and on Ubuntu 24.04 (aarch64, in a container).
  Not yet with a desktop, a serial port or sound.
- **Windows:** built, tested and started on GitHub for x86_64 and arm64; nobody has used it on a real Windows yet.
  The GUI uses `sharpdx.dll` there, as the static library would need
  import libraries that only cargo finds.
- **The icon** is a proposal: a pocket computer with an arrow each way, on the brown of the Calc-U icons.

## The new crate

`crates/sharpdx-io`, between `sharpdx` (no I/O) and its users. The name says the difference; "transfer" is taken by
the module `sharpdx::transfer`.

```
sharpdx  <-  sharpdx-io  <-  sde           (arguments, prompts, text)
                         <-  sharpdx-ffi   (only with its new feature `io`)
```

- Features `serial` and `audio`, as in `sde` today. cuasm and chrono become dependencies of this crate.
- It never prints, never reads the keyboard and never exits.
- The cuasm pin moves from `crates/sde/Cargo.toml` to `crates/sharpdx-io/Cargo.toml`. `release.yaml` (`pins`) and
  `tools/pin-cuasm.sh` name that file and change in the same commit. No sibling project reads it.

| Goes to `sharpdx-io` | Stays in `sde` |
|---|---|
| `serial`, `sender`, `receiver`, `pocket_device`, `audio_in`, `audio_out`, `link`, `location`, `paths`, `asm`, `disk_cmd`, `put_cmd`, `get_cmd`, `wav_cmd` | `main`, `setup`, `verbosity`, `numfmt` |
| `hints`: the lines to show | `hints`: showing them, waiting for Enter |
| From `main.rs`: the settings of a computer (`Settings`), the decision chain of `put` and `get`, the order of checks in `convert_file` | From `main.rs`: the argument types, help, usage errors, `config` |

The last row is new against the handover: `main.rs` holds rules as well, and the GUI must not repeat them.

## The interface

**Plan, then run (D5).** Every conversion already computes all its bytes before it writes, so the cut is clean:

- `plan` reads the input and returns data: what the file is, its computer and why, the target path, the kind of
  result, the bytes, and whether a file there is new, replaced or refused.
- `run` writes the plan. It checks the target again, because the folder may have changed since.
- `sde` plans and runs one input after the other, as now: an error in the third file leaves the first two written.

**Events and cancel (D14).** Long calls take one object:

```rust
pub trait Monitor {
    fn event(&mut self, e: Event);          // notes, warnings, status, hints, progress, the tape's level
    fn ready(&mut self) {}                  // before sending: `sde` waits for Enter, the GUI returns at once
    fn cancelled(&self) -> bool { false }
}
```

`sde` turns events into today's text, `Note` only with `-v`. The GUI turns them into the log and the progress bar.

Cancel means stop: end a transfer that hangs, because the pocket computer is not receiving or sending, or because
the user changed their mind. There is no orderly end in the middle of a file. Each waiting loop checks the flag:

| Place | Today | Change |
|---|---|---|
| Serial send with RTS/CTS | one write of the whole file; a large one can hang in the system while CTS is off | at most 256 bytes per write, checked each time; the unsent rest is dropped, so that closing the port does not wait for it |
| Serial send, paced | byte by byte | checked per byte |
| Serial receive | polls every 50 ms | checked per poll |
| Playing a tape | a loop every 50 ms | checked there, stream stopped |
| Recording a tape | the callback can already stop it | none |

The audio drivers' error callbacks print from their own thread; they hand the text to the loop instead.

## Milestones

One commit each, tests green before the next.

1. **The guard.** A script runs the old and the new `sde` over the same inputs and compares files, stdout, stderr and
   exit code: `convert` for every file kind and format, folders, floppy images, host drives, `dir`, `del`, `info`, dry
   runs, errors, with and without `-v`. `put` and `get` run over a pseudo-terminal. Temporary, outside the repository.
2. **The move.** The modules go to `sharpdx-io` unchanged, with the pin, `release.yaml`, `pin-cuasm.sh` and the docs
   that name the paths (`library.md`, `development.md`, `Autodetection-Design.md`).
3. **Events and cancel.** No printing left in `sharpdx-io`. Tests cancel a send and a receive on the in-memory port.
4. **Convert as plan and run,** tapes and assembly sources included.
5. **Drives.** A directory listing as data, storing as plan and run. Deleting stays one call with a dry run.
6. **Put and Get.** The chain from `main.rs`: file, computer, link, port, hints, as one plan.
7. **The C binding's feature `io`:** plan and run of a conversion, with events and cancel. Enough for step 2.

## The C binding's feature `io`

- Off by default, as `asm`. The header declares the functions always, also as with `asm`.
- JSON in and out, like `cuasm_assemble`; events through a callback, cancel through a flag that any thread may set.
  Calls block, so the GUI makes them on a worker thread.
- It covered conversions between folders first. The drives came with step 3, Put and Get with step 4; since then `io`
  turns on `serial` and `audio` of `sharpdx-io`.
- **Tested** by `cargo test --workspace --all-features`, already in `release.yaml` and in CI.
- **Emulators stay clean:** a new check in `release.yaml` fails if `cargo tree -p sharpdx-ffi --features asm` names
  `serialport`, `cpal`, `chrono` or `sharpdx-io`.
- **Built** for the GUI with `-p sharpdx-ffi --features asm,io`. The release archives keep `--features asm`.

## Checks at the end of step 1

- The guard shows no difference; all tests pass against the local Calc-U-Asm, with all features and with none.
- Not testable here, so by hand on real hardware: one `put` and one `get` each over a cable with RTS/CTS and over audio.

## After step 1

1. Done. Changes to `sde`, each with `docs/manual.md`: `convert --dry-run` (D5), the `.asm` options (D17), `.tap` instead
   of `.ce140f.bin` for the PC-1401 family (D19, D21; also `docs/formats.md`).
2. The GUI: Convert between folders (done), then floppy images and host drives (done), then Put · Get (done) (D8).
3. Settings and the transfer states are drawn (D20), in light only. Dark follows.

## Not checked

- Which conversions work on floppy images, and for the PC-1403, PC-1360, PC-1401 and PC-1421 beyond adding a
  header and writing a tape. The README's list "Not in `sde` today" rests on trials with PC-1500 and PC-1600 files.
  Milestone 1 covers part of this.
- Calc-U-SDK (D21): its tests and examples don't rely on a `.ce140f.bin` for a PC-1401, PC-1402 or PC-1421, but its
  `AGENTS.md` says that every SC61860 machine gets one. To correct there once `sde` 1.2.0 is released.
