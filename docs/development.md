# Developing Sharp-Data-Exchange

How to build, test and release Sharp-Data-Exchange. The user documentation is the
[manual](manual.md).

## Building

```
cargo build --release -p sde
```

`target/release/sde` is the CLI; it links only the system C library and the system's audio and serial-port
libraries. On Linux, building needs the ALSA and libudev development packages (`libasound2-dev` and `libudev-dev` on
Debian/Ubuntu, `alsa-lib-devel` and `systemd-devel` on Fedora). The C
library alone (`cargo build --release -p sharpdx-ffi`) needs neither. On macOS, `install.sh` builds the release
binary and copies it to `~/.local/bin`.

The repository is a Cargo workspace of five crates:

| Crate | Path | Builds |
|---|---|---|
| `sharpdx` | `crates/sharpdx` | the Rust library: formats, headers, tokenizer (no dependencies) |
| `sharpdx-messages` | `crates/sharpdx-messages` | the text of everything the libraries report |
| `sharpdx-ffi` | `crates/sharpdx-ffi` | its C ABI: `libsharpdx.a`, `libsharpdx.dylib`/`.so`/`sharpdx.dll`, `include/sharpdx.h` |
| `sharpdx-io` | `crates/sharpdx-io` | what `sde` and the GUI share: files, floppy images, host drives, serial, audio, assembling |
| `sde` | `crates/sde` | the `sde` program: arguments, prompts, text, setup |

A plain `cargo build --release` builds all of them. The C library's feature `asm`
(`cargo build --release -p sharpdx-ffi --features asm`, as in the release archives) adds the disassembler and the
assembler of [cuasm](https://github.com/tinue/Calc-U-Asm): see [library.md](../library.md#disassembler-feature-asm).

To build against a cuasm checkout instead of the pinned release (trying a cuasm change before it is released), run
`tools/pin-cuasm.sh --local ../path/to/Calc-U-Asm` once, then `tools/build-local.sh`. The override is a cargo patch
in `target/train-local/`. The pin and `Cargo.lock` stay as they are. ReleaseIt's `release --local` does
both steps and installs `sde`; `release train --local` does them for the whole chain.

## The GUI

`gui/` is the desktop GUI, Qt 6 Widgets on the C library with its feature `io`. Its design and
decisions are in [gui-design/Specification.md](gui-design/Specification.md), what is open in [todo.md](../todo.md). It needs Qt 6.4 or later and CMake;
Cargo is called by the build, through `tools/build-local.sh`.

```
cmake -S gui -B build/gui -G Ninja
cmake --build build/gui
ctest --test-dir build/gui -j 4
```

The tests drive the real window without showing it. `SDE_GUI_SHOTS=<folder>` makes `places_test` (the design's screens
A to I), `convert_test`, `transfer_test`, `manager_test` and `settings_test` save pictures of it. `tests/Screen.hpp` is
what the first four share. No test opens a real serial port or audio device.

`gui/faceplates/<computer>.jpg` are the pictures of the computers, 600 px wide, made from the faceplates of Calc-U
(`products/calc-u-1600/faceplate/` and `sc61860/faceplate/`; its generators also draw computers that no emulator shows,
such as the PC-1475). A computer without one is shown by its name. To add one:

```
uv run build_svg_1475.py -o /tmp/pc1475.svg      # writes the PNG next to it
magick /tmp/pc1475.png -background black -alpha remove -alpha off -resize 600x -quality 90 -strip gui/faceplates/pc1475.jpg
```

The packages are in `gui/packaging/`, and the `gui-*` jobs of `.github/workflows/release.yml` make them:

| Platform | Package | Made with |
|---|---|---|
| macOS (Apple Silicon) | `.dmg`, signed and notarized | `cmake --install`, macdeployqt, `.github/actions/mac-sign-dmg` |
| Windows (x86_64, arm64) | setup, not signed | `cmake --install` (with windeployqt), `windows/setup.iss` (Inno Setup) |
| Linux (x86_64, aarch64) | AppImage | `linux/appimage.sh` (linuxdeploy) |

`gui/packaging/linux/container.sh` does the Linux job on a Mac, in Podman: build, tests, AppImage, and a picture of the
started AppImage. To try the jobs on GitHub without a release, push the branch and run
`gh workflow run release.yml --ref <branch> -f gui_only=true`. `gui/packaging/make-icons.sh` makes all icons from one
drawing; run it after a change of the drawing and commit the results.

## Testing

```
cargo test          # byte-parity, round-trip, unit, and C-ABI tests (whole workspace)
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

The tree is not kept rustfmt-clean (nothing checks it); format only the code you change, not the
whole tree.

The byte-parity test compares `convert` output with the Java tool's fixtures. The CE-158 header's filename field is
the one difference (sde upper-cases it) and is compared as "don't care"; payloads match exactly.

`get`/`put`'s serial transport, config file, and pacing/receive logic are unit tested against an in-memory
transport double (no real hardware needed to run `cargo test`). Manually verified: real serial transfers against a
real PC-1600 on macOS, and port auto-detection on macOS. Still untested: real PC-1500/CE-158X transfers, and port
auto-detection on Windows and Linux. The floppy support was checked against files
the PC-1600 ROM wrote in Calc-U-1600.

### The sde manager

`crates/sharpdx-io/src/manager/manager.asm` runs on the PC-1600; `sde` assembles it when it has to send it. Its protocol
is in [formats.md](formats.md). A change to the protocol raises `VERSION` in `manager.asm` and in `mod.rs`.
`cargo test` runs the client against a simulated manager. `crates/sde/tests/emulator` runs the real one in Calc-U-1600. It
needs Calc-U-SDK, Calc-U and the ROMs, so it isn't part of `cargo test` or of the CI. Build `sde` first, then:

```
cd ../../../calc-u/Calc-U-SDK/python
uv run python -m pytest -q -n 6 <Sharp-Data-Exchange>/crates/sde/tests/emulator
```

`test_gui.py` there drives the GUI against it and needs the GUI's tests in `build/gui`; without them it is skipped.

## The keyword table

The BASIC keyword tables come from
[`Keyword-Tokens.md`](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/Keyword-Tokens.md) in
[Sharp-BASIC-Ref](https://github.com/tinue/Sharp-BASIC-Ref), included as a git submodule at
`external/Sharp-BASIC-Ref`. `crates/sharpdx/build.rs` (`build/keywords.rs`) parses it and generates the tables that
`crates/sharpdx/src/keywords.rs` includes, and the build fails with file:line when a row breaks the format rules
stated in that file. Clone with the submodule:

```
git clone --recursive https://github.com/tinue/Sharp-Data-Exchange
git submodule update --init                 # in an existing clone
```

- **Edit the table** in Sharp-BASIC-Ref. To build against an unpushed checkout, set
  `SHARP_BASIC_REF=/path/to/Sharp-BASIC-Ref`.
- **Take a new table version:** `git -C external/Sharp-BASIC-Ref pull origin main`, run `cargo test`, then commit
  the new submodule pointer.
- **Add a BASIC dialect:** add a ``## Table `Id` `` section (or a tagged column, `Id/tag`, in an existing
  table) and a row in its Sets table in Sharp-BASIC-Ref, add a `Device` variant for the new set in
  `crates/sharpdx/src/registry.rs` and its facts there (`tape_series`, `has_ce140f`, `keyword_set`), then update the
  submodule pointer.

## Messages

The libraries (`sharpdx`, `sharpdx-io`) report codes with values, never text. `sde`, the GUI and the C library turn
them into text with the crate `sharpdx-messages`. Codes, values and texts are in one table,
[`messages/messages.txt`](../messages/messages.txt), whose head explains the format. The build generates the enum
`sharpdx::Code` and one constructor per code (`sharpdx::msg`) from it, and fails with file:line on a mistake.

To add an error or a note:

1. Add an entry to the table. `text` is for everyone and never names an option or a command; add `sde` where the
   user of `sde` needs to know one.
2. Report it: `bail!(msg::area_what(values))`, `.with_context(|| msg::area_what(values))` to say what was being done when
   another error came up, or `mon.note(msg::area_what(values))` in `sharpdx-io`.

Rules:

- A code is permanent once released. Its wording may change.
- Text from elsewhere (the system, a driver, cuasm) is passed on as a value.
- Tests in the libraries compare codes; tests that run `sde` compare its text.
- What stays text: `sde info`, the hints, cuasm's diagnostics, and the errors of `sde`'s own argument handling.

## The manual

[`docs/manual.md`](manual.md) is the specification of the CLI's behavior: write it before building a change.
The manual follows the Calc-U documentation style and also builds as a PDF:
`tools/manual-pdf.sh` (needs pandoc, typst, node and `npm ci` in `tools/manual-pdf/`).

## Releasing

Releases are cut with the `release` command from [ReleaseIt](https://github.com/tinue/ReleaseIt), configured in
[`release.yaml`](../release.yaml); see also [`CHANGELOG.md`](../CHANGELOG.md).
