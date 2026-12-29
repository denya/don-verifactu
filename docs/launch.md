# Launch drafts

Nothing here is published. [Don Verifactu](../README.md) keeps the command name `verifactu`. The links below assume the repository has been renamed at release. For the artwork, edit `NAME` in [render.py](../assets/render.py) and run `python3 assets/render.py --output assets` with librsvg and Python fontTools installed. [Inter and Space Mono subsets](../assets/fonts/OFL.txt) are included. Use [social-preview](../assets/social-preview.png) for GitHub, [og](../assets/og.png) for link cards and [square](../assets/square.png) for feeds. The QR icon carries no data.

## GitHub description

Don Verifactu (VERI*FACTU) for AI agents and accounting software: a local Rust CLI. Invoice JSON in, chained record and QR code out. Test only: nothing sent to the AEAT yet.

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

Test only. Nothing has been sent to the AEAT yet.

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
- GitHub description: Don Verifactu (VERI*FACTU) for AI agents: a local Rust CLI. Short JSON in, numbered invoice PDF with the QR code out. Test only: nothing sent to the AEAT yet.
- Posts: replace “a chained XML record and the QR code come back” with “a numbered invoice PDF with the QR code comes back”. Keep the test-only line until the AEAT’s test service has accepted a record.

### README replacements after the merge

```markdown
`verifactu` is a local Rust CLI for AI agents. It turns short invoice JSON into a numbered invoice PDF with the VERI\*FACTU QR code, records it in a chain and sends the record to the AEAT with the taxpayer's own certificate.

> **For testing only.** No record has reached Spain's tax agency (AEAT) yet, not even its test service. The release carries no *declaración responsable*: whoever issues real invoices with it signs their own and answers for the software. The program refuses the real service until that is signed and the test service has accepted a record from this version.

- **`issue` numbers, computes and prints the invoice.** A program that numbers and prints its own invoices uses `seal` instead.

## En español: una CLI local, todavía solo para pruebas

Si desarrollas un programa de facturación o un agente de IA, puedes probar `verifactu` en tu equipo. Con los datos de la factura en JSON, `issue` la numera, calcula los importes y la imprime en PDF con el código QR de VERI\*FACTU. Encadena el registro con el anterior y lo envía a la AEAT con el certificado del contribuyente. Si tu programa ya numera e imprime las facturas, usa `seal`.

Aún no se ha enviado ningún registro a la AEAT, ni siquiera a su entorno de pruebas. Esta versión no incluye una declaración responsable. Quien emita facturas reales con ella debe firmar su propia declaración y asumir la responsabilidad del programa. El entorno real sigue bloqueado hasta que se firme la declaración y el servicio de pruebas acepte un registro de esta versión. Consulta los [requisitos y lo que falta](CONFORMITY.md).
```
