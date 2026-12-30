"""Shared SVG lettering for the cards and README illustrations."""
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
MARK = (HERE / "emblem.svg").read_text().split(">", 1)[1].split("</svg>")[0]


INTER = TTFont(HERE / "fonts/Inter.ttf")
MONO = TTFont(HERE / "fonts/SpaceMono.ttf")


def label(x, y, value, size, color, weight=500, tracking=0, font=INTER, suffix_color=None,
          suffix="for AI agents"):
    # Draw bundled glyphs directly so the host cannot substitute a system font.
    scale = size / font["head"].unitsPerEm
    glyphs = font.getGlyphSet(location={"wght": weight} if font is INTER else None)
    cmap = font.getBestCmap()
    parts = []
    for char in value:
        glyph = glyphs[cmap[ord(char)]]
        pen = SVGPathPen(glyphs)
        glyph.draw(pen)
        if char != " ":
            parts.append(f'<path transform="translate({x} {y}) scale({scale} {-scale})" '
                         f'fill="{color}" d="{pen.getCommands()}"/>')
        x += glyph.width * scale + (size * 0.05 if char == " " and font is INTER else tracking)
    if suffix_color:
        parts.append(label(x + 8, y, suffix, size, suffix_color, 500, tracking))
    return "".join(parts)


def mono(x, y, value, size=18, color="#bdbfbe"):
    return label(x, y, value, size, color, font=MONO)
