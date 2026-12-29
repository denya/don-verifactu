# Launch drafts

Working title in the [README](../README.md). For the artwork, edit `NAME` in [render.py](../assets/render.py) and run `python3 assets/render.py` with librsvg, Inter and Menlo installed. Use [social-preview](../assets/social-preview.png) for GitHub, [og](../assets/og.png) for link cards and [square](../assets/square.png) for feeds. The QR icon carries no data.

## GitHub description

Local Rust CLI for Spain’s VERI*FACTU. AI agents and accounting software pass invoice JSON and get a linked XML record and QR code. For testing only.

## Topics

`verifactu` `aeat` `rust` `cli` `ai-agents` `local-first` `facturacion` `autonomos` `spain` `invoicing` `accounting` `json` `xml` `qr-code`

## Search and listings

- Lead with `verifactu cli`, `verifactu rust` and `verifactu ai agent`. The 29 Dec 2026 GitHub snapshot found 7 CLI and 6 Rust results among 438 for `verifactu`. These are repository counts. Search volume is unknown.
- Use `VERI*FACTU` in the heading. Keep `verifactu` for the command. Searches for `veri*factu` and `VeriFactu` point to the same README.
- For Spanish searches like `AEAT`, `factura electrónica` and `autónomo`, explain who generates the invoice and who prepares the record. Link to the [sample input](../contracts/seal.example.json) and [limits](../CONFORMITY.md).
- Later, consider [Awesome Rust](https://github.com/rust-unofficial/awesome-rust) and [Awesome CLI Apps](https://github.com/agarrharr/awesome-cli-apps) after a usable release. Check inclusion criteria first.

## Alternative README openings

**Agent first** — Give your AI agent a local command for Spain’s VERI*FACTU. Pass invoice data as JSON to `verifactu seal` and get back a linked XML record and QR data. For testing only.

**Integration first** — Your billing software already numbers and prints invoices. The `verifactu` Rust CLI prepares the VERI*FACTU record and QR code on the same machine. Production is still locked.

## X · English draft

I wanted my AI agent to handle VERI*FACTU without filling in a form. So I wrote a local Rust CLI. Invoice JSON goes in, a linked XML record and QR code come back.

Test only. Nothing sent to the AEAT yet.

https://github.com/denya/verifactu

## LinkedIn · Borrador en español

Si tu programa ya numera las facturas y genera el PDF, ¿qué le falta para preparar un registro VERI*FACTU?

He escrito una herramienta en Rust que se ejecuta en tu equipo. Tu programa o tu agente de IA le pasa los datos en JSON. La herramienta guarda el registro, lo enlaza con el anterior y devuelve el XML y el QR para el PDF.

El envío va por separado. Aún no he enviado ningún registro a la AEAT, ni siquiera en pruebas. La declaración responsable sigue en borrador.

https://github.com/denya/verifactu

## Telegram · Черновик на русском

А зачем моему агенту открывать браузер и заполнять форму, если у него уже есть все данные фактуры?

Сделал для него маленькую утилиту на Rust для испанского VERI*FACTU. Агент передаёт JSON, в ответ получает XML и QR-код для фактуры. Утилита сохраняет запись на компьютере и связывает её с предыдущей.

Пока только для тестов. В AEAT ещё ничего не отправлял, даже на тестовый сервер. Отдельные свойства кода уже проверяем в Kani, с Lean ещё работаем.

https://github.com/denya/verifactu
