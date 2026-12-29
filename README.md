# Factotum for VERI\*FACTU

`verifactu` is a local Rust CLI that turns [invoice JSON](contracts/seal.example.json) into a linked VERI\*FACTU record and a QR code for the invoice.

> **For testing only.** No record has been sent to Spain’s tax agency (AEAT), even in its test environment. Production is locked while the producer’s *declaración responsable* is a draft and the first accepted test is still pending.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.png">
  <img src="assets/hero-light.png" alt="verifactu seal takes test invoice data and returns the XML record and QR data for invoice 2026-0001">
</picture>

An AI agent or accounting program supplies the invoice number and prints the document. `seal` saves the record locally without a network call. A separate command, `flush`, handles submission directly to the AEAT with the taxpayer’s own [certificate](SECURITY.md). Each installation serves one autónomo or company in mainland Spain or the Balearic Islands.

**Kani today, Lean in progress.** [Kani checks](core/src/proofs.rs) cover specific properties of sums, 21% VAT, dates and tax ID parsing. Legal compliance is a separate question. See the [requirements and gaps](CONFORMITY.md).

## VERI\*FACTU para autónomos y empresas

Si desarrollas un programa de facturación o un agente de IA, puedes probar `verifactu` en tu equipo. Tu programa numera la factura y la imprime con el QR que devuelve la herramienta. Cada registro queda enlazado con el anterior. Aún no se ha enviado ningún registro a la AEAT, ni siquiera en pruebas. El entorno de producción sigue bloqueado.

## Use

Each command writes one JSON object: `{"contract":1,"ok":true,"result":…}` or `{"contract":1,"ok":false,"error":{"class","code","message"}}`.

```sh
cargo install --locked --path agent

echo '{"nif":"…","name":"…"}' | verifactu setup
verifactu cert ~/Certificados/mio.p12     # asks the person for the password
verifactu doctor                          # what is missing
verifactu rehearse                        # a made-up invoice, to the AEAT's test service
verifactu go-live --accept                # opens the real service

verifactu seal < contracts/seal.example.json   # records, and returns the QR code to print
verifactu flush production --wait              # sends what is pending
```

`verifactu help` lists the rest. The caller numbers the invoice, prints it with the returned QR code, and calls `flush` after each invoice and at least every hour while something is pending.

`seal` is idempotent by `requestId`: after an error of class `network`, `store` or no answer at all, repeat the same request. After `invalid_input`, `conflict` or `setup` nothing was recorded.

**Going live is a commitment** until 31 December of the last year of use (art. 17.2 Orden HAC/1177/2024). The notice to leave (art. 17.3) is not implemented yet.

A record in `needs_review` is one of which this program cannot tell whether the AEAT holds it: the AEAT says that it already had the number, or it refused a repeat of a message whose first answer was lost. `flush` asks the AEAT and settles it when it can; otherwise a person looks at the AEAT's site and says what is there with `verifactu state`.

A message the AEAT cannot read is sent again in halves until the record at fault is alone; that record is set aside and the rest go on. When a third in a row is refused, the fault may be in the messages themselves: nothing more is set aside, everything stays queued, `flush` answers with an error, and each later turn tries the next record of the queue. As soon as the AEAT reads one, the queue goes on. If nothing readable is left in it, that is the next invoice you issue.

`flush` answers `ok` also when the AEAT could not be reached: look at `pending`, `problems` and `error`.

After an update, rehearse and `go-live --accept` again: each version needs its own accepted test and its own declaration.

## How it is checked

| What | How |
|---|---|
| Hash | The AEAT's three official examples |
| XML | Each kind of record and the whole message against the AEAT's schemas (`contracts/aeat`) |
| Amounts, dates, tax ids | [Kani](https://github.com/model-checking/kani) proofs of sums, of the 21 % tax, of dates from 1970 to 9999 and of tax id parsing (`core/src/proofs.rs`); tests for the rest |
| Lost answers, duplicates, unreadable records | A pretend AEAT. The real one has not been tried yet |
| Power cuts, altered files, several writers | Tests that cut the journal at many bytes, alter it and write from eight threads |
| Certificate and TLS | A test server that demands the client certificate |
| Code | `unsafe` forbidden; clippy `pedantic` plus no panics, no casts, no floats, no unchecked arithmetic in the lints of `Cargo.toml` |

```sh
cargo fmt --check && cargo clippy --all-targets && cargo test
cargo kani -p verifactu-core
```

`xmllint` and `openssl` are needed for the tests.

- [CONFORMITY.md](CONFORMITY.md): each legal requirement and where it is met (in Spanish; it is part of the declaration).
- [SECURITY.md](SECURITY.md): what is protected, and what is not.

Apache-2.0.
