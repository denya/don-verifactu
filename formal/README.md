# Formal verification (`formal/`)

Lean 4 model (core Lean `v4.37.1`, no Mathlib, no external dependencies) of the VERI\*FACTU legal and protocol rules, paired with an executable Lean oracle that cross-checks the real Rust implementation (`verifactu-core` and `verifactu`).

Kani (`core/src/proofs.rs`) stays in place for low-level properties of the Rust code itself (money arithmetic, 21 % tax tolerance, calendar dates 1970–9999, NIF parsing). Lean covers what Kani does not: canonical hash-text unambiguity, hash-chain tamper detection across arbitrary lengths, dual-environment isolation, seal idempotency and conflict rules, queue invariants over arbitrary event traces, and the production admission gate.

## 1. Proved about the model (in Lean 4)

Every theorem in `Verifactu.*` is machine-checked with zero `sorry`, zero custom `axiom`, zero `unsafe`, and zero `partial` (enforced by `formal/scripts/check-axioms.sh`, which restricts all axioms to Lean's standard `propext`, `Classical.choice`, and `Quot.sound`).

| Module | Legal / technical source | Proved theorems |
|---|---|---|
| `Verifactu/Hash.lean` | Orden HAC/1177/2024 arts. 6.a, 13; AEAT hash spec v0.1.2 §§2.1–2.2 | `alta_canonical_injective`, `cancel_canonical_injective` (two valid records with the same canonical text have identical hashed fields); `alta_cancel_canonical_disjoint` (Alta and Cancel never collide); `unrestricted_fields_collide` (counterexample showing why `'&'` must be excluded) |
| `Verifactu/Chain.lean` | RD 1007/2023 art. 16; Orden HAC/1177/2024 arts. 6.a, 7.a, 7.b, 13 | `verifyChain_iff` (executable verifier matches specification); `chain_unique_by_tip` (under explicit `CollisionFree H` and `NonEmptyDigest H` hypotheses — never axioms — two valid chains with the same tip digest are identical); `modify_detected_or_collision`, `remove_detected_or_collision`, `insert_detected_or_collision`, `reorder_detected_or_collision`, `local_modify_detected_or_collision` |
| `Verifactu/Queue.lean` | Orden HAC/1177/2024 arts. 4.d, 16.1, 16.2, 16.4 | Over every reachable sequence of events (`Sealed`, `Sending`, `Failed`, `SetAside`, `Looked`, `Stated`, `Answered`): `no_record_lost`, `sealed_bytes_immutable`, `no_ungrounded_acceptance` (no `Accepted` / `AcceptedWithErrors` without an AEAT answer or a person's `Stated` event, with `stated = false` guaranteeing an AEAT answer), `seq_matches_index`, `batch_strictly_ordered`, `batch_fifo_when_normal` |
| `Verifactu/Store.lean` | Orden HAC/1177/2024 arts. 7.c, 7.d; Contract 1 | `test_never_affects_production`, `production_never_affects_test`, `environments_isolated`; `seal_idempotent`, `seal_refuses_changed_request`, `seal_refuses_reused_number` |
| `Verifactu/GoLive.lean` | RD 1007/2023 arts. 13.2, 16.5; Orden HAC/1177/2024 arts. 15.1, 17.2 | `production_admits_iff` (production admits a record iff declaration is complete for this version and `live = some currentVersion`); `goLive_requires_all_three` (complete declaration, AEAT-accepted non-stated test for this version, explicit `--accept`); `person_statement_never_satisfies_test`; `upgrade_closes_production` |

## 2. Checked between model and program (differential testing)

`formal/Oracle/Main.lean` compiles to a native Lean 4 executable (`verifactu-oracle`, using a pure Lean FIPS 180-4 SHA-256 in `Oracle/Sha256.lean` that is never imported by `Verifactu.*`). `agent/src/oracle_diff.rs` runs both the real Rust code and `verifactu-oracle` on:

- The AEAT's three official hash vectors (`V1`, `V2`, `V3`, plus boundary whitespace trimming) and 300 generated `Alta` and `Cancel` cases (comparing both canonical string and SHA-256 digest).
- 25 generated mixed `Alta`/`Cancel` chains sealed through `verifactu-core` and verified by `seal::verify`, together with tampered variants (modify, remove first, remove middle, insert, reorder).
- 28 multi-step queue traces (lost answers, retries, `NeedsReview` -> `Looked` / `Stated`, unreadable-record halving, set-aside, 3rd-refused rotation, certificate refusal, plus 25 deterministic randomized traces) comparing `Journal` state and next-batch selection.
- 5 negative controls that mutate Rust outputs or feed forbidden transitions and verify that the differential harness catches every mismatch.

## 3. Not provable

Formal proofs and differential tests cannot establish:

- That our reading of RD 1007/2023, Orden HAC/1177/2024, or the AEAT technical documents matches the AEAT's legal or operational interpretation.
- That the AEAT's live or test servers will accept any message or certificate.
- Cryptographic assumptions (SHA-256 collision resistance is an explicit hypothesis in every chain theorem, not proved or axiomatised).
- The correctness of TLS, `ureq`, `rustls`, the macOS Keychain, the operating system, the filesystem, hardware, or the Rust and Lean compilers.
- Manual tampering with `config.json` or the disk outside the program's state transitions.

## Running locally

```sh
# Build proofs and verify no sorry / extra axioms
./formal/scripts/check-axioms.sh

# Build Lean oracle and run Rust <-> Lean differential tests (including negative controls)
./formal/scripts/diff-test.sh
```

Set `LEAN_BIN` if `lake` and `lean` are not already on `PATH`.

## Note on Charon / Aeneas translation

We evaluated whether Charon + Aeneas can translate `verifactu-core`'s pure functions directly to Lean 4 and decided **not** to use it here:

- The functions in `verifactu-core` that define hashing, canonicalisation, and XML/text validation (`chain.rs`, `text.rs`, `record.rs`, `time.rs`, `money.rs`) rely heavily on `String`, `format!`, `fmt::Display`, iterator combinators (`.try_fold`, `.map`, `.any`, `.chars().count()`), and the external `sha2` crate. In Charon/Aeneas, formatting macros and higher-order iterator chains either fail extraction or emit unproved Lean axioms (which would violate our zero-extra-axioms gate).
- The small arithmetic subset that would translate cleanly (`Rate::matches`, `Date::days`, `Date::from_days`) is already verified directly on the real Rust code by Kani in `core/src/proofs.rs`.
- Pairing a clean, dependency-free Lean 4 model with Kani and a Rust-vs-Lean differential oracle gives strong coverage of both the code and the protocol without adding an unstable nightly-rustc/OCaml/Mathlib toolchain to CI.
