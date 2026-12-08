#!/usr/bin/env python3
"""Regenerate the PC-1401 ROM reference fixtures in this folder (needs Calc-U).

For each `<name>.bas` here, types its lines into Calc-U-1403 (a PC-1401 running the real
ROM: cold boot, then BASIC PRO mode), key by key, then reads the program area from the
BASIC start pointer (46E1) to the end pointer (46E3), both markers included, into
`<name>.ram.bin`. Each character is typed as the key whose code the ROM's unshifted key
table (8220) maps to it, or SHIFT and the key whose code the shifted table (826E) maps to
it; the key names come from PC-1403-Ref `PC-140x/PC-140x-Keyboard.md` ("PC-1401 codes").

    python3 crates/sharpdx/tests/fixtures/pc1401/make_fixtures.py [--calcu DIR] [--ref DIR]

DIR defaults to ~/Development/calc-u/Calc-U and ~/Development/sharp/PC-1403/PC-1403-Ref.
sde's tests only read the files written here.
"""
import argparse, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
BOOT = ["model PC-1401", "cold-boot", "wait 1s", "key basic", "wait", "key basic", "wait"]
BASIC_ROM = "roms/PC1401-BASIC.bin"  # in products/calc-u-1403, mapped at 8000
UNSHIFTED, SHIFTED, KEYS = 0x8220, 0x826E, 0x4C
GLYPHS = {"π": 0xFB, "√": 0xFC}


def keymap(calcu_dir, ref_dir):
    """Character -> the keys that type it."""
    rows = open(os.path.join(ref_dir, "PC-140x/PC-140x-Keyboard.md"), encoding="utf-8").read()
    rows = rows[rows.index("### PC-1401 codes"):]
    rows = rows[:rows.index("\n#", 1)]
    names = {int(c, 16): n for c, n in re.findall(r"^\| ([0-9A-F]{2}) \|[^|]*\|[^|]*\|[^|]*\| (\w+) \|", rows, re.M)}
    rom = open(os.path.join(calcu_dir, "products/calc-u-1403", BASIC_ROM), "rb").read()
    out = {}
    for table, prefix in ((SHIFTED, ["shift"]), (UNSHIFTED, [])):  # unshifted wins
        typed = {}
        for code in range(KEYS):
            b = rom[table - 0x8000 + code]
            if code in names and (0x20 <= b < 0x80 or b in GLYPHS.values()):
                ch = next((g for g, v in GLYPHS.items() if v == b), chr(b))
                # E is the E key's and the EXP key's: the letter key types it.
                if ch not in typed or names[code] == ch.lower():
                    typed[ch] = prefix + [names[code]]
        out.update(typed)
    return out


def keys_for(line, km):
    keys = []
    for ch in line:
        if ch not in km:
            sys.exit(f"no key types {ch!r} on the PC-1401: {line!r}")
        keys += km[ch]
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
