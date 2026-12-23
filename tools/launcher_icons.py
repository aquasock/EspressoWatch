#!/usr/bin/env python3
"""Render the Launcher's icons into the share tree as PGM files.

Every `Icon=` named by a desktop entry in
userland/share/usr/share/applications is rendered from the Tabler outline SVG
of that name at 64x64, and its alpha (the icon's coverage) is written as a
binary 8-bit Netpbm graymap, P5, to
userland/share/usr/share/icons/hicolor/64x64/apps/<name>.pgm, the freedesktop
icon theme path. The kernel installs the share tree at boot; the Launcher reads
each PGM and tints its coverage green.

With --check nothing is rendered: it fails unless every named icon has a
64x64 8-bit P5 file there and no file is left that no entry names.

Usage:
    tools/launcher_icons.py
    tools/launcher_icons.py --check
    tools/launcher_icons.py --icons-dir tools/tabler-icons
"""

import argparse
import glob
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SHARE = os.path.join(REPO, "userland", "share")
APPS_DIR = os.path.join(SHARE, "usr", "share", "applications")
ICON_DIR = os.path.join(SHARE, "usr", "share", "icons", "hicolor", "64x64", "apps")
DEFAULT_ICONS = os.path.join(REPO, "tools", "tabler-icons")
ICON = 64


def desktop_icons(apps_dir=APPS_DIR):
    """The Icon= names of the desktop entries, sorted, without duplicates."""
    names = set()
    for path in glob.glob(os.path.join(apps_dir, "*.desktop")):
        group = None
        with open(path, encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line.startswith("["):
                    group = line
                elif group == "[Desktop Entry]" and line.startswith("Icon="):
                    names.add(line[len("Icon="):].strip())
    return sorted(names)


def pgm_bytes(alpha):
    """A P5 graymap of a 64x64 PIL 'L' image."""
    return b"P5\n%d %d\n255\n" % (ICON, ICON) + alpha.tobytes()


def check_pgm(path):
    """None if `path` is a 64x64 8-bit P5 graymap, else what is wrong."""
    if not os.path.exists(path):
        return "missing"
    data = open(path, "rb").read()
    header = b"P5\n%d %d\n255\n" % (ICON, ICON)
    if not data.startswith(header):
        return "not a 64x64 8-bit P5 graymap"
    if len(data) != len(header) + ICON * ICON:
        return "%d bytes, expected %d" % (len(data), len(header) + ICON * ICON)
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--icons-dir", default=DEFAULT_ICONS)
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    names = desktop_icons()
    if not names:
        raise SystemExit("no Icon= keys under " + APPS_DIR)

    if args.check:
        bad = []
        for name in names:
            why = check_pgm(os.path.join(ICON_DIR, name + ".pgm"))
            if why:
                bad.append("%s.pgm: %s" % (name, why))
        for path in glob.glob(os.path.join(ICON_DIR, "*.pgm")):
            if os.path.basename(path)[:-4] not in names:
                bad.append("%s: no desktop entry names it" % os.path.basename(path))
        if bad:
            raise SystemExit("\n".join(bad))
        print(len(names), "icons OK")
        return

    sys.path.insert(0, os.path.join(REPO, "tools"))
    from tabler_raster import render_tabler

    os.makedirs(ICON_DIR, exist_ok=True)
    for path in glob.glob(os.path.join(ICON_DIR, "*.pgm")):
        if os.path.basename(path)[:-4] not in names:
            os.remove(path)
    for name in names:
        im = render_tabler(os.path.join(args.icons_dir, name + ".svg"), ICON, ICON, "#ffffff")
        with open(os.path.join(ICON_DIR, name + ".pgm"), "wb") as f:
            f.write(pgm_bytes(im.getchannel("A")))
    print(ICON_DIR, len(names), "icons")


if __name__ == "__main__":
    main()
