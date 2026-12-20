#!/usr/bin/env python3
"""Scores the Game Boy emulator core against the public hardware test ROMs.

    tools/gameboy_accuracy.py                  score every suite
    tools/gameboy_accuracy.py --save a.json    and keep each test's result
    tools/gameboy_accuracy.py --against a.json and list what changed since then

Runs on the host; the watch is not involved. The ROMs are downloaded once to
`target/gameboy-accuracy` and checked against the hashes below. They are other
people's work under their own licences, so they are not part of this repository.

A low score is expected in places. The core draws a whole line at a time and
accesses memory once per instruction, so AGE, SameSuite's sound tests, Mealybug
and much of Gambatte measure things it does not model. Use the per-test changes
to see whether an edit helped or broke something.

Needs a host `rustc` and Pillow.
"""
from __future__ import annotations

import argparse
import collections
import concurrent.futures
import glob
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.request
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "tests"))
from espfs_flash_tests import host_rustc  # noqa: E402

CORE = os.path.join(HERE, "..", "vendor", "gnuboy", "src")
WORK = os.path.join(HERE, "..", "target", "gameboy-accuracy")
ROMS = ("https://github.com/c-sp/game-boy-test-roms/releases/download/v7.0/"
        "game-boy-test-roms-v7.0.zip",
        "b9a9d7a1075aa35a3d07c07c34974048672d8520dca9e07a50178f5860c3832c")
# Gambatte's tests show their result in this file's digit shapes.
DIGITS = ("https://raw.githubusercontent.com/pokemon-speedrunning/gambatte-core/d819bad196/"
          "test/testrunner.cpp",
          "b31af0aa974efed8a9f2ff496bf3b496b9c1b45d9b606ef28a13a3da5cc92086")

WIDTH = 160
PASS_REGISTERS = "0305080d1522"
# The core picks Game Boy or Game Boy Color from the cartridge header, as here.
REVISIONS = {"dmg": {"", "dmgABC", "dmgABCmgb", "GS", "G"}, "cgb": {"", "C", "cgb", "cgbABCDE"}}
RTC_PADS = {"basic-tests": ("60:10,66:0", 1200),
            "range-tests": ("60:8,66:0,90:10,96:0", 1000),
            "sub-second-writes": ("60:8,66:0,80:8,86:0,110:10,116:0", 2100)}


def fetch(source: tuple[str, str]) -> bytes:
    url, want = source
    path = os.path.join(WORK, os.path.basename(url))
    if not os.path.exists(path):
        print("downloading", url)
        with urllib.request.urlopen(url) as r, open(path, "wb") as f:
            f.write(r.read())
    data = open(path, "rb").read()
    if hashlib.sha256(data).hexdigest() != want:
        raise SystemExit(f"{path} is not the expected file; delete it to download it again")
    return data


def build() -> str:
    """Compiles the runner with a copy of the core whose fields it can read."""
    rustc = host_rustc()
    if not rustc:
        raise SystemExit("no host rustc")
    src = os.path.join(WORK, "core")
    shutil.rmtree(src, ignore_errors=True)
    shutil.copytree(CORE, src)
    for path in glob.glob(os.path.join(src, "*.rs")):
        text = open(path).read().replace("pub(crate)", "pub")
        open(path, "w").write(re.sub(r"(?m)^mod ", "pub mod ", text))
    env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
    base = [rustc, "--edition", "2021", "-O", "-A", "warnings", "--out-dir", WORK]
    for args in (["--crate-type", "rlib", "--crate-name", "gnuboy_core",
                  os.path.join(src, "lib.rs")],
                 ["--crate-name", "runner", "-L", WORK, "--extern", "gnuboy_core",
                  os.path.join(HERE, "gameboy_accuracy", "runner.rs")]):
        subprocess.run(base + args, env=env, check=True)
    return os.path.join(WORK, "runner")


def digit_shapes(source: str) -> list[list[bool]]:
    table = source[source.index("tiles[0x10 * 8 * 8] = {"):source.index("#undef O")]
    table = table[table.index("0x000000") + 8:]
    cells = [c == "O" for c in re.findall(r"[_O]", table)]
    return [cells[i:i + 64] for i in range(0, 1024, 64)]


def expected_picture(rom: str, mode: str) -> str | None:
    stem = re.sub(r"\.gbc?$", "", rom)
    found = [p for p in glob.glob(glob.escape(stem) + "*.png")
             if re.fullmatch(r"([-_](dmg|cgb|ncm)[\w-]*)?\.png", p[len(stem):])]
    wanted = r"[-_]dmg(?!_b\.)" if mode == "dmg" else r"cgb(_c|BCE|BC|\b|04c)"
    best = [p for p in found if re.search(wanted, p[len(stem):])]
    return (best or [p for p in found if p == stem + ".png"] or [None])[0]


def plan(roms: str) -> list[tuple]:
    """(name, rom, mode, frames, pads, how the result is read, expected)."""
    tests = []
    for rom in sorted(glob.glob(os.path.join(roms, "**", "*.gb*"), recursive=True)):
        if not re.search(r"\.gbc?$", rom):
            continue
        name = os.path.relpath(rom, roms)
        suite, base = name.split(os.sep)[0], os.path.basename(rom)
        with open(rom, "rb") as f:
            mode = "cgb" if f.read(0x144)[0x143] in (0x80, 0xC0) else "dmg"
        revision = re.search(r"-([A-Za-z0-9-]+)\.gbc?$", base)
        revision = revision.group(1) if revision else ""
        picture = expected_picture(rom, mode)

        def add(frames, how, expected=None, pads="", part=""):
            if how != "picture" or expected:
                tests.append((name + part, rom, mode, frames, pads, how, expected))

        if suite.startswith("mooneye"):
            if "manual-only" in name:
                add(120, "picture", picture)
            elif revision in REVISIONS[mode] and not re.search("utils|madness", name):
                add(3000, "registers")
        elif suite == "same-suite":
            if revision not in ("A", "cgb0", "cgb0B", "cgbB", "cgb0BC"):
                add(1200, "registers")
        elif suite == "age-test-roms":
            if picture:
                add(60, "picture", picture)
            elif "m3-bg" not in name and mode in base:
                add(900, "registers")
        elif suite == "gbmicrotest":
            add(40, "memory")
        elif suite == "gambatte":
            system = r"dmg08(?:_cgb04c)?" if mode == "dmg" else r"cgb04c"
            digits = re.search(system + r"_out([0-9A-F]+)(?=[_.])", base)
            if picture:
                add(16, "shapes", picture)
            elif digits:
                add(16, "digits", digits.group(1))
        elif suite == "blargg":
            # The Game Boy sound and OAM tests run in Color mode here.
            if not re.search("dmg_sound|oam_bug", name):
                add(3600 if re.search("cpu_instrs.gb|sound.gb", base) else 1500, "text")
        elif suite == "rtc3test":
            for part, (pads, frames) in RTC_PADS.items():
                add(frames, "picture", f"{rom[:-3]}-{part}-{mode}.png", pads, ":" + part)
        elif base == "tellinglys.gb":
            pads = ",".join(f"{60 + i * 20}:{1 << b:x},{67 + i * 20}:0"
                            for i, b in enumerate((0, 4, 2, 7, 1, 5, 3, 6)))
            add(900, "picture", picture, pads)
        else:
            add(120, "picture", picture)
    return tests


def same_picture(got: list[int], path: str, exact: bool) -> bool:
    from PIL import Image
    rgb = Image.open(path).convert("RGB")
    raw = rgb.tobytes()
    want = [(raw[i] >> 3) << 10 | (raw[i + 1] >> 3) << 5 | raw[i + 2] >> 3
            for i in range(0, len(raw), 3)]
    if exact or len(got) != len(want):
        return got == want
    # The colours may differ, but each must stand for one of the other's.
    pairs = set(zip(got, want))
    return len(pairs) == len({a for a, _ in pairs}) == len({b for _, b in pairs})


def run(runner: str, shapes: list[list[bool]], test: tuple) -> tuple[str, str]:
    name, rom, mode, frames, pads, how, expected = test
    try:
        r = subprocess.run([runner, rom, str(frames), pads], capture_output=True, text=True,
                           timeout=120)
    except subprocess.TimeoutExpired:
        return name, "hang"
    lines = r.stdout.splitlines()
    if r.returncode or len(lines) != 2:
        return name, "crash"
    registers, memory, text = lines[0].split(" ")
    if how == "registers":
        ok = registers == PASS_REGISTERS
    elif how == "memory":
        ok = memory.endswith("01")
    elif how == "text":
        ok = "Passed" in text and "Failed" not in text
    else:
        got = [int(lines[1][i:i + 4], 16) for i in range(0, len(lines[1]), 4)]
        if how == "digits":
            ok = all([got[y * WIDTH + n * 8 + x] != got[0] for y in range(8) for x in range(8)]
                     == shapes[int(c, 16)] for n, c in enumerate(expected))
        else:
            ok = same_picture(got, expected, how == "picture" and mode == "cgb")
    return name, "pass" if ok else "fail"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--save", metavar="FILE")
    ap.add_argument("--against", metavar="FILE")
    args = ap.parse_args()
    before = json.load(open(args.against)) if args.against else {}

    os.makedirs(WORK, exist_ok=True)
    roms = os.path.join(WORK, "roms")
    if not os.path.isdir(roms):
        with zipfile.ZipFile(io.BytesIO(fetch(ROMS))) as z:
            z.extractall(roms)
    shapes = digit_shapes(fetch(DIGITS).decode())
    runner = build()
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        results = dict(pool.map(lambda t: run(runner, shapes, t), plan(roms)))

    count = collections.defaultdict(collections.Counter)
    for name, result in results.items():
        count[name.split(os.sep)[0]][result] += 1
    for suite, c in count.items():
        bad = "".join(f"  {c[k]} {k}" for k in ("crash", "hang") if c[k])
        print(f"{suite:32}{c['pass']:5} of {sum(c.values()):4}{bad}")
    total = sum(c["pass"] for c in count.values())
    print(f"{'total':32}{total:5} of {len(results):4}")

    if before:
        for label, old, new in (("now pass", False, True), ("no longer pass", True, False)):
            names = [n for n, r in results.items() if n in before
                     and (before[n] == "pass", r == "pass") == (old, new)]
            print(f"\n{len(names)} {label}")
            for name in names:
                print("  " + name)
    if args.save:
        with open(args.save, "w") as f:
            json.dump(results, f, indent=0, sort_keys=True)


if __name__ == "__main__":
    main()
