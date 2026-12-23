# Supported machines

Which Sharp pocket computers `sde` 1.3.0 supports, and what the others still need. As of 2026-12-23.

A machine needs two things:

- **Tokens:** a table of its BASIC keywords and their codes, to tokenize and list programs.
- **Tape:** its cassette format, to read and write WAV files.

| Mark | Meaning |
|:---:|---|
| ✅ | supported |
| 🟢 | not supported by name, but what `sde` has already fits |
| 🟡 | partly there, details below |
| ❌ | missing |
| ❔ | unknown: no source found |

A `?` after a mark means that only a secondary source says so, or that it is inferred from a related machine.

## Overview

| Machines | `-d` | Tokens | Tape | Still needed |
|---|---|:---:|:---:|---|
| **PC-1500 series** | | | | |
| PC-1500, PC-1500A | `pc1500` | ✅ | ✅ | – |
| PC-1600 | `pc1600` | ✅ | ✅ | abbreviations (`P.`) |
| **PC-126x** | | | | |
| PC-1260, PC-1261, PC-1262 | `pc1261` | ✅ | ✅ | – |
| **PC-14xx** | | | | |
| PC-1401, PC-1402, EL-5500II | `pc1401` | ✅ | ✅ | – |
| PC-1403, PC-1403H, EL-5500III | `pc1403` | ✅ | ✅ | – |
| PC-1421, EL-5510 | `pc1421` | ✅ | ✅ | – |
| PC-1460 | `pc1460` | ✅ | ✅ | – |
| PC-1450, EL-5520 | – | 🟢 | 🟢 | its own keyword table, no new codes |
| PC-1425 | – | ❌ | 🟢 | 13 new keywords |
| PC-1475 | – | ❌ | 🟢 | 33 new keywords |
| PC-1470U, PC-1280, PC-1285 | – | ❌ | 🟢? | probably the PC-1475's table |
| PC-1440, PC-1445, PC-1416G, PC-1417G | – | ❌ | 🟢? | a source for the keywords |
| PC-1404G | – | ❔ | ❔ | a source |
| **PC-13xx, PC-2500** | | | | |
| PC-1360, PC-1365 | `pc1360` | ✅ | ✅ | – |
| PC-1360K, PC-1365K | `pc1360k` | ✅ | ✅ | – |
| PC-1350 | – | ❌ | 🟢 | 6 new keywords |
| PC-2500 | – | ❌ | 🟡 | 7 new keywords, reserve files |
| **PC-124x, PC-125x** | | | | |
| PC-1245, PC-1250/A, PC-1251/H, PC-1252H, PC-1253/H, PC-1255 | – | ❌ | ❌ | tokens, line format, character set, tape |
| **PC-121x** | | | | |
| PC-1210, PC-1211, PC-1212 | – | ❌ | ❌ | out of scope by decision |
| **4-bit models** | | | | |
| PC-1246, PC-1247, PC-1248, PC-1140, PC-1150 | – | ❌ | ❌ | a source; probably close to the PC-125x |
| PC-1430, PC-1431, PC-1100 | – | ❌ | 🟢? | a source |
| PC-1405G, PC-1415G, PC-1270 | – | ❔ | ❔ | a source |
| **PC-E and PC-G** | | | | |
| PC-E500, PC-E550, PC-E650, PC-1480U, PC-1490U, PC-U6000 | – | ❌ | 🟡 | tokens, binary numbers, tape header |
| PC-E200, PC-E220, PC-G801 to PC-G850VS | – | ❌ | 🟡 | tokens, tape header |

🟢 for the tape means that `sde` decodes the signal and all checksums today, but names the tape after a machine it
knows: a PC-1350 tape is reported as a PC-1403's, a PC-1475 tape as a PC-1360's. The program converts as long as it
uses only keywords that machine has too; otherwise `convert` stops at the first unknown code.

## Tape formats

| Format | Machines | BASIC IDs | `sde` |
|---|---|---|:---:|
| PC-1500 (CE-150) | PC-1500 series | – | ✅ |
| PC-1600 (CE-1600P) | PC-1600 | – | ✅ |
| New series | PC-126x, PC-1350, PC-2500, PC-14xx except the PC-1475 and PC-1470U | `70`, `71` | ✅ |
| Extended series | PC-1360, PC-1365, PC-1475, PC-1470U, PC-128x | `72`, `73` | ✅ |
| Old series | PC-124x, PC-125x, probably some 4-bit models | `20`, `21` | ❌ |
| PC-1211 | PC-121x | `80` | ❌ |
| PC-E and PC-G | PC-E and PC-G | – | 🟡 |

- **Old series:** the tones of the new series, but a checksum after every 8 bytes, the end mark `F0`, and file names
  in the machine's own character set. Data files have the ID `24`, machine code `26`.
- **PC-E and PC-G:** the PC-1600's tones and 48-byte header, then another header block before the program. The two
  families fill that block differently.

## Notes on the missing machines

- **PC-1450:** 100 keywords, every one with the PC-1460's code.
- **PC-1350:** new are `GCURSOR`, `GPRINT`, `LINE`, `POINT`, `PSET` and `PRESET` (`E6` to `EB`).
- **PC-2500:** the PC-1350's keywords and `TEST` (`B9`, which is `EQU#` on the PC-1261). Its reserve files carry the IDs
  `72` and `73`, which `sde` takes for PC-1360 BASIC.
- **PC-1425:** new are `NCR`, `NPR`, `PND`, `PTD`, `PXD`, `PFD`, `BDS`, `PDS`, `NDS`, `TDS`, `XDS`, `FDS` and `ERASE`, all
  two-byte codes `EF xx`.
- **PC-1475:** two-byte codes `FE xx` like the PC-1360. New are, among others, `HEX`, `XOR`, `DEFDBL`, `DEFSNG`, `AUTO`,
  `ERROR` and the record commands `FIELD`, `GET`, `PUT`.
- **PC-1440 and PC-1445:** probably the PC-1403's keywords with `CSI`, `INP` and `OUT` added.
- **PC-125x:** about 90 one-byte keywords. Characters aren't ASCII, line numbers are BCD, and a line ends with `00`.
- **PC-E500:** 168 keywords, `FE xx`. Numbers in a program are stored in binary after a `1D`.
- **PC-G850:** a published table for the PC-G850S has about 139 entries.

Each new table must follow the keyword order of the machine's ROM, because that order decides the abbreviations.

## Gaps in the supported machines

| Machine | Not supported |
|---|---|
| PC-1600 | keyword abbreviations; ASCII and data files on tape (recognized, not converted) |
| PC-1500 | `DAT` and `DEF` files on tape (recognized, not converted); fast formats such as Quick-Tape |
| Those with a CE-126P tape | `PRINT#` data becomes a `.tap`, not text |
| PC-1600K, PC-1500D | their kanji and kana codes: no source found |

**Known problem:** `sde` takes a PC-G850 recording for a PC-1600 tape, and `convert` writes a useless listing without an
error. A PC-E500 recording stops with an error, but is named a PC-1600 tape too.

## Suggested order

1. PC-1450, PC-1350, PC-2500: a small table each.
2. PC-1425, PC-1475: a larger table, the tape works.
3. PC-125x: the first to need a new tape format; it is well documented.
4. PC-E500 and PC-G850: new tokens and tape headers, from secondary sources only.

## Sources

- Supported keywords: [Keyword-Tokens.md](https://github.com/tinue/Sharp-BASIC-Ref/blob/main/Keyword-Tokens.md) in
  Sharp-BASIC-Ref.
- SC61860 machines (PC-125x to PC-1475, PC-13xx, PC-2500): `Shared/Tape-Format.md`, `Shared/BASIC-Program-Format.md` and
  `Shared/data/` in [PC-1403-Ref](https://github.com/tinue/PC-1403-Ref), read from the ROMs except for the PC-1280 and
  PC-1440/1445.
- 4-bit models, PC-1211, PC-1280, PC-1440/1445, and the tape headers of PC-E and PC-G: PocketTools 2.1, a secondary
  source. The PC-1350, PC-1425, PC-1430, PC-1445, PC-1450, PC-1475, PC-1280, PC-E and PC-G tapes were tried with WAV files
  made by its `bin2wav`, not with recordings of the machines.
- PC-E500: [pc-e500_tools](https://github.com/litchi-gh/pc-e500_tools). PC-G850S:
  [akiyan.com](https://www.akiyan.com/pc-g850_technical_data).
