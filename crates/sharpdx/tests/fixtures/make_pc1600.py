"""Regenerate the PC-1600 ROM reference fixtures (needs Calc-U-SDK, Calc-U-1600 and the ROMs).

Types the lines of each `pc1600/<name>.bas` into the machine, saves the program with `SAVE "COM1:"`
and writes its lines, without the header, to `pc1600/<name>.lines.bin`. The old and the new ROM must
store the same. sde is not used; its tests only read the files written here.

    cd ../../../calc-u/Calc-U-SDK/python
    uv run python <Sharp-Data-Exchange>/crates/sharpdx/tests/fixtures/make_pc1600.py
"""

import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from calcu_testkit.pc1600 import Machine

HERE = Path(__file__).parent / "pc1600"
HEADER = 16


def stored(rom, listing):
    with tempfile.TemporaryDirectory() as tmp:
        saved = Path(tmp) / "saved.bin"
        machine = Machine(tmp, model=f"PC-1600:{rom}")
        machine.key("mode").type("NEW0")
        for line in listing:
            machine.type(line)
        machine.key("mode").command(f"c1600 serial rs232c capture {saved}")
        machine.type('SETCOM "COM1:",9600,8,N,1,N,N').type('SAVE "COM1:"').run()
        machine.close()  # the capture is complete then
        data = saved.read_bytes()
    size = int.from_bytes(data[5:8], "little")
    return data[HEADER:HEADER + size]


def main():
    for bas in sorted(HERE.glob("*.bas")):
        listing = bas.read_text().splitlines()
        with ThreadPoolExecutor() as pool:
            new, old = pool.map(lambda rom: stored(rom, listing), ["new", "old"])
        if new != old:
            sys.exit(f"{bas.name}: the ROMs differ")
        bas.with_suffix(".lines.bin").write_bytes(new)
        print(f"pc1600/{bas.stem}.lines.bin: {len(new)} bytes")


main()
