# Don Verifactu

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.png">
  <img src="assets/hero-light.png" alt="Ask your agent, get the invoice: a request to an AI agent and three test invoices made by Don Verifactu">
</picture>

[![Release](https://img.shields.io/github/v/release/denya/don-verifactu?color=163d35)](https://github.com/denya/don-verifactu/releases) ![macOS, Linux, Windows](https://img.shields.io/badge/macOS%20·%20Linux%20·%20Windows-163d35) [![Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-163d35)](LICENSE)

Tell your AI agent whom to invoice and for what. You get a Spanish invoice: numbered, as a PDF with the QR code, recorded in VERI\*FACTU and sent to the AEAT from your own computer with your own certificate.

For an autónomo or a small company in Spain, and for anyone who builds an accounting agent. No subscription, no server of ours, open source.

## Start with one prompt

Paste this into Claude Code, Codex, Claude Desktop or the ChatGPT desktop app:

```text
Install https://github.com/denya/don-verifactu on this computer,
connect it to yourself as its AGENTS.md says, and make me a test invoice.
```

The agent installs the program (`verifactu`), connects it and asks who issues the invoices. Then you talk to it:

- "Invoice Cliente de Prueba for 2.5 hours of consulting at €80 plus 21% VAT. Show me the total first."
- "F2026-0007 was €100 too high. Make a rectificativa."
- "I made F2026-0008 by mistake and never delivered it. Cancel it."
- "List this year's invoices. Is anything still waiting to be sent?"

## What you get

Four test invoices with fictional data. Click one to open its PDF.

<table>
  <tr>
    <td width="25%"><a href="assets/showcase/F2026-0001.pdf"><img src="assets/showcase/F2026-0001.png" alt="Invoice with a logo, IBAN and IRPF"></a></td>
    <td width="25%"><a href="assets/showcase/S2026-0001.pdf"><img src="assets/showcase/S2026-0001.png" alt="Simplified invoice"></a></td>
    <td width="25%"><a href="assets/showcase/R2026-0001.pdf"><img src="assets/showcase/R2026-0001.png" alt="Corrective invoice"></a></td>
    <td width="25%"><a href="assets/showcase/F2026-0002.pdf"><img src="assets/showcase/F2026-0002.png" alt="Invoice in a design of its own"></a></td>
  </tr>
  <tr>
    <td align="center">Your logo, colour, IBAN and IRPF</td>
    <td align="center">Simplified, two VAT rates</td>
    <td align="center">Rectificativa</td>
    <td align="center">Drawn by the agent itself, checked by <code>check-pdf</code></td>
  </tr>
</table>

The [requests behind them](assets/showcase/samples) are short JSON files that the agent writes for you.

## Scan it yourself

<a href="https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30"><img src="assets/showcase/scan.png" alt="Demo invoice DEMO-0001 with a large QR code, and a phone with the answer of the AEAT's test service: Encontrada"></a>

Point your phone at the QR code, or [open the AEAT page it leads to](https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30). Don Verifactu made this [demo invoice](assets/showcase/DEMO-0001.pdf) and sent its record to the AEAT's test service, which accepted it on 30 December 2026 and answers «Encontrada» (found).

## What it does

- **Works with any agent or accounting program,** through MCP or a command line that speaks JSON. A program that numbers and prints its own invoices uses `seal`, which records them and returns the QR code.
- **You approve each real invoice.** The agent shows you the number, customer, lines and total. Through MCP the program asks you again in its own window.
- **Your PDF.** Add a logo, a colour and an IBAN. Or the agent draws its own design, and `check-pdf` compares it with the record.
- **Simplified invoices, IRPF, reverse charge, exemptions, customers abroad.**
- **macOS, Linux and Windows.** The macOS program is signed and notarized by Apple.

### Checked with proofs, not only tests

A [Lean 4](formal/README.md) model of the record chain, the sending queue and the numbering has machine-checked theorems. Two of them: no number is given twice or skipped, and nothing goes to the real service without your declaration, an accepted test and your yes. Tests run the program and the model side by side and compare them after every step. [Kani](core/src/proofs.rs) proves four properties of the code itself: sums, 21% VAT, dates and tax id parsing.

This does not show that the program complies with the law.

## Try it without consequences

A test invoice needs no certificate and is marked as a test. Made without one, or with "do not send", it never leaves your computer. The next level is the AEAT's test service, with your certificate. The third is real.

## Go real in four steps

Say "I want to issue real invoices". The agent leads, and the program opens a window for each step that is yours.

1. **Certificate.** Pick the `.p12` or `.pfx` file and type its password. [How to get the file](docs/certificate.md).
2. **Declaration.** The program fills in your *declaración responsable* and you sign it in a window. [What it says](docs/reference.md#who-signs-the-declaración-responsable).
3. **On.** The program tries itself out on the AEAT's test service, you confirm, and the next invoice can be real.

Until 6 October 2028 you can stop whenever you like: the AEAT calls it a [trial period](docs/reference.md#the-commitment). From then on, VERI\*FACTU stays on until 31 December of each year in which you use it.

**To update,** say "Update Don Verifactu". The agent installs the new version, and you confirm once, in one window.

## Where your invoices are kept

One folder holds the records, the AEAT's replies and the PDFs. Test and real invoices are in separate subfolders.

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/verifactu` |
| Linux | `~/.local/share/verifactu` |
| Windows | `%USERPROFILE%\.verifactu` |

The numbering and the record chain live there, so:

- **Back it up.** Never go on from an old copy: numbers would repeat. Before each real invoice the program asks the AEAT whether the number is free.
- **One folder, on one computer, for each taxpayer.** A synced folder makes two chains.
- **Do not edit it.**

Numbers run one after another within each series. The defaults are `F2026-0001`, `S2026-…` for simplified invoices, `R2026-…` for corrective ones and `RS2026-…` for corrections of simplified ones. The year is that of the invoice, so 2027 starts at `F2027-0001`. This form is the program's choice, not the law's.

## If you already issue invoices elsewhere

The program cannot see those invoices, and a number must never be used twice. Choose one way:

- **A series of its own.** Simplest while you use both. If your other program never numbers `F2026-…`, the defaults are already separate. Otherwise name one: "Number invoices here as DV2026-, and corrective ones as DVR2026-." Corrective invoices need a series of their own.
- **Go on with your series.** Say once: "Continue my series A2026-. The last number I used is A2026-0041." The program counts on from `A2026-0042`. The other program must stop using that series.

The program does not remember which series you prefer. Have your agent note it, and check the number in the preview before you say yes.

## Know before you use it

- What the agent reads (customers, tax ids, amounts) goes to its provider.
- Never type the certificate password into the chat.
- It runs on your computer. ChatGPT in a browser cannot run it, and a cloud machine is for [test invoices only](docs/cloud.md).
- Not for you if you keep your VAT books through the SII, or are taxed by the Basque Country, Navarre, the Canary Islands, Ceuta or Melilla.
- If the AEAT cannot be reached, the record waits, and nothing sends it later by itself. Ask the agent to send what is pending.

## En español

Pide una factura a tu agente de IA y la tienes: numerada, en PDF con el código QR, registrada en VERI\*FACTU y enviada a la AEAT desde tu ordenador con tu propio certificado. Para autónomos y pequeñas empresas, salvo quien está en el SII o tributa en el País Vasco, Navarra, Canarias, Ceuta o Melilla. Sin suscripción y sin servidores nuestros. Código abierto.

Pega esto en Claude Code, Codex, Claude Desktop o la app de escritorio de ChatGPT:

```text
Instala https://github.com/denya/don-verifactu en este ordenador,
conéctalo contigo como dice su AGENTS.md y hazme una factura de prueba.
```

Luego pide lo que necesites: una factura, una rectificativa, anular una hecha por error, la lista del año. Cada factura real la apruebas tú.

Para probar no hace falta certificado. Cuando quieras facturas reales, díselo: te guía por el certificado y la declaración responsable, y el programa hace antes un envío de prueba. Para actualizar, di «Actualiza Don Verifactu»: confirmas una vez, en una ventana. Hasta el 6 de octubre de 2028 puedes dejarlo en cualquier momento.

Las facturas se guardan en una carpeta de tu ordenador: haz copia y no sigas nunca desde una copia antigua. Si ya facturas con otro programa, usa aquí otra serie o di el último número de la tuya. Los requisitos: [CONFORMITY.md](CONFORMITY.md).

## Details

- [Reference](docs/reference.md): commands by hand, statuses, failures, leaving VERI\*FACTU, how the program is checked.
- [For agents](AGENTS.md) and [the skill](skills/verifactu/SKILL.md): what your agent follows.
- [Security](SECURITY.md): what is protected and what is not.
- [CONFORMITY.md](CONFORMITY.md): each legal requirement and where it is met (in Spanish).
- [The law, row by row](formal/TRACEABILITY.md), with the gaps.
- [Releases](https://github.com/denya/don-verifactu/releases).

Apache-2.0.
