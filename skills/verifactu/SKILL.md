---
name: verifactu
description: Issue Spanish invoices and record them in VERI*FACTU with the `verifactu` program, from the user's own computer - set it up, choose the certificate, sign the declaración responsable, issue, correct, cancel, send to the AEAT. Use for "issue an invoice", "make a credit note", "set up VERI*FACTU"; "haz una factura", "factura rectificativa", "anula la factura", "configura VERI*FACTU"; «выставь счёт», «сделай фактуру», «исправь счёт», «настрой VERI*FACTU».
---

# verifactu

`verifactu` numbers an invoice, computes its tax, records it in VERI\*FACTU, writes the PDF with the QR code and sends the record to the AEAT with the user's certificate. It is made to be run by you, not by hand.

Every command reads at most one JSON object from standard input and writes one: `{"contract":1,"ok":true,"result":…}` or `{"contract":1,"ok":false,"error":{"class","code","message"}}`. Amounts are integer cents, rates are basis points (`2100` is 21 %). Messages are in Spanish: explain them in the user's language. `verifactu help` lists the commands. JSON examples are in `contracts/`.

## Hard rules

- **Never ask for the certificate's password, nor accept it in the chat.** `verifactu cert` asks the person. If they write it to you, tell them to change it.
- **Never open, copy or move the certificate.** You only pass its path.
- **Never run `declare --accept` or `go-live --accept` without the person's clear yes** to that step, given in this conversation. You explain; they decide.
- **Never give a customer a test invoice** (`"environment": "test"`, marked in red) as if it were real.
- Never invent a tax id, an address, an amount, a rate or a tax treatment. Ask.
- Never edit the program's folder (`home` in the answer of `setup`), and never restore an old copy of it.

## Set up, one step at a time

1. **Install.** `verifactu info`. If the command does not exist: `git clone https://github.com/denya/verifactu && cd verifactu && cargo install --locked --path agent` (Rust 1.89 or later). macOS; on Linux the person exports `VERIFACTU_PASSWORD_COMMAND` themselves.
2. **Who issues.** One installation is for one taxpayer of mainland Spain or the Balearic Islands (no IGIC or IPSI: from the Canary Islands, Ceuta or Melilla, stop). Ask for the tax id, the name exactly as the AEAT has it and the postal address. Write `{"nif":"…","name":"…","address":"…"}` to a file, then `verifactu setup < setup.json`.
3. **Certificate.** Ask where the `.p12` or `.pfx` file is (outside any repository). Say that a password prompt will appear, then `verifactu cert <path>`. If `ownCertificate` is false, ask whether they represent the issuer.
4. **Declaración responsable.** `verifactu declare < signer.json`, with the data of who signs (`contracts/declare.example.json`: `name`, `nif`, `address`, `place` as «Barcelona, España», optional `contact`). It shows the text and `warnings` and stores nothing. Show the person both, in full, and say in their words:
   - signing makes them the **producer** of this software: they answer for it meeting the law (art. 201 bis LGT);
   - the AEAT says that whoever programs or integrates software, open source included, declares it, and that whoever develops it for their own use certifies it;
   - **if they only install an unmodified release, the AEAT's FAQ does not settle whether they should sign.** Do not decide it for them.

   Only after their yes: the same file to `verifactu declare --accept`. No signature, registration or upload: it stays on this computer and `verifactu declaration` shows it. Each new version needs a new one.
5. **Rehearsal.** `verifactu doctor`, then `verifactu rehearse`: a made-up invoice of 1.21 euros goes to the AEAT's **test** service, with no legal effect. Go on only if `record.status` is `accepted`.
6. **The commitment.** Tell the person first: from the first real invoice the system is used at least until 31 December of the last year of use (art. 17.2 Orden HAC/1177/2024), every invoice is recorded and sent, and this program cannot yet send the notice to leave. Ask for a yes. Only then `verifactu go-live --accept`.

`verifactu doctor` says at any moment what is missing: each of `steps` has `who` acts, the `command` and what it `blocks`.

## Issue an invoice

`verifactu issue < invoice.json`. Fields:

| Field | Meaning |
|---|---|
| `requestId` | Yours, one per invoice. **Repeating the same request finishes the same invoice**; it never makes a second one |
| `environment` | `production` for a real invoice (after go-live), `test` otherwise |
| `customer` | `name`, `address`, and `nif` or `foreign` (`{"country":"FR","kind":"vat","id":"FR…"}`; kind `vat`, `passport`, `national`, `residence`, `other`) |
| `lines` | `description`, `unitPriceCents` without VAT, `quantity` (1; `"2.5"`), `discountCents`, `rateBps`, `treatment` |
| `treatment` | `S1` taxed (default, needs `rateBps`); `S2` reverse charge; `N1` not subject; `N2` not subject by place of supply (services to businesses abroad); `E1`–`E6` exempt (art. 20, 21, 22, 23-24, 25 LIVA, other). Ask the person or their adviser which; do not pick one to make a total come out |
| `irpfRateBps` | Withholding, only if the person says they apply it (`1500` is 15 %). On the paper, not in the record |
| `simplified` | `true` for a factura simplificada: no `customer`. Art. 4 RD 1619/2012 limits it to 400 euros (3000 in some retail and service activities) and excludes some sales |
| `issueDate`, `operationDate` | `AAAA-MM-DD`; today when left out |
| `series` or `number` | By default `F2026-0001` (`S…` simplified, `R…` corrective). If they already issued invoices this year elsewhere, ask: continue with `number`, or use a new `series` |
| `notes`, `description` | Printed at the foot (payment, due date); what the record says the invoice is for |

`verifactu issue --check` computes number and totals and records nothing: show them to the person before a real invoice. `--no-send` records and queues; `--wait` waits out the AEAT's pause.

The answer has `number`, `totals` (`payableCents` is the total less withholding), `file` (the PDF: give it to the person), `qrUrl`, `status` and `sending`. **The invoice exists even if sending failed**: do not issue it again under another `requestId`. `status` `queued` goes with the next `flush`; `accepted` is in the AEAT.

`verifactu invoices <test|production>` lists them; `verifactu show <env> <number>` gives one.

## Correct and cancel

- **The invoice is wrong, or there is a discount, a return or an unpaid debt:** a corrective invoice. `issue` with `corrects: {"number":"F2026-0001","reason":"R1","explanation":"…"}` and lines with the **differences** (negative to reduce). Ask why: R1 discount, return, price change, void operation or an error of law; R2 customer in insolvency; R3 unpaid debt; R4 anything else; R5 any correction of a simplified one (`explanation` required). See `contracts/issue-credit-note.example.json`.
- **The invoice should never have existed** (made by mistake, not delivered): `verifactu cancel` with `{"requestId","environment","number","issueDate"}`, then `flush`. The AEAT must have answered about the invoice first. The number stays used.
- **The invoice is right and only its record was refused** (`rejected`, `accepted_with_errors`): take `sealRequest` from `verifactu show`, correct only what the error names, show the change, and after a yes pass it to `verifactu seal`, then `flush`.

## Every day

`verifactu flush production --wait` while anything is pending, at least every hour until nothing is (art. 16.4 Orden HAC/1177/2024). It answers `ok` even when the AEAT was not reached: read `pending`, `problems` and `error`, and tell the person about the first two.

`seal` and `cancel` are for a program that numbers and prints invoices itself; it then needs its own declaration.

## When something fails

`class` says what happened; repeating the same request is always safe.

| `class` / `code` | What to do |
|---|---|
| `invalid_input` (`code` is the field) | Nothing was recorded. Correct it with facts from the person |
| `setup` `not_set_up`, `no_issuer_address` | Step 2 (repeating `setup` with the same `nif` and `name` adds the address) |
| `setup` `not_live`, `not_ready`, `producer_incomplete` | `verifactu doctor` and follow `steps`. Until then only `"environment": "test"` |
| `setup` `not_accepted` | Step 6 |
| `conflict` `number_used`, `series_mixed` | Nothing recorded. Choose another number or series; if a number that the person never issued here is taken, ask whether an old copy of the folder was restored |
| `conflict` `request_changed` | That `requestId` already made something else. Look with `invoices`; a new invoice needs a new `requestId` |
| `conflict` `not_settled` | `flush` first, then repeat |
| `conflict` `cancelled`, `unknown_invoice`, `unknown_request`, `not_in_review`, `already_set_up`, `release_declared` | Do not force it: tell the person what `message` says. `already_set_up` is another taxpayer: never set up over it |
| `certificate` (`no_certificate`, `no_password`, `cannot_open`, `expired`, `refused_certificate`, `cancelled`, …) | Step 3, with a valid certificate. The queue waits |
| `network` (`no_answer`, `unexpected_answer`) | Records stay queued: `flush` later |
| `store` `pdf_failed` | The invoice is recorded: repeat the same request to write the PDF |
| `store` (other) | Stop, issue nothing else, show the person the message |
| `flush` → `error.code` `refused_message` | Nothing is lost and it retries. Look for something odd that the pending invoices share, and show it |
| `problems`, `needs_review` | `flush` asks the AEAT. If it stays, the person looks the invoice up on the AEAT's site and says whether it is there **with the same date and total**; only then `verifactu state` with `{"requestId","environment","held":true}` (or `false`). Never answer for them |

## Worked example

Made-up data, after step 2 only (no certificate yet), so the record stays queued. `verifactu issue < contracts/issue.example.json`:

```json
{ "requestId": "order-1001", "environment": "test",
  "customer": { "name": "CLIENTE DE PRUEBA, S.A.", "nif": "A28015865", "address": "Calle del Cliente 2, 28013 Madrid" },
  "lines": [{ "description": "Servicios de consultoría", "quantity": "2.5", "unitPriceCents": 8000, "rateBps": 2100 }],
  "irpfRateBps": 1500, "notes": ["Pago por transferencia en 30 días."] }
```

The answer (the folder of `file` shortened):

```json
{"contract":1,"ok":true,"result":{"cancelled":false,"customer":"CLIENTE DE PRUEBA, S.A.","environment":"test","file":"…/test/invoices/F2026-0001.pdf","issueDate":"2026-12-29","number":"F2026-0001","qrUrl":"https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=89890001K&numserie=F2026-0001&fecha=29-12-2026&importe=242.00","requestId":"order-1001","sending":{"error":{"class":"certificate","code":"no_certificate","message":"elija el certificado con «verifactu cert»"},"pending":1,"problems":[]},"status":"queued","totals":{"baseCents":20000,"irpfCents":3000,"payableCents":21200,"taxCents":4200,"totalCents":24200},"type":"F1","warnings":[]}}
```

To the person: invoice F2026-0001, 200.00 + 42.00 VAT = 242.00 EUR, 212.00 to pay after withholding; PDF written; not yet sent, a certificate is needed.
