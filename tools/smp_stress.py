#!/usr/bin/env python3
"""Run one shell command N times over the serial console and stop at a fault.

Written for the dual-core flash fault (`.ai/core-reference.md` API-023): every
shell command appends to /root/.sh_history, so even a builtin such as
`export A=1` writes flash while the other core is running.

Each iteration sends --cmd with {i} replaced by the iteration number, then waits
for the next prompt. The number is what ties a prompt to its command, so --cmd
must contain {i}. --pre runs once first, for example to start a program in the
background.

The run FAILS on an exception, a panic, a reset, or a prompt that does not come
back within --timeout seconds. The raw console of the run is kept in --out,
which .gitignore already excludes, because it can name the Wi-Fi network.

Examples (needs pyserial; the ESP-IDF Python environment has it):
  python3 tools/smp_stress.py --label guard --count 10000
  python3 tools/smp_stress.py --label spawn --count 2000 \\
      --pre "gbc /tmp/rom.gbc 1000000 &" --cmd "cat /proc/tasks; echo k{i}"
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import time

import serial

from boot_soak import FAULT, ROM, SHELL, find_port, open_port

# `!!` lines come from diagnostic builds that replace the normal handlers.
BAD = re.compile(FAULT.pattern + rb"|!!EXC|!!PANIC|!!MLOCK", re.I)
ESC = re.compile(rb"\x1b\[[0-9;?]*[A-Za-z]")
# Diagnostic builds print these once per timer tick, in the middle of anything.
TICKS = re.compile(rb"[.:]")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--label", required=True, help="name of the image under test")
    ap.add_argument("--count", type=int, default=10000)
    ap.add_argument("--cmd", default="export A={i}")
    ap.add_argument("--pre", default=None)
    ap.add_argument("--settle", type=float, default=25.0,
                    help="seconds after reset before the first command")
    # espfs compacts its log every several thousand commands and holds the shell
    # for about 10 s while it does (FS-019).
    ap.add_argument("--timeout", type=float, default=30.0)
    ap.add_argument("--port", default=None)
    ap.add_argument("--out", default="ci-artifacts/smp-stress")
    a = ap.parse_args()
    if "{i}" not in a.cmd:
        ap.error("--cmd must contain {i}")

    os.makedirs(a.out, exist_ok=True)
    s = open_port(a.port)
    log = open(os.path.join(a.out, f"{a.label}.log"), "wb")

    def pump() -> bytes:
        data = s.read(4096)
        log.write(data)
        return data

    # The USB endpoint can re-enumerate after a reset, which drops the port.
    s.rts = True
    time.sleep(0.1)
    s.rts = False
    buf = b""
    end = time.time() + a.settle
    while time.time() < end:
        try:
            buf += pump()
        except (serial.SerialException, OSError):
            s.close()
            time.sleep(0.2)
            find_port()
            try:
                s = open_port(a.port)
            except serial.SerialException:
                continue
    if BAD.search(buf) or not SHELL.search(TICKS.sub(b"", buf)):
        print(f"{a.label}: boot failed before the stress, see {log.name}")
        return 2
    if a.pre:
        s.write(a.pre.encode() + b"\n")
        end = time.time() + 8
        while time.time() < end:
            pump()

    began = time.time()
    why = None
    done = 0
    slowest = 0.0
    for i in range(1, a.count + 1):
        s.write(a.cmd.replace("{i}", str(i)).encode() + b"\n")
        want = re.compile(rb"%d\b.*\$" % i, re.S)
        buf = b""
        sent = time.time()
        while True:
            try:
                data = pump()
            except (serial.SerialException, OSError):
                why = "port lost"
                break
            buf += data
            if BAD.search(buf):
                why = "fault"
            elif ROM.search(buf):
                why = "reset"
            elif data and want.search(TICKS.sub(b"", ESC.sub(b"", buf))):
                break
            elif time.time() - sent > a.timeout:
                why = "hang"
            if why:
                break
        if why:
            # Let the register dump and the backtrace finish.
            end = time.time() + 4
            while time.time() < end and why != "port lost":
                try:
                    buf += pump()
                except (serial.SerialException, OSError):
                    break
            break
        slowest = max(slowest, time.time() - sent)
        done = i
        if i % 500 == 0:
            print(f"{i}/{a.count} ok, {time.time() - began:.0f}s", flush=True)
    log.close()
    s.close()
    took = time.time() - began
    print(f"{a.label}: {done} of {a.count} ok in {took:.0f}s, slowest "
          f"{slowest * 1000:.0f} ms, result {why or 'clean'}", flush=True)
    if why:
        print(buf[-1500:].decode("latin-1"))
    return 1 if why else 0


if __name__ == "__main__":
    sys.exit(main())
