#!/usr/bin/env python3
"""Host checks for the shell's `$(...)` command-substitution parsing.

Compiles `userland/apps/src/sh_subst.rs`, the file `/bin/sh` includes, with the
host `rustc` and runs cases for recognising a substitution, finding its closing
parenthesis, spotting an assignment, removing an assignment value's quotes and
cleaning captured output.
Needs a host rustc; skipped without one.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "sh_subst_host")


def host_rustc():
    """The system compiler, not the Xtensa fork a firmware build exports."""
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestShSubst(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "-C", "debug-assertions=on", "--out-dir", cls.tmp.name]
        r = subprocess.run(base + ["main.rs"], cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of sh_subst failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_start(self):
        self.run_case("start")

    def test_end(self):
        self.run_case("end")

    def test_assign(self):
        self.run_case("assign")

    def test_unquote(self):
        self.run_case("unquote")

    def test_clean(self):
        self.run_case("clean")


if __name__ == "__main__":
    unittest.main(verbosity=2)
