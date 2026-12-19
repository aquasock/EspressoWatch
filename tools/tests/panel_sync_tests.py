#!/usr/bin/env python3
"""Host checks for the panel tearing-effect timing rules.

Compiles the kernel's own `kernel/src/drivers/panel_sync_core.rs` with the host
`rustc` and runs cases for pulsed-timing acceptance and the safe start window.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "panel_sync_host")


def host_rustc():
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestPanelSync(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of panel sync failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_classify_60hz(self):
        self.run_case("classify_60hz")

    def test_classify_rejects(self):
        self.run_case("classify_rejects")

    def test_write_budget(self):
        self.run_case("write_budget")

    def test_windows_gb(self):
        self.run_case("windows_gb")

    def test_windows_full_fb(self):
        self.run_case("windows_full_fb")


if __name__ == "__main__":
    unittest.main(verbosity=2)
