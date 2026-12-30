# The Lean model

A model, in core Lean 4 (4.37.1, no Mathlib), of the part of the program where a mistake is hard to see in a test: the chain of records, the queue, the numbering, and the way in and out of the real service. It comes with theorems, and with a program (`verifactu-oracle`) that runs the model so that tests can compare it with the Rust code.

[TRACEABILITY.md](TRACEABILITY.md) has one row for each requirement of the norms, from the article to the test, the proof where there is one, and the code. Most rows have no proof, and some have nothing: they say so.

**This does not show that the program complies with the law.** It shows that a model has certain properties, and that the program did the same as the model in the steps that were tried.

## What is proved, about the model

`statements.txt` holds the exact statement of each theorem. In short:

| File | What |
|---|---|
| `Hash.lean` | Two records that differ in a hashed field never give the same text to hash, nor does an invoice give that of a cancellation. If a field could hold `&`, they could: a counterexample says so |
| `Chain.lean` | `verify` finds nothing exactly when every link is right. If two chains end in the same hash, the hashed fields of all their records are equal, or two of the texts hashed in them collide. Two limits are proved too: whoever redoes the end of the chain is not noticed, and what is not hashed can change |
| `Series.lean` | A number given by `issue` is the next of its series, or opens it; if every invoice keeps its series, there is no gap and no number twice. An invoice that keeps no series (of an earlier version, or whose number does not end in digits) counts nowhere: a series that its number begins with goes on only with a number that the person gives together with the series, after those of the series that are there, and by itself again from then on |
| `Queue.lean` | For everything that can happen from an empty journal, with a stop of the program at any step: records stay as they were sealed; messages carry what was sealed, in order, at most 1000; none overtakes an older one, except after a message that the AEAT could not read; the pause is kept; what is settled stays settled; a record counts as held by the AEAT only if an answer, a look-up or a person said so |
| `Sealed.lean` | The chain verifies at any moment; a request seals once; a number belongs to one invoice; no record follows an accepted cancellation; times do not go back |
| `Installation.lean` | Every real record went in with a declaration for that version, an accepted test of it, and a yes to both. After a notice to leave that went out, nothing real after its year without a new yes |

The accepted test and the yes are safeguards of this program: no norm that we know of asks for them. `Installation.lean` and `Journal.lean` say which rule is law and which is ours.

## What is tested: that the program does what the model does

`agent/src/tests/model.rs` lets the real functions and the model take the same steps, and compares the whole state after each: records, statuses, the next message, notices, gates. The steps are random, with fixed seeds; each test also fails if a kind of case on its list never came up. The answers of the AEAT are made up from its schemas.

To see whether these tests notice anything, `scripts/mutations.py` breaks the program in 31 ways, one at a time. On 29 December 2026 all 31 were noticed. At first two were not (`restart` and `settled`), and the steps that show them were added.

| Change | What it breaks | Tests that fail |
|---|---|---|
| `reverse` | the newest record goes first | 5 |
| `stated` | a person's word counts as an accepted test | 5 |
| `dup` | «duplicate» counts as accepted | 5 |
| `zero_wait` | the pause of the AEAT is ignored | 5 |
| `xml` | sending loses the sealed bytes | 5 |
| `split` | a message is divided by three | 5 |
| `link` | the link to the record before is not checked | 1 |
| `trim` | the hashed text keeps the blanks of the number | 1 |
| `acceptlost` | a message without an answer counts as accepted | 5 |
| `line_op` | an answer about another operation counts | 5 |
| `line_ref` | an answer with another reference counts | 5 |
| `contradiction` | of two answers that differ the first one counts | 5 |
| `prior` | a refusal hides that an earlier message may have arrived | 5 |
| `lookup` | any digest that the AEAT holds counts as ours | 4 |
| `late` | a message sent again does not say that it is late | 4 |
| `aside` | three records in a row are set aside, not two | 1 |
| `review` | an invoice is corrected before its last record is settled | 5 |
| `cancelled` | a cancelled invoice gets another record | 2 |
| `repeat` | a request with other data gets the old record | 6 |
| `clock` | a clock ten minutes behind is let through | 4 |
| `digest` | the yes outlives the declaration that it was given to | 2 |
| `version` | a test of another version opens the real service | 2 |
| `year` | nothing is recorded in the last year itself | 2 |
| `unsent` | a notice that never left closes the real service | 2 |
| `restart` | a new yes forgets the notice of this year | 2 |
| `next` | a number skips one | 2 |
| `follow` | a number by hand need not follow | 2 |
| `guess` | a series goes on by itself after an old invoice that begins like it | 2 |
| `alone` | after such an invoice a number is taken without its series | 2 |
| `back` | after such an invoice a number may go back | 1 |
| `settled` | a later invoice of the series does not settle it | 2 |

The comparison also found a mistake in the program: if a person said what the AEAT holds while the program was asking the AEAT the same, the program settled the record a second time. It is corrected, with a test. A theorem found another: with an old invoice that keeps no series in the way, a person could give a number at or before the last one of the series (`B05` after `B5`). That is refused now, with a test.

## What none of this covers

- Test invoices that stay on this computer (`status` `local`), added after the model. Only the test environment has them, and `a_test_invoice_that_is_to_stay_never_leaves` covers them.
- Whether our reading of the norms is right.
- What the AEAT does. Its test service has accepted a few invoices, one of them corrective (29 and 30 December 2026).
- Every step that was not tried. The comparison is a test, not a proof about the Rust code. Only the four [Kani](../core/src/proofs.rs) proofs are about the code itself.
- The content of the declaration, of the XML and of the PDF: there are Rust tests for them. The warnings of `issue`, and which sort of invoice may go in which series, are tested in Rust as well.
- The notice to leave that an earlier version kept in `leave.json`: taking it into the journal is tested in Rust (`agent/src/tests/upgrade.rs`), not modelled. Nor are the windows, MCP and the installers.
- Files changed by hand, and a disk that loses what it said it had written. The model takes a line of the journal as written whole or not at all, and one sender at a time.
- Who presses the button: the program cannot tell a person from another program in their session.
- A clock set back a whole year: the theorem on leaving takes it that years do not go back.
- SHA-256, TLS, the certificate, the operating system, the compilers, Lean itself. The theorems on the chain do not assume that SHA-256 has no collisions: they say where one would be.
- Blanks: the model trims the four of ASCII, the program all those of Unicode. The program takes no others in a hashed field.

## What the CI checks

- `scripts/toolchain.sh` downloads Lean and compares its SHA-256 with the one written there.
- `scripts/check-proofs.sh` fails if any declaration, theorem or not, rests on `sorry` or on an axiom other than `propext`, `Classical.choice` and `Quot.sound`; and if a listed theorem, or a definition that it speaks of, is not the one in `statements.txt`. After a change that is meant, `UPDATE=1 ./formal/scripts/check-proofs.sh` writes the file again: read its diff.
- `scripts/diff-test.sh` fails unless all eight tests ran and each compared something.
- `scripts/traceability.py` fails if a quote is not in the text of the norm (`law/`), if an article has no row, or if a test, theorem or symbol does not exist.

`LEAN_BIN` names the folder of `lake` and `lean`, if they are neither on the `PATH` nor put there by `toolchain.sh`.

## Other ways

Charon and Aeneas translate Rust to Lean, so that theorems speak of the code itself. We have not tried them here.

[lean-ley-espanola](https://github.com/PabloPC05/lean-ley-espanola) (Apache-2.0) writes RD 1007/2023 itself in Lean, article by article; it is about the norm, not about a program. We read its file on this decree (commit `0098f40`) and took nothing from it. We found no contradiction with our reading, and three points worth knowing:

- It takes art. 16.1 to the letter: a system that does not send «de forma continuada, segura, correcta, íntegra, automática, consecutiva, instantánea y fehaciente» is not a VERI\*FACTU system. This program sends when `flush` is run, and nothing runs it by itself; so our rows for arts. 8.1 and 16.1 say «partly».
- It shows with examples, as we prove in general, that the end of the chain can be redone without a trace. It counts on the log of events and on what the AEAT already holds to show it; a VERI\*FACTU system has only the second.
- It reads the time for keeping records (art. 8.2.c) as the four years of art. 66 LGT, and says that this is open to doubt. This program counts no years: it deletes nothing.
