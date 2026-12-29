"""Run python3 assets/render.py with librsvg, Inter and Menlo installed."""
from pathlib import Path
from subprocess import run
from xml.sax.saxutils import escape

NAME = "Factotum"
FOOT = "github.com/denya/verifactu · test only"
HERE = Path(__file__).resolve().parent
MARK = (HERE / "emblem.svg").read_text().split(">", 1)[1].split("</svg>")[0]


def label(x, y, value, size, color, weight=500, tracking=0, font="Inter"):
    return (f'<text x="{x}" y="{y}" xml:space="preserve" font-family="{font}" font-size="{size}" '
            f'font-weight="{weight}" letter-spacing="{tracking}" fill="{color}">'
            f'{escape(value)}</text>')


def mono(x, y, value, size=18, color="#bdbfbe"):
    return label(x, y, value, size, color, 400, 0, "Menlo, monospace")


# An icon with three corners only. No encoded data.
PANEL = f"""
<rect x="1" y="1" width="458" height="478" rx="22" fill="#202020" stroke="#383838" stroke-width="2"/>
{mono(32, 49, '$', 21, '#90f1cb')}
{mono(60, 49, 'verifactu seal', 21, '#eeeeee')}
<path d="M1 74H459" stroke="#393939"/>
{mono(32, 114, '"environment": "test",')}
{mono(32, 144, '"invoice": {')}
{mono(32, 174, '  "number": "2026-0001",', 18, '#90f1cb')}
{mono(32, 204, '  "totalCents": 121000,')}
{mono(32, 234, '  …')}
<g transform="translate(34 266)">
  <rect x="24" y="-16" width="344" height="156" rx="12" fill="#435b52"/>
  <rect x="12" y="-8" width="368" height="156" rx="12" fill="#89ad9f"/>
  <rect width="392" height="152" rx="12" fill="#f3f4ef"/>
  {label(24, 40, 'Factura 2026-0001', 21, '#222523', 650, -0.6)}
  {mono(24, 68, '29/12/2026', 15, '#525954')}
  <path d="M24 86H239" stroke="#c7ccc7"/>
  {label(24, 128, '1.210,00 €', 34, '#181818', 700, -1.6)}
  <g transform="translate(281 35)" fill="none" stroke="#21312b" stroke-width="7">
    <path d="M4 4h27v27H4zM51 4h27v27H51zM4 51h27v27H4z"/>
    <path d="M51 48v15h13v15m0-30h17M48 78h7m23-18v21"/>
  </g>
</g>
{mono(34, 455, 'result.xml  +  result.qr', 17, '#90f1cb')}
"""


def render(file, width, height, light=False):
    square = width == height
    bg, ink, grey = ("#fafafa", "#181818", "#545454") if light else ("#181818", "#ededed", "#a6a6a6")
    title = (f'<text x="52" y="29" font-family="Inter" font-size="27" letter-spacing="-1" '
             f'font-weight="700" fill="{ink}">{escape(NAME)}'
             f'<tspan dx="7" fill="{grey}" font-weight="500">for VERI*FACTU</tspan></text>')
    left = f"""
    <g transform="scale(.6)">{MARK}</g>
    {title}
    {label(0, 149, 'Invoice JSON in', 68, ink, 750, -3.7)}
    {label(0, 224, 'Record + QR out', 68, ink, 750, -3.7)}
    {label(2, 302, 'A local Rust CLI for AI agents', 27, grey, 500, -0.8)}
    {label(2, 338, 'and accounting software', 27, grey, 500, -0.8)}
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
    path = HERE / f"{file}.png"
    run(["rsvg-convert", "-o", path], input=svg.encode(), check=True)
    assert path.stat().st_size < 1_000_000


render("social-preview", 1280, 640)
render("og", 1200, 630)
render("square", 1080, 1080)
for theme in ("light", "dark"):
    render(f"hero-{theme}", 1800, 945, theme == "light")
