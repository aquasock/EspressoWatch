#!/usr/bin/env python3
"""Host checks for the widget module behind the watch's settings apps.

Compiles `userland/apps/src/ui.rs` with the host `rustc`, drawing into memory,
and runs cases for presses that fire on release and cancel when the finger
slides off, toggles, list scrolling and selection, text clipping and ellipsis,
number formatting, dialogs that block what is under them and redraw tracking.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "ui_host")


def host_rustc():
    """The system compiler, not the Xtensa fork a firmware build exports."""
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestUi(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of ui failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_button(self):
        self.run_case("button")

    def test_toggle(self):
        self.run_case("toggle")

    def test_list(self):
        self.run_case("list")

    def test_text(self):
        self.run_case("text")

    def test_dialog(self):
        self.run_case("dialog")

    def test_damage(self):
        self.run_case("damage")


if __name__ == "__main__":
    unittest.main(verbosity=2)
