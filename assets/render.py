"""Draws the pictures of the README and the cards for social networks from the sample PDFs in showcase/.

python3 assets/render.py [--output assets]: needs librsvg, Poppler and fontTools."""
from argparse import ArgumentParser
from base64 import b64encode
from pathlib import Path
from subprocess import run

from lettering import HERE, MARK, label, mono

parser = ArgumentParser()
parser.add_argument("--output", type=Path, default=HERE)
parser.add_argument("--showcase", type=Path, default=HERE / "showcase")
args = parser.parse_args()
(args.output / "showcase").mkdir(parents=True, exist_ok=True)
W, H = 595, 842  # A4 in points


def data(png):
    return f"data:image/png;base64,{b64encode(png).decode()}"


def sheet(number, dpi=150):
    pdf = args.showcase / f"{number}.pdf"
    return data(run(["pdftoppm", "-singlefile", "-png", "-r", str(dpi), pdf], capture_output=True, check=True).stdout)


def paper(number, x, y, width, turn=0, dpi=150):
    """A sheet with a soft shadow, turned around its middle."""
    height = width * H / W
    shadow = "".join(f'<rect x="{-i}" y="{6 - i / 2}" width="{width + 2 * i}" height="{height + 1.6 * i}" rx="{4 + i}" '
                     f'fill="#04130d" opacity=".016"/>' for i in range(2, 26, 3))
    return (f'<g transform="translate({x} {y}) rotate({turn} {width / 2} {height / 2})">{shadow}'
            f'<image width="{width}" height="{height}" xlink:href="{sheet(number, dpi)}"/>'
            f'<rect width="{width}" height="{height}" fill="none" stroke="#0b2a20" stroke-opacity=".16"/></g>')


def write(name, width, height, view, body, ground=None):
    back = f'<rect width="100%" height="100%" fill="{ground}"/>' if ground else ""
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" '
           f'height="{height}" viewBox="0 0 {view}" preserveAspectRatio="xMidYMid slice">{back}{body}</svg>')
    path = args.output / f"{name}.png"
    run(["rsvg-convert", "--unlimited", "-o", path], input=svg.encode(), check=True)
    print(path.name, path.stat().st_size // 1024, "KB")


def bubble(x, y, width, lines, size=22):
    height = 30 + size * 1.42 * len(lines)
    words = "".join(label(x + 24, y + 22 + size * 0.86 + i * size * 1.42, line, size, "#f4fffa", 550, -0.35)
                    for i, line in enumerate(lines))
    return f'<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="22" fill="#163d35"/>{words}'


# The words of the header picture in each language of the README: for whom, the headline, what it is, the request, and the size
# of the headline.
WORDS = {
    "en": ("for AI agents", ["Ask your agent,", "get the invoice"],
           ["Spanish invoices with VERI*FACTU,", "sent from your own computer"],
           ["Invoice El Faro: brand identity €1,200,", "two menus at €180, 3.5 hours of photos"], 66),
    "es": ("para agentes de IA", ["Pide la factura,", "tu agente la hace"],
           ["Facturas con VERI*FACTU,", "enviadas desde tu ordenador"],
           ["Factura a El Faro: identidad 1.200 €,", "dos cartas a 180 €, 3,5 horas de fotos"], 64),
    "ca": ("per a agents d’IA", ["Demana la factura,", "l’agent te la fa"],
           ["Factures amb VERI*FACTU,", "enviades des del teu ordinador"],
           ["Factura a El Faro: identitat 1.200 €,", "dues cartes a 180 €, 3,5 hores de fotos"], 62),
    "ru": ("для ИИ-агентов", ["Попросите агента,", "получите счёт"],
           ["Испанские счета с VERI*FACTU,", "отправка с вашего компьютера"],
           ["Счёт для El Faro: айдентика 1200 €,", "два меню по 180 €, 3,5 часа съёмки"], 61),
}


def fan(x, y, width):
    return (paper("S2026-0001", x - width * 0.30, y + 34, width, -7) + paper("F2026-0002", x + width * 0.32, y + 30, width, 7)
            + paper("F2026-0001", x, y, width))


def card(file, width, height, light=False, language="en"):
    whom, headline, what, ask, size = WORDS[language]
    square = width == height
    ground, ink, grey = ("#f3f7f5", "#14211c", "#51605a") if light else ("#0f1a16", "#f0f5f2", "#a3b3ac")
    name = f'<g transform="scale(.72)">{MARK}</g>' + label(60, 33, "Don Verifactu", 29, ink, 700, -0.8, suffix_color=grey, suffix=whom)
    words = name + "".join(label(-2, 154 + i * 74, line, size, ink, 760, -2.2) for i, line in enumerate(headline))
    words += "".join(label(1, 292 + i * 36, line, 27, grey, 500, -0.7) for i, line in enumerate(what))
    if square:
        body = f'<g transform="translate(90 84) scale(1.16)">{words}</g>' + fan(330, 620, 420) + bubble(250, 530, 580, ask, 25)
    else:
        body = f'<g transform="translate(66 74)">{words}{mono(2, 452, "github.com/denya/don-verifactu", 19, grey)}</g>'
        body += fan(752, 160, 300) + bubble(650, 62, 500, ask)
    write(file, width, height, "1080 1080" if square else "1200 630", body, ground)


card("social-preview", 1280, 640)
card("og", 1200, 630)
card("square", 1080, 1080)
for language in WORDS:
    end = "" if language == "en" else f"-{language}"
    card(f"hero{end}-light", 1800, 945, light=True, language=language)
    card(f"hero{end}-dark", 1800, 945, language=language)

# One picture for each sample, to link to its PDF.
for number in ("F2026-0001", "S2026-0001", "R2026-0001", "F2026-0002"):
    write(f"showcase/{number}", 700, 990, "640 905", paper(number, 22, 14, 596, dpi=110))

# The invoice that the AEAT's test service holds, and what its site says to whoever scans the code.
answer = args.showcase / "aeat.png"
if answer.exists():
    said = (label(830, 128, "Scan it yourself", 52, "#14211c", 760, -1.7)
            + label(832, 176, "The AEAT's test service knows this invoice", 25, "#51605a", 500, -0.5))
    phone = ('<rect x="830" y="238" width="560" height="900" rx="66" fill="#0b0f0d"/>'
             '<rect x="848" y="256" width="524" height="880" rx="50" fill="#ffffff"/>'
             '<rect x="1040" y="274" width="140" height="32" rx="16" fill="#0b0f0d"/>'
             + mono(1019, 350, "prewww2.aeat.es", 20, "#5a6a63")
             + f'<image x="862" y="378" width="496" height="463" xlink:href="{data(answer.read_bytes())}"/>')
    # The code of that page again, large enough for a phone to read from a screen.
    crop = ["pdftoppm", "-singlefile", "-png", "-r", "432", "-x", "240", "-y", "306", "-W", "666", "-H", "666"]
    code = data(run([*crop, args.showcase / "DEMO-0001.pdf"], capture_output=True, check=True).stdout)
    zoom = ('<g transform="translate(392 616) scale(.9)">'
            + "".join(f'<rect x="{-i}" y="{6 - i / 2}" width="{400 + 2 * i}" height="{400 + 1.6 * i}" rx="{28 + i}" fill="#04130d" '
                      f'opacity=".02"/>' for i in range(2, 26, 3))
            + '<rect width="400" height="400" rx="28" fill="#ffffff" stroke="#163d35" stroke-width="5"/>'
            + f'<image x="26" y="26" width="348" height="348" xlink:href="{code}"/></g>')
    phone += said + zoom
    write("showcase/scan", 1800, 1200, "1500 1000", paper("DEMO-0001", 80, 60, 640, dpi=220) + phone, "#e4eeea")
