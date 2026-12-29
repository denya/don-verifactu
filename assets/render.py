"""Run python3 assets/render.py --output assets with librsvg and fontTools installed."""
from argparse import ArgumentParser
from pathlib import Path
from subprocess import run

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont

NAME = "Don Verifactu"
FOOT = "github.com/denya/don-verifactu · test only"
HERE = Path(__file__).resolve().parent
MARK = (HERE / "emblem.svg").read_text().split(">", 1)[1].split("</svg>")[0]


INTER = TTFont(HERE / "fonts/Inter.ttf")
MONO = TTFont(HERE / "fonts/SpaceMono.ttf")


def label(x, y, value, size, color, weight=500, tracking=0, font=INTER, suffix_color=None):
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
        parts.append(label(x + 8, y, "for AI agents", size, suffix_color, 500, tracking))
    return "".join(parts)


def mono(x, y, value, size=18, color="#bdbfbe"):
    return label(x, y, value, size, color, font=MONO)


parser = ArgumentParser()
parser.add_argument("--issue", action="store_true", help="render the invoice PDF cards instead of seal")
parser.add_argument("--output", type=Path, required=True, help="directory for the five PNGs")
args = parser.parse_args()
args.output.mkdir(parents=True, exist_ok=True)
if args.issue:
    # Excerpt from issue-simplified.example.json, first invoice in the test series.
    command, headline = "verifactu issue", "PDF with QR out"
    fields = ['"lines": [{', '  "quantity": 2,', '  "unitPriceCents": 1999,', '  "rateBps": 400, …']
    number, amount, result = "S2026-0001", "41,58 €", "result.file  ·  S2026-0001.pdf"
else:
    command, headline = "verifactu seal", "Record + QR out"
    fields = ['"invoice": {', '  "number": "2026-0001",', '  "totalCents": 121000,', '  …']
    number, amount, result = "2026-0001", "1.210,00 €", "result.xml  +  result.qr"


# An icon with three corners only. No encoded data.
PANEL = f"""
<rect x="1" y="1" width="458" height="478" rx="22" fill="#202020" stroke="#383838" stroke-width="2"/>
{mono(32, 49, '$', 21, '#90f1cb')}
{mono(60, 49, command, 21, '#eeeeee')}
<path d="M1 74H459" stroke="#393939"/>
{mono(32, 114, '"environment": "test",')}
{mono(32, 144, fields[0])}
{mono(32, 174, fields[1], 18, '#90f1cb')}
{mono(32, 204, fields[2])}
{mono(32, 234, fields[3])}
<g transform="translate(34 266)">
  <rect x="24" y="-16" width="344" height="156" rx="12" fill="#435b52"/>
  <rect x="12" y="-8" width="368" height="156" rx="12" fill="#89ad9f"/>
  <rect width="392" height="152" rx="12" fill="#f3f4ef"/>
  {label(24, 40, 'Factura ' + number, 21, '#222523', 650, -0.6)}
  {mono(24, 68, '29/12/2026', 15, '#525954')}
  <path d="M24 86H239" stroke="#c7ccc7"/>
  {label(24, 128, amount, 34, '#181818', 700, -0.5)}
  <g transform="translate(281 35)" fill="none" stroke="#21312b" stroke-width="7">
    <path d="M4 4h27v27H4zM51 4h27v27H51zM4 51h27v27H4z"/>
    <path d="M51 48v15h13v15m0-30h17M48 78h7m23-18v21"/>
  </g>
</g>
{mono(34, 455, result, 17, '#90f1cb')}
"""


def render(file, width, height, light=False):
    square = width == height
    bg, ink, grey = ("#fafafa", "#181818", "#545454") if light else ("#181818", "#ededed", "#a6a6a6")
    title = label(52, 29, NAME, 27, ink, 700, -0.8, suffix_color=grey)
    left = f"""
    <g transform="scale(.6)">{MARK}</g>
    {title}
    {label(0, 149, 'Invoice JSON in', 68, ink, 750, -2)}
    {label(0, 224, headline, 68, ink, 750, -2)}
    {label(2, 302, "A local Rust CLI for Spain's VERI*FACTU", 27, grey, 500, -0.8)}
    """
    if square:
        layout = f'<g transform="translate(250 58) scale(1.20)">{left}</g>'
        layout += f'<g transform="translate(250 505)">{PANEL}</g>'
        layout += mono(250, 1035, FOOT, 20, grey)
    else:
        layout = f'<g transform="translate(70 75)">{left}{mono(2, 467, FOOT, 19, grey)}</g>'
        layout += f'<g transform="translate(670 75)">{PANEL}</g>'
    view = "1080 1080" if square else "1200 630"
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"
      viewBox="0 0 {view}" preserveAspectRatio="xMidYMid slice">
      <rect width="100%" height="100%" fill="{bg}"/>{layout}</svg>"""
    path = args.output / f"{file}.png"
    run(["rsvg-convert", "-o", path], input=svg.encode(), check=True)
    assert path.stat().st_size < 1_000_000


render("social-preview", 1280, 640)
render("og", 1200, 630)
render("square", 1080, 1080)
for theme in ("light", "dark"):
    render(f"hero-{theme}", 1800, 945, theme == "light")
