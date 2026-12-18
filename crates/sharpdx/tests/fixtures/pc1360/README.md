# PC-1360 fixtures

Everything here comes from the real PC-1360 ROM (version 5) running in Calc-U-1403's headless harness
(`calcu --product c1403`, `model PC-1360`, a 32 KB card in slot 1, cold boot, `Y` to the memory question), never
from sde. The scripts take `--calcu DIR` (default `~/Development/calc-u/Calc-U`) and `--calcu-bin FILE` (default
`DIR/build/c1403/library/harness/cli/calcu`).

## Program areas and listings (`*.bas` → `*.ram.bin`, `*.lst`)

`make_fixtures.py` types each line of `NAME.bas` in PRO mode with the harness's `type` (0.4 s between lines), reads
the program area from the BASIC start pointer (FFD7) to the end pointer (FFD9), both `FF` markers included, into
`NAME.ram.bin`, then lets the ROM write its own listing with `SAVE "X:L",A` onto the host drive (`NAME.lst`: CR LF,
a final `1A`). `lowercase.keys` lists key sequences instead of text: lower case needs SML.

```sh
python3 crates/sharpdx/tests/fixtures/pc1360/make_fixtures.py [NAME…]
```

| Fixture | What it checks |
|---|---|
| `keywords` | each of the 124 keywords of the `Pc1360` table typed in full |
| `abbrev` | every dotted prefix of every keyword (251 lines): the ROM's abbreviation rule |
| `quirks` | the PC-1403's quirks (spaces, `TOTAL`, `P R I N T`, `AS N`, strings, `REM`, `DATA`, dots, the colon after the line number, replaced and deleted lines) and the line numbers the ROM compiles to `1F hi lo` behind `GOTO`, `GOSUB`, `THEN`, `RESTORE`, `ARUN`, `AUTOGOTO` and `ON … GOTO/GOSUB` lists, with the cases that stay digits |
| `program` | a realistic program with the PC-1360's graphics and file words |
| `chars` | the shifted characters, `√` (FC) and `π` (FB) |
| `lowercase` | lower case in and outside strings, after `REM`, a lower-case keyword (stays letters), √ and π keys |
| `kanji` | the 8 words of the kanji model (`Pc1360K` table): on the PC-1360 they stay letters, partly with keywords inside |

What the ROM shows that the PC-1403 does differently: the space after `REM` is not kept, lower case outside strings
stays lower case, and line numbers are compiled. In the `.lst` listings the ROM writes a space before each keyword
(unless the line starts or a space is already there) and after it (unless the line ends), compiled line numbers in
decimal, and `FB`/`FC` as ` PI `/` SQR `, inside strings too.

## Tapes (`wav/`)

`make_wav_fixtures.py` runs the scenarios of the PC-1403 script on the PC-1360 with a CE-126P: the data typed, the
save command recorded onto a blank tape, and a breakpoint on the CPU ROM's byte writer `TAPE_WRBYTE` (160A) reads
every byte the ROM sends (`NAME.tap`, sde's `.tap` layout). `NAME.wav` is the recording, halved to 24 kHz, each 8 s
leader cut to 1 s; every trimmed WAV was loaded back by the ROM (`CLOAD`, `CLOAD M`, `INPUT#`) and the data came
back. Machine code lives at E000 (free card RAM). `--check DIR` loads sde-written tapes on the ROM.

| Fixture | Saved with |
|---|---|
| `csave` | `CSAVE "CAL"`: ID 72 |
| `csave-password` | `CSAVE "CAL","PW"`: ID 73 |
| `csave-120` | `CSAVE` of exactly 120 body bytes |
| `csave-m`, `csave-m-130` | `CSAVE M` of 4 and 130 bytes: ID 76 |
| `print-num`, `print-str`, `print-simple`, `print-array`, `print-mixed` | `PRINT#` as in the PC-1403 fixtures: ID 74 |
| `two-files` | `CSAVE "P1"` and `CSAVE M "M1"` on one tape |

The ROM's framing (bank 4, `TAPE_WRHEAD` 689F, `CSAVE_BODY` 6132) is the PC-1403's: an 8 s leader, ID, name and
header bytes with 1/5 stop bits, the body with 1/2, a block checksum every 120 bytes but none right before `FF FF`.

## Disk files (`disk/`)

`make_disk_fixtures.py` saves with the ROM's own disk commands onto the host drive (CE-140F): `CAL.BAS` (`SAVE`),
`CALA.BAS` (`SAVE …,A`), `AE.BIN` (`SAVE M "X:AE.BIN",&E000,&E003,&E002`), `D.TXT` (`PRINT#`). The 16-byte headers are
the PC-1403's with byte 1 = `30` (the PC-1403 writes `20`). The PC-1360's `LOAD` takes `30`–`37` and stops at `20`–`27`
and `38`/`40` with `ERROR 9` (tried by patching byte 1 of `CAL.BAS`). `--check FOLDER|IMAGE.floppy.yaml:0` loads what sde stored.
