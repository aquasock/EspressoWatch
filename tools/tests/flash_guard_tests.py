#!/usr/bin/env python3
"""Guards the rule that the other core is held in RAM during flash operations.

A cache miss on either core during an SPI1 operation or a cache flush returns
garbage. With `smp` on, that corrupted code the cores then executed
(`.ai/core-reference.md` API-023). Nothing on the host can reproduce it, so
these tests hold the source to the shape that fixed it.
"""

import glob
import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC = os.path.join(ROOT, "kernel", "src")
FLASH = os.path.join(SRC, "drivers", "flash.rs")


def code(path):
    with open(path, encoding="utf-8") as f:
        return "\n".join(line.split("//")[0] for line in f)


class TestFlashGuard(unittest.TestCase):
    def setUp(self):
        self.src = code(FLASH)

    def fn_body(self, name):
        m = re.search(r"fn %s\b.*?\n}" % name, self.src, re.S)
        self.assertIsNotNone(m, f"{name} not found")
        return m.group(0)

    def test_every_flash_operation_is_guarded(self):
        ops = re.findall(r"[^\n]*(?:fs\.(?:read|write|erase)\(|FlashStorage::new\b)[^\n]*", self.src)
        self.assertEqual(len(ops), 4, ops)
        for op in ops:
            self.assertIn("with_flash_bus(", op)
        self.assertRegex(
            self.fn_body("erase_block"),
            r"with_flash_bus\(\|\| \{\s*if rom_spiflash_unlock\(\) != 0 "
            r"\|\| rom_spiflash_erase_block\(block\) != 0",
        )

    def test_the_guard_holds_the_other_core_and_slows_the_bus(self):
        self.assertRegex(
            self.fn_body("with_flash_bus"),
            r"with_other_core_held\(\|\| esp_hal::psram::with_flash_command_timing\(f\)\)",
        )

    def test_flash_is_reached_only_through_this_driver(self):
        for path in glob.glob(os.path.join(SRC, "**", "*.rs"), recursive=True):
            if path != FLASH:
                self.assertNotRegex(code(path), r"esp_storage::|esp_rom_spiflash", path)

    def test_core_1_counts_as_running_before_it_starts(self):
        src = code(os.path.join(SRC, "scheduler", "core_sync.rs"))
        self.assertLess(
            src.find("SMP_RUNNING.store(true"), src.find("start_app_core("),
            "core 1 runs from flash before anyone knows to hold it",
        )


class TestHold(unittest.TestCase):
    def setUp(self):
        self.src = code(os.path.join(SRC, "arch", "xtensa", "quiesce.rs"))

    def in_order(self, body, steps):
        at = -1
        for step in steps:
            nxt = body.find(step, at + 1)
            self.assertNotEqual(nxt, -1, f"missing or out of order: {step}")
            at = nxt

    def test_the_operation_runs_only_after_the_other_core_answers(self):
        m = re.search(r"pub fn with_other_core_held<R>\(f: impl FnOnce\(\) -> R\) -> R \{\s+if.*?\n    }", self.src, re.S)
        self.in_order(m.group(0), [
            "interrupts::disable()", ".compare_exchange(0", "poll()",
            "REQUEST[other].store(1", ".raise()", "while HELD[other]", "== 0",
            "let res = f();", "REQUEST[other].store(0", "while HELD[other]", "!= 0",
            "OWNER.store(0", "interrupts::restore(prev)",
        ])

    def test_the_hold_is_in_ram_and_makes_no_calls(self):
        m = re.search(r'link_section = "\.rwtext"\]\s*fn hold\(.*?\n    }', self.src, re.S)
        self.assertIsNotNone(m, "hold must be in RAM")
        body = m.group(0)
        self.in_order(body, ['"rsil', '"s32i', '"l32i', '"bnez', '"s32i', '"wsr.ps'])
        self.assertIn("options(nostack)", body)
        self.assertNotRegex(body, r"call|crate::|loop \{")

    def test_a_core_waiting_for_a_lock_answers(self):
        m = re.search(r"impl SpinLock \{.*?pub fn lock\(&self\) \{(.*?)\n    }",
                      code(os.path.join(SRC, "arch", "xtensa", "sync.rs")), re.S)
        self.assertEqual(m.group(1).count("quiesce::poll()"), 2)

    def test_cache_flushes_hold_the_other_core(self):
        src = code(os.path.join(SRC, "mm", "psram_exec.rs"))
        calls = re.findall(r"[^\n]*(?<!fn )sync_caches_inner\([^\n]*", src)
        self.assertEqual(len(calls), 2)
        for c in calls:
            self.assertIn("with_other_core_held(", c)


class TestLeavingStack(unittest.TestCase):
    """The other core must not free or run a task whose stack is still in use."""

    def setUp(self):
        self.src = code(os.path.join(SRC, "scheduler", "mod.rs"))

    def test_preempt_switch_records_the_task_it_leaves(self):
        m = re.search(r"pub fn preempt_switch\(.*?\n}", self.src, re.S)
        body = m.group(0)
        order = ["s.leaving[core] = None", "reap_zombies_except(cur)",
                 "s.leaving[core] = Some(cur)", "*save_frame = next_task"]
        at = [body.find(s) for s in order]
        self.assertNotIn(-1, at)
        self.assertEqual(at, sorted(at))

    def test_reaper_and_picker_skip_it(self):
        self.assertIn("self.leaving.contains(&Some(*tid))", self.src)
        self.assertIn("sched.leaving[1 - core] == Some(tid)",
                      code(os.path.join(SRC, "scheduler", "policy.rs")))


if __name__ == "__main__":
    unittest.main()
