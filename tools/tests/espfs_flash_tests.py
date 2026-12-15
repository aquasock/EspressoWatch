#!/usr/bin/env python3
"""Runs the kernel's real espfs code against simulated NOR flash.

`espfs_tests.py` checks a Python port of the on-disk format. These compile
`kernel/src/fs/espfs/mod.rs` itself for the host, because the fault they guard
against (`.ai/core-reference.md` FS-020) was in what the code did to flash, which
a port would not have shown. Needs a host `rustc`; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "espfs_host")


def host_rustc():
    """The system compiler, not the Xtensa fork a firmware build exports."""
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestEspfsOnFlash(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        for args in (["--crate-type", "rlib", "--crate-name", "smoltcp", "smoltcp.rs"],
                     ["--crate-name", "espfs_host", "-L", cls.tmp.name,
                      "--extern", "smoltcp", "main.rs"]):
            r = subprocess.run(base + args, cwd=HOST, env=env, capture_output=True, text=True)
            if r.returncode:
                raise AssertionError("host build of espfs failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "espfs_host")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_old_data_ahead_of_the_log(self):
        self.run_case("old_data_ahead_of_the_log")

    def test_garbage_in_the_other_half(self):
        self.run_case("garbage_in_the_other_half")

    def test_torn_last_record(self):
        self.run_case("torn_last_record")

    def test_write_error_without_a_reboot(self):
        self.run_case("write_error_without_a_reboot")

    def test_power_loss_while_compacting(self):
        self.run_case("power_loss_while_compacting")

    def test_long_random_use(self):
        self.run_case("long_random_use")

    def test_no_needless_erases(self):
        self.run_case("no_needless_erases")


if __name__ == "__main__":
    unittest.main(verbosity=2)
