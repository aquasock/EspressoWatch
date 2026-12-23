#!/usr/bin/env python3
"""Host checks for the binary records `/dev/ble0` hands to programs.

Compiles `kernel/src/drivers/ble_abi.rs` with the host `rustc` and runs cases
that pin the `BLE_INFO` and `BLE_SEEN_LIST` layouts byte for byte, check that
decoding refuses short, out-of-range and other-version records, and check the
address formatting and the choice of slot to reuse.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "ble_abi_host")


def host_rustc():
    """The system compiler, not the Xtensa fork a firmware build exports."""
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestBleAbi(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of ble_abi failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_info(self):
        self.run_case("info")

    def test_seen(self):
        self.run_case("seen")

    def test_addr(self):
        self.run_case("addr")

    def test_replace(self):
        self.run_case("replace")


if __name__ == "__main__":
    unittest.main(verbosity=2)
