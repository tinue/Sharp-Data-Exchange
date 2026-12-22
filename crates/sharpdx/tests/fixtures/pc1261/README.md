# PC-1261 fixtures

Each `NAME.ram.bin` is the program area a PC-1261 stored after the lines of `NAME.bas` were typed: from the BASIC start
pointer (66E1) to the end pointer (66E3), both `FF` markers included. `make_pc1460_pc1261.py` in the folder above made them, with the
real PC-1261 ROM running in Calc-U's harness; sde was not used. A `.keys` file lists key sequences instead of text, for
small letters.

```sh
python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py           # the program areas
python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py --tapes   # tapes both ways, ROM and sde
```

| Fixture | What it checks |
|---|---|
| `keywords` | each of the 80 keywords typed in full, one per line |
| `abbrev` | every prefix of every keyword with a dot: the ROM's abbreviation rule |
| `quirks` | the PC-1403's `quirks.bas`, and `MEM#` with its abbreviations and spaces |
| `program` | a program with most statements; no line has more than 79 characters, as the ROM drops the rest |
| `lowercase` | small letters in strings and after `REM`, `√`, `π` |
| `small` | small letters outside strings: the ROM keeps them, and gives ERROR 9 when it runs the line |

`tests/pc1460_pc1261.rs` compares sde with these bytes.
