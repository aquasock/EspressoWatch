#!/usr/bin/env python3
"""Host checks for the CST9217 15-byte touch report decoder.

Compiles the kernel's own `kernel/src/drivers/touch_report.rs` with the host
`rustc` and checks idle, single-point, two-point and promotion decoding.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "touch_report_host")


def host_rustc():
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestTouchReport(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of touch report failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_idle(self):
        self.run_case("idle")

    def test_single(self):
        self.run_case("single")

    def test_two_fingers(self):
        self.run_case("two_fingers")

    def test_promotion(self):
        self.run_case("promotion")

    def test_reject(self):
        self.run_case("reject")


if __name__ == "__main__":
    unittest.main(verbosity=2)
