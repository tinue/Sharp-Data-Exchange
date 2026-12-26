"""The real `sde` against a PC-1600 in Calc-U: files on S2: and X: through the sde manager.

Needs Calc-U-1600, the ROMs and calcu-testkit of Calc-U-SDK, so it runs on the developer's Mac only
(docs/development.md, "The sde manager").
"""

import os
import select
import subprocess
import threading
import time
import tty
from pathlib import Path

import pytest
from calcu_testkit.pc1600 import Machine

ROOT = Path(__file__).parents[4]
SDE = os.environ.get("SDE", str(ROOT / "target/debug/sde"))
# What the hints of `sde put` say, except BLOAD.
SETUP = ['SETCOM "COM1:",9600,8,N,1,N,N', 'INIT "COM1:",1024', 'RCVSTAT "COM1:",28,0']


class Bench:
    """A PC-1600 whose time goes on while `sde` runs."""

    def __init__(self, folder, **machine):
        self.files = folder / "files"
        self.files.mkdir()
        work = folder / "machine"
        work.mkdir()
        self.m = Machine(work, **machine)
        self.socket = work / "save"
        # At most so many seconds of the machine in one of ours; None: as fast as it goes.
        self.pace = None
        self.m.send("c1600 serial rs232c link")

    def setup(self):
        for line in SETUP:
            self.m.type(line)
        self.m.run()

    def bload(self):
        self.m.key("cl").command('type BLOAD "COM1:"').wait(2)
        self.m.run()

    def start(self, *args, **options):
        args = ["--set", f"emulator.dir={self.socket}", *args]
        return subprocess.Popen([SDE, *args], cwd=self.files, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, **options)

    def finish(self, process, until=None):
        """Let the machine run until `sde` has ended, or `until()` is true."""
        lines = []
        reader = threading.Thread(target=lambda: lines.extend(process.stdout), daemon=True)
        reader.start()
        end = time.monotonic() + 50
        while process.poll() is None and not (until and until()):
            assert time.monotonic() < end, "".join(lines)
            due = time.monotonic() + (0.02 / self.pace if self.pace else 0.0005)
            self.m.wait(0.02).run()
            time.sleep(max(due - time.monotonic(), 0.0005 if not self.pace else 0))
        if until and process.poll() is None:
            return None
        reader.join()
        return "".join(lines)

    def sde(self, *args, fails=False):
        p = self.start(*args, "-d", "pc1600emul", "--no-hints")
        out = self.finish(p)
        assert (p.returncode != 0) == fails, out
        return out

    def ask(self, line):
        """Type a line in BASIC; what the display shows under it."""
        self.m.key("cl").type("CLS").type(line)
        self.m.run()
        shown = [row.strip() for row in self.m.lcd]
        return [row for row in shown if row and row != ">" and row != line]

    def basic(self):
        self.m.key("on").wait(1)
        self.m.run()


@pytest.fixture
def bench(tmp_path):
    benches = []

    def make(**machine):
        machine.setdefault("model", "PC-1600:new")
        b = Bench(tmp_path, **machine)
        benches.append(b)
        return b

    yield make
    for b in benches:
        b.m.close()


def ram_disk(bench, **machine):
    b = bench(slot_2="CE-1600M", **machine)
    b.m.type('INIT "S2:","F"')
    b.setup()
    b.bload()
    return b


PROGRAM = '10 PRINT "HI";6*7\n20 END\n'
READS = '10 OPEN "S2:SCORES.DAT" FOR INPUT AS #2\n20 INPUT #2,A$,B$:CLOSE #2\n30 PRINT A$+B$\n'
SOURCE = """        .cpu z80
        .machine pc1600
        .org 0xC800
        .entry start
start:  ld a, 0x5A
        ld (0xC900), a
        ld hl, (0xFE00)
        xor a
        ret
"""


@pytest.mark.parametrize("rom", ["new", "old"])
def test_the_rom_can_use_what_put_stores(bench, rom):
    b = ram_disk(bench, model=f"PC-1600:{rom}")
    (b.files / "read.bas").write_text(READS)
    (b.files / "scores.dat").write_text("ANNA\nBERT\n")
    (b.files / "poke.asm").write_text(SOURCE)
    out = b.sde("put", "read.bas", "scores.dat", "S2:")
    assert "read.bas -> READ.BAS (tokenized" in out and "scores.dat -> SCORES.DAT (text" in out
    # It is still running: nothing to type for the next ones.
    b.sde("put", "poke.asm", "S2:POKE.BIN", "-f", "binary")
    listing = b.sde("dir", "s2:")
    assert "Drive S2: of the PC-1600" in listing and "3 files" in listing
    b.basic()
    b.ask('BLOAD "S2:POKE.BIN"')
    assert b.m.peek("SC7852", "memory", 0xC900, 1) == b"\x5a"
    b.ask("MAXFILES=2")
    b.ask('LOAD "S2:READ.BAS"')
    assert "ANNABERT" in " ".join(b.ask("RUN"))


def test_every_byte_comes_back(bench):
    b = ram_disk(bench)
    sent = {}
    for n in (0, 1, 255, 256, 257, 512, 9000):
        sent[f"F{n}.DAT"] = bytes((i * 7 + i // 256) & 0xFF for i in range(n))
    for name, data in sent.items():
        (b.files / name).write_bytes(data)
    b.sde("put", "--raw", *sent, "S2:")
    b.sde("get", "--raw", "S2:*.*", "back/")
    assert {p.name: p.read_bytes() for p in (b.files / "back").iterdir()} == sent


def test_programs_and_text_come_back_as_they_were_written(bench):
    b = ram_disk(bench)
    (b.files / "hi.bas").write_text(PROGRAM)
    (b.files / "notes.txt").write_text("one\ntwo\n")
    b.sde("put", "hi.bas", "notes.txt", "S2:")
    assert "HI.BAS (" in b.sde("get", "S2:*.*", "back/", "--dry-run")
    assert not (b.files / "back").exists()
    b.sde("get", "S2:*.*", "back/", "--eol", "lf")
    assert (b.files / "back/HI.bas").read_text() == PROGRAM
    assert (b.files / "back/NOTES.TXT").read_text() == "one\ntwo\n"


def test_nothing_is_replaced_without_force(bench):
    b = ram_disk(bench)
    (b.files / "a.txt").write_text("old\n")
    (b.files / "b.txt").write_text("b\n")
    b.sde("put", "a.txt", "S2:")
    (b.files / "a.txt").write_text("new\n")
    assert "A.TXT already exists" in b.sde("put", "b.txt", "a.txt", "S2:", fails=True)
    assert "1 file," in b.sde("dir", "S2:")
    b.basic()
    b.ask('SET "S2:A.TXT","P"')
    b.setup()
    b.bload()
    assert "P--" in b.sde("dir", "S2:")
    assert "write-protected" in b.sde("del", "S2:A.TXT", fails=True)
    b.sde("put", "a.txt", "S2:", "--force")
    b.sde("get", "S2:A.TXT", "back.txt", "--eol", "lf")
    assert (b.files / "back.txt").read_text() == "new\n"
    assert "Would delete A.TXT" in b.sde("del", "--dry-run", "S2:*.TXT")
    assert "Deleted A.TXT from S2:" in b.sde("del", "S2:*.TXT")
    assert "0 files" in b.sde("dir", "S2:")


def test_too_little_space_stores_nothing(bench):
    b = ram_disk(bench)
    (b.files / "a.dat").write_bytes(bytes(1000))
    (b.files / "b.dat").write_bytes(bytes(30000))
    out = b.sde("put", "--raw", "a.dat", "b.dat", "S2:", fails=True)
    assert "but the files need" in out
    assert "0 files" in b.sde("dir", "S2:")


def test_a_floppy(bench):
    b = bench(printer="CE-1600P")
    b.m.floppy("$floppies/formatted.floppy.yaml")
    b.setup()
    b.bload()
    data = bytes(range(256)) * 9
    (b.files / "a.dat").write_bytes(data)
    b.sde("put", "--raw", "a.dat", "X:")
    b.sde("get", "--raw", "x:a.dat", "back.dat")
    assert (b.files / "back.dat").read_bytes() == data
    assert "has no module or disk" in b.sde("dir", "S2:", fails=True)


@pytest.mark.parametrize("how", ["break", "ctrl-c"])
def test_an_interrupted_file_is_gone(bench, how):
    b = ram_disk(bench)
    (b.files / "ok.dat").write_bytes(bytes(300))
    (b.files / "big.dat").write_bytes(bytes(20000))
    b.sde("dir", "S2:")
    p = b.start("put", "--raw", "ok.dat", "big.dat", "S2:", "-d", "pc1600emul")
    shows = lambda: "PUT S2:BIG.DAT" in b.m.lcd[1] and "KB" in b.m.lcd[2]
    b.finish(p, until=shows)
    assert p.poll() is None
    if how == "break":
        b.m.key("on")
    else:
        p.send_signal(2)
    b.finish(p)
    assert p.returncode != 0
    if how == "break":
        b.setup()
        b.bload()
    listing = b.sde("dir", "S2:")
    assert "OK.DAT" in listing and "1 file," in listing


def test_the_hints_lead_to_a_running_manager(bench):
    b = bench(slot_2="CE-1600M")
    b.m.type('INIT "S2:","F"')
    p = b.start("dir", "S2:", "-d", "pc1600emul", "--hints")
    time.sleep(2.5)
    b.setup()
    b.bload()
    p.stdin.write("\n")
    p.stdin.flush()
    out = b.finish(p)
    assert p.returncode == 0, out
    assert 'BLOAD "COM1:"' in out and all(line in out for line in SETUP) and "0 files" in out


def test_basic_keeps_its_program_its_variables_and_its_memory(bench):
    b = ram_disk(bench)
    b.basic()
    (b.files / "p.bas").write_text(PROGRAM)
    b.m.load_basic(b.files / "p.bas")
    b.ask("DIM Q(20)")
    b.ask("Q(7)=1234")
    memory = b.ask("MEM")
    b.bload()
    b.sde("dir", "S2:")
    b.basic()
    assert (b.ask("Q(7)"), b.ask("MEM")) == (["1234"], memory)
    assert "HI 42" in " ".join(b.ask("RUN"))


def test_memory_that_is_taken_stays_untouched(bench):
    b = bench(slot_2=None)
    b.ask("A=300")
    b.ask("CALL &02DD,A")
    b.setup()
    b.bload()
    assert "didn't start" in b.sde("dir", "S2:", fails=True)
    assert "EXROM3 in use" in b.m.lcd[0]


def test_a_module_in_slot_1(bench):
    b = bench(slot_1="CE-1600M")
    b.m.type('INIT "S1:","F"')
    b.setup()
    b.bload()
    (b.files / "a.dat").write_bytes(bytes(range(256)) * 3)
    b.sde("put", "--raw", "a.dat", "S1:")
    b.sde("get", "--raw", "S1:A.DAT", "back.dat")
    assert (b.files / "back.dat").read_bytes() == bytes(range(256)) * 3


class BadCable:
    """A port of its own that passes everything on to the machine's port, but drops one byte and
    changes one in every `every` bytes, in each direction."""

    def __init__(self, folder, real, every):
        self.spoiled = 0
        self.every = every
        self.real = os.open(real, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
        self.master, self.slave = os.openpty()
        for fd in (self.real, self.slave):
            tty.setraw(fd)
        folder.mkdir()
        (folder / Path(real).name).symlink_to(os.ttyname(self.slave))
        self.running = True
        self.thread = threading.Thread(target=self.relay, daemon=True)
        self.thread.start()

    def relay(self):
        seen = {self.master: 0, self.real: 0}
        while self.running:
            for fd in select.select(list(seen), [], [], 0.05)[0]:
                data = bytearray()
                for byte in os.read(fd, 4096):
                    seen[fd] += 1
                    place = seen[fd] % self.every
                    if place == 0:
                        self.spoiled += 1
                        continue
                    if place == self.every // 2:
                        self.spoiled += 1
                        byte ^= 0x04
                    data.append(byte)
                other = self.real if fd == self.master else self.master
                while data:
                    try:
                        del data[:os.write(other, data)]
                    except BlockingIOError:
                        time.sleep(0.001)

    def close(self):
        self.running = False
        self.thread.join()
        for fd in (self.real, self.master, self.slave):
            os.close(fd)


def test_a_bad_cable_damages_no_file(bench, tmp_path):
    b = ram_disk(bench)
    b.sde("dir", "S2:")     # The manager itself comes over a good one: BLOAD checks nothing.
    data = bytes((i * 11 + i // 256) & 0xFF for i in range(1200))
    (b.files / "a.dat").write_bytes(data)
    cable = BadCable(tmp_path / "cable", b.socket / "calcu1600-rs232c.serial", every=900)
    b.socket = tmp_path / "cable"
    # sde asks again after 3 s; the manager gives up a file after 10 s of its own time.
    b.pace = 1.5      # so that two lost tries in a row fit in
    try:
        b.sde("put", "--raw", "a.dat", "S2:")
        b.sde("get", "--raw", "S2:A.DAT", "back.dat")
    finally:
        cable.close()
    assert cable.spoiled >= 3
    assert (b.files / "back.dat").read_bytes() == data
