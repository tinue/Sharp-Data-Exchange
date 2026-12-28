# Sharp-Data-Exchange Formats Manual

A Sharp pocket computer gets a program out in three ways: on cassette tape, over a serial cable and onto a floppy
disk. Each way writes the bytes differently: with or without a header, with or without checksums. This manual
lays out those formats for the PC-1500, PC-1500A, PC-1600, PC-1403, PC-1403H, PC-1360, PC-1365 and their relatives, then lists the files
Sharp-Data-Exchange reads and writes and how it converts one into another.

Every byte dump below was produced by the machines' own ROMs, running in the Calc-U-1600 and Calc-U-1403
emulators, unless the text says otherwise. The commands that use these formats are in the
[Sharp-Data-Exchange manual](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/manual.md).

## Contents

- Part I: The machines' formats.
  [1 At a glance](#1-at-a-glance) ·
  [2 The program in memory](#2-the-program-in-memory) ·
  [3 PC-1600](#3-pc-1600) ·
  [4 PC-1500 and PC-1500A](#4-pc-1500-and-pc-1500a) ·
  [5 PC-1403 and PC-1360](#5-pc-1403-and-pc-1360)
- Part II: Sharp-Data-Exchange's files.
  [6 The files Sharp-Data-Exchange reads and writes](#6-the-files-sharp-data-exchange-reads-and-writes) ·
  [7 How Sharp-Data-Exchange converts](#7-how-sharp-data-exchange-converts) ·
  [8 The protocol of the sde manager](#8-the-protocol-of-the-sde-manager)
- Part III: Explanation.
  [9 Why there are tape images](#9-why-there-are-tape-images) ·
  [10 Why only the tape carries checksums](#10-why-only-the-tape-carries-checksums)
- Appendices.
  [A Sources](#a-sources) ·
  [B Words used in this manual](#b-words-used-in-this-manual)

---

## Part I: The machines' formats

### 1 At a glance

| Machine | Tape (WAV) | Serial | Floppy |
|---|---|---|---|
| PC-1600 | 48-byte header; 2 checksums | 16-byte header; none | the serial file, byte for byte |
| PC-1500, PC-1500A | 40-byte header; 1 checksum per 80 bytes | 27-byte header; none | no drive exists |
| PC-1403, PC-1403H | ID, name and address blocks; 1 checksum per 120 bytes | none from BASIC | 16-byte header; none |
| PC-1460, PC-1425 | as the PC-1403 | not described here | as the PC-1403 |
| PC-1401, PC-1402, PC-1421, PC-1260, PC-1261, PC-1262, PC-1350, PC-1450, PC-2500 | as the PC-1403 | none described | none |
| PC-1245, PC-1250 to PC-1255 | the older format ([5.5](#55-pc-1245-and-pc-1250-to-pc-1255)) | none | none |
| PC-1360, PC-1365, PC-1475 | as the PC-1403, its own IDs for BASIC | none used | as the PC-1403, its own second byte |

Three rules hold for every machine:

- **Every channel has a header.** It says what the file is (BASIC or machine code), how long it is and, for
  machine code, where it goes.
- **Only the tape carries checksums in the stream.** The serial and floppy files are the header and the payload,
  with nothing after it.
- **The payload is the program as it stands in memory**, give or take the end mark
  ([2.2 End marks](#22-end-marks)).

This diagram shows which channel each machine has:

```mermaid
flowchart LR
    p16["PC-1600"] --> t16["tape: CE-1600P"]
    p16 --> s16["serial: COM1:"]
    p16 --> f16["floppy: CE-1600F"]
    p15["PC-1500"] --> t15["tape: CE-150"]
    p15 --> s15["serial: CE-158"]
    p14["PC-1403, PC-1425, PC-1460"] --> t14["tape: CE-126P"]
    p14 --> f14["floppy: CE-140F"]
    p141["PC-1401, PC-1421, PC-1261,<br/>PC-1350, PC-1450, PC-2500"] --> t14
    p125["PC-1245, PC-1250 to PC-1255"] --> t14
    p136["PC-1360, PC-1475"] --> t14
    p136 --> f14
```

### 2 The program in memory

#### 2.1 Lines

Every machine but the PC-1245 and PC-1250 to PC-1255 ([5.5](#55-pc-1245-and-pc-1250-to-pc-1255)) stores a BASIC line the
same way:

```text
[line number, 2 bytes, high first] [length, 1 byte] [tokens ...] [0D]
```

The length counts the bytes after it, the `0D` included. The tokens differ:

| Machine | Keyword codes | A line number after `GOTO`, `GOSUB`, `THEN` |
|---|---|---|
| PC-1500 | two bytes: `F0 xx`, `F1 xx`; peripherals `E6 xx` (CE-150), `E8 xx` (CE-158) | ASCII digits |
| PC-1600, `MODE 0` | as the PC-1500, plus `F2 xx` | binary: `1F hi lo 00`; also after `ELSE`, `RESTORE`, `RESUME`, `RUN` and each `,` of `ON … GOTO`. Digits from a calculated one on (`GOTO 20+A`) |
| PC-1600, `MODE 1` | as the PC-1500 | ASCII digits |
| PC-1403 | one byte `80`–`EF`, two bytes `EF xx` | ASCII digits |
| PC-1360, PC-1475 | two bytes: `FE xx` | binary: `1F hi lo`; also after `RESTORE`, `ARUN`, `AUTOGOTO` and each `,` of `ON … GOTO` |

The program `10 PRINT "HELLO"` / `20 GOTO 10` in memory:

```text
PC-1500  00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D   00 14 05 F1 92 31 30 0D
PC-1600  00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D   00 14 07 F1 92 1F 00 0A 00 0D
PC-1403  00 0A 09 DE 22 48 45 4C 4C 4F 22 0D      00 14 04 C6 31 30 0D
PC-1360  00 0A 0A FE 60 22 48 45 4C 4C 4F 22 0D   00 14 06 FE 2B 1F 00 0A 0D
```

The token values are listed in
[Keyword-Tokens.md](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/Keyword-Tokens.md).

#### 2.2 End marks

In memory a program ends in `FF`; the PC-1403 and the PC-1360 also start it with `FF`. The channels treat the marks differently:

| Machine | Tape | Serial | Floppy |
|---|---|---|---|
| PC-1600 | none | none | none |
| PC-1500 | `FF` at the end, counted in the length | none | — |
| PC-1403, PC-1360 | `FF FF` and a checksum at the end; no start mark | — | `FF` at the start and at the end |

Machine code has no end mark anywhere. It is the bytes from the start address to the end address.

### 3 PC-1600

#### 3.1 Tape (CE-1600P, MODE 0)

`CSAVE` and `CSAVE M` write a header block and a data block, each behind its own lead-in:

```text
lead-in | header: 48 bytes | checksum: 2 bytes | "1"
lead-in | data: n bytes    | checksum: 2 bytes | "1"
```

**Signal.** Each bit is one cycle: `0` is a short cycle (about 3 kHz), `1` a long one (about 1.2 kHz). A byte is a
start bit `1` and the 8 data bits, most significant first; there is no stop bit. The header's lead-in is 10 000 `0`,
40 `1`, 40 `0` and one `1`; the data block's is 11 000, 20, 20 and one `1`.

**Header**, 48 bytes; numbers low byte first:

| Offset | Bytes | Content |
|---|---|---|
| `00` | 1 | type: `02` BASIC, `01` machine code |
| `01` | 16 | name as typed, padded with `00` |
| `11` | 1 | `0D` |
| `12` | 2 | length of the data, exact |
| `14` | 2 | load address (BASIC: `0000`) |
| `16` | 2 | run address; `FFFF` with `FF` at `1F` is none |
| `18` | 1 | sub-type: `01` BASIC, `00` machine code, `02` Reserve |
| `19` | 4 | month, day, hour, minute of the clock |
| `1D` | 3 | top bytes of the length, the load address (its bank) and the run address |
| `20` | 16 | `00` |

**Checksum**: the number of 1 bits in the block, 16 bits, high byte first. The data block gets one checksum, however
long it is.

`CSAVE "TEST"` of the program in [2.1](#21-lines):

```text
02 54 45 53 54 00 00 00 00 00 00 00 00 00 00 00 00 0D 17 00 00 00 00 00 01 01 01 00 00 ...  00 18
00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D 00 14 07 F1 92 1F 00 0A 00 0D  00 3B
```

`CSAVE M "CODE";#0,&C0C5,&C0C8`:

```text
01 43 4F 44 45 00 ... 00 0D 04 00 C5 C0 FF FF 00 01 01 00 00 00 00 FF 00 ... 00  00 32
00 0A 0A F0  00 08
```

In `MODE 1` the CE-1600P reads PC-1500 tapes ([4.1](#41-tape-ce-150)) and refuses to write any (`ERROR 110`). A
PC-1600 with a CE-150 writes PC-1500 tapes, bit for bit; nothing on such a tape tells it from a PC-1500's.

#### 3.2 Serial (COM1:, COM2:)

`SAVE "COM1:"` and `BSAVE "COM1:",…` send a 16-byte header and the payload. Numbers are low byte first:

| Offset | Bytes | Content |
|---|---|---|
| `00` | 4 | `FF 10 00 00` |
| `04` | 1 | type: `21` BASIC, `10` machine code |
| `05` | 3 | length of the payload, exact |
| `08` | 3 | load address with its bank (machine code; else `000000`) |
| `0B` | 3 | run address with its bank (machine code; low 16 bits `FFFF` is none) |
| `0E` | 2 | `00 0F` |

The header has no name: the name is the disk's or the receiver's. There is no checksum and no end mark.

```text
SAVE "COM1:"
FF 10 00 00 21 17 00 00 00 00 00 00 00 00 00 0F
00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D 00 14 07 F1 92 1F 00 0A 00 0D

BSAVE "COM1:",#0,&C0C5,&C0C8
FF 10 00 00 10 04 00 00 C5 C0 00 FF FF 00 00 0F  00 0A 0A F0
```

A text file (`SAVE "COM1:",A`) has no header: lines end in CR LF and the file in `1A`.

#### 3.3 Floppy (CE-1600F) and RAM disk

`SAVE "X:TEST"` and `BSAVE "X:CODE",…` write the same bytes as the serial port: a file on the disk is the serial
stream, header included. The disk's own structure (boot sector, FAT, 48 directory entries per side) is around the
file, not in it. The CE-140F writes the same disk layout, so a disk goes between a PC-1600 and a PC-1403.

### 4 PC-1500 and PC-1500A

#### 4.1 Tape (CE-150)

```text
lead-in | A | header: 40 bytes | checksum: 2 bytes | pause
        | data, a checksum after every 80 bytes and after the last ones | pause | 55 | pause
```

**Signal.** A bit is a burst: `0` is 4 cycles of about 1.25 kHz, `1` is 8 cycles of about 2.5 kHz. A byte is two
nibbles, the low nibble first; each nibble is a start bit `0`, 4 bits with the least significant first, and 6 stop
bits `1`. The lead-in is about 8 s of `1`. A single nibble `A` precedes the header.

**Header**, 40 bytes; numbers high byte first:

| Offset | Bytes | Content |
|---|---|---|
| `00` | 8 | `10 11 12 13 14 15 16 17` |
| `08` | 1 | type: `01` BASIC, `00` machine code |
| `09` | 16 | name, padded with `00` |
| `19` | 9 | `00` |
| `22` | 2 | load address: the program start (`40C5` on a stock PC-1500) or the code's first address |
| `24` | 2 | length − 1; a BASIC length counts the `FF` end mark |
| `26` | 2 | run address (BASIC `0000`; machine code `FFFF` is none) |

**Checksum**: the sum of the bytes, 16 bits, high byte first. It follows the header, every 80 data bytes and the
last 1 to 80 data bytes, the `FF` included; each checksum starts a new sum.

`CSAVE "TEST"`:

```text
A
10 11 12 13 14 15 16 17 01 54 45 53 54 00 ... 00 40 C5 00 15 00 00  02 F7
00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D 00 14 05 F1 92 31 30 0D FF  06 69
55
```

`CSAVE M "CODE";&40C5,&40C8`:

```text
A
10 11 12 13 14 15 16 17 00 43 4F 44 45 00 ... 00 40 C5 00 03 FF FF  04 BD
00 0A 0A F0  01 04
55
```

#### 4.2 Serial (CE-158)

With `SETDEV CO`, `CSAVE` and `CSAVE M` send a 27-byte header and the payload. Numbers are high byte first:

| Offset | Bytes | Content |
|---|---|---|
| `00` | 1 | `01` |
| `01` | 1 | type: `40` BASIC, `41` Reserve Area, `42` machine code, `48` variables |
| `02` | 3 | `COM` |
| `05` | 16 | name, padded with `00` |
| `15` | 2 | load address; read back only for machine code |
| `17` | 2 | length − 1 (meaningless for variables) |
| `19` | 2 | machine code: run address, `FFFF` is none; BASIC: the program's end address + 1 |

There is no checksum and no end mark: the payload is 1 byte shorter than on tape.

```text
CSAVE "TEST"
01 40 43 4F 4D 54 45 53 54 00 00 00 00 00 00 00 00 00 00 00 00 40 C5 00 14 40 DA
00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D 00 14 05 F1 92 31 30 0D

CSAVE M "CODE";&40C5,&40C8
01 42 43 4F 4D 43 4F 44 45 00 ... 00 40 C5 00 03 FF FF  00 0A 0A F0
```

The Reserve Area and variables payloads are described in the Sharp-Data-Exchange manual,
[30.5](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/manual.md#305-reserve-area-sdar) and
[30.6](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/manual.md#306-variables-sdav).

#### 4.3 Floppy

Sharp made no floppy drive for the PC-1500. The CE-1600F works only behind the PC-1600's CE-1600P.

### 5 PC-1403 and PC-1360

The PC-1403 and PC-1403H come first; the PC-1360 and PC-1365, which use the same tape and floppy formats with
other IDs, follow in [5.4](#54-pc-1360-and-pc-1365).

#### 5.1 Tape (CE-126P)

```text
lead-in | ID | name: 8 | cs | [password: 8 | cs] | data, a cs every 120 bytes | FF FF cs
lead-in | ID | name: 8 | cs | address: 8 | cs     | data, a cs every 120 bytes | FF FF cs
```

The first line is `CSAVE` (ID `70`; `71` with a password), the second `CSAVE M` (ID `76`).

**Signal.** A bit takes 2 ms: `0` is 4 cycles of 2 kHz, `1` is 8 cycles of 4 kHz. A byte is two nibbles; each is a
start bit `0`, 4 bits with the least significant first, and 1 to 5 stop bits `1`. Which nibble goes first depends on
the field:

| High nibble first | Low nibble first |
|---|---|
| the ID, program bytes, machine code bytes, checksums, the end code `FF FF` | the name, the password, the `CSAVE M` address block, `PRINT#` data |

**Name**: `F5`, up to 7 characters and `00` padding, sent in reverse order: the padding first, `F5` last.

**Address block** of `CSAVE M`: 4 bytes of no fixed value, the start address and the length − 1, each high byte
first.

**Checksum**: 1 byte, the sum of the nibbles in the order they are sent, with the carry out of the first nibble's
addition added back. It starts again before the name, before each header block, before the data and after each
data checksum. The last 1 to 120 data bytes get no checksum of their own: they and the first `FF` go into the one
after the end code.

`CSAVE "TEST"`, each byte written with its first nibble in the high half (the `.tap` convention,
[6.2](#62-tape-images-tap)):

```text
70  00 00 00 45 35 54 45 5F  37
00 0A 09 DE 22 48 45 4C 4C 4F 22 0D 00 14 04 C6 31 30 0D  FF FF D8
```

`CSAVE M "CODE";&8000,&8003`:

```text
76  00 00 00 54 44 F4 34 5F  3F  00 00 00 00 08 00 00 30  0B
20 21 22 23  FF FF 2C
```

`PRINT#` writes ID `74`: the name, then blocks of a 5-byte label and the variables, each with its checksums, and
`F0` after a block of fixed variables. The PC-1403 also reads the older machines' tapes (IDs `20`, `21`, `24`, [5.5](#55-pc-1245-and-pc-1250-to-pc-1255)) and
the PC-1211's (`80`, `8F`). The full layout is in PC-1403-Ref's
[Tape-Format.md](https://github.com/tinue/PC-1403-Ref/blob/main/Shared/Tape-Format.md).

The PC-1401, PC-1402, PC-1421, PC-1425, PC-1450, PC-1460, PC-1260, PC-1261, PC-1262, PC-1350 and PC-2500 write the same
tape format with their own keyword codes (the PC-1421 also stores its financial variables `n` and `i` as the bytes `6E`
and `69`). Sharp-Data-Exchange tells their BASIC tapes apart by
the tokens; if several machines have them all, the setting `device` decides.

#### 5.2 Floppy (CE-140F)

`SAVE "X:TEST"` and `SAVE M "X:CODE.BIN",…` write a 16-byte header and the payload. Numbers are low byte first:

| Offset | Bytes | Content |
|---|---|---|
| `00` | 4 | `FF 20 00 00` |
| `04` | 1 | type: `21` BASIC, `10` machine code |
| `05` | 3 | machine code: length of the payload; BASIC: `000000` |
| `08` | 2 | machine code: load address; BASIC: `0000` |
| `0A` | 1 | `00` |
| `0B` | 2 | machine code: run address; BASIC: `0000` |
| `0D` | 3 | `00 00 0F` |

The BASIC payload is the program with both end marks, `FF` lines `FF`. There is no checksum in the file.

```text
SAVE "X:TEST"
FF 20 00 00 21 00 00 00 00 00 00 00 00 00 00 0F
FF 00 0A 09 DE 22 48 45 4C 4C 4F 22 0D 00 14 04 C6 31 30 0D FF

SAVE M "X:CODE.BIN",&8000,&8003
FF 20 00 00 10 04 00 00 00 80 00 00 00 00 00 0F  20 21 22 23
```

`LOAD` takes `20` to `27` as the header's second byte. `SAVE "X:…",A` writes the listing without a header: lines
end in CR LF and the file in `1A`.

The PC-1403 talks to the drive over its 11-pin port in frames: a command, its parameters and an 8-bit sum, and the
data in frames of 256 bytes, each with its sum. The drive checks the sums and stores only the file.

The CE-140F needs the 11-pin port's IO1 and IO2 lines, which the PC-1360, PC-1403, PC-1425 and PC-1460 have and the
PC-1401 and PC-1402 don't.

#### 5.3 Serial

The PC-1403 has no serial connector. Its ROM holds the PC-1460's serial code, but no BASIC command reaches it;
only `LPRINT` and `LLIST` can print through it. On a PC-1460, `SAVE` in code B sends `FF`, the length − 1 (high byte
first) and the program bytes, without a checksum.

#### 5.4 PC-1360 and PC-1365

The PC-1360 writes the PC-1403's tape, signal and framing included, and the PC-1403's floppy files. Three things
differ:

- **Tape IDs.** `CSAVE` writes `72`, and `73` with a password. `CSAVE M` (`76`) and `PRINT#` (`74`) are the
  PC-1403's, byte for byte, so these tapes load on either machine. The PC-1360 also reads `70` and `71`, and
  `CSAVE@` writes them in the PC-1350's form.
- **Floppy header.** The second byte is `30`, not `20`. The PC-1360's `LOAD` takes `30` to `37` and stops a PC-1403
  file with `ERROR 9`, so a disk file loads only on the machine that wrote it.
- **The program.** Every keyword is two bytes, `FE xx`, and a line number after a jump is stored as `1F hi lo`
  ([2.1](#21-lines)).

`CSAVE "CAL"` of `10 REM CAL` / `20 INPUT "A=";A` / `30 PRINT A*A` / `40 GOTO 20`, each byte with its first nibble in
the high half:

```text
72  00 00 00 00 C4 14 34 5F  30
00 0A 06 FE 59 43 41 4C 0D  00 14 09 FE 61 22 41 3D 22 3B 41 0D
00 1E 06 FE 60 41 2A 41 0D  00 28 06 FE 2B 1F 00 14 0D  FF FF A8
```

`SAVE "X:CAL"` of the same program and `SAVE M "X:AE.BIN",&E000,&E003,&E002`:

```text
FF 30 00 00 21 00 00 00 00 00 00 00 00 00 00 0F
FF 00 0A 06 FE 59 43 41 4C 0D … 00 28 06 FE 2B 1F 00 14 0D FF

FF 30 00 00 10 04 00 00 00 E0 00 02 E0 00 00 0F  01 02 03 04
```

`SAVE "X:…",A` writes the listing as the PC-1403 does, CR LF and a final `1A`. It spells `π` and `√` as ` PI ` and
` SQR `. The PC-1360K and PC-1365K add eight kanji keywords (`KLEN`, `KMID$`, …); their codes are in
[Keyword-Tokens.md](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/Keyword-Tokens.md).

The PC-1475 uses the same tape IDs and the same floppy header, with its own `FE xx` codes. Sharp-Data-Exchange tells
the two apart by the tokens.

The PC-1360's 15-pin serial port is not covered here.

#### 5.5 PC-1245 and PC-1250 to PC-1255

These machines store a line without a length:

```text
[E0 + hundreds] [tens and units, BCD] [tokens and characters ...] [00]
```

Line numbers go from 1 to 999. A keyword is one byte, and `>=`, `<=` and `<>` are `82`, `83` and `84`. Characters have
codes of their own: `A` is `51`, a space `11`, a quote `12`.

The tape has the PC-1403's tones and ID block, with four differences:

- **IDs:** `20` BASIC, `21` BASIC with a password, `24` `PRINT#`, `26` machine code.
- **Names** are in the machine's own characters.
- **Checksums:** one after every 8 bytes, over the bytes since the start or since the last multiple of 80. The last 1 to 7
  bytes get none.
- **End:** a single `F0`, not counted in a checksum.

`CSAVE "HELLO"` of `10 PRINT "HELLO"` / `20 GOTO 10`, each byte with its first nibble in the high half:

```text
20  00 00 F5 C5 C5 55 85 5F  61
E0 10 C1 12 58 55 5C 5C  58  5F 12 00 E0 20 D7 41 40  9C  00  F0
```

## Part II: Sharp-Data-Exchange's files

### 6 The files Sharp-Data-Exchange reads and writes

#### 6.1 Overview

| File | Holds | Machines |
|---|---|---|
| `.bas` | a BASIC listing (text) | all |
| `.bbas` | tokenized BASIC with a CE-158 or PC-1600 header | PC-1500, PC-1600 |
| `.bin`, `.ce158.bin`, `.pc1600.bin` | machine code with a CE-158 or PC-1600 header | PC-1500, PC-1600 |
| `.pure.bin` | machine code without a header | all |
| `.tap` | a tape image: BASIC, machine code or `PRINT#` data | all |
| `.img` | tokenized lines without a header or end marks | all; `-d` names the machine |
| PC-1403 or PC-1360 disk file | the CE-140F file of [5.2](#52-floppy-ce-140f) and [5.4](#54-pc-1360-and-pc-1365) | PC-1403, PC-1360 |
| `.wav` | a cassette recording | all |
| `.sdar`, `.bsdar` | the Reserve Area, as text or behind a CE-158 header | PC-1500 |
| `.sdav`, `.bsdav` | variables, as text or behind a CE-158 header | PC-1500 |
| `.floppy.yaml`, a folder | a Calc-U floppy image or host drive | PC-1600, PC-1403, PC-1360 |

The files with a header and the tape images are complete programs: each holds what a machine needs to load it, and
they are equivalent. `.pure.bin` and `.img` are bare payloads, which need the machine and the address from you. A
`.bas` may be a listing or, copied off a disk, tokenized BASIC behind a header. The Sharp-Data-Exchange manual
groups the files in
[30 File formats](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/manual.md#30-file-formats) and says
why the name can't tell them apart in
[38](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/manual.md#38-why-the-extension-doesnt-say-what-a-file-holds).

Sharp-Data-Exchange recognizes each kind by its content, not its name. `sde info` names what a file is:

```text
$ sde info TEST.BAS
PC-1403 tokenized BASIC program, disk file (SAVE)
  kind:         basic-pc1403
  file size:    37 bytes
  header:       PC-1403 disk header, 16 bytes
  payload:      19 bytes
  lines:        2
```

#### 6.2 Tape images (.tap)

A tape image holds a cassette's content as bytes instead of sound: the bytes of one file in the order they are
recorded, with the ID or header, the name, the end mark and every checksum. The lead-in, the pauses and the single
bits around a block are left out. It is the format PocketTools defines (`bin2wav --tap`, `wav2bin --type=tap`), for
every machine:

| Machine | One file byte holds | The image |
|---|---|---|
| PC-1500 | one nibble as `F0`–`FF` (`F0` + the nibble), in recording order | `A`, the header ([4.1](#41-tape-ce-150)) and its checksum, the data with its checksums, `55` |
| PC-1600 | one byte | the header ([3.1](#31-tape-ce-1600p-mode-0)) and its checksum, the data and its checksum |
| PC-1403, PC-1360 | one byte, the nibble recorded first in the high half | the ID, the name, the password or address block, the data with its checksums, `FF FF` and the last checksum |
| PC-1250, PC-1245, PC-1253 | as the PC-1403 | the same blocks, the data with its checksums, `F0` |

The image of the PC-1500's `CSAVE "TEST"` in [4.1](#41-tape-ce-150), 135 bytes, begins and ends:

```text
FA F0 F1 F1 F1 F2 F1 F3 F1 F4 F1 F5 F1 F6 F1 F7 F1 F1 F0 F4 F5 ...
... F0 F3 FD F0 FF FF F6 F0 F9 F6 F5 F5
```

The PC-1600's in [3.1](#31-tape-ce-1600p-mode-0), 75 bytes, is the two blocks shown there, one after the other.

Sharp-Data-Exchange reads and writes the images of all three machines. It reads a PC-1500 or PC-1600 image the way
it reads the recording: every checksum must match, and several files may follow one another. It writes one image
per file (`convert -f tap`).

On the PC-1403 the program bytes and checksums read as their values, and the name and the address block read
nibble-swapped. A `.tap` that Sharp-Data-Exchange writes from a listing has the same data bytes as the ROM's own
`CSAVE`:

```text
$ sde convert -d pc1403 hello.bas
Converted hello.bas -> hello.tap (tokenized, Pc1403)
$ xxd hello.tap
00000000: 7000 00f4 c4c4 5484 5f5c 000a 09de 2248  p.....T._\...."H
00000010: 454c 4c4f 220d 0014 04c6 3130 0dff ffd8  ELLO".....10....
```

Sharp-Data-Exchange writes `00 00 00 00` for the 4 free bytes of the `CSAVE M` address block, and reads any value
there. The other files in circulation for the PC-1403 (`.shc`, `.bin` with an `.ADR` file, Intel HEX) are compared
in [PC-1403 file formats](https://github.com/tinue/Sharp-Data-Exchange/blob/main/docs/PC-1403-File-Formats.md).

#### 6.3 Headers Sharp-Data-Exchange writes

A header Sharp-Data-Exchange makes holds what the receiving ROM reads, and zeros where the ROM's own header holds
values that nobody reads back:

| Header | Sharp-Data-Exchange writes | The ROM writes |
|---|---|---|
| CE-158, BASIC | load address `0000`, run address `0000` | the program start and end + 1 |
| PC-1600 machine code taken off a tape | run address `FFFFFF` when none | `FFFF00` (`BSAVE`) |
| PC-1403 `.tap`, machine code | `00 00 00 00` in the free bytes | leftover memory |

The values that `CLOAD`, `LOAD` and `BLOAD` use are the same.

### 7 How Sharp-Data-Exchange converts

#### 7.1 The conversions

`convert` turns a file into another form on your computer. `put` turns a file into the form its target takes:
the serial header for a cable, a tape for an audio output, the disk file for a floppy image or a host drive.

This diagram shows the forms of one BASIC program and the command that takes the listing to each. `convert`
takes every one of them back to the listing.

```mermaid
flowchart LR
    bas["listing .bas"] -- "convert" --> bbas[".bbas"]
    bas -- "convert -d pc1403" --> tap[".tap"]
    bas -- "convert -f img" --> img[".img"]
    bas -- "convert -f wav" --> wav[".wav"]
    bbas -- "convert to a disk" --> disk["disk file"]
    tap -- "convert to a disk" --> disk
```

The full list:

| From | Command | To |
|---|---|---|
| a listing | `convert` | `.bbas` (PC-1500, PC-1600) or `.tap` (every other machine) |
| a listing | `convert -f img` | `.img` |
| any program, a cassette `.wav` | `convert -f tap` | a tape image `.tap` per file |
| `.bbas`, `.tap` with BASIC, `.img`, a PC-1403 or PC-1360 disk file | `convert` | a listing `.bas` |
| a PC-1500 or PC-1600 `.tap` with machine code | `convert` | `.bin` with the machine's header |
| a PC-1403 or PC-1360 `.tap` with machine code | `convert` | `.ce140f.bin`, without a run address |
| the same tape of a machine without a drive (PC-1401, …) | `convert -d pc1401` and so on; a PC-1250 tape needs no `-d` | `.pure.bin`; the address is printed. With `-f binary`: `.ce140f.bin` |
| machine code with a header: `.bin`, a `.ce140f.bin` or another PC-1403 or PC-1360 disk file | `convert` | `.pure.bin`; the addresses are printed |
| `.pure.bin` | `convert --start-address [--run-address]` | `.ce158.bin`, `.pc1600.bin`, `.ce140f.bin` or, for a machine without a drive (PC-1401, …), `.tap` (no run address; `.ce140f.bin` with `-f binary`), by `-d` |
| `.pure.bin` | `convert -d pc1403 -f tap --start-address` | a PC-1403 `.tap` (no run address) |
| a cassette `.wav` | `convert` | each file on the tape (below) |
| any program | `convert -f wav` | a cassette `.wav` |
| any program, a `.wav` | `convert … <image>:<side>:` or `convert … host:<folder>:` | the machine's disk file |

The files of a WAV, or of a PC-1500 or PC-1600 tape image, come out as follows:

| On the tape | Written as |
|---|---|
| BASIC, any machine | a listing `.bas` |
| PC-1500 machine code | `.bin` with a CE-158 header |
| PC-1600 machine code | `.bin` with a PC-1600 header |
| PC-1403 or PC-1360 machine code | `.ce140f.bin`, without a run address; `.tap` with `-d` for a machine without a drive, and from a PC-1250 tape |
| PC-1403 or PC-1360 `PRINT#` data | `.tap` |
| PC-1500 Reserve Area | its text form `.sdar` |

`convert` takes no `-f binary`: the direction follows from the content. To get tokenized BASIC from a tape, convert
the listing it writes once more.

#### 7.2 Examples

A PC-1403 tape image goes onto a host drive as the file the ROM's own `SAVE` writes:

```text
$ sde convert hello.tap host:host:
hello.tap: PC-1403 BASIC → PC-1403 → host drive host:
HELLO.BAS holds tokenized BASIC; BASIC is .BAS in both forms
hello.tap -> HELLO.BAS (tokenized BASIC, 37 bytes)
$ xxd host/HELLO.BAS
00000000: ff20 0000 2100 0000 0000 0000 0000 000f  . ..!...........
00000010: ff00 0a09 de22 4845 4c4c 4f22 0d00 1404  ....."HELLO"....
00000020: c631 300d ff                             .10..
```

A PC-1600 program goes onto a disk unchanged, because the disk file is the serial file:

```text
$ sde convert pc1600/hello.bbas host:host:
pc1600/hello.bbas: tokenized BASIC, PC-1600 header → PC-1600 → host drive host:
pc1600/hello.bbas -> HELLO.BAS (stored as-is, 39 bytes)
```

Bare machine code gets the header of the machine `-d` names:

```text
$ sde convert -d pc1500 --start-address 8000 p.bin p-pc1500
Converted p.bin -> p-pc1500.bin (CE-158 header added, load=0x8000)
$ sde convert -d pc1600 --start-address 8000 p.bin p-pc1600
Converted p.bin -> p-pc1600.bin (PC-1600 header added, load=0x008000)
$ sde convert -d pc1403 --start-address 8000 --run-address 8002 p.bin p-pc1403
Converted p.bin -> p-pc1403.bin (CE-140F header added, load=0x8000 run=0x8002)
```

The PC-1403's and the PC-1360's file is the one their ROM writes with `SAVE M` to the CE-140F: the disk file, which
has a place for the run address that `LOAD M` starts. Their tape has none, so `-f tap` and `-f wav` refuse
`--run-address`. On a disk the file is stored unchanged:

```text
$ sde convert p-pc1403.bin host:host:
p-pc1403.bin: PC-1403 machine code → PC-1403 → host drive host:
p-pc1403.bin -> P-PC1403.BIN (stored as-is, 20 bytes)
```

A recording becomes a tape image, and the image converts as the recording does:

```text
$ sde convert hello.wav -f tap
"TEST" (BASIC program, 21 bytes) -> hello.tap (PC-1500 (CE-150) tape image, 135 bytes)
$ sde info hello.tap
PC-1500 (CE-150) tape image: BASIC program "TEST", 21 bytes
  file size:    135 bytes
  content:      PC-1500 tokenized BASIC program
  name:         TEST
  payload:      21 bytes
  lines:        2
  line numbers: 10–20
$ sde convert hello.tap
"TEST" (BASIC program, 21 bytes) -> TEST.bas (tokenized BASIC (CE-158 header), 28 bytes)
```

A PC-1500 file can't go onto a disk:

```text
$ sde convert pc1500/hello.bbas host:host:
error: pc1500/hello.bbas: a PC-1500 file; the PC-1500 has no disk drive
```

### 8 The protocol of the sde manager

The sde manager is the program that `sde` runs on a PC-1600 to reach the files on its drives. `sde` sends a request
and waits for the reply before it sends the next one. All numbers are low byte first. The protocol's version is 1.

#### 8.1 Frames

| Bytes | Content |
|---|---|
| 1 | type of the request; in the reply, the same plus `80` |
| 2 | id: any number but 0, a new one for each request; the reply repeats it |
| 0–512 | body |
| 2 | CRC-16/CCITT-FALSE of everything before it |

The frame is sent COBS-encoded, so it holds no `00`, and a `00` follows it as the end mark. A receiver drops a damaged
frame without an answer.

If no reply comes, `sde` sends the same frame again, with the same id. The manager keeps its last reply: when an id
arrives a second time, it repeats that reply and doesn't carry the request out again.

While it waits and no file is open, the manager sends a `READY` frame (type `60`, id 0) every half second. Its body is
that of the `HELLO` reply without the status. `sde` waits for this frame before it sends anything. When **BREAK** ends
the manager, it sends an `END` frame (type `61`, id 0, no body). The GUI keeps listening between two transfers, and
answers a `READY` with a `HELLO` every two seconds.

#### 8.2 Requests

*Drive* is 4 bytes, the name without its colon, padded with `00` (`53 32 00 00` for `S2:`). *Name* is 11 bytes as in a
directory: 8 for the name and 3 for the extension, padded with spaces.

| Type | Request | Body | Reply, after the status |
|---|---|---|---|
| `10` | `HELLO` | — | version (1), machine (1; `01` is the PC-1600) |
| `11` | `INFO` | drive | bytes in a sector (2), sectors in a cluster (1), free clusters (2) |
| `12` | `FIND` | drive, name with `?` for any character | the first directory entry (32) |
| `13` | `NEXT` | — | the next entry (32); only directly after `FIND` or `NEXT` |
| `14` | `CREATE` | drive, name | — ; an existing file is emptied |
| `15` | `WRITE` | block number from 0 (2), 1–256 bytes | — ; only the last block may have fewer than 256 |
| `16` | `CLOSE` | size of the file (4); any after `OPEN` | — |
| `17` | `ABORT` | — | — ; closes the open file, and deletes it if it was being written |
| `18` | `OPEN` | drive, name | — |
| `19` | `READ` | block number from 0 (2) | 256 bytes; behind the end of the file they are padding |
| `1A` | `DELETE` | drive, name | — |
| `1B` | `ATTRIB` | drive, name, attribute (1) | — |
| `1F` | `BYE` | — | — ; the manager returns to BASIC |

One file can be open at a time. With a file open and no request for about 10 s, the manager acts as for `ABORT`.

#### 8.3 Status

Every reply starts with two bytes: the status and the PC-1600's error number, both 0 when the request succeeded. With
another status, nothing follows. `E0` and `E1` are the manager's own, with the error number 0; any other status comes from
the PC-1600's file routines, and the error number says what happened:

| Status | Error number | Meaning |
|---|---|---|
| `E0` | 0 | the request doesn't fit: no file open or one too many, a wrong block number or size |
| `E1` | 0 | unknown request |
| any other | 152 | no such file, or no further entry |
| | 155 | no such drive |
| | 159 | the file is write-protected |
| | 160 | no module or disk in the drive, or not formatted |
| | 164 | the disk is full, or its directory |
| | any other | as listed in the [PC-1600's error codes](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/PC-1600-Error-Codes.md) |

## Part III: Explanation

### 9 Why there are tape images

A tape image is the cassette in bytes. It exists for every machine, but it means something different on each.

The PC-1401 and PC-1402 have no other file. Their only way out is the cassette: no serial port, and no port for the
CE-140F. The only bytes the ROM ever writes as a whole are the tape's, with the ID, the reversed name and the
checksums. Whoever wanted to keep such a program as a file kept the tape bytes, and that is the `.tap` PocketTools
defined. For these machines it is the native file, because there is no other.

The PC-1403 is a PC-1401 with the CE-140F's port. Its ROM writes a file with a 16-byte header to disk, laid out
like the PC-1600's. For the PC-1403 the `.tap` is a choice, not a necessity: the disk file serves as its binary
form the way the PC-1600 file does. For BASIC, Sharp-Data-Exchange writes `.tap` for the PC-1403 by default
because it also serves the PC-1401 and PC-1402, and because the programs in circulation come as `.tap`. For machine
code it writes the disk file (`.ce140f.bin`), because only that one keeps the run address. For the same reason it can
write that file for the machines without a drive, the PC-1401 for example (`-f binary`, or the setting `machine-file`): the real machine
cannot load it, but an emulator can, and a tape can be made from it at any time.

The PC-1500 and the PC-1600 each have a file with a header that their own ROM writes: the CE-158 file and the
PC-1600 file. A tape image adds nothing that loading needs; it is equivalent to that file. What it keeps is the
rest of what the tape carried: the name the PC-1600 header lacks, and the checksums, which show where a damaged
recording went wrong. It is also the form PocketTools and the emulators that take its files exchange.

### 10 Why only the tape carries checksums

A cassette is the one link where nothing checks the bytes on the way. The recorder may lose a bit, and the
computer learns of it only when it reads the tape again, perhaps years later. So the ROM writes checksums into the
recording, and `CLOAD` compares them as it reads.

The other links check at the time of the transfer. The serial port has parity and framing errors (the PC-1600
stops with `ERROR 142`); the PC-1403 and the CE-140F add a sum to every frame and check it before the data goes
anywhere. Once the bytes have arrived, they are right, and a checksum in the file would add nothing. That is why a
serial or disk file is the payload behind its header and nothing more, and why Sharp-Data-Exchange accepts a tape
only when every checksum on it matches.

## Appendices

### A Sources

- PC-1600 and PC-1500: [PC-1600-Ref](https://github.com/tinue/PC-1600-Ref), `Data-Formats/` (tape and serial
  formats) and `Storage/` (the file system and the floppy).
- PC-1403: [PC-1403-Ref](https://github.com/tinue/PC-1403-Ref), `Shared/Tape-Format.md`, `Shared/11-Pin-Port.md`
  (the CE-140F) and `Shared/15-Pin-Serial.md`.
- BASIC keywords and tokens: [Sharp-BASIC-Ref](https://github.com/tinue/Sharp-BASIC-Ref).
- The byte dumps in Part I: the ROMs running in Calc-U-1600 (PC-1500 with CE-150 and CE-158, PC-1600 with
  CE-1600P and CE-1600F) and Calc-U-1403 (PC-1403H and PC-1360 with CE-126P and CE-140F), the tapes decoded from
  their WAV recordings.

### B Words used in this manual

| Word | Meaning |
|---|---|
| checksum | a value computed from the bytes before it, which the reader computes again to find damage |
| end mark | the byte `FF` behind (on the PC-1403 also before) a BASIC program in memory |
| header | the bytes before the payload that say what it is |
| lead-in | the tone before a tape block, which the reader uses to find the block and its speed |
| nibble | half a byte, 4 bits |
| payload | the program's bytes behind the header |
| tape image | a file with a tape file's bytes, checksums included, without the sound |
| token | the code a BASIC keyword is stored as |
