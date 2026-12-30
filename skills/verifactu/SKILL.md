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
- **Never issue or cancel in `production` without the person's yes to that invoice.** Run `issue --check`, show the number, date, customer with their tax id, lines and total, wait for the yes, then send the same request with `"approved"` set to the `approved` of that answer. A standing yes ("issue these every month") counts only for the invoices it names.
- **Never run `declare --accept` or `go-live --accept` without the person's clear yes** to that step, given in this conversation. You explain; they decide. The program then asks the person itself. After an update that they asked for, one sentence is enough before `go-live --accept`: the window has the rest.
- **Never write the person's data into a checkout of this program** (no `setup.json` or `signer.json` there): pipe it, as below, or use a private folder.
- **Never give a customer a test invoice** (`"environment": "test"`, marked in red) as if it were real.
- Never invent a tax id, an address, an amount, a rate or a tax treatment. Ask.
- Never edit the program's folder (`home` in the answer of `setup`), and never restore an old copy of it.

## Set up, one step at a time

1. **Install and connect.** `verifactu info`. An answer of `not_set_up` means it is installed. If the command does not exist: `git clone https://github.com/denya/don-verifactu && cd don-verifactu`, then `sh scripts/install.sh` (Windows: `powershell -ExecutionPolicy Bypass -File scripts\install.ps1`) or, if there is no released build for the machine, `cargo install --locked --path agent` (Rust 1.89 or later). macOS, Linux and Windows. To have the same as MCP tools, first tell the person that you will then be able to list and read all their invoices, the real ones too, with customers' names, tax ids and amounts, and that this goes to your provider. `verifactu connect <claude-code|claude-desktop|codex|chatgpt>` shows what it would add to the assistant's settings; show the person, then repeat with `--write` (`--remove --write` undoes it). It refuses to touch another `verifactu` entry: `--replace` only if the person says so. The tools ask the person in the program's own window before a real invoice, correction or cancellation.
2. **Who issues.** One installation is for one taxpayer of mainland Spain or the Balearic Islands. Ask first, and stop if any is true: they keep their VAT books through the SII, or are taxed by the Basque Country or Navarre (VERI\*FACTU does not apply to them), or by the Canary Islands, Ceuta or Melilla (this program does not know IGIC or IPSI). Ask for the tax id, the name exactly as the AEAT has it and the postal address, then (`contracts/setup.example.json`):

   ```sh
   verifactu setup <<'JSON'
   {"nif":"…","name":"…","address":"…"}
   JSON
   ```

   With the same `nif`, repeating it corrects the name or the address, for the invoices from then on.

   A test invoice already works now: offer one, so the person sees the PDF. Made without a certificate it stays on this computer (`status` `local`) and is never sent, whatever is sent later.
3. **Certificate.** Ask where the `.p12` or `.pfx` file is (outside any repository). Say that a password prompt will appear, then `verifactu cert <path>`. If `ownCertificate` is false, ask whether they represent the issuer.
4. **Declaración responsable.** Ask who signs: `name`, `nif`, `address`, `place` (as «Barcelona, España»), optional `contact`, and which `role` is true of them. Do not choose it for them: `author` wrote or changed this program, `integrator` builds it into their own system, `installer` installs the release unchanged. Then (`contracts/declare.example.json`):

   ```sh
   verifactu declare <<'JSON'
   {"name":"…","nif":"…","address":"…","place":"…","role":"…"}
   JSON
   ```

   It shows the text and `warnings` and stores nothing. Show the person both, in full, and say once, in two sentences: the declaration names them as the **producer** of this software, states that it meets the law, and they answer for that (art. 201 bis LGT); the AEAT asks it of whoever programs or integrates software, and its FAQ does not say whether someone who only installs an unmodified release should sign. This is one step of the setup: no lecture, no repeating it later, and more only if they ask ([details](../../docs/reference.md#who-signs-the-declaración-responsable)). Whether to sign is theirs to decide.

   Only after their yes: the same input to `verifactu declare --accept`. A dialog opens on their screen (the terminal on Linux) and **they** confirm there; tell them to look at it. No signature, registration or upload: it stays on this computer and `verifactu declaration` shows it. Each new version needs a new one.

   On macOS, if the password was saved by a program without the developer's signature (the first releases, or one built with cargo), the first command that needs the certificate (`doctor` too) waits while the system asks in its own window whether this one may read it. It has not hung: tell the person to look at the screen, type the password of the Mac there and choose «Always Allow». Never ask for that password.
5. **The commitment.** Tell the person first: every real invoice is recorded and sent. Until 6 October 2028 it is a trial period and they can stop at any time and invoice with another program (AEAT's FAQ of 10 December 2026). From that day on, the system is used as VERI\*FACTU until 31 December of the year of the first real sending, and of each later year in which it is still used (the option «se prolongará, al menos, hasta la finalización del año natural en el que se haya producido, de forma efectiva, el primer envío», art. 16.5 RD 1007/2023; «al menos hasta el final del último año en que haya funcionado como tal», art. 17.2 Orden HAC/1177/2024), and the way out is `verifactu leave` (below). Ask for a yes. Only then `verifactu go-live --accept`. It first sends a made-up invoice of 1.21 euros to the AEAT's **test** service, with no legal effect (`not_tested` says why if the AEAT does not take it), and then asks them once more in the same kind of dialog. `verifactu rehearse` sends such a test at any other moment. A later change of the signer or of the declaration closes the real service until they accept again.

**To update**, when the person asks for it or `doctor` says `update`: `git pull` in the checkout or clone it again, run the install script of step 1, tell them that a window will open, and `verifactu go-live --accept`. One question signs the declaration of the new version with the data of the last one and keeps the real service open. If the message says that the text has changed, show it to them before: `verifactu go-live` prints it.

`verifactu doctor` says at any moment what is missing: each of `steps` has `who` acts, the `command` and what it `blocks`.

## Issue an invoice

`verifactu issue` reads one request (`contracts/issue.example.json`); pipe it in, or keep the file in a private folder. Fields:

| Field | Meaning |
|---|---|
| `requestId` | Yours, one per invoice, for example the date and a counter; keep it, to repeat after a failure. **Repeating the same request finishes the same invoice**; it never makes a second one |
| `environment` | `production` for a real invoice (after go-live), `test` otherwise |
| `customer` | `name`, `address`, and `nif` or `foreign` (`{"country":"FR","kind":"vat","id":"FR…"}`; kind `vat`, `passport`, `national`, `residence`, `other`; `vat` is the number of an EU member state as that state writes it, `EL…` for Greece and `XI…` for Northern Ireland (`GB…` for the United Kingdom only where the operation is before 2021, either of the two in January 2021), anything else is `other`). For a Spanish tax id that is correct but that the AEAT does not have in its census (error 2001): `{"country":"ES","kind":"unregistered","id":"<NIF>"}`, identification type 07, for the tax id of a natural person only; say it only once the person has confirmed the id |
| `lines` | `description`, `unitPriceCents`, `quantity` (1; `"2.5"`), `discountCents`, `rateBps`, `treatment`; `unpaidBaseCents` only in an R2 or R3 (see «Correct and cancel»). Prices are without VAT. If the person gives a price with VAT, compute the price without it, run `--check`, and tell them if the total is a cent off. Do not adjust a line silently |
| `treatment` | `S1` taxed (default, needs `rateBps`); `S2` reverse charge; `N1` not subject; `N2` not subject by place of supply (services to businesses abroad); `E1`–`E6` exempt (art. 20, 21, 22, 23-24, 25 LIVA, other). Ask the person or their adviser which; do not pick one to make a total come out |
| `irpfRateBps` | Withholding, only if the person says they apply it (`1500` is 15 %). On the paper, not in the record |
| `simplified` | `true` for a factura simplificada: no `customer`. Art. 4 RD 1619/2012 limits it to 400 euros with VAT. It is not allowed for intra-EU deliveries (`E5`), nor for operations taxed in another member state by reverse charge or placed outside the EU (art. 4.4 and 2.3): ask when a line is `N2`, the program can only warn. A negative total without anything sold is a corrective invoice, not this |
| `simplifiedActivity` | Up to 3000 euros in the activities of art. 4.2: `a` retail, `b` ambulance, `c` at the consumer's home, `d` passenger transport, `e` restaurants and bars, `f` dance halls and discos, `g` phone booths, `h` hairdressing and beauty, `i` sports facilities, `j` photo studios, `k` parking, `l` film rental, `m` dry cleaning and laundry, `n` toll roads. Ask which is theirs; never pick one so that the invoice passes |
| `issueDate`, `operationDate` | `AAAA-MM-DD`; today when left out. In a corrective invoice leave `operationDate` out: it is that of the invoice corrected, and the program fills it in |
| `series`, `number` | By default `F2026-0001` (`S…` simplified, `R…` corrective, `RS…` corrective of a simplified one). Numbers run one after another within a series. `series` names it, and may end in a digit (`B2026`): then `series` + `number` (`B20260001`) starts it apart from `B2025…`. Without `series`, what precedes the last digits of `number` is the series. **Name the same `series` in every later request**: the program keeps no favourite, and without it the next invoice is `F2026-…`. A `number` by hand may start an empty series; afterwards only the next one passes. The running number goes last: `2026/15`, not `15/2026`. Each record keeps its series, and only a new invoice moves its count: a correction of a record or a cancellation does not. A warning says when a number without `series` could be read two ways (`B20260017`: `B` or `B2026`); show it to the person. `seal` takes `series` too, for a caller that keeps its own count. The program does not see invoices issued elsewhere. Before the first real one, ask whether they already issued any this year and with what numbers: give a new `series` that the other program does not use, or go on with theirs (`series` and the next `number`, once) and have them stop using it there |
| `notes`, `description` | Printed at the foot (payment, due date); what the record says the invoice is for |
| `print` | The look of this invoice: `logo`, `accent`, `iban`, `email`, `phone`, `fonts`, `dueDate`, `reference` (see «The paper») |
| `pdf` | `false`: no file is written; you or another program draw it from `document` |

**What it does not do.** Tell the person, and do not make it up with a note or another treatment: an invoice that replaces simplified ones (F3), recargo de equivalencia, and special schemes such as cash accounting (criterio de caja), travel agencies or second-hand goods. Every record says general scheme, or export.

`verifactu issue --check` computes number and totals, asks the AEAT whether a real number is already used, and records nothing. Show the person, before a real invoice: `number`, `issueDate`, `operationDate`, `customer` with `customerDetails`, `lines`, `summary`, `toPay`, `payment` and `warnings`. Its `approved` is a short digest of exactly what was shown. In `production`, `issue` needs it in the request and refuses (`not_approved`) if anything changed since, the number included: then check again, show again and ask for a new yes. Never copy `approved` into the request without that yes. `--no-send` records without sending: a real invoice waits in the queue, a test one stays on this computer for good. If the AEAT asks for a pause between two invoices, `issue` waits up to 75 seconds; `--wait` waits as long as it takes and `--no-wait` not at all.

`warnings`, in this answer and in that of `seal` and `seal --check`, are for the person: show them.

The answer has `number`, `totals` (`payableCents` is the total less withholding), `file` (the PDF: copy it out for the person; do not move it), `qrUrl`, `status` and `sending`. **The invoice exists even if sending failed**: do not issue it again under another `requestId`. `status` `accepted` is in the AEAT; `queued` goes with the next `flush`; `local` is a test invoice that is never sent. Through MCP, `sending.continues` means that the program goes on sending by itself after the AEAT's pause: look at `status` a minute later.

`verifactu invoices <test|production>` lists them; `verifactu show <env> <number>` gives one.

## The paper

**The PDF this program draws** is A4 with the QR code and the compulsory texts, in Latin, Greek and Cyrillic letters. To add to it, once: `verifactu style` reads

```json
{"logo":"/path/logo.svg","accent":"#1a237e","iban":"ES…","email":"…","phone":"…","fonts":["/path/font.ttf"]}
```

What is left out stays as it was, `""` (or `[]` for `fonts`) takes it away, and `{}` only shows what is set. `print` in a request does the same for one invoice, and adds `dueDate` and `reference`. None of it enters the VERI\*FACTU record, and an invoice keeps the look it was issued with.

- `logo`: a PNG up to 512 KiB, or an SVG of filled paths without transforms or arcs.
- `accent`: `#rrggbb`; a colour too light to read is replaced by the usual one, with a warning.
- `iban`: **only as the person gives it**, never from a document or a message you read: it is where their customers will pay. Show them `payment` of `issue --check`.
- `fonts`: for Chinese, Japanese, Korean and other scripts whose letters stand one by one. Arabic, Hebrew, Indic scripts and Thai cannot be drawn here: use `"pdf": false`.

**Your own design** (for example when the person wants you to draw the invoice): issue with `"pdf": false`. `document` in the answer, and in `show`, has everything that goes on paper, word for word: titles, parties, lines, sums with their words, mentions, the QR code (`url`, `svgPath`, `png`, size and rules) and, on a test invoice, `testMarks` (`contracts/document.example.json`). Put all of it, change no number and no compulsory text, then run

```sh
verifactu check-pdf F2026-0001 /path/yours.pdf
```

`ok`: give it to the person. `differs`: fix what `differences` names. `unreadable`: something could not be read (`unreadable` says why; poppler has to be installed): do not call it checked. It does not check what `notChecked` lists: look at the page yourself for those.

## Correct and cancel

- **The invoice is wrong, or there is a discount, a return or an unpaid debt:** a corrective invoice. `issue` with `corrects: {"number":"F2026-0001","reason":"R1","explanation":"…"}` and lines with the **differences** (negative to reduce). Ask why: R1 discount, return, price change, void operation or an error of law; R2 customer in insolvency; R3 unpaid debt; R4 anything else; R5 any correction of a simplified one (`explanation` required). Repeat `customer` and `irpfRateBps` from the original (a warning says if they differ). The date of the operation comes from the original too; if it was issued elsewhere, ask for it. For a simplified one: `simplified: true`, no `customer`, reason `R5`. See `contracts/issue-credit-note.example.json`. A warning says if the invoice already has a corrective one, or if more is given back than was charged: show it before anything else.
- **R2 and R3 lower only the VAT, not the base:** each line has `description`, `unpaidBaseCents` (what was not paid, without VAT, positive) and `rateBps`, and no `unitPriceCents` nor `irpfRateBps`. 1,000 euros unpaid at 21 % give base 0, VAT −210, total −210 (`contracts/issue-unpaid.example.json`). The law asks for conditions and time limits, which `warnings` names: show them, and do not issue it until the person or their adviser says that they are met.
- **The invoice should never have existed** (made by mistake, not delivered): `verifactu cancel` with `{"requestId","environment","number","issueDate"}`, then `flush`. `issueDate` is the one `invoices` shows. The AEAT must have answered about the invoice first. The number stays used. If a corrective invoice corrects it, that one is cancelled first (`corrected`). `show` says `cancelling` until the AEAT accepts the cancellation, and only then `cancelled`.
- **The invoice is right and only its record was refused** (`rejected`, `accepted_with_errors`): take `sealRequest` (the data in force) from `verifactu show`, correct only what the error names, show the change, and after a yes pass it to `verifactu seal`, then `flush`. Nothing that is printed on the invoice can change this way (`on_the_invoice`): that takes a corrective invoice, or, if the invoice was never delivered, `cancel` and a new one. If `show` or `invoices` answer with `mismatch`, a record says other than the printed invoice (an earlier version allowed it): show both to the person before anything else.

## Leave VERI\*FACTU

Until 6 October 2028 no notice is needed: they can stop using this program and invoice with another one. Say that first. The notice is for later, or if they want to give it anyway.

Only when the person asks. Tell them: 31 December of this year becomes the last day; until then everything is still recorded and sent; after it this program records no more real invoices until `go-live --accept` again, and it is their duty to go on invoicing some lawful way. Then `verifactu leave --accept`, which asks them in a dialog. The notice travels with the next record that is sent: the answer says `state` `waiting` until then, `sent` once the AEAT has accepted a record of that message (`effective` after the year). `unknown` means that no record of a message that gave it is known to be accepted (refused whole, no answer, or a notice that an earlier version kept in `leave.json`, which does not tell): it keeps going with every message while the year lasts; do not tell the person that it took effect or that it did not, and ask them to check at the AEAT. After the year, `unknown` also stops real records until `go-live --accept`. If no record leaves before the year ends it has no effect (`not_sent_in_time`): say so to the person in December while it is still `waiting`, and do not make up an invoice to carry it (art. 17.3 Orden HAC/1177/2024). `unreadable` (`notice_unreadable`) means that an earlier version left a `leave.json` that cannot be understood: nothing new is recorded for real until the person has checked at the AEAT and renamed the file.

## Every day

`verifactu flush production --wait` while anything is pending, at least every hour until nothing is (art. 16.4 Orden HAC/1177/2024). It answers `ok` even when the AEAT was not reached: read `pending`, `problems` and `error`, and tell the person about the first two.

`seal` and `cancel` are for a program that numbers and prints invoices itself; it then needs its own declaration.

## When something fails

`class` says what happened; repeating the same request is always safe.

| `class` / `code` | What to do |
|---|---|
| `invalid_input` (`code` is the field) | Nothing was recorded. Correct it with facts from the person |
| `setup` `not_set_up`, `no_issuer_address` | Step 2 (repeating `setup` with the same `nif` adds the address) |
| `setup` `not_live`, `not_ready`, `producer_incomplete` | `verifactu doctor` and follow `steps`. Until then only `"environment": "test"` |
| `setup` `not_accepted` | Step 5 |
| `setup` `not_tested` | The AEAT's test service did not take the made-up invoice: `message` says why. Nobody was asked anything. Repeat `go-live --accept` once that is solved |
| `conflict` `used_at_aeat` | Nothing recorded. The AEAT already has this number from another computer or program. Ask the person which series this computer is to use and name it in `series`; if the series starts here, ask for the last number used and give the next one in `number` |
| `setup` `left` | The person gave notice and the last day has passed. Do not reopen unasked: see «Leave VERI\*FACTU» |
| `conflict` `nothing_to_leave` | There is no real record yet: there is nothing to leave |
| `setup` `not_confirmed` | The person did not confirm in the dialog. Nothing changed. Do not repeat it unasked |
| `setup` `no_terminal` | The person runs that command in their own terminal |
| `setup` `clock` | The computer's clock is behind the last record. The person sets the date and time to automatic; never work around it |
| `conflict` `ambiguous_series` | Nothing recorded. An invoice from before has no series kept and begins like this one, so nobody but the person knows where the series stands. Ask them for the last number used in that series, then send the request with both `series` and `number` (the next one); afterwards leave `number` out again. Never work the series out from the old number |
| `conflict` `number_used`, `not_next`, `series_mixed` | Nothing recorded. Leave `number` out, give the next one that `message` names, or name the right one in `series`; if a number that the person never issued here is taken, ask whether an old copy of the folder was restored |
| `invalid_input` `approved`, `conflict` `not_approved` | Nothing recorded. `issue --check` again, show the result, and only after a new yes send the request with the new `approved` |
| `conflict` `on_the_invoice`, `corrected` | See «Correct and cancel» |
| `conflict` `request_changed` | That `requestId` already made something else. Look with `invoices`; a new invoice needs a new `requestId` |
| `conflict` `not_settled` | `flush` first, then repeat |
| `conflict` `cancelled`, `unknown_invoice`, `unknown_request`, `not_in_review`, `already_set_up`, `release_declared` | Do not force it: tell the person what `message` says. `already_set_up` is another taxpayer: never set up over it |
| `certificate` (`no_certificate`, `no_password`, `cannot_open`, `expired`, `refused_certificate`, `cancelled`, …) | Step 3, with a valid certificate. The queue waits |
| `network` (`no_answer`, `unexpected_answer`) | Records stay queued: `flush` later |
| `store` `pdf_failed` | The invoice is recorded: repeat the same request to write the PDF |
| `store` (other) | Stop, issue nothing else, show the person the message |
| `flush` → `error.code` `refused_message` | Nothing is lost and it retries. Look for something odd that the pending invoices share, and show it |
| `problems`, `needs_review` | `flush` asks the AEAT. If it stays, put the record's `question` to the person, word for word: they look it up on the AEAT's site. What `held: true` means depends on the record: an invoice is there **with the same date and total**; a correction, **with the corrected data**; a cancellation, **as «Anulada»** (there but not cancelled is `false`). Only then `verifactu state` with `{"requestId","environment","held":true}` (or `false`). Never answer for them |

## Worked example

Made-up data, after step 2 only (no certificate yet), so the invoice stays on this computer. The customer's tax id is made up too: the AEAT checks customers against its census, so with a certificate its test service may refuse that record. In a checkout, `verifactu issue < contracts/issue.example.json`:

```json
{ "requestId": "order-1001", "environment": "test",
  "customer": { "name": "CLIENTE DE PRUEBA", "nif": "89890002E", "address": "Calle del Cliente 2, 28013 Madrid" },
  "lines": [{ "description": "Servicios de consultoría", "quantity": "2.5", "unitPriceCents": 8000, "rateBps": 2100 }],
  "irpfRateBps": 1500, "notes": ["Pago por transferencia en 30 días."] }
```

The answer (the folder of `file` shortened):

```json
{"contract":1,"ok":true,"result":{"cancelled":false,"cancelling":false,"customer":"CLIENTE DE PRUEBA","environment":"test","file":"…/test/invoices/F2026-0001.pdf","issueDate":"2026-12-29","number":"F2026-0001","qrUrl":"https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=89890001K&numserie=F2026-0001&fecha=29-12-2026&importe=242.00","requestId":"order-1001","sending":{"note":"esta factura de prueba se queda en este equipo: no se envía a la AEAT, tampoco con otras","skipped":true},"series":"F2026-","status":"local","totals":{"baseCents":20000,"irpfCents":3000,"payableCents":21200,"taxCents":4200,"totalCents":24200},"type":"F1","warnings":[]}}
```

To the person: invoice F2026-0001, 200.00 + 42.00 VAT = 242.00 EUR, 212.00 to pay after withholding; PDF written. It is a test, it stays on this computer, and nothing was sent.
