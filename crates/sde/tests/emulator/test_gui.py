"""The GUI against the sde manager in Calc-U-1600: `in_calc_u_1600` of gui/tests/manager_test.cpp.

Needs the GUI's tests in build/gui (docs/development.md), or where SDE_GUI_TESTS says.
"""

import os
import subprocess
from pathlib import Path

import pytest
from test_manager import ROOT, bench, ram_disk  # noqa: F401  (bench is a fixture)

TEST = Path(os.environ.get("SDE_GUI_TESTS", ROOT / "build/gui")) / "manager_test"


@pytest.mark.skipif(not TEST.exists(), reason=f"no {TEST}")
def test_the_drives_in_the_gui(bench):  # noqa: F811
    b = ram_disk(bench)
    env = os.environ | {"SDE_GUI_EMULATOR": str(b.socket), "QT_QPA_PLATFORM": "offscreen", "QT_STYLE_OVERRIDE": "macos"}
    p = subprocess.Popen([TEST, "in_calc_u_1600"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)
    asked = b.socket / "press-break"
    out = b.finish(p, until=asked.exists)
    if p.poll() is None:
        b.basic()
        asked.unlink()
        out = b.finish(p)
    assert p.returncode == 0 and " 0 skipped" in out, out
