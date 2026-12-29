#!/usr/bin/env python3
"""Checks formal/TRACEABILITY.md: each quote is in the text of the norm, and each test, proof and symbol exists.

    python3 formal/scripts/traceability.py            what the CI runs; no network
    python3 formal/scripts/traceability.py --fetch    downloads the norms and the AEAT's documents: shows what changed in
                                                      formal/law, writes it, and checks the quotes of the AEAT too (pdftotext)

A row whose test or proof is missing has to say so in its status. That a test shows what the row says is for a person to judge.
"""
import pathlib
import re
import subprocess
import sys
import tempfile
import urllib.request
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parents[2]
TABLE, LAW = ROOT / "formal/TRACEABILITY.md", ROOT / "formal/law"
BOE = "https://www.boe.es/buscar/act.php?id="
API = "https://www.boe.es/datosabiertos/api/legislacion-consolidada/id/"
# The norm, the articles kept in formal/law (None: all), and the articles that need at least one row.
NORMS = {
    "BOE-A-2023-24840": (None, range(1, 18)),
    "BOE-A-2024-22138": (None, range(1, 22)),
    "BOE-A-2012-14696": ({"4", "6", "7", "15"}, (4, 6, 7, 15)),
}
STATUS = {"proved", "tested", "partly", "gap", "person", "excluded", "not applicable"}


def squeeze(text: str) -> str:
    return re.sub(r"\s+", " ", text.replace("\u00ad", "")).strip()


def get(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0", "Accept": "application/xml" if url.startswith(API) else "*/*"})
    with urllib.request.urlopen(request, timeout=60) as answer:
        return answer.read()


def fetch_norm(norm: str) -> str:
    """The text in force: of each block its last version."""
    keep = NORMS[norm][0]
    out = [f"{BOE}{norm}", "Text in force, as the BOE consolidates it. Written by formal/scripts/traceability.py --fetch."]
    for block in ET.fromstring(get(f"{API}{norm}/texto")).iter("bloque"):
        versions = block.findall("version")
        if not versions:
            continue
        paragraphs = [squeeze("".join(p.itertext())) for p in versions[-1].iter("p")]
        paragraphs = [p for p in paragraphs if p]
        article = re.match(r"Artículo (\d+)\.", paragraphs[0]) if paragraphs else None
        # The annexes of tables and the preambles are not quoted.
        if not (article or (keep is None and re.match(r"Disposición", paragraphs[0] if paragraphs else ""))):
            continue
        if keep is not None and article.group(1) not in keep:
            continue
        out.append(f"\n## {block.get('id')} {versions[-1].get('fecha_publicacion')}\n" + "\n".join(paragraphs))
    return "\n".join(out) + "\n"


def blocks(text: str) -> dict[str, str]:
    parts = re.split(r"^## (\S+) \d+$", text, flags=re.M)
    return {name: squeeze(body) for name, body in zip(parts[1::2], parts[2::2])}


def symbols() -> dict[str, set[str]]:
    kinds = r"(?:fn|struct|enum|const|static|type|trait|mod)"
    found = {}
    for path in [*ROOT.glob("core/src/*.rs"), *ROOT.glob("agent/src/*.rs")]:
        name = path.relative_to(ROOT).as_posix()
        found[name] = set(re.findall(rf"^\s*(?:pub(?:\([a-z]+\))? )?(?:const |static )?{kinds} (\w+)", path.read_text(), re.M))
        found[name] |= set(re.findall(r"^pub\(crate\) const (\w+)", path.read_text(), re.M))
    return found


def after(attribute: str, paths: list[pathlib.Path]) -> set[str]:
    """The functions under an attribute, whatever other attributes and comments stand between."""
    found = set()
    for path in paths:
        found |= set(re.findall(rf"^\s*#\[{attribute}\]\n(?:\s*(?:#\[|//).*\n)*\s*fn (\w+)", path.read_text(), re.M))
    return found


def rows() -> list[tuple[int, list[str]]]:
    found = []
    for number, line in enumerate(TABLE.read_text().splitlines(), 1):
        if line.startswith("| ["):
            found.append((number, [c.strip() for c in re.split(r"(?<!\\)\|", line)[1:-1]]))
    return found


def main() -> int:
    fetch = "--fetch" in sys.argv
    errors: list[str] = []
    for norm in NORMS if fetch else ():
        path, new = LAW / f"{norm}.txt", fetch_norm(norm)
        if path.exists() and path.read_text() != new:
            print(f"CHANGED: {norm}. Read the diff of formal/law/{norm}.txt", file=sys.stderr)
        path.write_text(new)
    law = {norm: blocks((LAW / f"{norm}.txt").read_text()) for norm in NORMS}
    tests = after("test", [*ROOT.glob("core/tests/*.rs"), *ROOT.glob("agent/src/**/*.rs"), *ROOT.glob("core/src/*.rs")])
    kani = after("kani::proof", [ROOT / "core/src/proofs.rs"])
    theorems = set(re.findall(r"^theorem Verifactu\.(\S+) :$", (ROOT / "formal/statements.txt").read_text(), re.M))
    code = symbols()
    table, named, documents = rows(), {norm: set() for norm in NORMS}, {}
    for number, cells in table:
        def wrong(what: str, at: int = number) -> None:
            errors.append(f"TRACEABILITY.md:{at}: {what}")

        if len(cells) != 7:
            wrong(f"{len(cells)} cells, not 7")
            continue
        source, quote, said, test, proof, where, status = cells
        link = re.match(r"\[([^\]]+)\]\((\S+?)\)", source)
        quoted = re.fullmatch(r"“(.+)”", quote)
        if not link or not quoted or not said:
            wrong("it needs a link, a “quote” and what is specified")
            continue
        text, url = squeeze(quoted.group(1).replace("\\", "")), link.group(2)
        if url.startswith(BOE):
            norm, _, block = url.removeprefix(BOE).partition("#")
            body = law.get(norm, {}).get(block)
            if body is None:
                wrong(f"no block {block} in {norm}")
            elif text not in body:
                wrong(f"{norm} {block} does not say “{text}”")
            else:
                article = re.match(r"Artículo (\d+)\.", body)
                # RD 1007/2023, Orden, RD 1619/2012: the label has to name the article that the link leads to.
                if article:
                    named[norm].add(int(article.group(1)))
                    if not re.search(rf"\b{article.group(1)}\b", link.group(1)):
                        wrong(f"the label says {link.group(1)}, the link leads to article {article.group(1)}")
        elif url == "../contracts/aeat/errores.properties":
            if text not in squeeze((ROOT / "contracts/aeat/errores.properties").read_text("latin-1")):
                wrong(f"the AEAT's list of errors does not say “{text}”")
        elif not url.startswith("https://www.agenciatributaria.es/"):
            wrong(f"what is {url}")
        elif fetch:
            if url not in documents:
                with tempfile.TemporaryDirectory() as folder:
                    pdf = pathlib.Path(folder) / "document.pdf"
                    pdf.write_bytes(get(url))
                    documents[url] = squeeze(subprocess.run(["pdftotext", pdf, "-"], capture_output=True, text=True, check=True).stdout)
            if text not in documents[url]:
                wrong(f"the AEAT's document does not say “{text}”")
        names = re.findall(r"`([^`]+)`", test)
        proofs = re.findall(r"`([^`]+)`", proof)
        places = re.findall(r"`([^`]+)`", where)
        for name in names:
            if name not in tests:
                wrong(f"no test {name}")
        for name in proofs:
            if name.startswith("kani "):
                if name.removeprefix("kani ") not in kani:
                    wrong(f"no Kani proof {name}")
            elif name not in theorems:
                wrong(f"no theorem {name} in formal/statements.txt")
        for place in places:
            file, _, symbol = place.partition("::")
            if file in code:
                if symbol not in code[file]:
                    wrong(f"no {symbol} in {file}")
            elif symbol or not (ROOT / file).exists():
                wrong(f"no {file}")
        for cell, listed, what in ((test, names, "test"), (proof, proofs, "proof"), (where, places, "code")):
            if not listed and cell != "none":
                wrong(f"the {what} column has no name and does not say «none»")
        kind = status.split(":")[0].strip("* ")
        if kind not in STATUS:
            wrong(f"status {kind}")
        if kind == "proved" and not (names and proofs and places):
            wrong("«proved» needs a proof, a test and the code")
        if kind == "tested" and (proofs or not (names and places)):
            wrong("«tested» needs a test and the code, and has no proof")
        if kind not in ("proved", "tested") and ":" not in status:
            wrong(f"«{kind}» has to say why")
    for norm, (_, articles) in NORMS.items():
        if missing := set(articles) - named[norm]:
            errors.append(f"no row for {norm}, articles {sorted(missing)}")
    if len(table) < 80:
        errors.append(f"only {len(table)} rows were read")
    print("\n".join(errors), file=sys.stderr)
    if errors:
        return 1
    count = {k: sum(r[6].split(":")[0].strip("* ") == k for _, r in table) for k in sorted(STATUS)}
    print(f"{len(table)} rows: " + ", ".join(f"{n} {k}" for k, n in count.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
