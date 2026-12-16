#!/usr/bin/env python3
"""A software cache write-back must run with every interrupt masked.

The ESP32-S3 can return wrong data for a line that is touched while it is being
written back, and task stacks live in PSRAM, so an interrupt taken during the
flush can reload a corrupted frame (`.ai/core-reference.md` API-019).
"""
from __future__ import annotations

import glob
import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC = os.path.join(ROOT, "kernel", "src")
EXEC = os.path.join(SRC, "mm", "psram_exec.rs")


class TestCacheSync(unittest.TestCase):
    def body(self):
        with open(EXEC, encoding="utf-8") as f:
            src = f.read()
        m = re.search(r"fn sync_caches_inner\(.*?\) \{(.*?)\n\}", src, re.S)
        self.assertIsNotNone(m, "sync_caches_inner not found")
        return m.group(1)

    def test_flush_is_inside_the_interrupt_mask(self):
        body = self.body()
        order = [
            "interrupts::disable()",
            "Cache_Suspend_DCache_Autoload()",
            "dcache_writeback_all_frozen()",
            "Cache_Resume_DCache_Autoload(",
            "Cache_Invalidate_ICache_Items(",
            "Cache_Invalidate_ICache_All()",
            "interrupts::restore(",
        ]
        at = [body.find(s) for s in order]
        self.assertNotIn(-1, at, "a step of the flush is missing")
        self.assertEqual(at, sorted(at), "the flush steps are out of order")

    def test_no_other_caller_flushes_unmasked(self):
        calls = 0
        rom_calls = 0
        for path in glob.glob(os.path.join(SRC, "**", "*.rs"), recursive=True):
            with open(path, encoding="utf-8") as f:
                for line in f:
                    code = line.split("//")[0]
                    if "dcache_writeback_all_frozen(" in code and "fn " not in code:
                        calls += 1
                    if "Cache_WriteBack" in code and "fn " not in code:
                        rom_calls += 1
        self.assertEqual(calls, 1, "write back only through sync_caches")
        self.assertEqual(rom_calls, 0, "the ROM write-back does not freeze the cache")

    def test_writeback_freezes_around_trigger(self):
        with open(EXEC, encoding="utf-8") as f:
            src = f.read()
        m = re.search(r"fn dcache_writeback_all_frozen\(\).*?\n\}", src, re.S)
        self.assertIsNotNone(m, "dcache_writeback_all_frozen not found")
        body = m.group(0)
        order = ["0x600c_4150", "0x600c_4028", "0x600c_402c", "memw", "bnone", "bany"]
        at = [body.find(s) for s in order]
        self.assertNotIn(-1, at, "a step of the frozen write-back is missing")
        self.assertEqual(at, sorted(at), "the frozen write-back steps are out of order")


if __name__ == "__main__":
    unittest.main(verbosity=2)
