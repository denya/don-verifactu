"""Render offline with the card dependencies plus Poppler's pdftoppm."""
from argparse import ArgumentParser
from base64 import b64encode
from pathlib import Path
from subprocess import run

from lettering import HERE, MARK, label, mono

parser = ArgumentParser()
parser.add_argument("--output", type=Path, required=True)
parser.add_argument("--mcp", action="store_true", help="include unreleased desktop concepts")
args = parser.parse_args()
args.output.mkdir(parents=True, exist_ok=True)
white, grey, mint = "#f4f4f4", "#c1c4c3", "#90f1cb"


def box(x, y, w, h, color, radius=18):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" fill="{color}"/>'


def picture(name, w, h, body):
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
      width="{w}" height="{h}">{box(0, 0, w, h, "#181818", 0)}{body}</svg>'''
    run(["rsvg-convert", "-o", args.output / f"{name}.png"], input=svg.encode(), check=True)


def page(x, y, w, h, *options):
    source = HERE / "showcase/S2026-0001.pdf"
    png = run(["pdftoppm", "-singlefile", "-png", *options, source], capture_output=True, check=True).stdout
    return (f'<image x="{x}" y="{y}" width="{w}" height="{h}" '
            f'xlink:href="data:image/png;base64,{b64encode(png).decode()}"/>')


# Both views come from one PDF. Crop at six pixels per point, inside both printed labels.
picture("invoice-and-qr", 1120, 840,
        page(36, 36, 544, 768, "-scale-to", "1536")
        + mono(647, 118, "TEST INVOICE", 23, mint)
        + label(645, 184, "S2026-0001", 50, white, 700, -1.5)
        + label(646, 235, "30 Dec 2026   ·   41,58 €", 29, grey, 500, -0.5)
        + page(648, 284, 405, 405, "-r", "432", "-x", "66", "-y", "122", "-W", "1020", "-H", "1020")
        + mono(648, 751, "prewww2.aeat.es", 26, grey))

flow = ""
steps = [
    ("Ask for an invoice", "Two printed manuals at €19.99 each, plus 4% VAT."),
    ("The agent checks the JSON", 'verifactu issue --check   ·   "quantity": 2'),
    ("Review it on your screen", "Check the number and €41.58 total. Say yes in chat."),
    ("Get the PDF with its QR code", "After go-live, the CLI sends the record to the AEAT."),
]
for i, (heading, detail) in enumerate(steps):
    y = 72 + 146 * i
    if i < 3:
        flow += box(75, y, 2, 146, "#3e5a50", 0)
    flow += box(44, y-32, 64, 64, "#163d35", 32) + mono(59, y+9, f"0{i+1}", 27, mint)
    flow += label(144, y+10, heading, 36, white, 650, -1)
    flow += mono(144, y+57, detail, 25, mint) if i == 1 else label(144, y+57, detail, 27, grey, 450, -0.5)
picture("workflow", 960, 624, flow)


def conversation(file, title, action, reply, future=False):
    caption = "Illustration  ·  MCP planned" if future else "Illustration  ·  verifactu skill"
    body = (label(46, 63, title, 32, white, 650, -0.8)
            + mono(930-len(caption)*13, 61, caption, 21, grey)
            + box(0, 96, 960, 2, "#333333")
            + box(112, 132, 804, 120, "#303030")
            + label(140, 180, "Make a simplified test invoice for two printed", 30, white, 450, -0.6)
            + label(140, 222, "manuals at €19.99 each plus 4% VAT. Do not send it.", 30, white, 450, -0.6)
            + f'<g transform="translate(40 300) scale(.9)">{MARK}</g>'
            + mono(120, 326, action, 23, mint)
            + label(120, 382, "S2026-0001   ·   €39.98 + €1.60 VAT = €41.58", 30, white, 600, -0.6)
            + label(120, 427, "Create the test PDF without sending the record?", 29, grey, 450, -0.6)
            + box(570, 468, 346, 74, "#303030")
            + label(595, 516, "Yes, create the PDF.", 30, white, 450, -0.6)
            + f'<g transform="translate(40 589) scale(.9)">{MARK}</g>'
            + mono(120, 616, reply, 23, mint)
            + label(120, 673, "S2026-0001.pdf", 34, white, 650, -0.8)
            + label(120, 718, "Record queued. Nothing sent to the AEAT.", 29, grey, 450, -0.6))
    picture(file, 960, 768, body)


conversation("claude-code", "Claude Code", "verifactu issue --check", "verifactu issue --no-send")

# Claude Desktop and ChatGPT desktop: publish only when mcp is merged.
if args.mcp:
    for file, title in [("claude-desktop", "Claude Desktop"), ("chatgpt-desktop", "ChatGPT desktop")]:
        conversation(file, title, "Preview  ·  test", "PDF created  ·  test", future=True)
