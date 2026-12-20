#!/usr/bin/env python3
"""Checks on 120 MHz flash and PSRAM timing in the vendored esp-hal.

Compiles the crate's own `mspi_select.rs` with the host `rustc` and runs cases
for the choice of sampling point. The rest are source checks on rules that only
fail on the watch: code that retimes the bus must not need the bus.
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.join(HERE, "mspi_select_host")
SOC = os.path.join(HERE, "..", "..", "vendor", "esp-hal", "src", "soc", "esp32s3")


def host_rustc():
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


def code(name):
    with open(os.path.join(SOC, name), encoding="utf-8") as f:
        return "\n".join(line.split("//")[0] for line in f)


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestSelection(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        r = subprocess.run(
            [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
             "-C", "debug-assertions=on", "--out-dir", cls.tmp.name, "main.rs"],
            cwd=HOST, env=env, capture_output=True, text=True)
        if r.returncode:
            raise AssertionError("host build of mspi_select failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "main")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_middle_of_run(self):
        self.run_case("middle_of_run")

    def test_longest_run_wins(self):
        self.run_case("longest_run_wins")

    def test_unclear_is_refused(self):
        self.run_case("unclear_is_refused")

    def test_choice_has_margin_both_sides(self):
        self.run_case("choice_has_margin_both_sides")

    def test_table_is_ordered(self):
        self.run_case("table_is_ordered")


class TestRetimingStaysInRam(unittest.TestCase):
    def test_functions_are_in_ram(self):
        src = code("mspi_tuning.rs")
        for name in ("sweep", "enter_fast", "apply"):
            self.assertRegex(src, r"#\[ram\](?:\s*#\[inline\(never\)\])?\s*(?:pub\(super\) )?(?:unsafe )?fn %s\b" % name)

    def test_the_table_is_in_ram(self):
        self.assertRegex(code("mspi_select.rs"), r'#\[link_section = "\.data"\]\s*pub static TABLE')

    def test_the_switch_uses_no_stack_and_makes_no_calls(self):
        body = re.search(r"unsafe fn apply\(.*?\n}", code("mspi_tuning.rs"), re.S).group(0)
        self.assertIn("options(nostack)", body)
        self.assertNotRegex(body, r'"call|"entry|, a1\b')


if __name__ == "__main__":
    unittest.main()
