"""Regenerate the ROM reference fixtures of the computers no emulator of ours runs whole: the
PC-1450, PC-1350, PC-2500, PC-1425, PC-1475, PC-1250 and PC-1245 (needs PC-1403-ROM-Dev).

The ROM's own tokenizer (and, for the PC-1250, its tape writer) runs on the small SC61860 core of
PC-1403-ROM-Dev (`disasm/tools/emu1475.py`); sde is not used. No keyboard, no line editor: each
line's text goes to the tokenizer as KEY_ENTER would hand it over, and the line number, the length
byte and the line end are put around the result here.

    uv run --no-project python crates/sharpdx/tests/fixtures/make_rom_tokenizer.py            # NAME.lines.bin
    uv run --no-project python crates/sharpdx/tests/fixtures/make_rom_tokenizer.py --tables   # keywords.bas, abbrev.bas
    uv run --no-project python crates/sharpdx/tests/fixtures/make_rom_tokenizer.py --tapes    # pc1250/*.tap, *.cells

`--tables` writes the two listings that follow from Keyword-Tokens.md ($SHARP_BASIC_REF, else the
submodule): every keyword, and every prefix of every keyword with a dot. `--rom-dev DIR` names the
ROM repository. sde's tests only read the files written here.
"""
import argparse, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "../../../.."))
# rom: (first address, file); entry: the tokenizer; ram: where the text goes and
# its result, clear of the ROM's variables.
MODELS = {
    "pc1450": dict(tag="1450", rom=[(0x0000, "cpu-1450.rom"), (0x8000, "bas-1450.rom")], entry=0xCCC5, ram=0x4800),
    "pc1350": dict(tag="1350", rom=[(0x0000, "cpu-1350.rom"), (0x8000, "bas-1350.rom")], entry=0xB60A, ram=0x4800),
    "pc2500": dict(tag="2500", rom=[(0x0000, "cpu-2500.bin"), (0x8000, "r1-2500.bin")], entry=0xBB39, ram=0x4800),
    "pc1425": dict(tag="1425", rom=[(0x0000, "cpu-1425.bin"), (0x4000, "b0-1425.bin")], entry=0x6BBD, ram=0xD000),
    "pc1475": dict(tag="", rom=[], entry=0x47F9, ram=0xD000),
    "pc1250": dict(tag="1250", rom=[(0x0000, "cpu-1250.rom"), (0x4000, "bas-1250.rom")], entry=0x60B8, ram=0xD000),
    "pc1245": dict(tag="1245", rom=[(0x0000, "cpu-1245.rom"), (0x4000, "bas-1245.rom")], entry=0x6067, ram=0xD000),
}
OLD = ("pc1250", "pc1245")
HIGH = {"♠": 0xF5, "♥": 0xF6, "♦": 0xF7, "♣": 0xF8, "■": 0xF9, "□": 0xFA, "π": 0xFB, "√": 0xFC}
OLD_CODE = {c: 0x11 + i for i, c in enumerate(' "?!#%¥$π√,;:@&')}
OLD_CODE |= {c: 0x30 + i for i, c in enumerate("()><=+-*/^")}
OLD_CODE |= {c: 0x40 + i for i, c in enumerate("0123456789.ᴇ█~_")}
OLD_CODE |= {chr(65 + i): 0x51 + i for i in range(26)}


def machine(core, rom_dev, model):
    """The core with this machine's ROM, and `test`, `outc` and friends for the tape writer."""
    images = [(a, open(os.path.join(rom_dev, "roms", model, f), "rb").read()) for a, f in MODELS[model]["rom"]]
    space = bytearray(65536)
    for a, b in images:
        space[a:a + len(b)] = b

    class Machine(core.M):
        cells = None

        def rd(s, a):
            a &= 0xFFFF
            if not images:
                return core.M.rd(s, a)
            return space[a] if any(b <= a < b + len(i) for b, i in images) else s.m[a]

        def step(s):
            o = s.rd(s.pc)
            if o == 0x6B:  # TEST n: the 2 ms tick always comes, ON/BRK is never pressed
                tick = s.rd(s.pc + 1) == 0x02
                if tick and s.cells is not None:
                    s.cells.append(s.tone)
                s.Z, s.pc = int(not tick), s.pc + 2
            elif o == 0xDF:  # OUTC: the tone bits of (5F), 011 = 4 kHz (a 1), 010 = 2 kHz (a 0)
                s.tone, s.pc = {3: 1, 2: 0}.get(s.r[0x5F] >> 4 & 7), s.pc + 1
            elif o in (0x4D, 0x5D, 0x5F, 0xDD):  # NOPW, OUTA, OUTF, OUTB: no effect here
                s.pc += 1
            elif o == 0x4E:  # WAIT n
                s.pc += 2
            else:
                core.M.step(s)

    return Machine


def text_bytes(model, text):
    if model in OLD:
        return bytes(OLD_CODE[c] for c in text)
    return bytes(HIGH.get(c) or ord(c) for c in text)


def tokenize(Machine, model, number, text):
    """What the ROM stores for one line, without number and length: the body and its end byte."""
    m, s = MODELS[model], Machine(0)
    end = 0x00 if model in OLD else 0x0D
    at = m["ram"] + 0x50
    data = text_bytes(model, text) + bytes([end])
    s.m[at:at + len(data)] = data
    s.w16(4, at - 1)
    s.w16(6, at - 1)
    # PC-1475, TOKEN_LINE: the room behind the digits. (TOKENIZE_PROG miscounts the digits of 100-59136.)
    s.r[2] = 80 - len(str(number))
    if s.call(m["entry"]) and model not in OLD:
        return None  # ERROR 3 on the PC-1475
    out = bytes(s.m[at:at + 0x100])
    return out[:s.w16(6) - at + 1]


def program(Machine, model, path):
    """The lines as the program area holds them: in the order of their numbers."""
    lines = {}
    refused = os.path.basename(path) == "refused.bas"  # lines the ROM must answer with an error
    for l in open(path, encoding="utf-8").read().splitlines():
        number, text = re.fullmatch(r"(\d+) (.*)", l).groups()
        body = tokenize(Machine, model, int(number), text)
        if refused != (body is None):
            sys.exit(f"{path}: the ROM {'takes' if refused else 'refuses'} {l!r}")
        if refused:
            continue
        n = int(number)
        if model in OLD:
            lines[n] = bytes([0xE0 | n // 100, n // 10 % 10 << 4 | n % 10]) + body
        else:
            lines[n] = n.to_bytes(2, "big") + bytes([len(body)]) + body
    return b"".join(lines[n] for n in sorted(lines))


def tables():
    ref = os.environ.get("SHARP_BASIC_REF") or os.path.join(REPO, "external/Sharp-BASIC-Ref")
    text = open(os.path.join(os.path.expanduser(ref), "Keyword-Tokens.md"), encoding="utf-8").read()
    for model, m in MODELS.items():
        table = {"pc1475": "Pc1475", "pc1250": "Pc125x", "pc1245": "Pc125x"}.get(model, "Pc140x")
        part = re.split(r"^## ", text.split(f"## Table `{table}`", 1)[1], maxsplit=1, flags=re.M)[0]
        names = [r[0] for r in re.findall(r"^\| `([^`]+)` \| [^|]*\| [0-9A-F]+ \| \w+ \| ([^|]*) \|", part, re.M)
                 if not m["tag"] or m["tag"] in r[1].split()]
        abbrev = list(dict.fromkeys(n[:i] + "." for n in names for i in range(1, len(n) + 1)))
        os.makedirs(os.path.join(HERE, model), exist_ok=True)
        for stem, words in (("keywords", names), ("abbrev", abbrev)):
            with open(os.path.join(HERE, model, stem + ".bas"), "w", encoding="utf-8", newline="\n") as f:
                f.writelines(f"{i} {w}\n" for i, w in enumerate(words, 1))
            print(f"{model}/{stem}.bas: {len(words)} lines")


def tapes(Machine):
    """What the PC-1250's CSAVE sends: TAPE_WRHEAD (6FD7) and CSAVE_BODY (6F7F), cell by cell.

    NAME.cells is the 2 ms cells as text, `0` or `1`, from the end of the leader on; NAME.tap the
    bytes in them, the first nibble in the high half."""
    folder = os.path.join(HERE, "pc1250")
    prog = open(os.path.join(folder, "program.lines.bin"), "rb").read()
    code = bytes(range(1, 21))
    jobs = {"csave": (prog, "PROGRAM", None, 0x00), "csave-password": (prog, "P", b"PW", 0x20),
            "csave-80": (prog_of(80), "B", None, 0x00), "csave-24": (prog_of(24), "", None, 0x00),
            "csave-m": (code, "M", (0xC100, len(code) - 1), 0x60)}
    for name, (body, title, second, flags) in jobs.items():
        s = Machine(0)
        s.cells, s.tone = [], 1
        start = 0xC100
        s.m[start:start + len(body)] = body
        field = lambda t: (b"\xF5" + text_bytes("pc1250", t)).ljust(8, b"\0")
        s.r[0x30:0x38] = field(title)
        if isinstance(second, bytes):
            s.r[0x28:0x30] = field(second.decode())
        elif second:
            s.r[0x28:0x2C] = [second[1] & 255, second[1] >> 8, second[0] & 255, second[0] >> 8]
        s.r[0x11] = flags
        s.call(0x6FD7)
        s.w16(4, start)
        s.w16(0x0E, start + len(body) - 1)
        s.m[0xC6B5], s.m[0xC6B6] = 0, 0
        s.call(0x6F7F)
        cells = "".join(str(c) for c in s.cells if c is not None)
        cells = cells[cells.index("0"):]
        nibbles, i = [], 0
        while (i := cells.find("0", i)) >= 0:
            nibbles.append(sum(int(cells[i + 1 + b]) << b for b in range(4)))
            i += 5
        tap = bytes(a << 4 | b for a, b in zip(nibbles[::2], nibbles[1::2]))
        open(os.path.join(folder, name + ".tap"), "wb").write(tap)
        open(os.path.join(folder, name + ".cells"), "w", newline="\n").write(cells + "\n")
        print(f"pc1250/{name}.tap: {len(tap)} bytes, {len(cells)} cells")


def prog_of(size):
    """REM lines of `size` bytes in all."""
    out, n = b"", 0
    while len(out) < size:
        n += 1
        fill = min(size - len(out), 40) - 4
        out += bytes([0xE0, n << 4, 0xD3]) + b"\x51" * fill + b"\0"
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rom-dev", default=os.path.expanduser("~/Development/sharp/PC-1403/PC-1403-ROM-Dev"))
    ap.add_argument("--tables", action="store_true")
    ap.add_argument("--tapes", action="store_true")
    ap.add_argument("models", nargs="*")
    args = ap.parse_args()
    if args.tables:
        return tables()
    sys.dont_write_bytecode = True
    sys.path.insert(0, os.path.join(args.rom_dev, "disasm/tools"))
    import emu1475 as core
    if args.tapes:
        return tapes(machine(core, args.rom_dev, "pc1250"))
    for model in args.models or MODELS:
        Machine = machine(core, args.rom_dev, model)
        for name in sorted(os.listdir(os.path.join(HERE, model))):
            if name.endswith(".bas"):
                data = program(Machine, model, os.path.join(HERE, model, name))
                if not data:
                    continue
                with open(os.path.join(HERE, model, name[:-4] + ".lines.bin"), "wb") as f:
                    f.write(data)
                print(f"{model}/{name[:-4]}.lines.bin: {len(data)} bytes")


if __name__ == "__main__":
    main()
