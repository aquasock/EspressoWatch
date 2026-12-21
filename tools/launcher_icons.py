#!/usr/bin/env python3
"""Generate the Launcher app's embedded icon table.

Each Tabler outline SVG is rasterised at 64x64 and its alpha converted to a
2-bit coverage level per pixel (0 = black, 1..3 = dimmer to full icon colour),
packed four pixels per byte. The 36 icons form four pages of nine apps each.
The packed 36 KB pixel table is compressed with a small LZSS scheme (2048-byte
window, 3..34-byte matches) so it fits the userland 16 KB data slot; the
output is a Rust module with the labels, the compressed byte stream, and the
metadata needed to unpack it. The app tints every icon green from the unpacked
coverage levels.

Usage:
    tools/launcher_icons.py
    tools/launcher_icons.py --icons-dir tools/tabler-icons
"""

import argparse
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(REPO, "tools"))
from tabler_raster import render_tabler

DEFAULT_ICONS = os.path.join(REPO, "tools", "tabler-icons")
OUT = os.path.join(REPO, "userland/apps/src/launcher_icons.rs")

ICON = 64
ICON_PIXEL_BYTES = (ICON * ICON * 2) // 8
APPS_PER_PAGE = 9
LZSS_WINDOW = 2048
LZSS_MIN_MATCH = 3
LZSS_MAX_MATCH = 34

APPS = [
    # Page 1
    ("FILES", "folder"),
    ("GBC", "device-gamepad-2"),
    ("CLOCK", "clock"),
    ("MUSIC", "music"),
    ("NOTES", "note"),
    ("CONSOLE", "terminal-2"),
    ("CONFIG", "settings"),
    ("CALC", "calculator"),
    ("DATE", "calendar"),
    # Page 2
    ("WEATHER", "sun"),
    ("CAMERA", "camera"),
    ("RADIO", "radio"),
    ("TIMER", "stopwatch"),
    ("PHOTOS", "photo"),
    ("MAIL", "mail"),
    ("MAPS", "map"),
    ("WEB", "world"),
    ("VIDEO", "video"),
    # Page 3
    ("VOICE", "microphone"),
    ("ALARM", "alarm"),
    ("LIGHT", "bulb"),
    ("BATTERY", "battery-charging"),
    ("WIFI", "wifi"),
    ("BLE", "bluetooth"),
    ("GPS", "map-pin"),
    ("HEALTH", "heartbeat"),
    ("STEPS", "walk"),
    # Page 4
    ("GAMES", "dice"),
    ("NEWS", "news"),
    ("README", "book"),
    ("SYSTEM", "cpu"),
    ("STORAGE", "database"),
    ("NETWORK", "network"),
    ("RADAR", "radar"),
    ("LOCK", "shield"),
    ("ABOUT", "info-circle"),
]


def icon_levels(path):
    """Rasterise one outline SVG and return 64x64 coverage levels 0..3."""
    im = render_tabler(path, ICON, ICON, "#ffffff")
    alpha = im.getchannel("A")
    levels = []
    for y in range(ICON):
        for x in range(ICON):
            a = alpha.getpixel((x, y))
            # Round the 0..255 coverage to the nearest of 0, 1/3, 2/3, 1.
            levels.append((a * 3 + 127) // 255)
    return levels


def pack_levels(levels):
    packed = bytearray(ICON_PIXEL_BYTES)
    for i, level in enumerate(levels):
        byte = i // 4
        shift = 6 - (i % 4) * 2
        packed[byte] |= (level & 3) << shift
    return bytes(packed)


def lzss_compress(data, window=LZSS_WINDOW, min_match=LZSS_MIN_MATCH,
                  max_match=LZSS_MAX_MATCH):
    """Compress bytes with a small LZSS stream: flag byte, literals/matches.

    Each flag byte precedes up to eight tokens, LSB first; a set bit means a
    two-byte match token packing `offset - 1` (11 bits) and `length - 3`
    (5 bits), and a clear bit means one literal byte.
    """
    n = len(data)
    out = bytearray()
    posmap = {}
    i = 0
    flag_pos = 0
    flag_idx = 0
    while i < n:
        if flag_idx == 0:
            flag_pos = len(out)
            out.append(0)
        best_len = 0
        best_off = 0
        if i + min_match <= n:
            for p in reversed(posmap.get(data[i:i + 3], [])):
                off = i - p
                if off > window:
                    break
                maxl = min(max_match, n - i)
                l = 0
                while l < maxl and data[p + l] == data[i + l]:
                    l += 1
                if l > best_len:
                    best_len = l
                    best_off = off
                    if l == maxl:
                        break
        if best_len >= min_match:
            out[flag_pos] |= 1 << flag_idx
            val = ((best_off - 1) << 5) | (best_len - min_match)
            out.append((val >> 8) & 0xFF)
            out.append(val & 0xFF)
            end = i + best_len
            for j in range(i, end):
                if j + 3 <= n:
                    posmap.setdefault(data[j:j + 3], []).append(j)
            i = end
        else:
            out.append(data[i])
            if i + 3 <= n:
                posmap.setdefault(data[i:i + 3], []).append(i)
            i += 1
        flag_idx = (flag_idx + 1) % 8
    return bytes(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--icons-dir", default=DEFAULT_ICONS)
    ap.add_argument("--out", default=OUT)
    args = ap.parse_args()

    if len(APPS) != 4 * APPS_PER_PAGE:
        raise SystemExit("expected 4 pages of 9 apps")
    if len({label for label, _ in APPS}) != len(APPS):
        raise SystemExit("app labels must be unique")
    if len({name for _, name in APPS}) != len(APPS):
        raise SystemExit("icon names must be unique")

    raw = bytearray()
    for label, name in APPS:
        levels = icon_levels(os.path.join(args.icons_dir, name + ".svg"))
        raw.extend(pack_levels(levels))
    packed = lzss_compress(bytes(raw))

    parts = []
    parts.append("// Generated by tools/launcher_icons.py from the Tabler outline icons\n")
    parts.append("// vendored under tools/tabler-icons (MIT; see THIRD_PARTY.md).\n")
    parts.append("// 64x64 icons as 2-bit coverage levels, four pixels per byte, compressed\n")
    parts.append("// with the LZSS stream decoded by launcher.rs.\n\n")
    parts.append("pub const ICON_COUNT: usize = %d;\n" % len(APPS))
    parts.append("pub const ICON_SIZE: usize = %d;\n" % ICON)
    parts.append("pub const ICON_PIXEL_BYTES: usize = %d;\n" % ICON_PIXEL_BYTES)
    parts.append("pub const ICONS_PER_PAGE: usize = %d;\n\n" % APPS_PER_PAGE)
    parts.append("pub static ICON_LABELS: [&'static str; ICON_COUNT] = [\n")
    for label, _ in APPS:
        parts.append("    \"%s\",\n" % label)
    parts.append("];\n\n")
    parts.append("pub static ICON_DATA_LZSS: [u8; %d] = [\n" % len(packed))
    for i in range(0, len(packed), 16):
        parts.append("    " + ", ".join("0x%02X" % v for v in packed[i:i + 16]) + ",\n")
    parts.append("];\n")
    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    with open(args.out, "w") as f:
        f.write("".join(parts))
    print(args.out, len(APPS), "icons", len(raw), "raw bytes ->", len(packed), "compressed bytes")


if __name__ == "__main__":
    main()
