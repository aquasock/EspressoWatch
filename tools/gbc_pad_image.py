#!/usr/bin/env python3
"""Generates userland/apps/src/gbc_pad_image.rs, the Game Boy control cluster
that gbc blits onto the lower glass, from userland/apps/src/gamepad_geom.rs.

Builds tools/tests/gbc_pad_host with the host rustc and runs its `emit` case.
`--check` exits 1 if the committed file differs from a fresh generation.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HOST = os.path.join(ROOT, "tools", "tests", "gbc_pad_host")
OUT = os.path.join(ROOT, "userland", "apps", "src", "gbc_pad_image.rs")


def host_rustc():
    for path in ("/usr/bin/rustc", shutil.which("rustc")):
        if path and os.path.exists(path):
            return path
    return None


def generate() -> str:
    rustc = host_rustc()
    if not rustc:
        raise SystemExit("gbc_pad_image: no host rustc")
    env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([rustc, "--edition", "2021", "-O", "-A", "warnings", "--out-dir", tmp, "main.rs"],
                       cwd=HOST, env=env, check=True)
        r = subprocess.run([os.path.join(tmp, "main"), "emit"], capture_output=True, text=True, check=True)
    return r.stdout


def main() -> int:
    text = generate()
    if "--check" in sys.argv[1:]:
        with open(OUT) as f:
            return 0 if f.read() == text else 1
    with open(OUT, "w") as f:
        f.write(text)
    print(f"wrote {os.path.relpath(OUT, ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
