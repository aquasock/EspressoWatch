#!/usr/bin/env python3
"""Host checks for the margin buttons' geometry and tap rules.

Compiles the kernel's own `kernel/src/drivers/margins_geom.rs` with the host
`rustc` and runs cases for edges, gaps, no-op buttons, tap, hold and slide.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "margin_host")


def host_rustc():
    """The system compiler, not the Xtensa fork a firmware build exports."""
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestMarginInput(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of margin input failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_edges(self):
        self.run_case("edges")

    def test_gaps(self):
        self.run_case("gaps")

    def test_noop_buttons(self):
        self.run_case("noop_buttons")

    def test_tap(self):
        self.run_case("tap")

    def test_hold(self):
        self.run_case("hold")

    def test_slide(self):
        self.run_case("slide")

    def test_emu_hidden(self):
        self.run_case("emu_hidden")

    def test_app_controls(self):
        self.run_case("app_controls")

    def test_emu_controls(self):
        self.run_case("emu_controls")

    def test_emu_volume(self):
        self.run_case("emu_volume")

    def test_emu_hold(self):
        self.run_case("emu_hold")

    def test_layout_slots(self):
        self.run_case("layout_slots")

    def test_fb_tap(self):
        self.run_case("fb_tap")


if __name__ == "__main__":
    unittest.main(verbosity=2)
