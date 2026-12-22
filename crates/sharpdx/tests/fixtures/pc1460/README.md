# PC-1460 fixtures

Each `NAME.ram.bin` is the program area a PC-1460 stored after the lines of `NAME.bas` were typed: from the BASIC start
pointer (FF01) to the end pointer (FF03), both `FF` markers included. `make_pc1460_pc1261.py` in the folder above made them, with a 32-KB card, with the
real PC-1460 ROM running in Calc-U's harness; sde was not used. A `.keys` file lists key sequences instead of text, for
small letters.

```sh
python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py           # the program areas
python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py --tapes   # tapes both ways, ROM and sde
```

| Fixture | What it checks |
|---|---|
| `keywords` | each of the 131 keywords typed in full, one per line |
| `abbrev` | every prefix of every keyword with a dot: the ROM's abbreviation rule |
| `quirks` | the PC-1403's `quirks.bas`, and `OPEN$` with its abbreviations and spaces |
| `program` | a program with most statements; no line has more than 79 characters, as the ROM drops the rest |
| `lowercase` | small letters in strings and after `REM`, `√`, `π` |

`tests/pc1460_pc1261.rs` compares sde with these bytes.
