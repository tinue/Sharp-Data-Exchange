#!/usr/bin/env python3
"""Regenerate the PC-1403 disk fixtures in disk/ (needs Calc-U built).

Calc-U-1403 (a PC-1403H, the real ROM, cold boot) gets the host drive (CE-140F) on a
temporary folder; the program is typed and saved with the ROM's own disk commands. What
lands in the folder is copied to disk/ as it is:

  CAL.BAS    SAVE "X:CAL"                      16-byte header (type 21), FF, lines, FF
  CALA.BAS   SAVE "X:CALA",A                   the listing, CR LF, 1A
  AE.BIN     SAVE M "X:AE.BIN",&8100,&8103,&8102   header (type 10, start, entry), 4 bytes
  D.TXT      OPEN/PRINT#/CLOSE                 "AB" + CHR$ 252 (√), 12

    python3 crates/sharpdx/tests/fixtures/pc1403/make_disk_fixtures.py [--calcu DIR]
    python3 crates/sharpdx/tests/fixtures/pc1403/make_disk_fixtures.py --check FOLDER
    python3 crates/sharpdx/tests/fixtures/pc1403/make_disk_fixtures.py --check IMAGE.floppy.yaml:0

`--check` is the other direction: FOLDER (the host drive) or side 0 of the floppy image (in
the CE-140F) holds files sde stored (`sde convert … host:FOLDER:`, `… IMAGE.floppy.yaml:0:`); the ROM
loads each `.BAS` and runs it, and `LOAD M`s each `.BIN`; what it shows is printed.
"""
import argparse, os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from make_wav_fixtures import Calcu  # noqa: E402

PROGRAM = ["10 REM CAL", '20 INPUT "A=";A', "30 PRINT A*A", "40 GOTO 20"]


def ready(calcu_dir, folder=None, floppy=None):
    c = Calcu(calcu_dir)
    for cmd in ["model PC-1403H", "cold-boot", "wait", "key enter", "wait"]:
        c.line(cmd)
    if floppy:
        c.line("attach disk-drive CE-140F")
        c.line(f"floppy {{ file: {floppy} }}")
    else:
        c.line(f"host-drive {folder}")
    c.mode("RUN")
    return c


def make(calcu_dir):
    out = os.path.join(HERE, "disk")
    os.makedirs(out, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        c = ready(calcu_dir, folder)
        c.program(PROGRAM)
        c.typed('SAVE "X:CAL"')
        c.typed('SAVE "X:CALA",A')
        c.typed("POKE &8100,1,2,3,4")
        c.typed('SAVE M "X:AE.BIN",&8100,&8103,&8102')
        c.typed('OPEN "X:D.TXT" FOR OUTPUT AS #2')
        c.typed('PRINT #2,"AB"+CHR$ 252')
        c.typed("PRINT #2,12")
        c.typed("CLOSE")
        c.close()
        for name in ["CAL.BAS", "CALA.BAS", "AE.BIN", "D.TXT"]:
            shutil.copyfile(os.path.join(folder, name), os.path.join(out, name))
            print(name, os.path.getsize(os.path.join(out, name)), "bytes")


def check(calcu_dir, target):
    if ".floppy.yaml" in target:
        image = os.path.abspath(target.split(".floppy.yaml")[0] + ".floppy.yaml")
        if not target.endswith((".floppy.yaml", ":0", ":0:", ":A", ":A:")):
            sys.exit("the CE-140F reads side 0 of an image")
        sde = os.path.join(HERE, "../../../../../target/debug/sde")
        listing = subprocess.run([sde, "dir", image + ":0"], capture_output=True, text=True, check=True).stdout
        names = [l.split()[0] for l in listing.splitlines() if l.startswith("  ") and "." in l.split()[0]]
        c = ready(calcu_dir, floppy=image)
    else:
        folder = os.path.abspath(target)
        names = sorted(os.listdir(folder))
        c = ready(calcu_dir, folder=folder)
    def shown(command):
        c.line("type " + command)
        c.line("wait")
        return c.display()

    for name in names:
        ext = name.upper().partition(".")[2]
        if ext == "BAS":
            c.mode("PRO")
            c.typed("NEW")
            c.mode("RUN")
            loaded = shown(f'LOAD "X:{name}"')
            # A file for another computer (the PC-1600) is ERROR 9 here, as it should be.
            print(name, "RUN:", loaded if "ERROR" in loaded else shown("RUN"))
            if "ERROR" in c.display():
                c.line("key cce")
                c.line("wait")
        elif ext == "BIN":
            print(name, "LOAD M:", shown(f'LOAD M "X:{name}"'))
    c.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--check", metavar="FOLDER|IMAGE:0")
    a = ap.parse_args()
    if a.check:
        check(a.calcu, a.check)
    else:
        make(a.calcu)


if __name__ == "__main__":
    main()
