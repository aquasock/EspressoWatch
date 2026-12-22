#!/usr/bin/env python3
"""Host checks for the Game Boy on-glass control geometry and pixel colours.

Compiles the kernel's own `kernel/src/drivers/gamepad_geom.rs` and font tables
with the host `rustc` and checks the drawn bounds, colours and hit regions.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "gbc_pad_host")


def host_rustc():
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestGbcPad(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of gbc pad failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_pixels(self):
        self.run_case("pixels")

    def test_hit(self):
        self.run_case("hit")

    def test_multitouch(self):
        self.run_case("multitouch")

    def test_rle(self):
        self.run_case("rle")

    def test_image_current(self):
        """userland/apps/src/gbc_pad_image.rs matches the kernel geometry."""
        r = subprocess.run([self.exe, "emit"], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        path = os.path.join(HERE, "..", "..", "userland", "apps", "src", "gbc_pad_image.rs")
        with open(path) as f:
            self.assertEqual(f.read(), r.stdout, "run tools/gbc_pad_image.py")


if __name__ == "__main__":
    unittest.main(verbosity=2)
