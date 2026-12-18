#!/usr/bin/env python3
"""Regenerate the PC-1360 ROM reference fixtures in this folder (needs Calc-U).

For each `<name>.bas` here, types its lines into Calc-U-1403's harness (a PC-1360 running the
real ROM, version 5, with a 32 KB card in slot 1: cold boot, Y to the memory question, MODE to
PRO) with the harness's `type` command, then reads the program area from the BASIC start pointer
(FFD7) to the end pointer (FFD9), both markers included, into `<name>.ram.bin`. Then the ROM writes its own listing
(`SAVE "X:L",A` onto the host drive: CR LF line ends, a final 1A) into `<name>.lst`. `<name>.keys` lists key sequences instead
of text (the harness types letters as the plain letter keys, so lower case needs SML).

    python3 crates/sharpdx/tests/fixtures/pc1360/make_fixtures.py [--calcu DIR] [--calcu-bin FILE] [NAME…]

DIR defaults to ~/Development/calc-u/Calc-U, the binary to DIR/build/c1403/library/harness/cli/calcu.
sde's tests only read the files written here.
"""
import argparse, os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
BOOT = ["model PC-1360", "cold-boot", "wait", "key y", "wait", "key mode", "wait"]


def calcu_cmd(args, steps):
    cmd = [args.calcu_bin, "--product", "c1403"]
    for i, s in enumerate(steps):
        if i:
            cmd.append("then")
        word, _, rest = s.partition(" ")
        cmd += [word, rest] if word == "type" else s.split()
    r = subprocess.run(cmd, cwd=os.path.join(args.calcu, "products/calc-u-1403"), capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"calcu failed ({r.returncode}): {r.stderr[-500:]} {r.stdout[-500:]}")
    refused = [l for l in r.stdout.splitlines() if l.startswith("refused")]
    if refused:
        sys.exit(f"harness refused: {refused[0]}")
    return r.stdout


def run(args, steps):
    with tempfile.TemporaryDirectory() as folder:
        out = calcu_cmd(args, BOOT + steps + ["peek SC61860 memory 0xFFD7 4", "peek SC61860 memory 0x8000 0x7000",
                                              f"host-drive {folder}", "key mode", "wait", 'type SAVE "X:L",A',
                                              "wait"])
        with open(os.path.join(folder, "L.BAS"), "rb") as f:
            listing = f.read()
    cells = {int(a, 16): int(v, 16) for a, v in re.findall(r"^0x([0-9a-f]+): 0x([0-9a-f]+)$", out, re.M)}
    start = cells[0xFFD7] | cells[0xFFD8] << 8
    end = cells[0xFFD9] | cells[0xFFDA] << 8
    return bytes(cells[a] for a in range(start, end + 1)), listing


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--calcu-bin")
    ap.add_argument("names", nargs="*")
    args = ap.parse_args()
    args.calcu_bin = args.calcu_bin or os.path.join(args.calcu, "build/c1403/library/harness/cli/calcu")
    for name in sorted(os.listdir(HERE)):
        stem, ext = os.path.splitext(name)
        if args.names and stem not in args.names:
            continue
        steps = []
        if ext == ".bas":
            for l in open(os.path.join(HERE, name), encoding="utf-8"):
                l = l.rstrip("\r\n")
                if l.strip():
                    steps += [f"type {l}", "wait 0.4s"]
        elif ext == ".keys":
            for l in open(os.path.join(HERE, name), encoding="utf-8"):
                if l.strip() and not l.startswith("#"):
                    for k in l.split():
                        steps += [f"key {k}", "wait 0.15s"]
                    steps += ["key enter", "wait 0.6s"]
        else:
            continue
        ram, listing = run(args, steps)
        with open(os.path.join(HERE, stem + ".ram.bin"), "wb") as f:
            f.write(ram)
        with open(os.path.join(HERE, stem + ".lst"), "wb") as f:
            f.write(listing)
        print(f"{stem}.ram.bin: {len(ram)} bytes")


if __name__ == "__main__":
    main()
