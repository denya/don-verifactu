# Launch drafts

Nothing here is published. [Don Verifactu](../README.md) keeps the command name `verifactu`. The links below assume the repository has been renamed at release. For the artwork, edit `NAME` in [render.py](../assets/render.py) and run `python3 assets/render.py --output assets` with librsvg and Python fontTools installed. [Inter and Space Mono subsets](../assets/fonts/OFL.txt) are included. Use [social-preview](../assets/social-preview.png) for GitHub, [og](../assets/og.png) for link cards and [square](../assets/square.png) for feeds. The QR icon carries no data.

## GitHub description

Don Verifactu (VERI*FACTU) for AI agents and accounting software: a local Rust CLI. Invoice JSON in, chained record and QR code out. Accepted by the AEAT's test service.

The plain word `Verifactu` must stay in the description. The repository is found by it even if the name changes.

## Topics

`verifactu` `veri-factu` `aeat` `spain` `facturacion` `autonomos` `invoicing` `rust` `cli` `ai-agents` `llm` `local-first` `qr-code` `kani`

Add `agent-skills` when the agent skill is merged.

## Search and listings

- Lead with `verifactu cli`, `verifactu rust` and `verifactu ai agent`. On 29 December 2026 GitHub listed 439 repositories for `verifactu`: 7 with `cli` and 6 in Rust. These are repository counts. Search volume is unknown.
- The crate name `verifactu` on crates.io belongs to another project, [curriedsoftware/verifactu](https://github.com/curriedsoftware/verifactu), a Rust library for the same system. Publishing this program as a crate needs a different name.
- Use `Don Verifactu` in the heading and `VERI*FACTU` in the first sentence. Keep `verifactu` for the command.
- Do not call this *factura electrónica*. That is a different obligation (Facturae, Ley Crea y Crece). For Spanish searches like `AEAT` and `autónomo`, say who numbers the invoice and who prepares the record. Link to the [sample input](../contracts/seal.example.json) and the [requirements and gaps](../CONFORMITY.md).
- After a usable release, consider [Awesome Rust](https://github.com/rust-unofficial/awesome-rust) and [Awesome CLI Apps](https://github.com/agarrharr/awesome-cli-apps). Check their inclusion criteria first.

## Alternative README openings

**Agent first** — A local command for your AI agent and Spain’s VERI*FACTU. The agent passes invoice data as JSON to `verifactu seal` and gets back a chained XML record and the QR code. For testing only.

**Integration first** — Your billing software already numbers and prints invoices. The `verifactu` Rust CLI prepares the VERI*FACTU record and the QR code on the same machine. The real service stays locked.

## X · English draft

I did not want my AI agent to fill in a web form for every Spanish invoice. So I built a local Rust CLI for VERI*FACTU. Invoice JSON goes in. A chained XML record and the QR code come back.

Accepted by the AEAT's test service. No real invoice sent yet.

https://github.com/denya/don-verifactu

## LinkedIn · Borrador en español

He escrito una herramienta en Rust para VERI*FACTU que se ejecuta en tu equipo. Está pensada para agentes de IA y programas de facturación.

Tu programa le pasa los datos de la factura en JSON. La herramienta guarda el registro, lo encadena con el anterior y devuelve el XML y el QR para la factura.

Es solo para pruebas. Aún no he enviado ningún registro a la AEAT, ni siquiera a su entorno de pruebas, y la declaración responsable sigue en borrador.

El código es abierto:
https://github.com/denya/don-verifactu

## Telegram · Черновик на русском

Сделал утилиту для испанской системы VERI*FACTU, с которой работает ИИ-агент, а не человек. По правилам VERI*FACTU программа записывает каждую фактуру в цепочку и печатает на ней QR-код налоговой (AEAT).

Агент передаёт данные фактуры в JSON. Утилита сохраняет запись на компьютере, связывает её с предыдущей и возвращает XML и QR-код. Браузер и формы не нужны.

Пока только для тестов: в AEAT я ещё ничего не отправлял, даже на тестовый сервер. Суммы, НДС 21% и даты проверяет Kani, инструмент формальной проверки кода на Rust. Соответствие закону он не доказывает.

Код открыт:
https://github.com/denya/don-verifactu

## After `verifactu issue` is merged

Preview with `python3 assets/render.py --issue --output /tmp/don-verifactu-preview`. Use `--output assets` only when ready to replace the five cards. The example uses fields from `contracts/issue-simplified.example.json`. Check the merged command and update the README alt text and workflow before release.

- Image headline: `Invoice JSON in` / `PDF with QR out`. Terminal line: `$ verifactu issue`.
- GitHub description: Don Verifactu (VERI*FACTU) for AI agents: a local Rust CLI. Short JSON in, numbered invoice PDF with the QR code out. Accepted by the AEAT's test service.
- Posts: replace “a chained XML record and the QR code come back” with “a numbered invoice PDF with the QR code comes back”. Keep the test-only line until the AEAT’s test service has accepted a record.

### README replacements after the merge

```markdown
`verifactu` is a local Rust CLI for AI agents. It turns short invoice JSON into a numbered invoice PDF with the VERI\*FACTU QR code, records it in a chain and sends the record to the AEAT with the taxpayer's own certificate.

> **Works with the AEAT’s test service.** On 29 December 2026 it accepted the first invoice sent with this program and a real certificate. No real invoice has been sent yet. The release carries no *declaración responsable*, so the program refuses the real service until the person who issues the invoices has signed one and the test service has accepted a record from this version.

- **`issue` numbers, computes and prints the invoice.** A program that numbers and prints its own invoices uses `seal` instead.

## En español: una CLI local, todavía solo para pruebas

Si desarrollas un programa de facturación o un agente de IA, puedes probar `verifactu` en tu equipo. Con los datos de la factura en JSON, `issue` la numera, calcula los importes y la imprime en PDF con el código QR de VERI\*FACTU. Encadena el registro con el anterior y lo envía a la AEAT con el certificado del contribuyente. Si tu programa ya numera e imprime las facturas, usa `seal`.

Aún no se ha enviado ningún registro a la AEAT, ni siquiera a su entorno de pruebas. Esta versión no incluye una declaración responsable. Quien emita facturas reales con ella debe firmar su propia declaración y asumir la responsabilidad del programa. El entorno real sigue bloqueado hasta que se firme la declaración y el servicio de pruebas acepte un registro de esta versión. Consulta los [requisitos y lo que falta](CONFORMITY.md).
```

## After merge

Place the following sections below the introduction once `issue` and the skill land. The links inside the block are relative to the repository root. Start with the generated document. Keep the four steps and the conversation together, followed by the storage table.

```markdown
## What you get

[![Test invoice S2026-0001 for €41.58 and its enlarged QR code](assets/showcase/invoice-and-qr.png)](assets/showcase/S2026-0001.pdf)

[Open the PDF](assets/showcase/S2026-0001.pdf) generated by `verifactu issue --no-send`. The QR points to the AEAT test service with fictional data. This invoice was never sent. A QR code alone tells you nothing about acceptance.

## How it works

![Ask for an invoice, preview the JSON with issue --check, approve in chat and get a PDF. The CLI sends the billing record to the AEAT when enabled.](assets/showcase/workflow.png)

The assistant passes [invoice data](contracts/issue-simplified.example.json) to `verifactu issue --check`. The preview records nothing. Check the proposed number, customer if any, taxes and total on your screen. The skill tells the assistant to wait for your approval before issuing a real invoice. The CLI itself has no per-invoice confirmation dialog.

With `issue`, the PDF can exist even if delivery fails. Look for `status: accepted` to confirm acceptance. A `queued` record is still pending. Keep the same `requestId` if you need to retry.

## In your assistant

Install the CLI as described in [Use](#use). In Claude Code or Codex, give the assistant [the skill](skills/verifactu/SKILL.md) or copy the `skills/verifactu` folder into its skills directory. Run it on the computer with the CLI installed. For a first test after setup, ask:

> Make a simplified test invoice for two printed manuals at €19.99 each plus 4% VAT. Show me the total first. Create the PDF only after I confirm. Do not send the record.

![Illustration in Claude Code. The preview shows €39.98 plus €1.60 VAT. After approval, issue --no-send writes S2026-0001.pdf and queues the record.](assets/showcase/claude-code.png)

Claude Desktop and ChatGPT desktop need a separate MCP connection. This version does not provide `verifactu mcp`.

## What is kept where

| Where | What |
|---|---|
| Your certificate file | The .p12 or .pfx stays where you keep it. The CLI saves its path. |
| macOS Keychain | You enter the password in the local prompt. The CLI never returns it to the assistant. |
| Your computer | One folder holds settings, the declaration, journals, replies and PDFs. Test and production files are separate. |
| Your assistant | It sees the invoice data you supply and the command results, including the PDF path. Its own privacy settings apply. Never paste the password into chat. |
| AEAT | When you send, the CLI transmits the billing record. The PDF stays on your computer. |

`setup` returns the folder as `home`. The defaults are `~/Library/Application Support/verifactu` on macOS and `~/.local/share/verifactu` on Linux. `VERIFACTU_HOME` overrides them. On Linux you supply the password command yourself.

**Same-user access matters.** A program running as your macOS user can read the certificate and ask Keychain for its password. Use a separate account if you need isolation. See [Security](SECURITY.md).
```

### Artwork and release checks

- Render the PDF comparison, workflow and Claude Code illustration with `python3 assets/showcase.py --output /tmp/don-showcase`. Install Poppler alongside the card dependencies. The [test PDF](../assets/showcase/S2026-0001.pdf) is the source for both views. The [proposed layout](design/invoice/README.md) is a design study. After the Rust layout changes, regenerate the offline sample with the same fictional inputs, check its crop and decode the QR locally before replacing it.
- Reproduce the sample in an empty scratch `VERIFACTU_HOME` using `setup` with `{"nif":"00000000T","name":"Taller de Prueba","address":"Calle del Ejemplo, s/n · Ciudad de Prueba"}`. Add `"issueDate":"2026-12-29"` to the simplified example, run `issue --check`, then `issue --no-send`. The PDF is under `test/invoices/`. Leave this journal offline.
- **Publish only when MCP is merged.** Add `--mcp` to preview [Claude Desktop](../assets/showcase/claude-desktop.png) and [ChatGPT desktop](../assets/showcase/chatgpt-desktop.png). These are concepts. Verify setup, preview, approval and PDF access in each client before documenting the connection or removing the planned label.
