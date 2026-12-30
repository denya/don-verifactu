"""Run python3 assets/render.py --output assets with librsvg, Poppler and fontTools installed."""
from argparse import ArgumentParser
from base64 import b64encode
from pathlib import Path
from subprocess import run

from lettering import HERE, MARK, label, mono

NAME = "Don Verifactu"
FOOT = "github.com/denya/don-verifactu"

parser = ArgumentParser()
parser.add_argument("--output", type=Path, required=True, help="directory for the five PNGs")
args = parser.parse_args()
args.output.mkdir(parents=True, exist_ok=True)
page = run(["pdftoppm", "-singlefile", "-png", "-r", "144", HERE / "showcase/S2026-0001.pdf"], capture_output=True, check=True).stdout
PAGE = f"data:image/png;base64,{b64encode(page).decode()}"

# What the person says, and the test invoice that the program wrote for it, whole width, cut at the bottom.
PANEL = f"""
<defs>
  <clipPath id="sheet"><path d="M22 128h416v352H22z"/></clipPath>
</defs>
<rect x="1" y="1" width="458" height="478" rx="22" fill="#202020" stroke="#383838" stroke-width="2"/>
<rect x="22" y="20" width="416" height="86" rx="16" fill="#163d35"/>
{label(42, 55, 'Invoice two printed manuals', 23, '#f4f4f4', 550, -0.4)}
{label(42, 86, 'at €19.99 each plus 4% VAT', 23, '#f4f4f4', 550, -0.4)}
<g clip-path="url(#sheet)"><image x="22" y="128" width="416" height="588.5" xlink:href="{PAGE}"/></g>
<rect x="1" y="1" width="458" height="478" rx="22" fill="none" stroke="#383838" stroke-width="2"/>
"""


def render(file, width, height, light=False):
    square = width == height
    bg, ink, grey = ("#fafafa", "#181818", "#545454") if light else ("#181818", "#ededed", "#a6a6a6")
    title = label(52, 29, NAME, 27, ink, 700, -0.8, suffix_color=grey)
    left = f"""
    <g transform="scale(.6)">{MARK}</g>
    {title}
    {label(0, 149, 'Ask your agent,', 68, ink, 750, -2)}
    {label(0, 224, 'get the invoice', 68, ink, 750, -2)}
    {label(2, 302, "VERI*FACTU from your own computer", 27, grey, 500, -0.8)}
    """
    if square:
        layout = f'<g transform="translate(250 58) scale(1.20)">{left}</g>'
        layout += f'<g transform="translate(250 505)">{PANEL}</g>'
        layout += mono(250, 1035, FOOT, 20, grey)
    else:
        layout = f'<g transform="translate(70 75)">{left}{mono(2, 467, FOOT, 19, grey)}</g>'
        layout += f'<g transform="translate(670 75)">{PANEL}</g>'
    view = "1080 1080" if square else "1200 630"
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}"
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
