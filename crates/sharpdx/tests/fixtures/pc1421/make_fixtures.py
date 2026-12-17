#!/usr/bin/env python3
"""Regenerate the PC-1421 ROM reference fixtures in this folder (needs Calc-U).

For each `<name>.bas` here, types its lines into Calc-U-1403 (a PC-1421 running the real
ROM: cold boot, then BASIC PRO mode), key by key, then reads the program area from the
BASIC start pointer (46E1) to the end pointer (46E3), both markers included, into
`<name>.ram.bin`. Each character is typed as the key whose code the ROM's unshifted key
table (8246) maps to it, or SHIFT and the key whose code the shifted table (8294) maps to
it; the key names come from PC-1403-Ref `PC-140x/PC-140x-Keyboard.md` ("PC-1401 codes"), those
of codes 36 and up (the financial keys) from its "PC-1421 matrix" and Calc-U-1403's key names.
`n` and `i` are the keys n and i (6E, 69); `DAYSⅠ` and `DAYSⅡ` are typed with their keys,
SHIFT 0 and SHIFT +/− (letters typed one by one stay letters).

    python3 crates/sharpdx/tests/fixtures/pc1421/make_fixtures.py [--calcu DIR] [--ref DIR]

DIR defaults to ~/Development/calc-u/Calc-U and ~/Development/sharp/PC-1403/PC-1403-Ref.
sde's tests only read the files written here.
"""
import argparse, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
BOOT = ["model PC-1421", "cold-boot", "wait 1s", "key basic", "wait", "key basic", "wait"]
BASIC_ROM = "roms/PC1421-BASIC.bin"  # in products/calc-u-1403, mapped at 8000
UNSHIFTED, SHIFTED, KEYS = 0x8246, 0x8294, 0x4C
GLYPHS = {"√": 0xFC}
# Codes 36 and up: the PC-1421's own keys (PC-140x-Keyboard.md, "PC-1421 matrix").
PC1421_KEYS = {0x36: "cst", 0x37: "sel", 0x38: "mar", 0x39: "pow", 0x3A: "recip", 0x3B: "sqrt",
               0x3C: "mplus", 0x3E: "fin-n", 0x3F: "fin-i", 0x40: "pv", 0x41: "fv", 0x42: "pmt",
               0x43: "pct", 0x44: "rm", 0x46: "comp", 0x47: "amrt", 0x48: "p1p2", 0x49: "acc",
               0x4A: "cfi"}
WORD_KEYS = {"DAYSⅡ": ["shift", "sign"], "DAYSⅠ": ["shift", "0"]}


def keymap(calcu_dir, ref_dir):
    """Character -> the keys that type it."""
    rows = open(os.path.join(ref_dir, "PC-140x/PC-140x-Keyboard.md"), encoding="utf-8").read()
    rows = rows[rows.index("### PC-1401 codes"):]
    rows = rows[:rows.index("\n#", 1)]
    names = {int(c, 16): n for c, n in re.findall(r"^\| ([0-9A-F]{2}) \|[^|]*\|[^|]*\|[^|]*\| (\w+) \|", rows, re.M)}
    names = {c: n for c, n in names.items() if c < 0x36} | PC1421_KEYS
    rom = open(os.path.join(calcu_dir, "products/calc-u-1403", BASIC_ROM), "rb").read()
    out = {}
    for table, prefix in ((SHIFTED, ["shift"]), (UNSHIFTED, [])):  # unshifted wins
        typed = {}
        for code in range(KEYS):
            b = rom[table - 0x8000 + code]
            if code in names and (0x20 <= b < 0x80 or b in GLYPHS.values()):
                ch = next((g for g, v in GLYPHS.items() if v == b), chr(b))
                # E is the E key's and the EXP key's: the letter key types it.
                if ch not in typed or names[code] == ch.lower() or names[code] == "fin-" + ch:
                    typed[ch] = prefix + [names[code]]
        out.update(typed)
    return out


def keys_for(line, km):
    keys = []
    i = 0
    while i < len(line):
        word = next((w for w in WORD_KEYS if line.startswith(w, i)), None)
        if word:
            keys += WORD_KEYS[word]
            i += len(word)
            continue
        ch = line[i]
        if ch not in km:
            sys.exit(f"no key types {ch!r} on the PC-1421: {line!r}")
        keys += km[ch]
        i += 1
    return keys + ["enter"]


def run(calcu_dir, steps):
    calcu = os.path.join(calcu_dir, "build/c1403/library/harness/cli/calcu")
    cwd = os.path.join(calcu_dir, "products/calc-u-1403")
    cmd = [calcu, "--product", "c1403"]
    for i, s in enumerate(BOOT + steps + ["peek SC61860 memory 0x46E1 4", "peek SC61860 memory 0x3800 0x1000"]):
        if i:
            cmd.append("then")
        cmd += s.split()
    r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"calcu failed ({r.returncode}): {r.stderr[-500:]} {r.stdout[-500:]}")
    out = r.stdout
    refused = [l for l in out.splitlines() if l.startswith("refused")]
    if refused:
        sys.exit(f"harness refused: {refused[0]}")
    cells = {int(a, 16): int(v, 16) for a, v in re.findall(r"^0x([0-9a-f]+): 0x([0-9a-f]+)$", out, re.M)}
    start = cells[0x46E1] | cells[0x46E2] << 8
    end = cells[0x46E3] | cells[0x46E4] << 8
    return bytes(cells[a] for a in range(start, end + 1))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--ref", default=os.path.expanduser("~/Development/sharp/PC-1403/PC-1403-Ref"))
    ap.add_argument("names", nargs="*")
    args = ap.parse_args()
    km = keymap(args.calcu, args.ref)
    for name in sorted(os.listdir(HERE)):
        stem, ext = os.path.splitext(name)
        if ext != ".bas" or (args.names and stem not in args.names):
            continue
        steps = []
        for l in open(os.path.join(HERE, name), encoding="utf-8"):
            l = l.rstrip("\r\n")
            if l.strip():
                steps += ["key " + " ".join(keys_for(l, km)), "wait 0.4s"]
        ram = run(args.calcu, steps)
        with open(os.path.join(HERE, stem + ".ram.bin"), "wb") as f:
            f.write(ram)
        print(f"{stem}.ram.bin: {len(ram)} bytes")


if __name__ == "__main__":
    main()
