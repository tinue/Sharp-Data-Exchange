# GUI handover, 2026-12-18

Delete this file once the build plan exists.

## State

- The specification is complete: [Specification.md](Specification.md), D1 to D24, no open items.
  [README.md](README.md) describes the screens and follows it. The screenshots and `source/` are older; the
  README's top lists where they differ.
- No code has changed. Branch `dev-1.2.0`.

## Next: the build plan for step 1 (D4, D8)

Move the reusable code out of the `sde` crate into a Rust library layer on top of `sharpdx`, with no change in
how `sde` behaves. The existing tests guard this.

- Probably moves: `serial.rs`, `sender.rs`, `receiver.rs`, `put_cmd.rs`, `get_cmd.rs`, `link.rs`, `hints.rs`,
  `audio_in.rs`, `audio_out.rs`, `wav_cmd.rs`, `disk_cmd.rs`, `paths.rs`, `location.rs`, `asm.rs`, `pocket_device.rs`.
- Probably stays: `main.rs`, `setup.rs`, `verbosity.rs`, `numfmt.rs`.
- The work is less in moving files than in separating results from text: many functions return a finished
  message or print on the way. The GUI needs data, progress events and a cancel signal (D5, D14).
- To settle in the plan: the new crate's name, and how the C binding's optional feature is tested and built.
- `sharpdx-ffi` must still build without the feature, without serial or audio (the emulators).

Build and test as always against the local Calc-U-Asm: `tools/pin-cuasm.sh --local <Calc-U-Asm>` once, then
`tools/build-local.sh test -q --workspace`.

## After step 1

1. Changes to `sde`: `convert --dry-run` (D5), the `.asm` options (D17), `.tap` instead of `.ce140f.bin` for the
   PC-1401 family (D19, D21). Each needs `docs/manual.md`, and D21 also `docs/formats.md`.
2. The GUI: Convert between folders, then floppy images and host drives, then Put · Get (D8).
3. Before the GUI's settings and transfers: draw those screens (D20).

## Not checked

- Which conversions work on floppy images, and for the PC-1403, PC-1360, PC-1401 and PC-1421 beyond adding a
  header and writing a tape. The README's list "Not in `sde` today" rests on trials with PC-1500 and PC-1600 files.
- Whether Calc-U-SDK's tests or examples rely on a `.ce140f.bin` for a PC-1401, PC-1402 or PC-1421 (D21).
