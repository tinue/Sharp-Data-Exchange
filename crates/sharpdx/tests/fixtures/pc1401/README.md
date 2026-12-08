# PC-1401 fixtures

Each `NAME.ram.bin` is the program area a PC-1401 stored after the lines of `NAME.bas` were typed: the bytes from
the BASIC start pointer (46E1) to the end pointer (46E3), both `FF` markers included. They were made by
`make_fixtures.py` in this folder, with the real PC-1401 ROM running in the Calc-U-1403 emulator: cold boot, BASIC
PRO mode, each line typed key by key (SHIFT and a key for the shifted characters, by the ROM's key tables at 8220
and 826E), 0.4 s between lines, then the memory read with `peek`.

```sh
python3 crates/sharpdx/tests/fixtures/pc1401/make_fixtures.py [NAME…]   # needs ~/Development/calc-u/Calc-U built in build/c1403
```

| Fixture | What it checks |
|---|---|
| `keywords` | each of the 90 keywords typed in full, one per line |
| `abbrev` | every prefix of every keyword with a dot (245 lines): the ROM's abbreviation rule |
| `quirks` | the PC-1403's `quirks.bas`: spaces, `TOTAL`, strings, `REM`, `DATA`, dots, line numbers, replaced and deleted lines |
| `program` | the PC-1403's `program.bas`; its PC-1403-only keywords are letters here |
| `chars` | √ and π, shifted characters in and outside strings |
| `pc1403-words` | each keyword the PC-1403 has and the PC-1401 lacks, in full and abbreviated |

`tests/pc1401.rs` checks that sde tokenizes each `.bas` to exactly these bytes and that the de-tokenized listings
tokenize back to them. sde was not used to make them.
