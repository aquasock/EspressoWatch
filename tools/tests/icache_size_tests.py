#!/usr/bin/env python3
"""PSRAM setup must not shrink the instruction cache the reset code configured.

Upstream esp-hal 0.23.1 sets a 32 KB instruction cache at reset and then cuts it
to 16 KB while bringing up PSRAM. Userland runs from PSRAM, so the smaller cache
slows every program that does not fit in it, the Game Boy emulator most of all.
Re-vendoring the crate would silently bring the smaller size back.
"""
from __future__ import annotations

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
HAL = os.path.join(ROOT, "vendor", "esp-hal")
SIZE = re.compile(r"CONFIG_ESP32S3_INSTRUCTION_CACHE_SIZE: u32 = (0x[0-9a-fA-F]+);")


def read(*parts):
    with open(os.path.join(HAL, *parts), encoding="utf-8") as f:
        return f.read()


class TestInstructionCacheSize(unittest.TestCase):
    def test_both_setups_use_32_kb(self):
        for name in ("mod.rs", "psram.rs"):
            sizes = SIZE.findall(read("src", "soc", "esp32s3", name))
            self.assertEqual([int(s, 16) for s in sizes], [0x8000], name)

    def test_the_linker_reserves_that_much_ram(self):
        m = re.search(r"RESERVE_ICACHE = (0x[0-9a-fA-F]+);", read("ld", "esp32s3", "memory.x"))
        self.assertIsNotNone(m, "RESERVE_ICACHE not found")
        self.assertGreaterEqual(int(m.group(1), 16), 0x8000)


if __name__ == "__main__":
    unittest.main()
