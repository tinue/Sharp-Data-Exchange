#!/usr/bin/env python3
"""Regenerate the PC-1403 tape fixtures in wav/ (needs Calc-U built).

Each scenario runs on Calc-U-1403 (a PC-1403H with a CE-126P, the real ROM, cold boot): the
program or data is typed, the save command records onto a blank tape (`tape record`), and a
breakpoint on the ROM's byte writer TAPE_WRBYTE (introm 09EE) reads register A at every call.
TAPE_WRBYTE sends A low nibble first, so the `.tap` byte (first nibble sent in the high half)
is A with its nibbles swapped. That gives, per scenario:

  wav/<name>.tap   the bytes the ROM sent, in sde's .tap layout (not made by sde)
  wav/<name>.wav   the emulator's recording: 48 kHz halved to 24 kHz (the mean of each pair),
                   the ROM's 8 s leader cut to 1 s before each file

Then the trimmed recording is put back in as a cassette and loaded by the ROM (CLOAD, CLOAD M or
INPUT#); a scenario whose data does not come back stops the script.

    python3 crates/sharpdx/tests/fixtures/pc1403/make_wav_fixtures.py [--calcu DIR]
    python3 crates/sharpdx/tests/fixtures/pc1403/make_wav_fixtures.py --trim REAL.wav OUT.wav
    python3 crates/sharpdx/tests/fixtures/pc1403/make_wav_fixtures.py --check DIR

`--check DIR` is the other direction: DIR holds `<name>.wav` tapes written by sde (the
ignored test `write_encoded_fixture_tapes` in tests/pc1403.rs writes them from the `.tap`
files here). For each scenario the data is set up as for the recording, cleared, and the
ROM loads sde's tape; the data must come back.

DIR defaults to ~/Development/calc-u/Calc-U. `--trim` applies the same halving and leader cut
to a real recording. sde's tests only read the files written here.
"""
import argparse, os, re, struct, subprocess, sys, tempfile, wave

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "wav")
TAPE_WRBYTE = 0x09EE
KEEP_LEADER = 1.0  # seconds of leader kept before each file


class Calcu:
    def __init__(self, calcu_dir):
        exe = os.path.join(calcu_dir, "build/tests/library/harness/cli/calcu")
        self.p = subprocess.Popen([exe, "--product", "c1403", "serve"],
                                  cwd=os.path.join(calcu_dir, "products/calc-u-1403"),
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

    def line(self, cmd):
        self.p.stdin.write(cmd + "\n")
        self.p.stdin.flush()
        first = self.p.stdout.readline().rstrip("\n")
        word, _, n = first.partition(" ")
        if word != "done":
            sys.exit(f"harness: {cmd!r}: {first}")
        return "\n".join(self.p.stdout.readline().rstrip("\n") for _ in range(int(n or 0)))

    def close(self):
        self.p.stdin.close()
        self.p.wait()

    def display(self):
        return self.line("display-text").split("\n")[0].strip()

    def mode(self, m):
        for _ in range(3):
            if m in self.line("display-text"):
                return
            self.line("key basic")
            self.line("wait")
        if m not in self.line("display-text"):
            sys.exit(f"mode {m} not reached")

    def typed(self, text):
        """A direct command (or a line): typed, ENTER, until idle; its display line."""
        self.line("type " + text)
        self.line("wait")
        shown = self.display()
        if "ERROR" in shown:
            sys.exit(f"{text!r} -> {shown}")
        return shown

    def boot(self, wav):
        for c in ["model PC-1403H", "cold-boot", "wait", "key enter", "wait", "attach printer CE-126P"]:
            self.line(c)
        self.line("tape record " + wav)
        self.mode("RUN")

    def program(self, lines):
        self.mode("PRO")
        for l in lines:
            self.typed(l)
        self.mode("RUN")

    def save(self, command):
        """`command` with TAPE_WRBYTE watched: the .tap bytes it sent."""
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

    def insert(self, wav):
        yaml = os.path.splitext(wav)[0] + ".cassette.yaml"  # the sound is named relative to it
        with open(yaml, "w") as f:
            f.write('format: cassette\nformat-version: 1\ncassette-name: "Tape"\n'
                    f"audio: {{ file: {os.path.basename(wav)} }}\nposition: 0\n")
        self.line("eject cassette")
        self.line(f"cassette {{ file: {yaml} }}")
        os.remove(yaml)


def new(c):
    c.mode("PRO")
    c.typed("NEW")
    c.mode("RUN")


def listing(c):
    return c.line("c1403 list-basic")


def peek_sum(c, lo, hi):
    out = c.line(f"peek SC61860 memory {lo:#x} {hi - lo + 1}")
    return [int(v, 16) for v in re.findall(r": 0x([0-9a-f]+)$", out, re.M)]


# Each scenario: setup(c), the save commands (one tape may hold several files),
# clear(c) after the save, load(c) from the tape, and what must come back.
PROG = ["10 REM CAL", '20 INPUT "A=";A', "30 PRINT A*A", "40 GOTO 20"]
BODY120 = [f"{10 * (i + 1)} REM{'A' * 35}" for i in range(3)]  # 3 lines of 40 bytes


def scenario_list():
    def basic(lines, saves, load):
        return dict(setup=lambda c: c.program(lines), saves=saves, clear=new,
                    load=lambda c: [c.typed(x) for x in load], back=listing)

    def mem(lo, hi, values):
        def setup(c):
            for a in range(lo, hi + 1, 8):
                chunk = values[a - lo:a - lo + 8]
                c.typed(f"POKE &{a:X}," + ",".join(str(v) for v in chunk))
        return setup

    big = [(i * 37 + 11) & 0xFF for i in range(130)]
    return {
        "csave": basic(PROG, ['CSAVE "CAL"'], ['CLOAD "CAL"']),
        "csave-password": basic(PROG, ['CSAVE "CAL","PW"'], ['CLOAD "CAL"']),
        "csave-120": basic(BODY120, ['CSAVE "B120"'], ['CLOAD "B120"']),
        "csave-m": dict(setup=mem(0x8100, 0x8103, [1, 2, 3, 4]), saves=['CSAVE M "AB";&8100,&8103'],
                        clear=lambda c: c.typed("POKE &8100,0,0,0,0"), load=lambda c: c.typed('CLOAD M "AB"'),
                        back=lambda c: peek_sum(c, 0x8100, 0x8103)),
        "csave-m-130": dict(setup=mem(0x8100, 0x8181, big), saves=['CSAVE M "BIG";&8100,&8181'],
                            clear=mem(0x8100, 0x8181, [0] * 130), load=lambda c: c.typed('CLOAD M "BIG"'),
                            back=lambda c: peek_sum(c, 0x8100, 0x8181)),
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
        "print-array-str": dict(setup=lambda c: [c.typed("DIM X$(2)*5")] + [c.typed(f'X$({i})="AB{i}"') for i in range(3)],
                                saves=['PRINT# "T";X$(*)'], clear=lambda c: [c.typed(f'X$({i})=""') for i in range(3)],
                                load=lambda c: c.typed('INPUT# "T";X$(*)'),
                                back=lambda c: [c.typed(f"X$({i})") for i in range(3)]),
        "print-mixed": dict(setup=lambda c: [c.typed("A=1.5"), c.typed('B$="XY"'), c.typed("DIM C(1)"),
                                             c.typed("C(0)=7"), c.typed("C(1)=8")],
                            saves=['PRINT# "M";A,B$,C(*)'],
                            clear=lambda c: [c.typed("A=0"), c.typed('B$=""'), c.typed("C(0)=0"), c.typed("C(1)=0")],
                            load=lambda c: c.typed('INPUT# "M";A,B$,C(*)'),
                            back=lambda c: [c.typed(x) for x in ["A", "B$", "C(0)", "C(1)"]]),
        "two-files": dict(setup=lambda c: [c.program(["10 PRINT 1"]), c.typed("POKE &8100,9,8")],
                          saves=['CSAVE "P1"', 'CSAVE M "M1";&8100,&8101'],
                          clear=lambda c: [new(c), c.typed("POKE &8100,0,0")],
                          load=lambda c: [c.typed('CLOAD "P1"'), c.typed('CLOAD M "M1"')],
                          back=lambda c: [listing(c), peek_sum(c, 0x8100, 0x8101)]),
    }


def read_wav(path):
    with wave.open(path) as w:
        assert w.getsampwidth() == 2, path
        n, ch, rate = w.getnframes(), w.getnchannels(), w.getframerate()
        s = struct.unpack(f"<{n * ch}h", w.readframes(n))
    return [sum(s[i:i + ch]) // ch for i in range(0, len(s), ch)], rate


def trim(src, dst):
    """Halve the rate (mean of each pair) and cut each leader longer than KEEP_LEADER + 0.5 s."""
    s, rate = read_wav(src)
    s = [(s[i] + s[i + 1]) // 2 for i in range(0, len(s) - 1, 2)]
    rate //= 2
    # A tone of 4 kHz has a sign change every 0.125 ms; a leader is a run of such changes
    # with no longer gap. Find runs by the spacing of sign changes over a level threshold.
    peak = max(1, max(abs(v) for v in s))
    gate = peak // 8
    flips, prev = [], 0
    for i, v in enumerate(s):
        sign = 1 if v > gate else -1 if v < -gate else 0
        if sign and sign != prev:
            if prev:
                flips.append(i)
            prev = sign
    short = rate / 6000  # between the half periods of 4 kHz (rate/8000) and 2 kHz (rate/4000)
    # A run ends at 4 long half periods in a row (a 0 bit has 8); single long ones are noise.
    cuts, run_start, longs = [], None, []
    for a, b in zip(flips, flips[1:] + [len(s)]):
        if b - a < short:
            run_start = a if run_start is None else run_start
            longs = []
            continue
        longs.append(a)
        if len(longs) < 4 and b - a < rate / 100:
            continue
        end = longs[0]
        if run_start is not None and (end - run_start) / rate > KEEP_LEADER + 0.5:
            cuts.append((run_start, end - int(KEEP_LEADER * rate)))
        run_start, longs = None, []
    out, pos = [], 0
    lead_in = int(0.2 * rate)
    for a, b in cuts:
        out += s[pos:a] if pos else s[max(0, a - lead_in):a]
        pos = b
    out += s[pos:]
    with wave.open(dst, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(struct.pack(f"<{len(out)}h", *out))
    return len(out) / rate


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--calcu", default=os.path.expanduser("~/Development/calc-u/Calc-U"))
    ap.add_argument("--trim", nargs=2, metavar=("IN", "OUT"))
    ap.add_argument("--check", metavar="DIR")
    ap.add_argument("only", nargs="*")
    args = ap.parse_args()
    if args.trim:
        print(f"{args.trim[1]}: {trim(*args.trim):.1f} s")
        return
    if args.check:
        failed = 0
        for name, sc in scenario_list().items():
            if args.only and name not in args.only:
                continue
            wav = os.path.join(os.path.abspath(args.check), name + ".wav")
            c = Calcu(args.calcu)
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
        for name, sc in scenario_list().items():
            if args.only and name not in args.only:
                continue
            c = Calcu(args.calcu)
            raw = os.path.join(tmp, name + ".wav")
            c.boot(raw)
            sc["setup"](c)
            want = sc["back"](c)
            tap = b"".join(c.save(cmd) for cmd in sc["saves"])
            c.line("eject cassette")
            wav = os.path.join(OUT, name + ".wav")
            secs = trim(raw, wav)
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
