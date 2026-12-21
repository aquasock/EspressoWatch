#!/usr/bin/env python3
"""Rasterise Tabler SVG icons to RGBA images for the launcher tooling.

Tabler icons are 24x24 single-colour line SVGs using `currentColor` for their
stroke or fill. This helper substitutes a concrete colour and rasterises the
SVG at the requested pixel size through librsvg and cairo, loaded with ctypes
so the tools need no Python bindings for either library. The alpha channel of
the result is the icon's coverage and is what the launcher tooling samples to
build the embedded 64x64 bitmaps.
"""

import ctypes
import os
import tempfile

from PIL import Image


class _RsvgRectangle(ctypes.Structure):
    _fields_ = [
        ("x", ctypes.c_double),
        ("y", ctypes.c_double),
        ("width", ctypes.c_double),
        ("height", ctypes.c_double),
    ]


def _load():
    cairo = ctypes.CDLL("libcairo.so.2")
    rsvg = ctypes.CDLL("librsvg-2.so.2")

    cairo.cairo_image_surface_create.restype = ctypes.c_void_p
    cairo.cairo_image_surface_create.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int]
    cairo.cairo_create.restype = ctypes.c_void_p
    cairo.cairo_create.argtypes = [ctypes.c_void_p]
    cairo.cairo_surface_write_to_png.restype = ctypes.c_int
    cairo.cairo_surface_write_to_png.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
    cairo.cairo_destroy.argtypes = [ctypes.c_void_p]
    cairo.cairo_surface_destroy.argtypes = [ctypes.c_void_p]

    rsvg.rsvg_handle_new_from_data.restype = ctypes.c_void_p
    rsvg.rsvg_handle_new_from_data.argtypes = [ctypes.c_char_p, ctypes.c_size_t, ctypes.c_void_p]
    rsvg.rsvg_handle_render_document.restype = ctypes.c_int
    rsvg.rsvg_handle_render_document.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.POINTER(_RsvgRectangle),
        ctypes.c_void_p,
    ]
    return cairo, rsvg


def render_svg(svg_text, width, height, color="#ffffff"):
    """Render `svg_text` at `width` x `height` with `currentColor` set to `color`."""
    cairo, rsvg = _load()
    svg = svg_text.replace("currentColor", color).encode()
    handle = rsvg.rsvg_handle_new_from_data(svg, len(svg), None)
    if not handle:
        raise ValueError("librsvg could not parse the SVG")
    surface = cairo.cairo_image_surface_create(0, width, height)
    cr = cairo.cairo_create(surface)
    rect = _RsvgRectangle(0.0, 0.0, float(width), float(height))
    ok = rsvg.rsvg_handle_render_document(handle, cr, ctypes.byref(rect), None)
    if not ok:
        cairo.cairo_destroy(cr)
        cairo.cairo_surface_destroy(surface)
        raise RuntimeError("librsvg could not render the SVG")
    fd, path = tempfile.mkstemp(suffix=".png")
    os.close(fd)
    try:
        if cairo.cairo_surface_write_to_png(surface, path.encode()) != 0:
            raise RuntimeError("cairo could not encode the SVG render")
        with Image.open(path) as im:
            image = im.convert("RGBA")
    finally:
        os.unlink(path)
        cairo.cairo_destroy(cr)
        cairo.cairo_surface_destroy(surface)
    return image


def render_tabler(path, width, height, color="#ffffff"):
    """Render a Tabler SVG file at `width` x `height` in `color`."""
    with open(path) as f:
        return render_svg(f.read(), width, height, color)
