#!/usr/bin/env python3
"""Regenerate the PC-1403 ROM reference fixtures in this folder (needs Calc-U).

For each `<name>.bas` here, types its lines into Calc-U-1403 (a PC-1403H running the real
ROM: cold boot, then BASIC PRO mode) with the harness's `type` command, then reads the
program area from the BASIC start pointer (FF01) to the end pointer (FF03), both markers
included, into `<name>.ram.bin`. `lowercase.keys` lists key sequences instead of text
(the harness types letters as the plain letter keys, so lower case needs SML).

    python3 crates/sharpdx/tests/fixtures/pc1403/make_fixtures.py [--calcu DIR]

DIR defaults to ~/Development/calc-u/Calc-U. sde's tests only read the files written here.
"""
import argparse, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
BOOT = ["model PC-1403H", "cold-boot", "wait", "key enter", "wait 1s", "key basic", "wait", "key basic", "wait"]


def run(calcu_dir, steps):
    calcu = os.path.join(calcu_dir, "build/tests/library/harness/cli/calcu")
    cwd = os.path.join(calcu_dir, "products/calc-u-1403")
    cmd = [calcu, "--product", "c1403"]
    for i, s in enumerate(BOOT + steps + ["peek SC61860 memory 0xFF01 4", "peek SC61860 memory 0x8000 0x7000"]):
        if i:
            cmd.append("then")
        word, _, rest = s.partition(" ")
        cmd += [word, rest] if word == "type" else s.split()
    r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"calcu failed ({r.returncode}): {r.stderr[-500:]} {r.stdout[-500:]}")
    out = r.stdout
    refused = [l for l in out.splitlines() if l.startswith("refused")]
    if refused:
        sys.exit(f"harness refused: {refused[0]}")
    cells = {int(a, 16): int(v, 16) for a, v in re.findall(r"^0x([0-9a-f]+): 0x([0-9a-f]+)$", out, re.M)}
    start = cells[0xFF01] | cells[0xFF02] << 8
    end = cells[0xFF03] | cells[0xFF04] << 8
    return bytes(cells[a] for a in range(start, end + 1))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    args = ap.parse_args()
    for name in sorted(os.listdir(HERE)):
        stem, ext = os.path.splitext(name)
        if ext == ".bas":
            lines = [l.rstrip("\r\n") for l in open(os.path.join(HERE, name), encoding="utf-8")]
            steps = []
            for l in lines:
                if l.strip():
                    steps += [f"type {l}", "wait 0.4s"]
        elif ext == ".keys":
            steps = []
            for l in open(os.path.join(HERE, name), encoding="utf-8"):
                if l.strip() and not l.startswith("#"):
                    for k in l.split():
                        steps += [f"key {k}", "wait 0.15s"]
                    steps += ["key enter", "wait 0.6s"]
        else:
            continue
        ram = run(args.calcu, steps)
        with open(os.path.join(HERE, stem + ".ram.bin"), "wb") as f:
            f.write(ram)
        print(f"{stem}.ram.bin: {len(ram)} bytes")


if __name__ == "__main__":
    main()
