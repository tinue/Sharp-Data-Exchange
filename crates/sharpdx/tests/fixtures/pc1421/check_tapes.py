#!/usr/bin/env python3
"""Check the PC-1401's and the PC-1421's tapes on their ROMs (needs Calc-U built in build/c1403,
and sde in target/debug).

Both machines write the PC-1403's tapes. For each model, in Calc-U-1403 with the real ROM:

1. The ROM records `CSAVE`, `CSAVE M` and `PRINT#` onto a blank tape; sde must read all three
   files (`sde info`) and convert them with `-d <model>`: the program as a listing, the
   machine code and the data as tape images (these machines have no disk drive).
2. sde writes a listing as a WAV (`sde convert -d <model> -f wav`); the ROM loads it with
   `CLOAD` and prints it with `LLIST` on the CE-126P, which must show the listing.

    python3 crates/sharpdx/tests/fixtures/pc1421/check_tapes.py [--calcu DIR]

Nothing is written into the repository; the WAVs go to a temporary folder.
"""
import argparse, importlib.util, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "../../../../.."))
SDE = os.path.join(REPO, "target/debug/sde")
spec = importlib.util.spec_from_file_location("w", os.path.join(HERE, "../pc1403/make_wav_fixtures.py"))
w = importlib.util.module_from_spec(spec)
spec.loader.exec_module(w)

MODELS = {
    "PC-1401": dict(prog=['10 PRINT "HI"', "20 A=SQR 2"], listing="10 PRINT 1\n20 A=√2\n",
                    printed=["10:PRINT 1", "20:A=√2"]),
    "PC-1421": dict(prog=['10 PRINT "HI"', "20 A=PMT"], listing="10 n=12:i=1:PRINT n*i\n20 A=DAYSII(1,2)\n",
                    printed=["10:n =12:i =1:PRINT n *", "i", "20:A=DAYSⅡ (1,2)"]),
}


class Calcu(w.Calcu):
    def __init__(self, calcu_dir):
        exe = os.path.join(calcu_dir, "build/c1403/library/harness/cli/calcu")
        self.p = subprocess.Popen([exe, "--product", "c1403", "serve"],
                                  cwd=os.path.join(calcu_dir, "products/calc-u-1403"),
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

    def start(self, model, wav):
        for c in [f"model {model}", "cold-boot", "wait 1s", "attach printer CE-126P"]:
            self.line(c)
        self.line("tape record " + wav)
        self.mode("RUN")


def sde(tmp, *args):
    r = subprocess.run([SDE, *args], capture_output=True, text=True, cwd=tmp, env=dict(os.environ, HOME=tmp))
    if r.returncode:
        sys.exit(f"sde {' '.join(args)}: {r.stderr.strip()}")
    return r.stdout + r.stderr


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    args = ap.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        for model, m in MODELS.items():
            key = model.lower().replace("-", "")
            rom = os.path.join(tmp, f"{key}-rom.wav")
            c = Calcu(args.calcu)
            c.start(model, rom)
            c.program(m["prog"])
            c.typed('CSAVE "P"')
            c.typed('CSAVE M "M";&8000,&8003')
            c.typed("A=57")
            c.typed('PRINT# "D";A')
            c.line("eject cassette")
            c.close()
            info = sde(tmp, "info", rom)
            for want in ['BASIC program "P"', 'machine code "M", 4 bytes', 'data file "D"']:
                if want not in info:
                    sys.exit(f"{model}: sde info of the ROM's tape lacks {want!r}:\n{info}")
            sde(tmp, "convert", "-d", key, rom, f"{key}/")
            got = open(os.path.join(tmp, key, "P.bas")).read()
            if got != "\n".join(m["prog"]) + "\n":
                sys.exit(f"{model}: the ROM's CSAVE converts to {got!r}")
            for f in ["M.tap", "D.tap"]:
                if not os.path.exists(os.path.join(tmp, key, f)):
                    sys.exit(f"{model}: no {f} from the ROM's tape")
            print(f"{model}: sde reads the ROM's CSAVE, CSAVE M and PRINT# tape")

            with open(os.path.join(tmp, f"{key}.bas"), "w") as f:
                f.write(m["listing"])
            sde(tmp, "convert", "-d", key, f"{key}.bas", "-f", "wav")
            c = Calcu(args.calcu)
            c.start(model, os.path.join(tmp, "unused.wav"))
            c.line("eject cassette")
            c.insert(os.path.join(tmp, f"{key}.wav"))
            c.typed("CLOAD")
            c.typed("LLIST")
            c.line("wait 3s")
            printed = [l.strip() for l in c.line("paper text").splitlines() if l.strip()]
            c.close()
            if printed != m["printed"]:
                sys.exit(f"{model}: the ROM printed {printed!r}, want {m['printed']!r}")
            print(f"{model}: the ROM loads sde's tape and LLISTs it")


if __name__ == "__main__":
    main()
