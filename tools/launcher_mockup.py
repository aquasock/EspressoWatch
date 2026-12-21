#!/usr/bin/env python3
"""Render a static mockup of the Launcher app's icon-grid screen.

The mockup keeps the Files launcher's 410x502 glass, margin buttons, status
strip and app-mode labels so the icon grid can be reviewed in context. The
proposal is a 4x4 grid of 64x64 RGB565 icon tiles on the 320x400 framebuffer,
with a 1x Lumen label under each tile. The icons come from the supplied
32x32 FatCow set, scaled 2x with nearest-neighbour to fill each tile.

Usage:
    tools/launcher_mockup.py
    tools/launcher_mockup.py --out /tmp/launcher.png --zoom-out /tmp/launcher-2x.png
"""

import argparse
import math
import os
import re
from datetime import datetime
from zoneinfo import ZoneInfo

from PIL import Image, ImageDraw

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LUMEN = os.path.join(REPO, "kernel/src/drivers/font_lumen.rs")
SYMBOL = os.path.join(REPO, "kernel/src/drivers/font_symbol.rs")


def load_lumen(path):
    text = open(path).read()
    cw = int(re.search(r"FONT_CELL_W:\s*usize\s*=\s*(\d+)", text).group(1))
    ch = int(re.search(r"FONT_CELL_H:\s*usize\s*=\s*(\d+)", text).group(1))
    body = text[text.index("pub static FONT"):]
    glyphs = {}
    for line in body.splitlines():
        m_code = re.search(r"/\*\s*0x([0-9A-Fa-f]{2})", line)
        m_rows = re.search(r"\[([0-9A-Fa-fx,\s]+)\]\s*,?\s*$", line)
        if m_code and m_rows:
            code = int(m_code.group(1), 16)
            rows = [int(v, 16) for v in re.findall(r"0x([0-9A-Fa-f]{2})", m_rows.group(1))]
            glyphs[code] = rows
    return cw, ch, glyphs


def load_symbol(path):
    text = open(path).read()
    body = text[text.index("pub static SYMBOL"):]
    glyphs = {}
    for line in body.splitlines():
        m = re.search(r"\(0x([0-9A-Fa-f]{4}),\s*\[([0-9A-Fa-fx,\s]+)\]\)\s*,?", line)
        if m:
            code = int(m.group(1), 16)
            rows = [int(v, 16) for v in re.findall(r"0x([0-9A-Fa-f]{2})", m.group(2))]
            glyphs[code] = rows
    return glyphs


CW, CH, FONT = load_lumen(LUMEN)
SYMBOLS = load_symbol(SYMBOL)
FONT_FIRST = 32
FONT_LAST = 126


def rgb565(v):
    r = (v >> 11) & 0x1F
    g = (v >> 5) & 0x3F
    b = v & 0x1F
    return ((r * 255 + 15) // 31, (g * 255 + 31) // 63, (b * 255 + 15) // 31)


BLACK = rgb565(0x0000)
COL_EDGE = rgb565(0x58CB)
COL_FILL = rgb565(0x10A2)
COL_LABEL = rgb565(0x07E0)
COL_FILL_HOLD = COL_LABEL
WHITE = rgb565(0xFFFF)

# Geometry from margins_geom.rs
BTN_SEP = 2
COL_N = 5
BTN_N = 3
BTN_RADIUS = 10
BTN_BORDER = 2
FB_X0, FB_Y0, FB_W, FB_H = 45, 45, 320, 400
FB_X1 = FB_X0 + FB_W - 1
FB_Y1 = FB_Y0 + FB_H - 1
PANEL_W, PANEL_H = 410, 502
COL_Y0, COL_Y1 = FB_Y0, FB_Y1
LEFT_X0, LEFT_X1 = 0, FB_X0 - 1
RIGHT_X0, RIGHT_X1 = FB_X1 + 1, PANEL_W - 1
BTN_X0, BTN_X1 = FB_X0, FB_X1
BTN_Y0, BTN_Y1 = FB_Y1 + 1, PANEL_H - 1
EMU_HOLD_SLOT = 0
SCALE = 2

LEFT_LABELS = ["OPT", "APPS", "ABCD", "ABCD", "ABCD"]
RIGHT_ARROWS = [None, 0x2190, 0x2192, 0x2191, 0x2193]
# App-mode labels shared with the Files launcher.
RIGHT_LABELS = [None, "PgUp", "PgDn", None, None]
BTN_LABELS = ["Up", "Enter", "Quit"]


def col_slot_y(i):
    return COL_Y0 + (i * (COL_Y1 - COL_Y0 + 1)) // COL_N


def btn_slot_x(i):
    return BTN_X0 + (i * (BTN_X1 - BTN_X0 + 1)) // BTN_N


def col_face_y(s):
    g0 = COL_Y0 if s == 0 else col_slot_y(s) + BTN_SEP
    g1 = col_slot_y(s + 1) - 1
    return g0, g1


def btn_face_x(s):
    g0 = BTN_X0 if s == 0 else btn_slot_x(s) + BTN_SEP
    g1 = btn_slot_x(s + 1) - 1
    return g0, g1


class Corners:
    def __init__(self, tl=False, tr=False, bl=False, br=False):
        self.tl, self.tr, self.bl, self.br = tl, tr, bl, br


def button_has(x, y, x0, y0, x1, y1, r, c):
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    if r <= 0:
        return True
    if y < y0 + r:
        if c.tl and x < x0 + r:
            cx, cy = x0 + r, y0 + r
        elif c.tr and x > x1 - r:
            cx, cy = x1 - r, y0 + r
        else:
            return True
    elif y > y1 - r:
        if c.bl and x < x0 + r:
            cx, cy = x0 + r, y1 - r
        elif c.br and x > x1 - r:
            cx, cy = x1 - r, y1 - r
        else:
            return True
    else:
        return True
    dx, dy = x - cx, y - cy
    return dx * dx + dy * dy <= r * r


def button_pixel(x, y, x0, y0, x1, y1, c, fill):
    if not button_has(x, y, x0, y0, x1, y1, BTN_RADIUS, c):
        return BLACK
    r = BTN_RADIUS - BTN_BORDER
    if x1 - x0 + 1 <= 2 * BTN_BORDER or y1 - y0 + 1 <= 2 * BTN_BORDER:
        return fill
    if not button_has(x, y, x0 + BTN_BORDER, y0 + BTN_BORDER,
                      x1 - BTN_BORDER, y1 - BTN_BORDER, max(r, 0), c):
        return COL_EDGE
    return fill


def column_corners(s, desk_right):
    if desk_right:
        return Corners(tl=(s == 0), tr=True, bl=(s == COL_N - 1), br=True)
    return Corners(tl=True, tr=(s == 0), bl=True, br=(s == COL_N - 1))


def bar_corners(s):
    return Corners(tl=True, tr=True, bl=(s == 0), br=(s == BTN_N - 1))


def column_label_origin(label, x0, x1, g0, g1):
    n = len(label)
    w = CH * SCALE
    h = n * CW * SCALE
    fx0, fx1 = x0 + BTN_RADIUS, x1 - BTN_RADIUS
    fy0, fy1 = g0 + BTN_RADIUS, g1 - BTN_RADIUS
    return (
        fx0 + ((fx1 - fx0 + 1) - w) // 2 + w // 4,
        fy0 + ((fy1 - fy0 + 1) - h) // 2,
    )


def clockwise_label_pixel(label, x, y, x0, x1, g0, g1):
    ox, oy = column_label_origin(label, x0, x1, g0, g1)
    cw = CW * SCALE
    ch = CH * SCALE
    dx, dy = x - ox, y - oy
    if dx < 0 or dx >= ch or dy < 0 or dy >= len(label) * cw:
        return None
    idx = dy // cw
    ch_byte = ord(label[idx])
    if ch_byte < FONT_FIRST or ch_byte > FONT_LAST:
        return None
    gy = (CH - 1) - dx // SCALE
    gx = (dy % cw) // SCALE
    row = FONT[ch_byte][gy]
    if row & (0x40 >> gx):
        return COL_LABEL
    return None


def right_label_origin(label, x0, x1, g0, g1):
    n = len(label)
    w = CH * SCALE
    h = n * CW * SCALE
    fx0, fx1 = x0 + BTN_RADIUS, x1 - BTN_RADIUS
    fy0, fy1 = g0 + BTN_RADIUS, g1 - BTN_RADIUS
    return (
        fx0 + ((fx1 - fx0 + 1) - w) // 2,
        fy0 + ((fy1 - fy0 + 1) - h) // 2,
    )


def ccw_label_pixel(label, x, y, x0, x1, g0, g1):
    ox, oy = right_label_origin(label, x0, x1, g0, g1)
    cw = CW * SCALE
    ch = CH * SCALE
    dx, dy = x - ox, y - oy
    if dx < 0 or dx >= ch or dy < 0 or dy >= len(label) * cw:
        return None
    idx = len(label) - 1 - dy // cw
    ch_byte = ord(label[idx])
    if ch_byte < FONT_FIRST or ch_byte > FONT_LAST:
        return None
    gy = dx // SCALE
    gx = (CW - 1) - (dy % cw) // SCALE
    row = FONT[ch_byte][gy]
    if row & (0x40 >> gx):
        return COL_LABEL
    return None


def column_arrow_pixel(s, x, y, x0, x1, g0, g1):
    label = RIGHT_LABELS[s]
    if label is not None:
        return ccw_label_pixel(label, x, y, x0, x1, g0, g1)
    cp = RIGHT_ARROWS[s]
    if cp is None:
        return None
    glyph = SYMBOLS[cp]
    w = CW * SCALE
    h = CH * SCALE
    fx0, fx1 = x0 + BTN_RADIUS, x1 - BTN_RADIUS
    fy0, fy1 = g0 + BTN_RADIUS, g1 - BTN_RADIUS
    ox = fx0 + ((fx1 - fx0 + 1) - w) // 2
    oy = fy0 + ((fy1 - fy0 + 1) - h) // 2 - h // 4
    dx, dy = x - ox, y - oy
    if dx < 0 or dx >= w or dy < 0 or dy >= h:
        return None
    gx, gy = dx // SCALE, dy // SCALE
    if glyph[gy] & (0x40 >> gx):
        return COL_LABEL
    return None


def bottom_label_origin(s):
    g0, g1 = btn_face_x(s)
    label = BTN_LABELS[s]
    n = len(label)
    w = n * CW * SCALE
    h = CH * SCALE
    fx0, fx1 = g0 + BTN_RADIUS, g1 - BTN_RADIUS
    fy0, fy1 = BTN_Y0 + BTN_RADIUS, BTN_Y1 - BTN_RADIUS
    return (
        fx0 + ((fx1 - fx0 + 1) - w) // 2,
        fy0 + ((fy1 - fy0 + 1) - h) // 2 - h // 4,
    )


def bottom_label_pixel(s, x, y):
    label = BTN_LABELS[s]
    ox, oy = bottom_label_origin(s)
    cw = CW * SCALE
    ch = CH * SCALE
    n = len(label)
    if x < ox or x >= ox + n * cw or y < oy or y >= oy + ch:
        return None
    idx = (x - ox) // cw
    ch_byte = ord(label[idx])
    if ch_byte < FONT_FIRST or ch_byte > FONT_LAST:
        return None
    gx = ((x - ox) % cw) // SCALE
    gy = ((y - oy) % ch) // SCALE
    row = FONT[ch_byte][gy]
    if row & (0x40 >> gx):
        return COL_LABEL
    return None


def column_pixel(x, y, x0, x1, desk_right):
    if x < x0 or x > x1 or y < COL_Y0 or y > COL_Y1:
        return BLACK
    for s in range(COL_N):
        g0, g1 = col_face_y(s)
        if y < g0 or y > g1:
            continue
        fill = COL_FILL_HOLD if (not desk_right and s == EMU_HOLD_SLOT) else COL_FILL
        c = button_pixel(x, y, x0, g0, x1, g1, column_corners(s, desk_right), fill)
        if c == fill:
            if desk_right:
                ink = clockwise_label_pixel(LEFT_LABELS[s], x, y, x0, x1, g0, g1)
            else:
                ink = column_arrow_pixel(s, x, y, x0, x1, g0, g1)
            if ink is not None:
                return ink
        return c
    return BLACK


def bottom_pixel(x, y):
    if x < BTN_X0 or x > BTN_X1 or y < BTN_Y0 or y > BTN_Y1:
        return BLACK
    for s in range(BTN_N):
        g0, g1 = btn_face_x(s)
        if x < g0 or x > g1:
            continue
        c = button_pixel(x, y, g0, BTN_Y0, g1, BTN_Y1, bar_corners(s), COL_FILL)
        if c == COL_FILL:
            ink = bottom_label_pixel(s, x, y)
            if ink is not None:
                return ink
        return c
    return BLACK


def draw_glyph(img, draw, glyph, x, y, scale, color, clip=None):
    for gy in range(CH):
        row = glyph[gy]
        for gx in range(CW):
            if row & (0x40 >> gx):
                x0 = x + gx * scale
                y0 = y + gy * scale
                x1 = x0 + scale
                y1 = y0 + scale
                if clip:
                    cx0, cy0, cx1, cy1 = clip
                    if x1 <= cx0 or x0 >= cx1 or y1 <= cy0 or y0 >= cy1:
                        continue
                    x0, y0 = max(x0, cx0), max(y0, cy0)
                    x1, y1 = min(x1, cx1), min(y1, cy1)
                if x1 > x0 and y1 > y0:
                    draw.rectangle([x0, y0, x1 - 1, y1 - 1], fill=color)


def text_width(s, scale=SCALE):
    return len(s) * CW * scale


def draw_text(img, draw, text, x, y, scale=SCALE, color=WHITE, clip=None):
    for i, ch in enumerate(text):
        code = ord(ch)
        if code < FONT_FIRST or code > FONT_LAST:
            code = 32
        draw_glyph(img, draw, FONT[code], x + i * CW * scale, y, scale, color, clip)


# ---------------------------------------------------------------------------
# Launcher proposal: 4x4 grid of 64x64 purple-bordered tiles with native
# 32x32 (1x) icons centred inside them on the 320x400 framebuffer.
# ---------------------------------------------------------------------------
TILE = 64
ICON = 32
COLS = 4
ROWS = 4
GAP_X = 12
MARGIN_X = 14
MARGIN_TOP = 20
MARGIN_BOTTOM = 20
ICON_LABEL_GAP = 4
LABEL_H = CH
CELL_H = TILE + ICON_LABEL_GAP + LABEL_H          # 78 px
GAP_Y = (FB_H - 2 * MARGIN_TOP - ROWS * CELL_H) // (ROWS - 1)

APPS = [
    ("FILES", "folder.png"), ("GBC", "controller.png"), ("CLOCK", "clock.png"), ("MUSIC", "music.png"),
    ("NOTES", "note.png"), ("TERMINAL", "terminal.png"), ("SETTINGS", "setting_tools.png"), ("WEATHER", "weather_sun.png"),
    ("CALENDAR", "calendar.png"), ("CALC", "calculator.png"), ("RADIO", "radio_modern.png"), ("STOPWATCH", "stopwatch_start.png"),
    ("GALLERY", "photo_album.png"), ("MESSAGES", "envelope.png"), ("VAULT", "safe.png"), ("ABOUT", "information.png"),
]
SELECTED = 0
DEFAULT_ICONS = "/run/media/vash/GIT/fatcow/32x32"


def icon_tile_position(index):
    col = index % COLS
    row = index // COLS
    return MARGIN_X + col * (TILE + GAP_X), MARGIN_TOP + row * (CELL_H + GAP_Y)


def load_icon(icons_dir, filename):
    """Load a 32x32 FatCow icon at its native 1x size."""
    from PIL import Image as PILImage
    path = os.path.join(icons_dir, filename)
    icon = PILImage.open(path).convert("RGBA")
    return icon.resize((ICON, ICON), PILImage.NEAREST)


def render(icons_dir=DEFAULT_ICONS):
    img = Image.new("RGB", (PANEL_W, PANEL_H), BLACK)
    px = img.load()

    # Margins and status strip match the approved Files launcher mockup.
    for y in range(COL_Y0, COL_Y1 + 1):
        for x in range(LEFT_X0, LEFT_X1 + 1):
            px[x, y] = column_pixel(x, y, LEFT_X0, LEFT_X1, True)
        for x in range(RIGHT_X0, RIGHT_X1 + 1):
            px[x, y] = column_pixel(x, y, RIGHT_X0, RIGHT_X1, False)
    for y in range(BTN_Y0, BTN_Y1 + 1):
        for x in range(BTN_X0, BTN_X1 + 1):
            px[x, y] = bottom_pixel(x, y)

    draw = ImageDraw.Draw(img)

    # Status strip: date 1x, time 2x, battery 1x, white on black.
    now = datetime.now(ZoneInfo("America/Phoenix"))
    date_s = now.strftime("%d-%m")
    time_s = now.strftime("%H:%M")
    date_x, time_x, battery_x = 116, 165, 249
    time_y, small_y = 12, 22
    draw_text(img, draw, date_s, date_x, small_y, 1, WHITE)
    draw_text(img, draw, time_s, time_x, time_y, 2, WHITE)
    draw_text(img, draw, "100%", battery_x, small_y, 1, WHITE)

    # Framebuffer-local helpers.
    def fb_text(text, x, y, color=WHITE, scale=1):
        draw_text(img, draw, text, FB_X0 + x, FB_Y0 + y, scale, color,
                  clip=(FB_X0, FB_Y0, FB_X0 + FB_W, FB_Y0 + FB_H))

    # Icon grid: 4 columns x 4 rows, 64x64 tiles, 1x label beneath each.
    # The supplied FatCow icons are 32x32, so each one is drawn at its native
    # 1x size in a 32x32 tile.
    for i, (label, filename) in enumerate(APPS):
        x, y = icon_tile_position(i)
        gx, gy = FB_X0 + x, FB_Y0 + y
        draw.rounded_rectangle([gx, gy, gx + TILE - 1, gy + TILE - 1], radius=10,
                               fill=COL_FILL, outline=COL_EDGE, width=2)
        icon = load_icon(icons_dir, filename)
        ox = gx + (TILE - ICON) // 2
        oy = gy + (TILE - ICON) // 2
        img.paste(icon, (ox, oy), icon)
        if i == SELECTED:
            draw.rounded_rectangle([gx, gy, gx + TILE - 1, gy + TILE - 1],
                                   radius=10, outline=COL_LABEL, width=3)
            bar_w = max(TILE, text_width(label, 1) + 4)
            bar_x = gx - (bar_w - TILE) // 2
            bar_y = gy + TILE + ICON_LABEL_GAP - 1
            draw.rounded_rectangle([bar_x, bar_y, bar_x + bar_w - 1, bar_y + LABEL_H + 2],
                                   radius=3, fill=COL_LABEL)
            ink = BLACK
        else:
            ink = WHITE
        label_y = gy + TILE + ICON_LABEL_GAP
        label_x = gx + max(0, (TILE - text_width(label, 1)) // 2)
        fb_text(label, label_x - FB_X0, label_y - FB_Y0, ink, 1)

    return img


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default=os.path.join(REPO, "ci-artifacts", "launcher-mockup.png"))
    ap.add_argument("--zoom-out", default=os.path.join(REPO, "ci-artifacts", "launcher-mockup-2x.png"))
    ap.add_argument("--icons", default=DEFAULT_ICONS)
    args = ap.parse_args()
    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    os.makedirs(os.path.dirname(os.path.abspath(args.zoom_out)), exist_ok=True)
    img = render(args.icons)
    img.save(args.out)
    zoom = img.resize((PANEL_W * 2, PANEL_H * 2), Image.NEAREST)
    zoom.save(args.zoom_out)
    print(args.out, img.size)
    print(args.zoom_out, zoom.size)


if __name__ == "__main__":
    main()
