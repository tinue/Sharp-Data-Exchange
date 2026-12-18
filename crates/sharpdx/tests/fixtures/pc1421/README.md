# PC-1421 fixtures

Each `NAME.ram.bin` is the program area a PC-1421 stored after the lines of `NAME.bas` were typed: the bytes from
the BASIC start pointer (46E1) to the end pointer (46E3), both `FF` markers included. They were made by
`make_fixtures.py` in this folder, with the real PC-1421 ROM running in the Calc-U-1403 emulator: cold boot, BASIC
PRO mode, each line typed key by key (SHIFT and a key for the shifted characters, by the ROM's key tables at 8246
and 8294; `n` and `i` with the keys n and i; `DAYSⅠ` and `DAYSⅡ` with SHIFT 0 and SHIFT +/−), 0.4 s between lines,
then the memory read with `peek`.

```sh
python3 crates/sharpdx/tests/fixtures/pc1421/make_fixtures.py [NAME…]   # needs ~/Development/calc-u/Calc-U built in build/c1403
python3 crates/sharpdx/tests/fixtures/pc1421/check_tapes.py             # the PC-1401's and PC-1421's tapes, both ways
```

| Fixture | What it checks |
|---|---|
| `keywords` | each of the 118 keywords typed in full, one per line (`DAYSI` and `DAYSII` from their keys) |
| `abbrev` | every prefix of every keyword with a dot (308 lines): the ROM's abbreviation rule |
| `quirks` | the PC-1401's `quirks.bas` |
| `program` | the PC-1401's `program.bas` |
| `chars` | √, shifted characters in and outside strings (the PC-1421 has no π key) |
| `financial` | `n` and `i`, the financial words, `ERASE FIN`, `SIN .5` (`SINTE 5`), `INT .7`, `INT E`, `AMU` (`A` + `MU`) |

What the printer shows (LLIST on the CE-126P, Calc-U-1403): `n` and `i` in lower case, with a space between them and
a letter; `DAYSI` with the numeral Ⅰ and `DAYSII` with the single character Ⅱ. Typed letter by letter, D A Y S I stay
five letters; `DAYS.` is `DAYSI`.

`tests/pc1421.rs` checks that sde tokenizes each `.bas` to exactly these bytes and that the de-tokenized listings
tokenize back to them. sde was not used to make them. `check_tapes.py` has the ROM record `CSAVE`, `CSAVE M` and
`PRINT#` for sde to read, and load and `LLIST` a tape sde wrote.
