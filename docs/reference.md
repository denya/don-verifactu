# Reference

What the [README](../README.md) leaves out. The rules an agent follows, field by field, are in [the skill](../skills/verifactu/SKILL.md).

## Commands by hand

Each command reads at most one JSON object and writes one: `{"contract":1,"ok":true,"result":…}` or `{"contract":1,"ok":false,"error":{"class","code","message"}}`. Messages are in Spanish. Examples of every request are in [contracts/](../contracts).

```sh
sh scripts/install.sh                 # a released build, checksum verified; Windows: scripts\install.ps1
cargo install --locked --path agent   # or build it (Rust 1.89 or later)

echo '{"nif":"…","name":"…","address":"…"}' | verifactu setup
verifactu issue < contracts/issue.example.json   # a test invoice: number, sums and PDF with QR; no certificate yet
echo '{"logo":"logo.svg","iban":"…"}' | verifactu style   # optional: what the invoices from now on also carry

verifactu cert                                   # the person picks the file and types its password
signer='{"name":"…","nif":"…","address":"…","place":"…","role":"…"}'   # contracts/declare.example.json
echo "$signer" | verifactu declare               # shows the declaración responsable and what signing it means
echo "$signer" | verifactu declare --accept      # asks you in a dialog, then signs it
verifactu rehearse                               # a made-up invoice, to the AEAT's test service
verifactu go-live --accept                       # asks you, then opens the real service

verifactu issue < invoice.json                   # "environment": "production"
verifactu flush production --wait                # sends what is pending
```

`verifactu doctor` says what is missing, who has to do it and with which command. `verifactu help` lists the rest.

The program's windows use `osascript` on macOS, PowerShell on Windows, and `zenity` or `kdialog` on Linux. If there is none, it asks in the terminal.

Released builds: macOS and Linux on arm64 and x86_64, Windows on x86_64.

## Issuing and sending

`issue` numbers the invoice, computes it, records it, writes the PDF and sends the record. The invoice is in Spanish and in euros.

- `verifactu issue --check` records nothing. It returns the number and the totals to show the person, and `approved`, which a real invoice must carry.
- The command line has no confirmation window for each invoice. `verifactu mcp` opens one before a real invoice, correction or cancellation.
- The PDF can exist even if sending failed. `status: accepted` means that the AEAT has the record. `queued` means that it is still pending.
- `issue` and `seal` are idempotent by `requestId`. After an error of class `network` or `store`, or no answer at all, repeat the same request. After `invalid_input`, `conflict` or `setup` nothing was recorded.
- `flush` sends pending records straight to the AEAT and talks to nobody else. It answers `ok` even if the AEAT could not be reached: look at `pending`, `problems` and `error`.
- The program runs only when it is called. While something is pending, the agent, the calling program or the person must run `flush` at least every hour (art. 16.4 Orden HAC/1177/2024).

## Programs that number and print their own invoices

Such a program uses `seal` and `cancel` in place of `issue`. It prints the returned QR code, and calls `flush` after each invoice and at least every hour while something is pending. `seal` takes `series` for a caller that keeps its own count. Such a program needs its own declaración responsable.

## The PDF

`verifactu style`, or `print` in one request, adds a logo, an accent colour, an IBAN with due date and reference, an e-mail and a phone. None of it enters the record.

The built-in font has Latin, Greek and Cyrillic. For Chinese, Japanese, Korean and other scripts that need no shaping, name a font file in `fonts`. Arabic, Hebrew, Indic scripts and Thai are not drawn.

To draw the invoice yourself, or have an agent do it, issue with `"pdf": false`. The answer's [`document`](../contracts/document.example.json) has every text, every sum and the QR code. `verifactu check-pdf <number> <file>` compares the result with the record. It needs poppler (`pdftotext`, `pdftoppm`).

The QR code on an invoice points to the AEAT. A QR code alone does not tell you that the AEAT accepted the record.

## What is kept where

| Where | What |
|---|---|
| Your certificate file | The `.p12` or `.pfx` stays where you keep it. The program saves its path |
| Your system's password store | macOS Keychain, Windows Credential Manager or the Linux Secret Service. You type the password in a local prompt, and no command gives it to its caller. If Linux has no such store, you type it each time |
| Your computer | One folder holds settings, the declaration, journals, replies and PDFs. Test and production files are separate |
| Your agent | It sees the invoice data you supply and the command results, including the PDF path. Through MCP it can list and read all your invoices. Its provider's privacy terms apply |
| AEAT | When you send, the program transmits the billing record. The PDF stays on your computer |

`setup` returns the folder as `home`. `VERIFACTU_HOME` overrides the default.

A program running as you can read the certificate file, and on Windows and Linux the saved password too. Use a separate user account if you need isolation. [SECURITY.md](../SECURITY.md) lists what is protected and what is not.

## Who signs the declaración responsable

The release does not carry one, so you sign your own with `verifactu declare`. The declaration names whoever signs it as the producer of this software and states that it meets the law. `role` says what is true of you, and the text says only that:

- `author`: you wrote or changed the program.
- `integrator`: you build it into your own system.
- `installer`: you install the release unchanged.

The [AEAT's FAQ](https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu/preguntas-frecuentes/certificacion-sistemas-informaticos-declaracion-responsable.html) says that whoever programs or integrates software, open source included, declares it, and that whoever develops it for their own use certifies it. A producer answers for what they produce (art. 201 bis LGT).

> ⚠️ If you only install an unmodified release, that FAQ does not settle whether you should sign, nor what follows from signing. The program does not forbid it: the decision is yours.

Nothing is registered or uploaded. The declaration stays on your computer, and `verifactu declaration` shows it.

## The commitment

Going live is a commitment until 31 December of the year of the first real sending, and of each later year in which the program is still used.

- Art. 16.5 RD 1007/2023: the option «se prolongará, al menos, hasta la finalización del año natural en el que se haya producido, de forma efectiva, el primer envío».
- Art. 17.2 Orden HAC/1177/2024: it is kept «al menos hasta el final del último año en que haya funcionado como tal».

The program refuses the real service until the person who issues the invoices has signed a declaration and the AEAT's test service has accepted a record from this version.

After an update, run `declare`, `rehearse` and `go-live --accept` again. Each version needs its own declaration and its own accepted test. The macOS programs are signed and notarized, so an update reads the saved password without a question. If it was saved by one of the first releases, which were not signed, or by a program you built, macOS asks once in its own window: type the password of your Mac and choose «Always Allow».

## Leaving VERI\*FACTU

`verifactu leave --accept` (art. 17.3) asks the person and tells the AEAT that 31 December of this year is the last day.

The notice has no message of its own. It travels in the header of the messages that carry records. If no record is sent before the year ends, it has no effect.

`info` and `status production` show how far it got. The notice counts as taken only once the AEAT has accepted a record of a message that carried it. A message refused whole or never answered leaves it `unknown`, and the program then does not say whether it took effect.

## A record in `needs_review`

A record in `needs_review` is one of which this program cannot tell whether the AEAT holds it. Either the AEAT says that it already had the number, or it refused a repeat of a message whose first answer was lost.

`flush` asks the AEAT and settles the record if it can. Otherwise a person looks at the AEAT's site and says what is there with `verifactu state`.

## Records that the AEAT cannot read

A message that the AEAT cannot read is sent again in halves until the record at fault is alone. That record is set aside and the rest go on.

If a third record in a row is refused, the fault may be in the messages themselves. Then nothing more is set aside, everything stays queued, `flush` answers with an error, and each later turn tries the next record of the queue. As soon as the AEAT reads one, the queue goes on. If nothing readable is left in the queue, that is the next invoice you issue.

## How it is checked

| What | How |
|---|---|
| Hash | The AEAT's three official examples |
| XML | Each kind of record and the whole message against the AEAT's schemas (`contracts/aeat`) |
| Amounts, dates, tax ids | [Kani](https://github.com/model-checking/kani) proofs of sums, of the 21 % tax, of dates from 1970 to 9999 and of tax id parsing (`core/src/proofs.rs`); tests for the rest |
| Chain, queue, numbering, go-live, leaving | [Lean 4](../formal/README.md) theorems about a model, and tests that let the program and the model take the same steps and compare them after each one |
| Law | [One row for each requirement](../formal/TRACEABILITY.md); a script checks the quotes against the text of the BOE and that each test, theorem and symbol exists. Whether the row reads the law rightly is for a person to judge |
| Invoices | Numbering, rounding and totals; interruption at every step; the text of the PDF read back and its QR code decoded |
| Lost answers, duplicates, unreadable records | A pretend AEAT. The AEAT's test service has seen a few invoices, one of them corrective, sent by hand, and accepted them |
| Power cuts, altered files, several writers | Tests that cut the journal at many bytes, alter it and write from eight threads |
| Certificate and TLS | A test server that demands the client certificate |
| Code | `unsafe` forbidden; clippy `pedantic` plus no panics, no casts, no floats, no unchecked arithmetic in the lints of `Cargo.toml` |

```sh
scripts/check.sh         # traceability table, formatting, clippy, tests, cargo-deny
scripts/check.sh model   # also the Lean proofs, and the program against the model
cargo kani -p verifactu-core
```

The tests need `xmllint`, `openssl` and poppler (`pdftotext`, `pdftoppm`, `pdfimages`, `pdffonts`).

None of this shows that the program complies with the law.

## What the Lean 4 model covers

- **Proved, about the model, for every sequence of events in it:** a sealed record is never changed or dropped; the chain verifies; a request seals once; a record is sent with the bytes that were sealed, in order, except after a message that the AEAT cannot read; it counts as held by the AEAT only if an answer, a look-up or a person said so; numbers given by `issue` leave no gap; nothing goes into the real environment without a declaration, an accepted test and the person's yes, nor after the year of a notice to leave that went out.
- **Tested, not proved:** that the Rust code does what the model does. Eight tests make thousands of random steps in both and compare the states.
- **Shown not to hold:** the hash covers neither the description nor the customer nor the lines (the AEAT defines it so), and whoever can write the files can redo the end of the chain.
- **Outside:** whether our reading of the law is right, what the AEAT's servers do, SHA-256, TLS, the disk, the clock, the operating system and the compilers. [formal/README.md](../formal/README.md) has the full list.
