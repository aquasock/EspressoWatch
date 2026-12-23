#!/usr/bin/env python3
"""Host check that the Launcher's icon files match its desktop entries.

Runs `tools/launcher_icons.py --check`: every `Icon=` named by a desktop entry
in userland/share/usr/share/applications must have a 64x64 8-bit P5 graymap in
userland/share/usr/share/icons/hicolor/64x64/apps, and no icon file may be left
that no entry names. Nothing is rendered, so no SVG rasteriser is needed.
"""
from __future__ import annotations

import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(os.path.dirname(HERE), "launcher_icons.py")


class TestLauncherIcons(unittest.TestCase):
    def test_icons_current(self):
        r = subprocess.run([sys.executable, TOOL, "--check"], capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
