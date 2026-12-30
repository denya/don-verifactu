# Don Verifactu

Ask your AI agent for an invoice and get a Spanish invoice: numbered, a PDF with the QR code, recorded in VERI\*FACTU and sent to the AEAT from your own computer with your own certificate. For an autónomo or a small company in Spain. No subscription and no server of ours. Open source.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.png">
  <img src="assets/hero-light.png" alt="A person asks for an invoice for two printed manuals and gets a test invoice with its QR code">
</picture>

[Open this test invoice as a PDF](assets/showcase/S2026-0001.pdf). It was made with fictional data and never sent.

**Where it stands.** On 29 and 30 December 2026 the AEAT's test service accepted invoices from this program, a corrective one included. No real invoice has been sent with it yet. The AEAT has not certified or approved it, and each person signs their own *declaración responsable*.

## Start with one prompt

Paste this into Claude Code, Codex, Claude Desktop or the ChatGPT desktop app:

```text
Install https://github.com/denya/don-verifactu on this computer, connect it to yourself as its AGENTS.md says, and make me a test invoice.
```

The agent installs the program (`verifactu`), connects it and asks who issues the invoices. Then you talk to it:

- 'Invoice Cliente de Prueba for 2.5 hours of consulting at €80 plus 21% VAT. Show me the total first.'
- 'F2026-0007 was €100 too high. Make a rectificativa.'
- 'I made F2026-0008 by mistake and never delivered it. Cancel it.'
- 'List this year's invoices. Is anything still waiting to be sent?'

## What it does

- **Works with any agent or accounting program,** through MCP or a command line that speaks JSON. A program that numbers and prints its own invoices uses `seal`, which records them and returns the QR code.
- **You approve each real invoice.** The agent shows you the number, customer and total. Through MCP the program asks you again in its own window.
- **Your PDF.** Add a logo, a colour and an IBAN. Or the agent draws its own design, and `check-pdf` compares it with the record.
- **Simplified invoices, IRPF, reverse charge, exemptions, customers abroad.**
- **macOS, Linux and Windows.**

### Checked with proofs, not only tests

A [Lean 4](formal/README.md) model of the record chain, the sending queue and the numbering has machine-checked theorems. Two of them: no number is given twice or skipped, and nothing goes to the real service without your declaration, an accepted test and your yes. Tests run the program and the model side by side and compare them after every step. [Kani](core/src/proofs.rs) proves four properties of the code itself: sums, 21% VAT, dates and tax id parsing.

This does not show that the program complies with the law.

## Try it without consequences

A test invoice needs no certificate and is marked as a test. Say 'do not send' and nothing leaves your computer. The next level is the AEAT's test service, with your certificate. The third is real.

## Go real in four steps

The agent leads. You act in the program's own windows.

1. **Certificate.** You pick the `.p12` or `.pfx` file and type its password. [How to get the file](docs/certificate.md).
2. **Declaración responsable.** You read it and sign it. It names you as the producer of this software: read [who signs](docs/reference.md#who-signs-the-declaración-responsable) first.
3. **Test sending.** The AEAT's test service must accept a made-up invoice.
4. **Real service.** You confirm.

**You commit** until 31 December of the year of your first real invoice, and of each later year in which you still use the program: every invoice is recorded and sent. A new version needs steps 2 to 4 again.

## Where your invoices are kept

One folder holds the records, the AEAT's replies and the PDFs. Test and real invoices are in separate subfolders.

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/verifactu` |
| Linux | `~/.local/share/verifactu` |
| Windows | `%USERPROFILE%\.verifactu` |

The numbering and the record chain live there, so:

- **Back it up.** Never go on from an old copy: numbers would repeat.
- **One folder, on one computer, for each taxpayer.** A synced folder makes two chains.
- **Do not edit it.**

Numbers run one after another within each series. The defaults are `F2026-0001`, `S2026-…` for simplified invoices, `R2026-…` for corrective ones and `RS2026-…` for corrections of simplified ones. The year is that of the invoice, so 2027 starts at `F2027-0001`. This form is the program's choice, not the law's.

## If you already issue invoices elsewhere

The program cannot see those invoices, and a number must never be used twice. Choose one way:

- **A series of its own.** Simplest while you use both. If your other program never numbers `F2026-…`, the defaults are already separate. Otherwise name one: 'Number invoices here as DV2026-, and corrective ones as DVR2026-.' Corrective invoices need a series of their own.
- **Go on with your series.** Say once: 'Continue my series A2026-. The last number I used is A2026-0041.' The program counts on from `A2026-0042`. The other program must stop using that series.

The program does not remember which series you prefer. Have your agent note it, and check the number in the preview before you say yes.

## Know before you use it

- What the agent reads (customers, tax ids, amounts) goes to its provider.
- Never type the certificate password into the chat.
- It runs on your computer. ChatGPT in a browser cannot run it, and a cloud machine is for [test invoices only](docs/cloud.md).
- Not for the Canary Islands, Ceuta or Melilla.
- If the AEAT cannot be reached, the record waits, and nothing sends it later by itself. Ask the agent to send what is pending.

## En español

Pide una factura a tu agente de IA y la tienes: numerada, en PDF con el código QR, registrada en VERI\*FACTU y enviada a la AEAT desde tu ordenador con tu propio certificado. Para autónomos y pequeñas empresas (sin Canarias, Ceuta ni Melilla). Sin suscripción y sin servidores nuestros. Código abierto.

Pega esto en Claude Code, Codex, Claude Desktop o la app de escritorio de ChatGPT:

```text
Instala https://github.com/denya/don-verifactu en este ordenador, conéctalo contigo como dice su AGENTS.md y hazme una factura de prueba.
```

Luego pide lo que necesites: una factura, una rectificativa, anular una hecha por error, la lista del año. Cada factura real la apruebas tú.

El 29 y el 30 de diciembre de 2026, el entorno de pruebas de la AEAT aceptó facturas de este programa, también una rectificativa. Al entorno real aún no se ha enviado ninguna. La AEAT no ha certificado ni aprobado el programa, y la declaración responsable la firma cada persona.

Las facturas se guardan en una carpeta de tu ordenador: haz copia y no sigas nunca desde una copia antigua. Si ya facturas con otro programa, usa aquí otra serie o di el último número de la tuya. Los requisitos: [CONFORMITY.md](CONFORMITY.md).

## Details

- [Reference](docs/reference.md): commands by hand, statuses, failures, leaving VERI\*FACTU, how the program is checked.
- [For agents](AGENTS.md) and [the skill](skills/verifactu/SKILL.md): what your agent follows.
- [Security](SECURITY.md): what is protected and what is not.
- [CONFORMITY.md](CONFORMITY.md): each legal requirement and where it is met (in Spanish).
- [The law, row by row](formal/TRACEABILITY.md), with the gaps.
- [Releases](https://github.com/denya/don-verifactu/releases).

Apache-2.0.
