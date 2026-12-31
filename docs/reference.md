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
verifactu go-live --accept                       # a made-up invoice to the AEAT's test service, then asks you and opens the real one

verifactu issue < invoice.json                   # "environment": "production"
verifactu flush production --wait                # sends what is pending
```

`verifactu doctor` says what is missing, who has to do it and with which command. In `ready`, `local` stands for test invoices that stay on this computer, `test` for sending to the AEAT's test service, and `production` for real invoices. `verifactu help` lists the rest.

The program's windows use `osascript` on macOS, PowerShell on Windows, and `zenity` or `kdialog` on Linux. If there is none, it asks in the terminal.

The program is not for a taxpayer who keeps the VAT books through the SII, nor for one under the tax rules of the Basque Country or Navarre: VERI\*FACTU does not apply to them ([AEAT's FAQ, scope](https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu/preguntas-frecuentes/cuestiones-generales-ambitos-aplicacion.html)). It does not know the taxes of the Canary Islands, Ceuta and Melilla either.

Nor does it make invoices with recargo de equivalencia or under a special scheme (cash accounting, travel agencies, second-hand goods), or those that replace simplified invoices (F3).

Released builds: macOS and Linux on arm64 and x86_64, Windows on x86_64.

## Issuing and sending

`issue` numbers the invoice, computes it, records it, writes the PDF and sends the record. The invoice is in Spanish and in euros.

- `verifactu issue --check` records nothing. It returns the number and the totals to show the person, and `approved`, which a real invoice must carry.
- For a real invoice, `--check` also asks the AEAT whether it already has that number, from another computer or another VERI\*FACTU program. If so, it answers `used_at_aeat` and nothing is issued. If the AEAT cannot be asked, a warning says so and you decide. The AEAT only knows invoices that were sent to it.
- A Spanish tax id may come as people write it, with `ES`, spaces, dots or dashes. `seal` takes it only as the law writes it.
- Text pasted from a PDF or a web page is tidied: letters in two pieces, invisible characters and line breaks. `seal` takes it as it comes.
- The command line has no confirmation window for each invoice. `verifactu mcp` opens one before a real invoice, correction or cancellation.
- `issue --check` also returns what the person should see before a yes: the customer's tax id and address (`customerDetails`), the lines, the sums and the date of the operation.
- The PDF can exist even if sending failed. `status: accepted` means that the AEAT has the record. `queued` means that it is still pending. `local` is a test invoice made without a certificate or with `--no-send`: it stays on this computer and is never sent, not even with later ones.
- The AEAT asks for a pause between messages, a minute as a rule. `issue` waits it out, for 75 seconds at most. `--wait` waits as long as it takes and `--no-wait` not at all. Through MCP the answer comes at once, with `"continues": true` in `sending`, and the program sends the rest by itself after the pause.
- `issue` and `seal` are idempotent by `requestId`. After an error of class `network` or `store`, or no answer at all, repeat the same request. After `invalid_input`, `conflict` or `setup` nothing was recorded.
- `flush` sends pending records straight to the AEAT and talks to nobody else. It answers `ok` even if the AEAT could not be reached: look at `pending`, `problems` and `error`.
- The program runs only when it is called. While something is pending, the agent, the calling program or the person must run `flush` at least every hour (art. 16.4 Orden HAC/1177/2024).

## Corrective invoices

`issue` with `corrects` makes one, by differences. Its lines carry what changes.

- **The date of the operation** is that of the invoice corrected ([AEAT's FAQ, billing procedures](https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu/preguntas-frecuentes/procedimientos-facturacion.html)). The program takes it from its own records. For an invoice issued elsewhere it takes the issue date you give, and says so: if the supply was on another day, give `operationDate`.
- **Unpaid invoices** (R3, and R2 when the customer is in insolvency) change the tax and not the base, as in example 3 of the same FAQ: base 0, tax −210, total −210. A line has `unpaidBaseCents`, the unpaid amount without tax, in place of `unitPriceCents` ([example](../contracts/issue-unpaid.example.json)). The law sets conditions and time limits (art. 80.Tres and 80.Cuatro of Ley 37/1992) that the program cannot check. It names them in `warnings`.
- A different customer or withholding from those of the invoice corrected gives a warning. So does a second corrective invoice of the same one, and giving back more than was charged. More unpaid base than the invoice has is refused, its discounts and earlier unpaid amounts taken off; what a corrective invoice added is left unpaid on that corrective invoice. Charging again more VAT than was lowered is refused too, or gives a warning if the invoice was made with another program.
- An invoice with a corrective one is not cancelled before it (`corrected`).

## Programs that number and print their own invoices

Such a program uses `seal` and `cancel` in place of `issue`. It prints the returned QR code, and calls `flush` after each invoice and at least every hour while something is pending. `seal` takes `series` for a caller that keeps its own count. Such a program needs its own declaración responsable.

## The PDF

`verifactu style`, or `print` in one request, adds a logo, an accent colour, an IBAN with due date and reference, an e-mail and a phone. None of it enters the record. What you leave out stays as it was, an empty text takes it away, and `{}` shows what is set.

The built-in font has Latin, Greek and Cyrillic. For Chinese, Japanese, Korean and other scripts that need no shaping, name a font file in `fonts`. Arabic, Hebrew, Indic scripts and Thai are not drawn.

To draw the invoice yourself, or have an agent do it, issue with `"pdf": false`. The answer's [`document`](../contracts/document.example.json) has every text, every sum and the QR code. `verifactu check-pdf <number> <file>` compares the result with the record, and the quantities too. What an invoice may leave out (IBAN, due date, reference, notes, logo) is not compared. `notChecked` lists what else is not. It needs poppler (`pdftotext`, `pdftoppm`).

The QR code on an invoice points to the AEAT. A QR code alone does not tell you that the AEAT accepted the record.

## What is kept where

| Where | What |
|---|---|
| Your certificate file | The `.p12` or `.pfx` stays where you keep it. The program saves its path |
| Your system's password store | macOS Keychain, Windows Credential Manager or the Linux Secret Service. You type the password in a local prompt, and no command gives it to its caller. If Linux has no such store, you type it each time |
| Your computer | One folder holds settings, the declaration, journals, replies and PDFs. Test and production files are separate |
| Your agent | It sees the invoice data you supply and the command results, including the PDF path. Through MCP it can list and read all your invoices. Its provider's privacy terms apply |
| AEAT | When you send, the program transmits the billing record. The PDF stays on your computer |

`setup` returns the folder as `home`. `VERIFACTU_HOME` overrides the default. Repeat `setup` with the same tax id to change the name or the address for the invoices from then on.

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

**Until 6 October 2028** there is none. The AEAT calls the time before VERI\*FACTU becomes compulsory a trial period, in which you may stop sending records and issue invoices with another system ([FAQ](https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu/preguntas-frecuentes.html?faqId=e27c77fe52572910VgnVCM100000dc381e0aRCRD), read on 30 December 2026; the date is that of RDL 43/2026).

**From then on**, using VERI\*FACTU is a commitment until 31 December of the year of the first real sending, and of each later year in which the program is still used.

- Art. 16.5 RD 1007/2023: the option «se prolongará, al menos, hasta la finalización del año natural en el que se haya producido, de forma efectiva, el primer envío».
- Art. 17.2 Orden HAC/1177/2024: it is kept «al menos hasta el final del último año en que haya funcionado como tal».

The program refuses the real service until the person who issues the invoices has signed a declaration and the AEAT's test service has accepted a record from this version.

**After an update**, run `go-live --accept` once. Each version needs a declaration of its own, «por pequeña variación que introduzca» ([AEAT's FAQ](https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu/preguntas-frecuentes/certificacion-sistemas-informaticos-declaracion-responsable.html)). So the program sends its made-up invoice to the test service and then asks you one question, in its own window: you sign the declaration of the new version with the data of the last one, and the real service stays open. If the text of the declaration has changed, `go-live` without `--accept` shows it. To sign as somebody else, use `declare`.

The macOS programs are signed and notarized, so an update reads the saved password without a question. If it was saved by one of the first releases, which were not signed, or by a program you built, macOS asks once in its own window: type the password of your Mac and choose «Always Allow».

## Leaving VERI\*FACTU

Until 6 October 2028 you can simply stop and invoice with another program. After that, or if you want to tell the AEAT anyway, there is a notice.

`verifactu leave --accept` (art. 17.3) asks the person and tells the AEAT that 31 December of this year is the last day.

The notice has no message of its own. It travels in the header of the messages that carry records. If no record is sent before the year ends, it has no effect.

`info` and `status production` show how far it got. The notice counts as taken only once the AEAT has accepted a record of a message that carried it. A message refused whole or never answered leaves it `unknown`, and the program then does not say whether it took effect.

## A record in `needs_review`

A record in `needs_review` is one of which this program cannot tell whether the AEAT holds it. Either the AEAT says that it already had the number, or it refused a repeat of a message whose first answer was lost.

`flush` asks the AEAT and settles the record if it can. Otherwise a person looks at the AEAT's site and says what is there with `verifactu state`. The record's `question` says what to look for, because it depends on the record:

| The record is | `"held": true` only if the AEAT shows |
|---|---|
| an invoice | this invoice, with the same date and total |
| a correction | the invoice with the corrected data |
| a cancellation | the invoice as «Anulada». If it is there and not cancelled, the answer is `false` |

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
- **Outside:** whether our reading of the law is right, what the AEAT's servers do, SHA-256, TLS, the disk, the clock, the operating system and the compilers. Neither does the model know the test invoices that stay on this computer (`local`): only tests cover them. [formal/README.md](../formal/README.md) has the full list.
