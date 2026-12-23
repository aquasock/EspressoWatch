#!/usr/bin/env python3
"""Checks the emulator core's instructions and pictures on the host.

SBC did not store its result, and the rotates and shifts on (HL) did not store
their flags. Neither crashes anything: Zelda DX drew its title screen with most
of the background missing. The picture tests came with a line renderer that works
on four pixels at a time and with drawing into two buffers in turn. All of them run
generated programs on `vendor/gnuboy` itself and compare against the documented
hardware. Needs a host `rustc`; skipped without one.
"""
from __future__ import annotations

import os
import subprocess
import tempfile
import unittest

from espfs_flash_tests import host_rustc

HERE = os.path.dirname(os.path.abspath(__file__))
CORE = os.path.join(HERE, "..", "..", "vendor", "gnuboy", "src", "lib.rs")


@unittest.skipUnless(host_rustc(), "no host rustc")
class TestGnuboyCore(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
        base = [host_rustc(), "--edition", "2021", "-O", "-A", "warnings",
                "--out-dir", cls.tmp.name]
        for args in (["--crate-type", "rlib", "--crate-name", "gnuboy_core", CORE],
                     ["--crate-name", "gnuboy_host", "-L", cls.tmp.name,
                      "--extern", "gnuboy_core", os.path.join(HERE, "gnuboy_host", "main.rs")]):
            r = subprocess.run(base + args, env=env, capture_output=True, text=True)
            if r.returncode:
                raise AssertionError("host build of gnuboy failed:\n" + r.stderr)
        cls.exe = os.path.join(cls.tmp.name, "gnuboy_host")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_case(self, name):
        r = subprocess.run([self.exe, name], capture_output=True, text=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_alu(self):
        self.run_case("alu")

    def test_cb_on_registers(self):
        self.run_case("cb_register")

    def test_cb_on_memory(self):
        self.run_case("cb_memory")

    def test_pictures(self):
        self.run_case("pictures")

    def test_sprite_priority(self):
        self.run_case("sprite_priority")

    def test_two_buffers_show_what_one_does(self):
        self.run_case("two_buffers")

    def test_sent_frame_stays_the_same_while_the_next_is_drawn(self):
        self.run_case("sent_frame")

    def test_cartridge_banks(self):
        self.run_case("mappers")

    def test_hidden_window_carries_on_at_its_own_row(self):
        self.run_case("window_rows")

    def test_lcd_off_is_white_and_skips_a_frame(self):
        self.run_case("lcd_off")

    def test_halt_with_an_interrupt_waiting(self):
        self.run_case("halt_pending")

    def test_audio(self):
        self.run_case("audio")

    def test_sound_registers(self):
        self.run_case("sound_regs")

    def test_timer_timing(self):
        self.run_case("timing")

    def test_battery_sram(self):
        self.run_case("battery_sram")

    def test_rtc(self):
        self.run_case("rtc")

    def test_savestate(self):
        self.run_case("savestate")

    def test_raster_palette_lands_on_its_row(self):
        self.run_case("raster_palette")

    def test_palette_readback_follows_the_index(self):
        self.run_case("palette_readback")


if __name__ == "__main__":
    unittest.main()
