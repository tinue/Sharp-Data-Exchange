# PC-1403 fixtures

## Program areas from the real ROM (`*.bas` → `*.ram.bin`)

Each `NAME.ram.bin` is the program area a PC-1403H stored after the lines of `NAME.bas` were typed: the bytes from
the BASIC start pointer (FF01) to the end pointer (FF03), both `FF` markers included. They were made by
`make_fixtures.py` in this folder, with the real PC-1403H ROM running in the Calc-U-1403 emulator: cold boot, BASIC
PRO mode, each line typed with the harness's `type` command (which presses ENTER), 0.4 s between lines, then the
memory read with `peek`. `lowercase.keys` is the same for key sequences, because the harness types letters as the
plain letter keys: lower case needs SML, √ and π need their keys.

```sh
python3 crates/sharpdx/tests/fixtures/pc1403/make_fixtures.py     # needs ~/Development/calc-u/Calc-U built; rewrites *.ram.bin
```

| Fixture | What it checks |
|---|---|
| `keywords` | each of the 114 keywords typed in full, one per line |
| `abbrev` | every prefix of every keyword with a dot (436 lines): the ROM's abbreviation rule |
| `quirks` | spaces, `TOTAL`, `P R I N T`, `AS N`, `XTO`, strings, `REM`, `DATA`, dots, line numbers with spaces, the colon after the line number, replaced and deleted lines |
| `program` | a realistic program (the example of PC-1403-Ref `PC-140x-BASIC.md` and more) |
| `lowercase` | lower case in and outside strings and after `REM`, the √ key (FC) and SHIFT EXP (π, FB) |

`tests/pc1403.rs` checks that sde tokenizes each `.bas` to exactly these bytes and that the de-tokenized listings
tokenize back to them. sde was not used to make them. For comparison, PocketTools 2.1 `bas2img -p 1403` gives the
same bytes for `keywords` and `program`, but differs on 42 of the 436 abbreviations and on 18 of the 56 `quirks` lines.

## Tape images (`tap/`)

`CHRONO.tap`, `TEST64.tap` (= `test-64/TEST.tap`), `TEST65.tap` (= `test-65/TEST.tap`) and their `.bas` files are the
examples of [PhilippeCavenel/SharpManager-Updated](https://github.com/PhilippeCavenel/SharpManager-Updated)
(`examples/`, commit 597e083), Apache License 2.0 (`LICENSE-Apache-2.0`), unchanged. The `.tap` files were made with
PocketTools (`bas2img`, `bin2wav --tap`), not saved by a PC-1403: PocketTools drops the space after `REM`, which the
ROM keeps, so `tests/pc1403.rs` compares them with the listings minus that space. All their checksums are correct;
`CHRONO.tap` has one 120-byte block checksum.

## Tapes from the real ROM (`wav/`)

Made by `make_wav_fixtures.py` with Calc-U-1403: a PC-1403H with a CE-126P, cold boot, the data typed, then the save
command recorded onto a blank tape. A breakpoint on the ROM's byte writer `TAPE_WRBYTE` (09EE) reads every byte the
ROM sends, so `NAME.tap` holds the ROM's own bytes in sde's `.tap` layout (first nibble sent in the high half), not
bytes made by sde. `NAME.wav` is the emulator's recording, halved from 48 to 24 kHz (the mean of each pair) and with
each ≈ 8 s leader cut to 1 s. Each trimmed WAV was put back into the emulator and loaded by the ROM (`CLOAD`,
`CLOAD M`, `INPUT#`), and the data came back.

```sh
python3 crates/sharpdx/tests/fixtures/pc1403/make_wav_fixtures.py [scenario…]   # needs ~/Development/calc-u/Calc-U built
```

| Fixture | Saved with |
|---|---|
| `csave` | `CSAVE "CAL"` of a 4-line program (its `.tap` equals sde's for the same listing) |
| `csave-password` | `CSAVE "CAL","PW"`: ID 71 |
| `csave-120` | `CSAVE` of exactly 120 body bytes: `FF FF` follows the full block with no block checksum |
| `csave-m`, `csave-m-130` | `CSAVE M` of 4 and of 130 bytes (one block checksum) |
| `print-num`, `print-str` | `PRINT#` of the fixed variables `A` (57) and `A$` |
| `print-simple` | `PRINT#` of the simple variables `AB` (−0.25) and `CD$` |
| `print-array` | `PRINT#` of `B(*)`, `DIM B(3)` |
| `print-array-str` | `PRINT#` of `X$(*)`, `DIM X$(2)*5`: 15 data bytes, a checksum after byte 8 and after byte 15 |
| `print-mixed` | `PRINT# "M";A,B$,C(*)` |
| `two-files` | `CSAVE "P1"` and `CSAVE M "M1"` on one tape; its `.tap` is the two files one after the other |

`real/cal-csave.wav` was recorded from a real PC-1403H and CE-126P (`CSAVE "CAL"`, a 20-line program; 2026-12-04, the
`MIC` plug into a line input, about −26 dBFS). It is trimmed the same way (`make_wav_fixtures.py --trim`) but not
amplified. It is too quiet to load in the emulator, as it would be on the machine; it is here for the decoder's
tolerance to real audio.

## Disk files (`disk/`)

What the real PC-1403H ROM wrote with its own disk commands onto Calc-U-1403's host drive (CE-140F), made by
`make_disk_fixtures.py` (needs Calc-U built): `CAL.BAS` (`SAVE`: 16-byte header type 21, the program area with its
`FF` markers), `CALA.BAS` (`SAVE …,A`: the ROM's listing, CR LF, `1A`), `AE.BIN` (`SAVE M` with an entry address:
header type 10, length, start, entry), `D.TXT` (`PRINT#` of `"AB"+CHR$ 252` and `12`). The program is the one of
`wav/csave.tap`. `crates/sde/tests/disk_image.rs` checks that sde reads them and writes the same bytes. `--check FOLDER` runs the
other direction: the ROM loads (and runs) what sde stored in FOLDER.
