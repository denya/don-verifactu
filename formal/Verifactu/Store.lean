import Verifactu.Queue

/-!
# Dual-environment isolation and seal idempotency / conflict rules

Legal and technical sources:
- Orden HAC/1177/2024, arts. 7.c and 7.d (single chain per installation across all series and
  operations; test and production environments never share a chain).
- Contract 1 (`verifactu seal`): `seal` is idempotent by `requestId`, refuses a changed request
  with the same `requestId`, and refuses a reused invoice number for a new (non-correcting) `Alta`.
-/

namespace Verifactu.Store

open Verifactu.Queue

/-- Target AEAT environment. Test and production never share a chain.
    Source: Orden HAC/1177/2024, arts. 7.c, 7.d. -/
inductive Environment where
  | test
  | production
deriving DecidableEq, Repr

/-- Installation store holding completely separate journals for `test` and `production`. -/
structure Store where
  test       : Journal
  production : Journal
deriving DecidableEq, Repr

/-- Initial empty store. -/
def Store.empty : Store :=
  { test := Journal.empty, production := Journal.empty }

/-- Project the journal of one environment. -/
def Store.journal (s : Store) : Environment → Journal
  | .test => s.test
  | .production => s.production

/-- Update only the journal of the targeted environment. -/
def Store.setJournal (s : Store) (env : Environment) (j : Journal) : Store :=
  match env with
  | .test => { s with test := j }
  | .production => { s with production := j }

/-- Theorem (Orden HAC/1177/2024, arts. 7.c, 7.d):
    Any operation on `test` leaves the `production` journal and chain completely untouched. -/
theorem test_never_affects_production (s : Store) (j' : Journal) :
    (s.setJournal .test j').production = s.production := rfl

/-- Theorem (Orden HAC/1177/2024, arts. 7.c, 7.d):
    Any operation on `production` leaves the `test` journal and chain completely untouched. -/
theorem production_never_affects_test (s : Store) (j' : Journal) :
    (s.setJournal .production j').test = s.test := rfl

/-- Generalised isolation: updating environment `e₁` never changes environment `e₂` when `e₁ ≠ e₂`. -/
theorem environments_isolated (s : Store) (e₁ e₂ : Environment) (j' : Journal) (hne : e₁ ≠ e₂) :
    (s.setJournal e₁ j').journal e₂ = s.journal e₂ := by
  cases e₁ <;> cases e₂ <;> first | exact absurd rfl hne | rfl

/-! ### Seal idempotency and conflict rules -/

/-- Abstract seal request for a new (non-correcting) `Alta`. -/
structure SealReq where
  requestId     : String
  requestSha256 : String
  issuer        : String
  number        : String
  issueDate     : String
  sealedAt      : Int
  hash          : String
  xml           : String
deriving DecidableEq, Repr

/-- Outcome of `sealNewAlta`: either an existing entry (idempotent replay), a newly appended
    record, or a conflict refusal leaving the journal unchanged. -/
inductive SealOutcome where
  | existing (entry : Entry)
  | appended (entry : Entry) (journal : Journal)
  | conflictRequestChanged
  | conflictNumberUsed
deriving DecidableEq, Repr

/-- Build the newly sealed `Entry` for `req` at sequence number `seq`. -/
def mkNewEntry (seq : Nat) (req : SealReq) : Entry :=
  { record :=
      { seq := seq
        requestId := req.requestId
        requestSha256 := req.requestSha256
        operation := .alta
        issuer := req.issuer
        number := req.number
        issueDate := req.issueDate
        sealedAt := req.sealedAt
        hash := req.hash
        xml := req.xml }
    status := .queued
    prior := .queued
    csv := none
    code := none
    message := none
    stated := false }

/-- Pure decision logic of `seal` for a new (non-correcting) `Alta`:
    1. If `requestId` already exists with the same `requestSha256`, return the existing entry
       without modifying the journal (idempotency).
    2. If `requestId` already exists with a different `requestSha256`, refuse (`request_changed`).
    3. If any entry already has the same invoice `number`, refuse (`number_used`).
    4. Otherwise append the new sealed record to the journal. -/
def sealNewAlta (j : Journal) (req : SealReq) : SealOutcome :=
  match j.entries.find? (fun e => e.record.requestId == req.requestId) with
  | some e =>
    if e.record.requestSha256 == req.requestSha256 then
      .existing e
    else
      .conflictRequestChanged
  | none =>
    if j.entries.any (fun e => e.record.number == req.number) then
      .conflictNumberUsed
    else
      let e := mkNewEntry j.entries.length req
      .appended e { j with entries := j.entries ++ [e] }

/-- Theorem (Contract 1 idempotency):
    After `sealNewAlta j req` appends a record yielding `j'`, repeating the exact same `req`
    returns `.existing entry` (no duplicate record is added and `j'` is unchanged). -/
theorem seal_idempotent {j j' : Journal} {req : SealReq} {entry : Entry}
    (h : sealNewAlta j req = .appended entry j') :
    sealNewAlta j' req = .existing entry := by
  unfold sealNewAlta at h
  cases hfind : j.entries.find? (fun e => e.record.requestId == req.requestId) with
  | some _ =>
    rw [hfind] at h; dsimp only at h; split at h <;> cases h
  | none =>
    rw [hfind] at h; dsimp only at h
    split at h
    · cases h
    · injection h with he hj
      subst he; subst hj
      simp [sealNewAlta, List.find?_append, hfind, mkNewEntry]

/-- Theorem (Contract 1 conflict on changed request):
    After `sealNewAlta j req` appends a record yielding `j'`, submitting another request `req'`
    with the same `requestId` but a different `requestSha256` is refused with `.conflictRequestChanged`. -/
theorem seal_refuses_changed_request {j j' : Journal} {req req' : SealReq} {entry : Entry}
    (h : sealNewAlta j req = .appended entry j')
    (hid : req'.requestId = req.requestId)
    (hdiff : req'.requestSha256 ≠ req.requestSha256) :
    sealNewAlta j' req' = .conflictRequestChanged := by
  unfold sealNewAlta at h
  cases hfind : j.entries.find? (fun e => e.record.requestId == req.requestId) with
  | some _ =>
    rw [hfind] at h; dsimp only at h; split at h <;> cases h
  | none =>
    rw [hfind] at h; dsimp only at h
    split at h
    · cases h
    · injection h with he hj
      subst he; subst hj
      have hne : (req.requestSha256 == req'.requestSha256) = false :=
        beq_eq_false_iff_ne.mpr (Ne.symm hdiff)
      simp [sealNewAlta, hid, List.find?_append, hfind, mkNewEntry, hne]

/-- Theorem (Contract 1 conflict on reused invoice number):
    After `sealNewAlta j req` appends a record yielding `j'`, submitting a fresh `requestId`
    with the same invoice `number` (not already in `j`) is refused with `.conflictNumberUsed`. -/
theorem seal_refuses_reused_number {j j' : Journal} {req req' : SealReq} {entry : Entry}
    (h : sealNewAlta j req = .appended entry j')
    (hfresh : j.entries.find? (fun e => e.record.requestId == req'.requestId) = none)
    (hdiffId : req'.requestId ≠ req.requestId)
    (hsameNum : req'.number = req.number) :
    sealNewAlta j' req' = .conflictNumberUsed := by
  unfold sealNewAlta at h
  cases hfind : j.entries.find? (fun e => e.record.requestId == req.requestId) with
  | some _ =>
    rw [hfind] at h; dsimp only at h; split at h <;> cases h
  | none =>
    rw [hfind] at h; dsimp only at h
    split at h
    · cases h
    · injection h with he hj
      subst he; subst hj
      have hneId : (req.requestId == req'.requestId) = false :=
        beq_eq_false_iff_ne.mpr (Ne.symm hdiffId)
      simp [sealNewAlta, List.find?_append, hfresh, mkNewEntry, hneId, List.any_append, hsameNum]

end Verifactu.Store
