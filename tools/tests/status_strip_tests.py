#!/usr/bin/env python3
"""Host checks for the top status strip's formatting and Lumen layout.

Compiles the kernel's own `kernel/src/drivers/status_strip_core.rs` with the
host `rustc` and runs cases for clock formatting, date rollover and layout.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "status_strip_host")


def host_rustc():
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestStatusStrip(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of status strip failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_unset(self):
        self.run_case("unset")

    def test_known_time(self):
        self.run_case("known_time")

    def test_leap_day_and_midnight(self):
        self.run_case("leap_day_and_midnight")

    def test_layout(self):
        self.run_case("layout")

    def test_month_rollover(self):
        self.run_case("month_rollover")

    def test_phoenix_time(self):
        self.run_case("phoenix_time")

    def test_timezone_table(self):
        self.run_case("timezone_table")


if __name__ == "__main__":
    unittest.main(verbosity=2)
