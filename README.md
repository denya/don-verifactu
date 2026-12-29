# Don Verifactu

`verifactu` is a local Rust CLI for AI agents and accounting programs that use VERI\*FACTU. It turns [invoice JSON](contracts/seal.example.json) into a billing record, chained to the previous one, and the QR code to print on the invoice.

> **For testing only.** No record has reached Spain’s tax agency (AEAT) yet, not even its test service. The program refuses the real service until the producer’s *declaración responsable* is complete and the test service has accepted a record from this version.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.png">
  <img src="assets/hero-light.png" alt="verifactu seal takes test invoice data and returns the XML record and QR data for invoice 2026-0001">
</picture>

- **The caller numbers and prints the invoice.** `seal` saves the record on disk and makes no network call.
- **`flush` sends pending records straight to the AEAT** with the taxpayer’s own certificate. It talks to nobody else.
- **The caller never sees the certificate password.** The person types it, and it goes to the macOS Keychain. [SECURITY.md](SECURITY.md) lists what is protected and what is not.
- **One installation serves one taxpayer:** an autónomo or a company in mainland Spain or the Balearic Islands. The Canary Islands, Ceuta and Melilla are not covered.

[Kani](core/src/proofs.rs) proves four narrow properties: sums, 21% VAT, dates and tax ID parsing. Tests cover the rest. None of this shows that the program complies with the law: [CONFORMITY.md](CONFORMITY.md) lists each requirement and the gaps.

## En español: una CLI local, todavía solo para pruebas

Si desarrollas un programa de facturación o un agente de IA, puedes probar `verifactu` en tu equipo. Tu programa numera la factura y la imprime con el QR que devuelve la herramienta. Cada registro queda encadenado con el anterior.

Aún no se ha enviado ningún registro a la AEAT, ni siquiera a su entorno de pruebas, y el programa rechaza el entorno real. Los requisitos y lo que falta están en [CONFORMITY.md](CONFORMITY.md).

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
