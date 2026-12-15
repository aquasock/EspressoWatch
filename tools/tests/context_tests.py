#!/usr/bin/env python3
"""The initial frame of a task must keep interrupts masked until `rfe`.

`init_task_stack` builds by hand the frame that the level-1 restore path loads on
a task's first dispatch. Without PS.EXCM that path opens interrupts between
writing PS and executing `rfe`, and an interrupt taken there can overwrite EPC1,
so the task starts at somebody else's address (`.ai/core-reference.md` API-018).
"""
from __future__ import annotations

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CONTEXT = os.path.join(ROOT, "kernel", "src", "arch", "xtensa", "context.rs")


class TestInitialFrame(unittest.TestCase):
    def setUp(self):
        with open(CONTEXT, encoding="utf-8") as f:
            self.src = f.read()

    def test_excm_is_bit_four(self):
        self.assertRegex(self.src, r"const PS_EXCM: u32 = 1 << 4;")

    def test_both_task_kinds_start_with_excm(self):
        m = re.search(
            r"frame\.PS = if is_user \{(.*?)\} else \{(.*?)\};", self.src, re.S
        )
        self.assertIsNotNone(m, "init_task_stack no longer sets frame.PS this way")
        for kind, expr in zip(("user", "kernel"), m.groups()):
            flags = {f.strip() for f in expr.split("|")}
            self.assertIn("PS_EXCM", flags, f"{kind} task frame lacks PS_EXCM")


if __name__ == "__main__":
    unittest.main(verbosity=2)
