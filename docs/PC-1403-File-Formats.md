# PC-1403 program files: the formats in circulation and what sde reads

Survey of 2026-11-30: which files PC-1403 (and other SC61860) programs come in, how each is laid out and recognised,
and which of them sde supports. Machine facts (the tape format, the line format) are in
[PC-1403-Ref](https://github.com/tinue/PC-1403-Ref): `Shared/Tape-Format.md`, `Shared/BASIC-Program-Format.md`,
`PC-140x/PC-140x-BASIC.md`. "PT" is PocketTools 2.1 (Mücker et al., LGPL v3), sources `bin2wav.c`, `wav2bin.c`,
`bas2img.c` of release 211c1d2 (the peil-partner site is gone; Wayback copy).

## What circulates

| Format | What it is | Written by | Found for the PC-1403 | sde |
|---|---|---|---|---|
| BASIC listing (`.bas`, `.txt`) | text | everyone | nearly everything on the web: Pühringer's archive, qsl.net, ffxx68/sharp-pc-software, SharpManager-Updated | read, write |
| `.tap` | the tape bytes of one file, checksums included, no leader | PT `bin2wav --tap`, `wav2bin --type=tap`; SharpTools `sharp_tap.py wrap`; SharpManager-Updated (through PT); made for Olivier De Smet's Android emulators | yes: SharpManager-Updated's examples (Apache 2.0), PT's `HELLO.tap` | **read** 70, 71, 76, and 74 as data (`info`, WAV); **write** 70, 76, and 74 from a WAV |
| `.img` | the bare program lines as in RAM, no header, no end mark by default (`bas2img -e` adds one `FF`) | PT `bas2img`, `wav2bin --type=img` | no free sample (every `.tap` holds one) | **read**, **write** (`-f img`) |
| `.bin` (SharpTools) | the same lines plus the `FF` end mark | SharpTools `sharp_tok.py`, `sharp_tap.py strip` | — | read when named `.img` |
| `.bin` | raw machine code, no address | PT `wav2bin --type=bin`, pasm, SharpTools `sharp_b2ml.py` | — | with `--start-address` |
| `.ADR`, `.CFG` | side files with the load address (`0xFF3F`; `startaddr=`) | PT scripts, SharpTools; `wav2bin -m` | rare | no |
| `.shc` | Transfile PC plus: the `.tap` bytes without checksums, end marks cut | Transfile (DOS); PT | none found; layout known only from PT's code | no |
| `.sha`, `.khx`, data/reserve images | Transfile text, DSave-30 hex, PRINT#/reserve images | Transfile, PT | none for the PC-1403 | no |
| Intel HEX, `.dmp`, `.hex` | addressed machine code as text | pokecom-go-plus, sc61box | in those projects | no |
| WAV | audio | the machines, PT, emulators | yes | **read**, **write** (`-f wav`) |

PockEmul loads only WAVs for these machines; MAME's pocketc drivers have no cassette or quickload, only NVRAM.
`.typ` in the PT manual is a placeholder ("the extension of the chosen type"), not a format.

## `.tap`

One disk byte per tape byte, its first nibble sent in the high half. Program bytes, end marks and checksums
therefore appear as their values; the name, the password and the `CSAVE M` header, which the tape sends low nibble
first, appear nibble-swapped. PT writes every byte unchanged and swaps those fields in advance (`WriteHeadToBinWav`),
`wav2bin` swaps them back (`ReadByteFromTap`).

| Offset | Bytes | Content |
|---|---|---|
| 0 | 1 | ID: `70` BASIC, `71` BASIC with password, `76` machine code (`74` data; `72`/`73` the PC-1360/1475 series) |
| 1 | 8 | name: `F5`, up to 7 characters, `00` padding, in reverse order and nibble-swapped; so byte 8 is `5F` |
| 9 | 1 | name checksum |
| 10 | 8 + 1 | `71`: the password, coded like the name, and its checksum |
| 10 | 8 + 1 | `76`: four bytes of unsettled meaning, start high, low, length − 1 high, low, each nibble-swapped; checksum |
| then | n | the body: program lines without the start `FF`, or the data; a checksum after every 120 bytes, except right before the end |
| end | 3 | `FF FF`, then the checksum of the last 1–120 body bytes and the first `FF` |

Checksum, per byte in disk order: `s += b >> 4; if s > 0xFF: s = (s + 1) & 0xFF; s = (s + (b & 0x0F)) & 0xFF`, from 0
before the name, before each header block, before the body and after each block checksum (PT `CheckSumB1`; Sharp's
definition, Tape-Format.md). It verifies every checksum of the five real files below.

The same layout holds for the bytes the PC-1403 ROM hands its tape writer (`TAPE_WRBYTE` at 09EE, which sends A low
nibble first): read in the emulator for `CSAVE M "AB";&8100,&8103` and for 120-byte BASIC and machine-code bodies,
which end `FF FF cs` with no block checksum. sde's `crates/sharpdx/src/pc1403/tape.rs` tests rebuild those streams byte for byte.

**The four `CSAVE M` header bytes:** PT writes `00 00 00 00` and its reader ignores them; the ROM wrote `00 00 00 00`
after a cold boot in the emulator; a real PC-1403H wrote `33 32 32 34` and `33 34 30 35` (PC-1403-Ref). sde reads
them without insisting on a value, reports them (`sde info`, `SdeTapeImage::reserved`) and writes `00 00 00 00`.

**Recognition:** ID 70, 71, 72, 73, 74 or 76, byte 8 = `5F`, and a matching name checksum. A bare program would need a line
number of 28672 or more and both of the other matches; sde then walks the body and checks every checksum.

**Samples:** SharpManager-Updated `examples/` (`CHRONO.tap`, two `TEST.tap`; Apache 2.0, in `crates/sharpdx/tests/fixtures/pc1403/tap/`);
PT's `HELLO.tap` (a PC-1401 file); Queen's Quest in SharpManager-Updated (19 blocks, the author's property, so not a
fixture; sde reads it without a problem). No real `76` file was found.

**SharpManager:** both SharpManager versions swap the nibbles of tap bytes 1–7 before their Arduino sends them high
nibble first, which by this layout sends the name wrong. That would fit SharpManager-Updated's note that named files
failed to `CLOAD` while a nameless one loaded (inference, not tested). sde writes `.tap` as PT does.

## `.img`

The program lines `[line hi][line lo][length][body][0D]…` as in RAM, without the start marker; no end mark by default
(PT `bas2img`; `-e` appends one `FF`; SharpTools' variant ends in `FF`). Nothing in it says which machine it is for: the
line format is that of every new-series Sharp and of the PC-1500, and the tokens overlap. For a file named `.img`,
sde rules out the machines whose token format the lines don't follow (the `structure` clue, see the
[manual](manual.md#273-which-pocket-computer)), and `--device` names the machine; 0–2 trailing `FF` are accepted.
Under another extension `sde info` only notes "bare tokenized program lines". The C ABI's
`sde_detokenize` takes it with `SDE_DEVICE_PC1403`, or `SDE_DEVICE_PC1360` for PC-1360 lines (`FE xx` tokens, which
the `structure` clue tells apart).

## Model differences

| Models | Tape IDs (BASIC / code) | Body | End | Tokens |
|---|---|---|---|---|
| PC-1245 … 1255 (old series) | 20 / 26 | checksum every 8 bytes, sum reset every 80 | `F0` | old 1-byte set, old character set |
| PC-1260/61/62, 1350, 1401/02, 1421, 1403/03H, 1425, 1450, 1460 | 70 / 76 | checksum every 120 | `FF FF` cs | 1 byte 80–EF; the PC-1403/1425 also `EF xx`; the PC-1421 its own table |
| PC-1360, 1475, 1280 | 72 / 76 | checksum every 120 | `FF FF` cs | always `FE xx`; line numbers after jumps as `1F hi lo` |

A PC-1401/1402 `.tap` has the same layout as a PC-1403 one, and sde reads it, but its tokens are the PC-1401's: the
PC-1401 has no `EF` table and lacks a few keywords. The `sde` program reads it with the PC-1403's keywords, the
library with the PC-1401's when it gets `SDE_DEVICE_PC1401`.

The PC-1360 row is checked against the PC-1360 ROM in Calc-U-1403 (`crates/sharpdx/tests/fixtures/pc1360/`): its
`CSAVE` writes 72 (73 with a password), and its `CSAVE M` and `PRINT#` tapes are the PC-1403's 76 and 74 byte for
byte, framing included, so they load on either machine. sde reads and writes the PC-1360's tapes; the PC-1475
shares the IDs and is told apart by its tokens, and the PC-1280 shares them too but has no keyword table in sde yet. On a CE-140F disk the PC-1360 writes the PC-1403's
16-byte header with `30` in byte 1 (`FF 30 …`), and its `LOAD` refuses the PC-1403's `FF 20 …` with `ERROR 9`. PT's default load addresses for a `76` file
without `-a`: PC-1403 E030, PC-1401 3800 (old ROM) / 2000, PC-1350 2030.

## Checked against PocketTools

On the fixtures in `crates/sharpdx/tests/fixtures/pc1403/`: `bin2wav --tap` writes the same `.tap` as sde, byte for byte, for BASIC and
machine code, 120-byte bodies included, and `wav2bin` reads sde's files back. PT's `bas2img -p 1403` agrees with the
ROM on every keyword typed in full and on the test program, but not on 42 of the 436 dotted abbreviations (`AS.`,
`CU.`, `CA.`, …, PT uses its own table), nor on spaces inside keywords (`P R I N T`, `AS N`), the space after `REM`
(which the ROM keeps) and the colon or spaces after the line number. sde follows the ROM.
