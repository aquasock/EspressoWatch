#!/usr/bin/env python3
"""Hard-reset the board N times and count boots that fault, over a FIXED window.

The intermittent boot fault (`.ai/core-reference.md` API-018) struck at about
4 s, as BLE scanning starts and startup launches its first programs, just before
the shell prompt. BLE then scans continuously until about 14 s. Every boot is
observed for the same number of seconds, whatever it prints, so that two images
get the same exposure; reaching the shell is recorded but is not the criterion.

A boot FAILS if, inside the window, it prints an exception or a panic, resets
again by itself, or never reaches the shell. With --window of 16 s or more it
must also be seen to finish the BLE scan; a shorter window ends before that.

Each boot's raw console is kept under --out. Those logs name the Wi-Fi network,
so the default directory is one .gitignore already excludes.

Example (needs pyserial; the ESP-IDF Python environment has it):
  python3 tools/boot_soak.py --label head --boots 60 --window 35
"""

from __future__ import annotations

import argparse
import glob
import os
import re
import sys
import time

import serial

FAULT = re.compile(
    rb"Exception occurr?ed|IllegalInstruction|LoadProhibited|StoreProhibited|"
    rb"InstrFetchProhibited|LoadStoreError|PANIC|panicked|deadlock|Guru", re.I)
ROM = re.compile(rb"ESP-ROM:")
SHELL = re.compile(rb"EspressoOS Shell \(Userland\)")
SCAN_OPEN = re.compile(rb"connecting keyboard before Wi-Fi")
SCAN_DONE = re.compile(rb"\[ble\] no keyboard after|\[net\] connecting to SSID")
# Time kept after a fault so the register dump and backtrace finish printing.
FAULT_TAIL_S = 3.0
# The scan closes at about 14 s; a shorter window cannot be asked to show it.
SCAN_CHECK_S = 16.0


def find_port(deadline_s: float = 15.0) -> str:
    end = time.time() + deadline_s
    while time.time() < end:
        ports = sorted(glob.glob("/dev/ttyACM*"))
        if ports:
            return ports[0]
        time.sleep(0.1)
    raise SystemExit("no /dev/ttyACM* port")


def open_port(port: str | None) -> serial.Serial:
    s = serial.Serial()
    s.port = port or find_port()
    s.baudrate = 115200
    s.timeout = 0.05
    s.dtr = False
    s.rts = False
    s.open()
    return s


def one_boot(s: serial.Serial, window: float) -> tuple[bytes, float | None, bool]:
    """Reset through the handle that is then read; returns (log, fault_at, lost)."""
    s.reset_input_buffer()
    s.rts = True
    time.sleep(0.1)
    s.reset_input_buffer()
    s.rts = False
    start = time.time()
    end = start + window
    buf = b""
    fault_at = None
    while time.time() < end:
        try:
            data = s.read(4096)
        except serial.SerialException:
            return buf, fault_at, True
        if data:
            buf += data
            if fault_at is None and FAULT.search(buf):
                fault_at = time.time() - start
                end = min(end, time.time() + FAULT_TAIL_S)
    return buf, fault_at, False


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--label", required=True, help="name of the image under test")
    ap.add_argument("--boots", type=int, default=60)
    ap.add_argument("--window", type=float, default=35.0)
    ap.add_argument("--port", default=None)
    ap.add_argument("--out", default="ci-artifacts/boot-soak")
    a = ap.parse_args()

    out = os.path.join(a.out, a.label)
    os.makedirs(out, exist_ok=True)
    s = open_port(a.port)
    tally = {"ok": 0, "fault": 0, "reset": 0, "silent": 0, "lost": 0}
    shells = 0
    for n in range(1, a.boots + 1):
        log, fault_at, lost = one_boot(s, a.window)
        with open(os.path.join(out, f"boot-{n:03d}.log"), "wb") as f:
            f.write(log)
        shell = bool(SHELL.search(log))
        shells += shell
        if fault_at is not None:
            kind = "fault"
        elif lost:
            kind = "lost"
        elif len(ROM.findall(log)) > 1:
            kind = "reset"
        elif not shell or (a.window >= SCAN_CHECK_S and not SCAN_DONE.search(log)):
            kind = "silent"
        else:
            kind = "ok"
        tally[kind] += 1
        note = f" at {fault_at:.1f}s" if fault_at is not None else ""
        print(f"boot {n:3d}/{a.boots} {kind}{note} shell={shell} "
              f"scan={bool(SCAN_OPEN.search(log))} bytes={len(log)}", flush=True)
        if lost:
            s.close()
            time.sleep(1.0)
            s = open_port(a.port)
    s.close()
    bad = a.boots - tally["ok"]
    print(f"{a.label}: {bad} bad of {a.boots}, shell reached {shells}, "
          f"window {a.window}s, {tally}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
