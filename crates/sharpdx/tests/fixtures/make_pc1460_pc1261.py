#!/usr/bin/env python3
"""Regenerate the PC-1460 and PC-1261 ROM reference fixtures (needs Calc-U).

For each `<name>.bas` in `pc1460/` and `pc1261/`, types its lines into the machine (the real
ROM in Calc-U's harness: cold boot, then PRO mode) and reads the program area from the BASIC
start pointer to the end pointer, both markers included, into `<name>.ram.bin`. `lowercase.keys`
lists key sequences instead of text: small letters need the SML key. The PC-1460 has a 32-KB
card, without which it has no memory for programs.

    python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py [NAME…]
    python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py --tables   # keywords.bas, abbrev.bas
    python3 crates/sharpdx/tests/fixtures/make_pc1460_pc1261.py --tapes    # needs target/debug/sde

`--tables` writes the two listings that follow from Keyword-Tokens.md: every keyword, and every
prefix of every keyword with a dot. `--tapes` writes no fixture; it checks tapes both ways: sde
reads what the ROM's CSAVE, CSAVE M and PRINT# recorded, and the ROM's CLOAD stores a tape sde
wrote from `program.bas` as the bytes of `program.ram.bin`.

`--calcu DIR` (default ~/Development/calc-u/Calc-U) and `--harness FILE` (default
build/groups/library/harness/cli/calcu there) name the emulator. sde's tests only read the
files written here.
"""
import argparse, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "../../../.."))
SDE = os.path.join(REPO, "target/debug/sde")
MODELS = {
    "pc1460": dict(
        boot=["model PC-1460", "attach slot-1 RAM-32K", "cold-boot", "wait 3s", "key enter", "wait 1s",
              "key basic", "wait 0.5s"],
        pro=["key basic", "wait 0.5s"], pointers=0xFF01, ram=(0x8000, 0x4000), code=0x8000),
    "pc1261": dict(
        boot=["model PC-1261", "cold-boot", "wait 1s"],
        pro=["key pro", "wait 0.5s"], pointers=0x66E1, ram=(0x4000, 0x2600), code=0x8000),
}


class Harness:
    def __init__(self, args):
        self.exe = args.harness or os.path.join(args.calcu, "build/groups/library/harness/cli/calcu")
        self.cwd = os.path.join(args.calcu, "products/calc-u-1600")

    def run(self, steps):
        r = subprocess.run([self.exe, "--product", "c1600", "serve"], cwd=self.cwd, capture_output=True,
                           text=True, input="\n".join(steps) + "\n")
        bad = [l for l in r.stdout.splitlines() if l.startswith("refused")]
        if r.returncode or bad:
            sys.exit(f"harness: {bad[:1] or r.stderr[-500:]}")
        return r.stdout

    def program_area(self, model, steps):
        """The program area after `steps`."""
        m = MODELS[model]
        p = m["pointers"]
        out = self.run(steps + [f"peek SC61860 memory {p:#x} 4", "peek SC61860 memory {:#x} {:#x}".format(*m["ram"])])
        cells = {int(a, 16): int(v, 16) for a, v in re.findall(r"^0x([0-9a-f]+): 0x([0-9a-f]+)$", out, re.M)}
        start, end = (cells[p + i] | cells[p + i + 1] << 8 for i in (0, 2))
        return bytes(cells[a] for a in range(start, end + 1))


def lines(path):
    return [l.rstrip("\r\n") for l in open(path, encoding="utf-8") if l.strip()]


def make(h, model, name):
    stem, ext = os.path.splitext(name)
    steps = MODELS[model]["boot"] + MODELS[model]["pro"]
    for l in lines(os.path.join(HERE, model, name)):
        if ext == ".bas":
            steps += [f"type {l}", "wait 0.3s"]
        elif not l.startswith("#"):
            for k in l.split():
                steps += [f"key {k}", "wait 0.15s"]
            steps += ["key enter", "wait 0.3s"]
    ram = h.program_area(model, steps)
    with open(os.path.join(HERE, model, stem + ".ram.bin"), "wb") as f:
        f.write(ram)
    return f"{model}/{stem}.ram.bin: {len(ram)} bytes"


def tables():
    text = open(os.path.join(REPO, "external/Sharp-BASIC-Ref/Keyword-Tokens.md"), encoding="utf-8").read()
    text = text[text.index("## Table `Pc140x`"):]
    rows = re.findall(r"^\| `([^`]+)` \| [^|]*\| [0-9A-F]+ \| \w+ \| ([0-9 ]+) \|", text, re.M)
    for model in MODELS:
        names = [n for n, tags in rows if model[2:] in tags.split()]
        abbrev = [n[:i] + "." for n in names for i in range(1, len(n) + 1)]
        seen = list(dict.fromkeys(abbrev))
        for stem, words in (("keywords", names), ("abbrev", seen)):
            with open(os.path.join(HERE, model, stem + ".bas"), "w", encoding="utf-8", newline="\n") as f:
                f.writelines(f"{i} {w}\n" for i, w in enumerate(words, 1))
            print(f"{model}/{stem}.bas: {len(words)} lines")


def sde(tmp, *args):
    r = subprocess.run([SDE, *args], capture_output=True, text=True, cwd=tmp, env=dict(os.environ, HOME=tmp))
    if r.returncode:
        sys.exit(f"sde {' '.join(args)}: {r.stderr.strip()}")
    return r.stdout + r.stderr


def tapes(h, model):
    m = MODELS[model]
    with tempfile.TemporaryDirectory() as tmp:
        rom = os.path.join(tmp, "rom.wav")
        prog = ['10 PRINT "HI"', "20 A=" + {"pc1460": "OPEN$", "pc1261": "MEM#"}[model]]
        steps = m["boot"] + ["attach printer CE-126P", "tape record " + rom] + m["pro"]
        steps += [s for l in prog for s in (f"type {l}", "wait 0.3s")]
        steps += {"pc1460": ["key basic"], "pc1261": ["key run"]}[model] + ["wait 0.5s"]
        for c in ['CSAVE "P"', 'CSAVE M "M";&{0:X},&{1:X}'.format(m["code"], m["code"] + 3), "A=57", 'PRINT# "D";A']:
            steps += ["type " + c, "wait"]
        h.run(steps + ["eject cassette"])
        info = sde(tmp, "info", rom)
        for want in ['BASIC program "P"', 'machine code "M", 4 bytes', 'data file "D"']:
            if want not in info:
                sys.exit(f"{model}: sde info of the ROM's tape lacks {want!r}:\n{info}")
        sde(tmp, "convert", "-d", model, rom, "out/")
        got = lines(os.path.join(tmp, "out/P.bas"))
        if got != prog:
            sys.exit(f"{model}: the ROM's CSAVE converts to {got}")

        bas = os.path.join(HERE, model, "program.bas")
        sde(tmp, "convert", "-d", model, bas, "sde.wav", "-f", "wav")
        cassette = os.path.join(tmp, "sde.cassette.yaml")
        with open(cassette, "w") as f:
            f.write('format: cassette\nformat-version: 1\ncassette-name: "Tape"\naudio: { file: sde.wav }\nposition: 0\n')
        ram = h.program_area(model, m["boot"] + ["attach printer CE-126P",
                                                 f"cassette {{ file: {cassette} }}",
                                                 "type CLOAD", "wait"])
        if ram != open(os.path.join(HERE, model, "program.ram.bin"), "rb").read():
            sys.exit(f"{model}: the ROM's CLOAD of sde's tape gives other bytes: {ram[:40].hex(' ')}")
    return f"{model}: sde reads the ROM's tapes, the ROM loads sde's"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--harness")
    ap.add_argument("--tables", action="store_true")
    ap.add_argument("--tapes", action="store_true")
    ap.add_argument("names", nargs="*")
    args = ap.parse_args()
    if args.tables:
        return tables()
    h = Harness(args)
    with ThreadPoolExecutor(4) as pool:
        if args.tapes:
            jobs = [pool.submit(tapes, h, model) for model in MODELS]
        else:
            jobs = [pool.submit(make, h, model, name) for model in MODELS
                    for name in sorted(os.listdir(os.path.join(HERE, model)))
                    if name.endswith((".bas", ".keys")) and (not args.names or os.path.splitext(name)[0] in args.names)]
        for j in jobs:
            print(j.result())


if __name__ == "__main__":
    main()
