# verifactu

Records Spanish invoices in **VERI\*FACTU** and sends them to the AEAT from the taxpayer's own computer, with their own certificate. One program, `verifactu`, for one taxpayer (autónomo or company) of mainland Spain or the Balearic Islands, driven by an accounting program or by an AI assistant.

> **Not ready for real invoices.** The producer's *declaración responsable* is a draft, and no record has been sent to the AEAT yet, not even to its test service. The program refuses the real service until both are done.

- **Nothing in between.** It talks to two addresses of the AEAT and to nobody else.
- **The certificate stays where it is.** The program keeps its path; the person types the password, which goes to the macOS Keychain. The assistant or program that calls it sees neither.
- **A record is never lost or doubled.** Each one is on disk before it is acknowledged and is always sent as the same bytes.
- **VERI\*FACTU only.** The other mode (local signature and event log) does not exist here.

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
| Canonical text, chain, queue, go-live gate | [Lean 4](formal/README.md) proofs of the model (no `sorry`, no extra axioms) plus a differential test against the real Rust code (`./formal/scripts/check-axioms.sh`, `./formal/scripts/diff-test.sh`) |
| Lost answers, duplicates, unreadable records | A pretend AEAT. The real one has not been tried yet |
| Power cuts, altered files, several writers | Tests that cut the journal at many bytes, alter it and write from eight threads |
| Certificate and TLS | A test server that demands the client certificate |
| Code | `unsafe` forbidden; clippy `pedantic` plus no panics, no casts, no floats, no unchecked arithmetic in the lints of `Cargo.toml` |

```sh
cargo fmt --check && cargo clippy --all-targets && cargo test
cargo kani -p verifactu-core
./formal/scripts/check-axioms.sh && ./formal/scripts/diff-test.sh
```

`xmllint` and `openssl` are needed for the tests.

### What the Lean 4 model covers (and does not)

- **Proved about the model:** canonical hash-text unambiguity and Alta/Cancel domain separation; chain tamper detection (modify, remove, insert, reorder) under an explicit collision-resistance hypothesis; test/production isolation and seal idempotency/conflict rules; queue invariants over every event sequence (no lost records, immutable sealed bytes, no acceptance without an AEAT answer or a person's word, generation-order sending apart from the documented set-aside rotation); production admission requires a complete declaration, an AEAT-accepted test, and explicit go-live acceptance for the running version.
- **Checked between model and program:** an executable Lean oracle (`verifactu-oracle`) cross-checks the real Rust code on the AEAT's official vectors, generated hashes, valid and tampered chains, multi-step queue traces, and negative controls.
- **Not provable:** that our reading of the law is right, that the AEAT's servers will accept a message, SHA-256 collision resistance, TLS, the operating system, or the compilers. See [formal/README.md](formal/README.md) for the full list.

- [CONFORMITY.md](CONFORMITY.md): each legal requirement and where it is met (in Spanish; it is part of the declaration).
- [SECURITY.md](SECURITY.md): what is protected, and what is not.

Apache-2.0.
