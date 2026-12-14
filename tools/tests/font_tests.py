#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
font_tests.py -- Guardas sobre la tabla de glifos y su unica resolucion.

No porta un algoritmo: comprueba invariantes sobre las FUENTES. El fallo que
motivo este arnes no era de logica sino de duplicacion. El kernel tiene dos
tablas de glifos -- `font_lumen` (ASCII 32..126) y `font_box` (41 glifos de
caja en U+2500..U+2593) -- porque obedecen reglas de layout opuestas. La
resolucion de codepunto a glifo vivia en `st7789`, y cuando la consola paso a
dibujar en el framebuffer escribio su PROPIA resolucion, que consultaba solo
Lumen. Resultado: cada caracter de caja del banner se dibujaba como `?`.

Ningun test de comportamiento podia verlo: la consola dibujaba, el contador de
pixeles subia, y `?` es un glifo perfectamente valido. Por eso lo que se vigila
aqui es que exista UNA sola resolucion y que cubra las dos tablas.

Ejecutar:
    python tools/tests/font_tests.py
"""

import os
import re
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
KERNEL = os.path.normpath(os.path.join(HERE, "..", "..", "kernel", "src"))
DRIVERS = os.path.join(KERNEL, "drivers")


def read(name):
    with open(os.path.join(DRIVERS, name), encoding="utf-8") as f:
        return f.read()


def lumen_range():
    """(first, last) de la tabla Lumen, leidos de las constantes."""
    src = read("font_lumen.rs")
    first = int(re.search(r"FONT_FIRST:\s*u8\s*=\s*(\d+)", src).group(1))
    last = int(re.search(r"FONT_LAST:\s*u8\s*=\s*(\d+)", src).group(1))
    return first, last


def box_codepoints():
    """Todos los codepuntos de la tabla de caja, en orden de aparicion."""
    src = read("font_box.rs")
    # Cada entrada es `(0x2500, [..]),` con el codepunto en hexadecimal.
    return [int(m, 16) for m in re.findall(r"\(0x([0-9A-Fa-f]{4}),\s*\[", src)]


def symbol_codepoints():
    """Todos los codepuntos de la tabla de simbolos (flechas), en orden."""
    src = read("font_symbol.rs")
    return [int(m, 16) for m in re.findall(r"\(0x([0-9A-Fa-f]{4}),\s*\[", src)]


class TestGlyphTables(unittest.TestCase):
    def test_box_table_is_not_empty(self):
        cps = box_codepoints()
        self.assertGreater(len(cps), 0, "font_box.rs no declara ningun glifo")
        # El comentario del archivo dice 41 entradas; si cambia, el doc miente.
        self.assertEqual(
            len(cps), 41, f"font_box.rs declara {len(cps)} glifos, el doc dice 41"
        )

    def test_box_codepoints_are_unique(self):
        cps = box_codepoints()
        dupes = sorted({c for c in cps if cps.count(c) > 1})
        self.assertEqual(dupes, [], f"codepuntos duplicados en font_box: {dupes}")

    def test_box_codepoints_do_not_collide_with_lumen(self):
        """Un codepunto de caja dentro del rango Lumen seria inalcanzable.

        La resolucion consulta Lumen primero, porque es un rango contiguo y el
        caso comun es texto. Si la tabla de caja usara un codepunto ASCII, Lumen
        lo taparia en silencio y el glifo de caja nunca se dibujaria.
        """
        first, last = lumen_range()
        clashing = sorted(c for c in box_codepoints() if first <= c <= last)
        self.assertEqual(
            clashing, [], f"codepuntos de caja dentro del rango Lumen {first}..{last}: {clashing}"
        )

    def test_symbol_table_has_the_four_arrows(self):
        cps = symbol_codepoints()
        self.assertEqual(cps, [0x2190, 0x2191, 0x2192, 0x2193],
                         f"font_symbol.rs declara {cps}, se esperaban las cuatro flechas")

    def test_symbol_codepoints_are_unique(self):
        cps = symbol_codepoints()
        dupes = sorted({c for c in cps if cps.count(c) > 1})
        self.assertEqual(dupes, [], f"codepuntos duplicados en font_symbol: {dupes}")

    def test_symbol_arrow_shapes_are_mirrors(self):
        """Las flechas horizontales y verticales deben ser espejos exactos."""
        src = read("font_symbol.rs")
        rows = {}
        for m in re.finditer(r"\(0x(219[0-3]),\s*\[([^\]]+)\]\)", src):
            code = int(m.group(1), 16)
            rows[code] = [int(v, 16) for v in re.findall(r"0x([0-9A-Fa-f]{2})", m.group(2))]

        def mirror_h(g):
            out = []
            for r in g:
                v = 0
                for c in range(7):
                    if r & (1 << (6 - c)):
                        v |= 1 << c
                out.append(v)
            return out

        def mirror_v(g):
            return list(reversed(g))

        self.assertEqual(rows[0x2192], mirror_h(rows[0x2190]), "right no es espejo de left")
        self.assertEqual(rows[0x2193], mirror_v(rows[0x2191]), "down no es espejo de up")


class TestSingleLookup(unittest.TestCase):
    """La resolucion debe vivir en un solo sitio.

    Es la invariante que el fallo del banner rompio. Si alguien vuelve a escribir
    un `if cp in FONT` dentro de otro driver, este test lo dice.
    """

    def test_shared_lookup_exists_and_covers_both_tables(self):
        src = read("font.rs")
        self.assertIn("font_lumen", src, "font.rs no consulta la tabla Lumen")
        self.assertIn("font_box", src, "font.rs no consulta la tabla de caja")
        self.assertIn("font_symbol", src, "font.rs no consulta la tabla de simbolos")

    def test_fb_does_not_reimplement_the_lookup(self):
        """fb.rs dibuja con la resolucion compartida, no con la suya.

        Se comprueba que no nombre FONT/FONT_FIRST/FONT_LAST al resolver: esos
        son los simbolos con los que se escribio la copia defectuosa.
        """
        src = read("fb.rs")
        for symbol in ("FONT_FIRST", "FONT_LAST"):
            self.assertNotIn(
                symbol,
                src,
                f"fb.rs volvio a indexar {symbol} directamente en vez de usar drivers::font",
            )
        self.assertIn(
            "font::glyph",
            src,
            "fb.rs no usa drivers::font::glyph",
        )

    def test_st7789_delegates(self):
        src = read("st7789.rs")
        self.assertIn(
            "font::glyph",
            src,
            "st7789.rs dejo de delegar en drivers::font",
        )


class TestBannerGlyphsResolve(unittest.TestCase):
    """Cada codepunto que el banner dibuja tiene que existir en alguna tabla."""

    def test_welcome_banner_codepoints_are_covered(self):
        src = read("panelterm.rs")
        block = src[src.index("const WELCOME"):]
        block = block[: block.index('";')]
        cps = [int(m, 16) for m in re.findall(r"\\u\{([0-9A-Fa-f]+)\}", block)]
        self.assertGreater(len(cps), 0, "no se extrajo ningun codepunto del banner")

        first, last = lumen_range()
        box = set(box_codepoints())
        symbol = set(symbol_codepoints())
        unresolved = sorted(
            {c for c in cps if not (first <= c <= last or c in box or c in symbol)}
        )
        self.assertEqual(
            unresolved,
            [],
            "codepuntos del banner sin glifo (se dibujarian como '?'): "
            + ", ".join(f"U+{c:04X}" for c in unresolved),
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
