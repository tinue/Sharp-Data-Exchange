#!/usr/bin/env python3
"""Regenerate the PC-1360 disk fixtures in disk/ (needs Calc-U built).

The PC-1403 script (`../pc1403/make_disk_fixtures.py`) on a PC-1360: Calc-U-1403's harness runs
the real PC-1360 ROM with the host drive (CE-140F) on a temporary folder; the program is typed and
saved with the ROM's own disk commands, and what lands in the folder is copied to disk/:

  CAL.BAS    SAVE "X:CAL"
  CALA.BAS   SAVE "X:CALA",A
  AE.BIN     SAVE M "X:AE.BIN",&E000,&E003,&E002
  D.TXT      OPEN/PRINT#/CLOSE: "AB" + CHR$ 252 (√), 12

    python3 crates/sharpdx/tests/fixtures/pc1360/make_disk_fixtures.py [--calcu DIR] [--calcu-bin FILE]
    python3 crates/sharpdx/tests/fixtures/pc1360/make_disk_fixtures.py --check FOLDER|IMAGE.floppy.yaml:A

`--check` loads each `.BAS` sde stored in FOLDER (the host drive) or on side A of the floppy image
and runs it, and `LOAD M`s each `.BIN`; what the ROM shows is printed.
"""
import argparse, os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from make_wav_fixtures import Calcu  # noqa: E402

PROGRAM = ["10 REM CAL", '20 INPUT "A=";A', "30 PRINT A*A", "40 GOTO 20"]


def ready(args, folder=None, floppy=None):
    c = Calcu(args)
    for cmd in ["model PC-1360", "cold-boot", "wait", "key y", "wait"]:
        c.line(cmd)
    if floppy:
        c.line("attach disk-drive CE-140F")
        c.line(f"floppy {{ file: {floppy} }}")
    else:
        c.line(f"host-drive {folder}")
    c.mode("RUN")
    return c


def make(args):
    out = os.path.join(HERE, "disk")
    os.makedirs(out, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        c = ready(args, folder)
        c.program(PROGRAM)
        c.typed('SAVE "X:CAL"')
        c.typed('SAVE "X:CALA",A')
        c.typed("POKE &E000,1,2,3,4")
        c.typed('SAVE M "X:AE.BIN",&E000,&E003,&E002')
        c.typed('OPEN "X:D.TXT" FOR OUTPUT AS #2')
        c.typed('PRINT #2,"AB"+CHR$ 252')
        c.typed("PRINT #2,12")
        c.typed("CLOSE")
        c.close()
        for name in sorted(os.listdir(folder)):
            shutil.copyfile(os.path.join(folder, name), os.path.join(out, name))
            print(name, os.path.getsize(os.path.join(out, name)), "bytes")


def check(args, target):
    if ".floppy.yaml" in target:
        image = os.path.abspath(target.split(".floppy.yaml")[0] + ".floppy.yaml")
        sde = os.path.join(HERE, "../../../../../target/debug/sde")
        listing = subprocess.run([sde, "dir", image + ":A"], capture_output=True, text=True, check=True).stdout
        names = [l.split()[0] for l in listing.splitlines() if l.startswith("  ") and "." in l.split()[0]]
        c = ready(args, floppy=image)
    else:
        folder = os.path.abspath(target)
        names = sorted(os.listdir(folder))
        c = ready(args, folder=folder)

    def shown(command):
        # All four display lines: the answer is on the line below the command.
        c.line("type " + command)
        c.line("wait")
        lines = c.line("display-text").split("\n")[:4]
        return " | ".join(l.strip() for l in lines if l.strip())

    for name in names:
        ext = name.upper().partition(".")[2]
        if ext == "BAS":
            c.mode("PRO")
            c.typed("NEW")
            c.mode("RUN")
            loaded = shown(f'LOAD "X:{name}"')
            print(name, "RUN:", loaded if "ERROR" in loaded else shown("RUN"))
            c.line("key cls")
            c.line("wait")
        elif ext == "BIN":
            print(name, "LOAD M:", shown(f'LOAD M "X:{name}"'))
            c.line("key cls")
            c.line("wait")
    c.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--calcu-bin")
    ap.add_argument("--check", metavar="FOLDER|IMAGE:A")
    a = ap.parse_args()
    a.calcu_bin = a.calcu_bin or os.path.join(a.calcu, "build/c1403/library/harness/cli/calcu")
    if a.check:
        check(a, a.check)
    else:
        make(a)


if __name__ == "__main__":
    main()
