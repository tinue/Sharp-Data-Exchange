#!/usr/bin/env python3
"""Regenerate the PC-1360 tape fixtures in wav/ (needs Calc-U built).

The PC-1403 script (`../pc1403/make_wav_fixtures.py`) on a PC-1360: Calc-U-1403's harness runs the
real PC-1360 ROM (version 5, a 32 KB card in slot 1) with a CE-126P, cold boot; the program or data
is typed, the save command records onto a blank tape (`tape record`), and a breakpoint on the CPU
ROM's byte writer TAPE_WRBYTE (160A, PC1360-CPU.asm) reads register A at every call. TAPE_WRBYTE
sends A low nibble first, so the `.tap` byte is A with its nibbles swapped. Per scenario:

  wav/<name>.tap   the bytes the ROM sent, in sde's .tap layout (not made by sde)
  wav/<name>.wav   the recording, halved to 24 kHz, the ROM's 8 s leader cut to 1 s

The trimmed recording is then loaded back by the ROM (CLOAD, CLOAD M, INPUT#); a scenario whose
data does not come back stops the script. A BASIC program is compared as the program area's bytes
(the harness lists no PC-1360 program).

    python3 crates/sharpdx/tests/fixtures/pc1360/make_wav_fixtures.py [--calcu DIR] [--calcu-bin FILE] [NAME…]
    python3 crates/sharpdx/tests/fixtures/pc1360/make_wav_fixtures.py --check DIR [NAME…]

`--check DIR` loads `<name>.wav` tapes written by sde (the ignored test `write_encoded_fixture_tapes`
in tests/pc1360.rs writes them from the `.tap` files here) on the ROM; the data must come back.
"""
import argparse, importlib.util, os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("pc1403_wav", os.path.join(HERE, "../pc1403/make_wav_fixtures.py"))
pc1403 = importlib.util.module_from_spec(_spec)  # Calcu, trim
_spec.loader.exec_module(pc1403)

OUT = os.path.join(HERE, "wav")
TAPE_WRBYTE = 0x160A
MEM = 0xE000  # free card RAM for the machine-code scenarios


class Calcu(pc1403.Calcu):
    def __init__(self, args):
        self.p = subprocess.Popen([args.calcu_bin, "--product", "c1403", "serve"],
                                  cwd=os.path.join(args.calcu, "products/calc-u-1403"),
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

    def mode(self, m):
        for _ in range(3):
            if m in self.line("display-text"):
                return
            self.line("key mode")
            self.line("wait")
        if m not in self.line("display-text"):
            sys.exit(f"mode {m} not reached")

    def typed(self, text):
        shown = super().typed(text)
        self.line("key cls")
        self.line("wait")
        return shown

    def boot(self, wav):
        for c in ["model PC-1360", "cold-boot", "wait", "key y", "wait", "attach printer CE-126P"]:
            self.line(c)
        self.line("tape record " + wav)
        self.mode("RUN")

    def save(self, command):
        self.line(f"break SC61860 {TAPE_WRBYTE:#x}")
        self.line("type " + command)
        sent = []
        while "paused" in self.line("wait 30s"):
            a = int(re.search(r"^A = 0x([0-9a-f]+)$", self.line("registers SC61860"), re.M).group(1), 16)
            sent.append((a << 4 | a >> 4) & 0xFF)
            self.line("resume")
        self.line("break off")
        self.line("wait")
        if "ERROR" in self.display():
            sys.exit(f"{command!r} -> {self.display()}")
        return bytes(sent)


def peek(c, lo, n):
    out = c.line(f"peek SC61860 memory {lo:#x} {n}")
    return [int(v, 16) for v in re.findall(r": 0x([0-9a-f]+)$", out, re.M)]


def program_area(c):
    p = peek(c, 0xFFD7, 4)
    start, end = p[0] | p[1] << 8, p[2] | p[3] << 8
    return peek(c, start, end - start + 1)


def new(c):
    c.mode("PRO")
    c.typed("NEW")
    c.mode("RUN")


PROG = ["10 REM CAL", '20 INPUT "A=";A', "30 PRINT A*A", "40 GOTO 20"]
BODY120 = [f"{10 * (i + 1)} REM{'A' * 34}" for i in range(3)]  # 3 lines of 40 bytes (FE 59 = 2)


def scenario_list():
    def basic(lines, saves, load):
        return dict(setup=lambda c: c.program(lines), saves=saves, clear=new,
                    load=lambda c: [c.typed(x) for x in load], back=program_area)

    def mem(lo, hi, values):
        def setup(c):
            for a in range(lo, hi + 1, 8):
                chunk = values[a - lo:a - lo + 8]
                c.typed(f"POKE &{a:X}," + ",".join(str(v) for v in chunk))
        return setup

    big = [(i * 37 + 11) & 0xFF for i in range(130)]
    m, m4, m130 = f"&{MEM:X}", f"&{MEM + 3:X}", f"&{MEM + 129:X}"
    return {
        "csave": basic(PROG, ['CSAVE "CAL"'], ['CLOAD "CAL"']),
        "csave-password": basic(PROG, ['CSAVE "CAL","PW"'], ['CLOAD "CAL"']),
        "csave-120": basic(BODY120, ['CSAVE "B120"'], ['CLOAD "B120"']),
        "csave-m": dict(setup=mem(MEM, MEM + 3, [1, 2, 3, 4]), saves=[f'CSAVE M "AB";{m},{m4}'],
                        clear=lambda c: c.typed(f"POKE {m},0,0,0,0"), load=lambda c: c.typed('CLOAD M "AB"'),
                        back=lambda c: peek(c, MEM, 4)),
        "csave-m-130": dict(setup=mem(MEM, MEM + 129, big), saves=[f'CSAVE M "BIG";{m},{m130}'],
                            clear=mem(MEM, MEM + 129, [0] * 130), load=lambda c: c.typed('CLOAD M "BIG"'),
                            back=lambda c: peek(c, MEM, 130)),
        "print-num": dict(setup=lambda c: c.typed("A=57"), saves=['PRINT# "D";A'],
                          clear=lambda c: c.typed("A=0"), load=lambda c: c.typed('INPUT# "D";A'),
                          back=lambda c: c.typed("A")),
        "print-str": dict(setup=lambda c: c.typed('A$="HELLO"'), saves=['PRINT# "S";A$'],
                          clear=lambda c: c.typed('A$=""'), load=lambda c: c.typed('INPUT# "S";A$'),
                          back=lambda c: c.typed("A$")),
        "print-simple": dict(setup=lambda c: [c.typed("AB=-0.25"), c.typed('CD$="XYZ"')],
                             saves=['PRINT# "V";AB,CD$'], clear=lambda c: [c.typed("AB=0"), c.typed('CD$=""')],
                             load=lambda c: c.typed('INPUT# "V";AB,CD$'),
                             back=lambda c: [c.typed("AB"), c.typed("CD$")]),
        "print-array": dict(setup=lambda c: [c.typed("DIM B(3)")] + [c.typed(f"B({i})={i + 1}") for i in range(4)],
                            saves=['PRINT# "R";B(*)'], clear=lambda c: [c.typed(f"B({i})=0") for i in range(4)],
                            load=lambda c: c.typed('INPUT# "R";B(*)'),
                            back=lambda c: [c.typed(f"B({i})") for i in range(4)]),
        "print-mixed": dict(setup=lambda c: [c.typed("A=1.5"), c.typed('B$="XY"'), c.typed("DIM C(1)"),
                                             c.typed("C(0)=7"), c.typed("C(1)=8")],
                            saves=['PRINT# "M";A,B$,C(*)'],
                            clear=lambda c: [c.typed("A=0"), c.typed('B$=""'), c.typed("C(0)=0"), c.typed("C(1)=0")],
                            load=lambda c: c.typed('INPUT# "M";A,B$,C(*)'),
                            back=lambda c: [c.typed(x) for x in ["A", "B$", "C(0)", "C(1)"]]),
        "two-files": dict(setup=lambda c: [c.program(["10 PRINT 1"]), c.typed(f"POKE {m},9,8")],
                          saves=['CSAVE "P1"', f'CSAVE M "M1";{m},&{MEM + 1:X}'],
                          clear=lambda c: [new(c), c.typed(f"POKE {m},0,0")],
                          load=lambda c: [c.typed('CLOAD "P1"'), c.typed('CLOAD M "M1"')],
                          back=lambda c: [program_area(c), peek(c, MEM, 2)]),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--calcu-bin")
    ap.add_argument("--check", metavar="DIR")
    ap.add_argument("only", nargs="*")
    args = ap.parse_args()
    args.calcu_bin = args.calcu_bin or os.path.join(args.calcu, "build/c1403/library/harness/cli/calcu")
    scenarios = {n: s for n, s in scenario_list().items() if not args.only or n in args.only}
    if args.check:
        failed = 0
        for name, sc in scenarios.items():
            wav = os.path.join(os.path.abspath(args.check), name + ".wav")
            c = Calcu(args)
            c.boot(os.path.join(tempfile.gettempdir(), "sde-check-unused.wav"))
            sc["setup"](c)
            want = sc["back"](c)
            c.line("eject cassette")
            sc["clear"](c)
            c.insert(wav)
            sc["load"](c)
            got = sc["back"](c)
            c.close()
            ok = got == want
            failed += not ok
            print(f"{name}: {'loads on the ROM' if ok else f'FAILED: got {got!r}, want {want!r}'}")
        sys.exit(1 if failed else 0)
    os.makedirs(OUT, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for name, sc in scenarios.items():
            c = Calcu(args)
            raw = os.path.join(tmp, name + ".wav")
            c.boot(raw)
            sc["setup"](c)
            want = sc["back"](c)
            tap = b"".join(c.save(cmd) for cmd in sc["saves"])
            c.line("eject cassette")
            wav = os.path.join(OUT, name + ".wav")
            secs = pc1403.trim(raw, wav)
            sc["clear"](c)
            c.insert(wav)
            sc["load"](c)
            got = sc["back"](c)
            c.close()
            if got != want:
                sys.exit(f"{name}: loaded back {got!r}, saved {want!r}")
            with open(os.path.join(OUT, name + ".tap"), "wb") as f:
                f.write(tap)
            print(f"{name}: {len(tap)} tape bytes, {secs:.1f} s, loads back")


if __name__ == "__main__":
    main()
