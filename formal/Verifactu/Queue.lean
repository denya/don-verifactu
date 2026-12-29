/-!
# Queue and delivery state machine for VERI*FACTU

Legal and technical sources:
- Orden HAC/1177/2024, art. 4.d (handling AEAT answers record-by-record, consulting on duplicates,
  recording person-verified status).
- Orden HAC/1177/2024, art. 16.1 (sending billing records in generation order).
- Orden HAC/1177/2024, art. 16.2 (at most 1000 records per message; honouring `TiempoEsperaEnvio`).
- Orden HAC/1177/2024, art. 16.4 (incidents and retries).

This module models the journal event log and queue selection, and proves over every reachable
sequence of events (lost answers, crashes, duplicates, refusals, unreadable-record set-aside,
consultations, and person statements):
1. No sealed record is ever lost (`no_record_lost`).
2. A sealed record's bytes (fields, XML, hash) never change (`sealed_bytes_immutable`).
3. No record is ever reported accepted or accepted-with-errors without an AEAT answer (`Answered`
   or `Looked`) or a person's word (`Stated`), and `stated = false` guarantees an AEAT answer
   (`no_ungrounded_acceptance`).
4. Sending follows generation order (`seq`), taking the earliest pending records up to `batch`,
   apart from the documented rotation after `MAX_SET_ASIDE` consecutive unreadable records
   (`batch_strictly_ordered`, `batch_fifo_when_normal`).
-/

namespace Verifactu.Queue

/-- Maximum records per SOAP submission (Orden HAC/1177/2024, art. 16.2). -/
def MAX_RECORDS : Nat := 1000

/-- Consecutive unreadable lone records set aside before switching to rotation mode
    so a systemic fault does not drain the queue. -/
def MAX_SET_ASIDE : Nat := 2

/-- Record operation kind (Orden HAC/1177/2024, arts. 10 and 11). -/
inductive Operation where
  | alta
  | cancel
deriving DecidableEq, Repr

/-- Delivery status of a sealed record in the journal. -/
inductive Status where
  | queued
  | unknown
  | accepted
  | acceptedWithErrors
  | rejected
  | needsReview
deriving DecidableEq, Repr

/-- Whether a record is still awaiting delivery or an answer from the AEAT. -/
def Status.isPending : Status → Bool
  | .queued | .unknown => true
  | _ => false

/-- Whether a status reports acceptance by the AEAT (or person verification). -/
def Status.isAccepted : Status → Bool
  | .accepted | .acceptedWithErrors => true
  | _ => false

/-- Immutable sealed record data written once to the journal. -/
structure SealedRecord where
  seq           : Nat
  requestId     : String
  requestSha256 : String
  operation     : Operation
  issuer        : String
  number        : String
  issueDate     : String
  sealedAt      : Int
  hash          : String
  xml           : String
deriving DecidableEq, Repr

/-- Per-record outcome reported by an AEAT answer, consultation, set-aside, or person. -/
structure RecordResult where
  seq     : Nat
  status  : Status
  code    : Option String
  message : Option String
deriving DecidableEq, Repr

/-- One journal entry: immutable sealed record plus mutable delivery metadata. -/
structure Entry where
  record  : SealedRecord
  status  : Status
  prior   : Status
  csv     : Option String
  code    : Option String
  message : Option String
  stated  : Bool
deriving DecidableEq, Repr

/-- Events appended to the journal (append-only log). -/
inductive Event where
  | sealed   (record : SealedRecord)
  | sending  (ts : Int) (records : List Nat) (incident : Bool)
  | failed   (ts : Int) (code : String) (detail : String)
  | setAside (ts : Int) (answerSha : String) (result : RecordResult)
  | stated   (ts : Int) (result : RecordResult)
  | looked   (ts : Int) (answerSha : String) (result : RecordResult)
  | answered (ts : Int) (waitSeconds : Int) (csv : Option String) (answerSha : String) (results : List RecordResult)
deriving DecidableEq, Repr

/-- State of one environment's journal. -/
structure Journal where
  entries     : List Entry
  lastSent    : Option Int
  waitSeconds : Int
  batch       : Nat
  lastMessage : List Nat
  setAside    : Nat
  refused     : Option Nat
deriving DecidableEq, Repr

/-- Initial empty journal. -/
def Journal.empty : Journal :=
  { entries := []
    lastSent := none
    waitSeconds := 60
    batch := MAX_RECORDS
    lastMessage := []
    setAside := 0
    refused := none }

/-- Update entry at index `seq` if it exists; returns `none` if out of bounds. -/
def updateAt (entries : List Entry) (seq : Nat) (f : Entry → Entry) : Option (List Entry) :=
  match entries, seq with
  | [], _ => none
  | e :: es, 0 => some (f e :: es)
  | e :: es, n + 1 => (updateAt es n f).map (e :: ·)

/-- Apply a list of `seq` updates in sequence. -/
def updateMany (entries : List Entry) (seqs : List Nat) (f : Entry → Entry) : Option (List Entry) :=
  seqs.foldlM (fun es seq => updateAt es seq f) entries

/-- Apply `RecordResult` to an entry (setting `stated := false`). -/
def takeResult (entries : List Entry) (r : RecordResult) : Option (List Entry) :=
  updateAt entries r.seq fun e =>
    { e with status := r.status, code := r.code, message := r.message, stated := false }

/-- Apply `Answered` results, preserving CSV for accepted records. -/
def applyAnsweredResults (entries : List Entry) (csv : Option String) (results : List RecordResult) :
    Option (List Entry) :=
  results.foldlM (fun es r =>
    updateAt es r.seq fun e =>
      let csv' := if r.status.isAccepted then csv else e.csv
      { e with status := r.status, code := r.code, message := r.message, csv := csv', stated := false })
    entries

/-- Failure codes where the AEAT rejected the entire message without accepting any record. -/
def isWholeMessageRefusal (code : String) : Bool :=
  code == "unreadable_record" || code == "refused_message" || code == "refused_certificate"

/-- Deterministic event application function (pure state transition). -/
def applyEvent (j : Journal) (ev : Event) : Option Journal :=
  match ev with
  | .sealed r =>
    if r.seq == j.entries.length then
      let entry : Entry :=
        { record := r, status := .queued, prior := .queued,
          csv := none, code := none, message := none, stated := false }
      some { j with entries := j.entries ++ [entry] }
    else
      none
  | .sending atTime records _ =>
    match updateMany j.entries records (fun e => { e with prior := e.status, status := .unknown }) with
    | none => none
    | some es => some { j with entries := es, lastSent := some atTime, lastMessage := records }
  | .failed _ code _ =>
    let batch' := if code == "unreadable_record" then (j.lastMessage.length + 1) / 2 else j.batch
    let refused' :=
      match j.lastMessage, code == "refused_message" with
      | [seq], true => some seq
      | _, _ => j.refused
    if isWholeMessageRefusal code then
      match updateMany j.entries j.lastMessage (fun e => { e with status := e.prior }) with
      | none => none
      | some es => some { j with entries := es, batch := batch', refused := refused' }
    else
      some { j with batch := batch', refused := refused' }
  | .setAside _ _ r =>
    match takeResult j.entries r with
    | none => none
    | some es => some { j with entries := es, batch := MAX_RECORDS, setAside := j.setAside + 1 }
  | .looked _ _ r =>
    match takeResult j.entries r with
    | none => none
    | some es => some { j with entries := es }
  | .stated _ r =>
    match takeResult j.entries r with
    | none => none
    | some es =>
      match updateAt es r.seq (fun e => { e with stated := true }) with
      | none => none
      | some es' => some { j with entries := es' }
  | .answered _ waitSecs csv _ results =>
    match applyAnsweredResults j.entries csv results with
    | none => none
    | some es =>
      some { j with
        entries := es
        waitSeconds := waitSecs
        batch := MAX_RECORDS
        setAside := 0
        refused := none }

/-- Protocol well-formedness rules for an event emitted by the sender / CLI:
    - `sending` only sends currently pending records (and at most `MAX_RECORDS`).
    - `setAside` only records `needsReview` or `rejected` (never `accepted` or `acceptedWithErrors`).
    - `stated` only settles a `needsReview` record as `accepted` or `rejected`. -/
def ValidEvent (j : Journal) : Event → Prop
  | .sealed r => r.seq = j.entries.length
  | .sending _ records _ =>
      records.length ≤ MAX_RECORDS ∧
      ∀ seq ∈ records, ∃ h : seq < j.entries.length, (j.entries[seq]'h).status.isPending = true
  | .failed _ _ _ => True
  | .setAside _ _ r => r.status = .needsReview ∨ r.status = .rejected
  | .looked _ _ _ => True
  | .stated _ r =>
      (∃ h : r.seq < j.entries.length, (j.entries[r.seq]'h).status = .needsReview) ∧
      (r.status = .accepted ∨ r.status = .rejected)
  | .answered _ _ _ _ _ => True

/-- Single valid step of the journal state machine. -/
def Step (j : Journal) (ev : Event) (j' : Journal) : Prop :=
  ValidEvent j ev ∧ applyEvent j ev = some j'

/-- Multi-step reachability from `Journal.empty`, recording the exact event trace. -/
inductive Reachable : List Event → Journal → Prop where
  | init : Reachable [] Journal.empty
  | step {evs : List Event} {j j' : Journal} {ev : Event} :
      Reachable evs j → Step j ev j' → Reachable (evs ++ [ev]) j'

/-! ### Helper lemmas for `updateAt`, `updateMany`, `takeResult`, `applyAnsweredResults` -/

theorem updateAt_length {es es' : List Entry} {seq : Nat} {f : Entry → Entry}
    (h : updateAt es seq f = some es') : es'.length = es.length := by
  induction es generalizing seq es' with
  | nil => simp [updateAt] at h
  | cons e es ih =>
    cases seq with
    | zero =>
      simp [updateAt] at h
      subst h; rfl
    | succ n =>
      simp only [updateAt] at h
      cases h' : updateAt es n f with
      | none => rw [h'] at h; simp at h
      | some rest =>
        rw [h'] at h; simp at h; subst h
        simp [ih h']

theorem updateAt_record_eq {es es' : List Entry} {seq : Nat} {f : Entry → Entry}
    (h : updateAt es seq f = some es')
    (hf : ∀ e, (f e).record = e.record)
    (i : Nat) (hi : i < es.length) :
    (es'[i]'(by rw [updateAt_length h]; exact hi)).record = (es[i]'hi).record := by
  induction es generalizing seq es' i with
  | nil => cases hi
  | cons e es ih =>
    cases seq with
    | zero =>
      simp [updateAt] at h; subst h
      cases i with
      | zero => exact hf e
      | succ k => rfl
    | succ n =>
      simp only [updateAt] at h
      cases h' : updateAt es n f with
      | none => rw [h'] at h; simp at h
      | some rest =>
        rw [h'] at h; simp at h; subst h
        cases i with
        | zero => rfl
        | succ k => exact ih h' k (Nat.lt_of_succ_lt_succ hi)

theorem updateAt_get_ne {es es' : List Entry} {seq : Nat} {f : Entry → Entry}
    (h : updateAt es seq f = some es')
    (i : Nat) (hi : i < es.length) (hne : i ≠ seq) :
    es'[i]'(by rw [updateAt_length h]; exact hi) = es[i]'hi := by
  induction es generalizing seq es' i with
  | nil => cases hi
  | cons e es ih =>
    cases seq with
    | zero =>
      simp [updateAt] at h; subst h
      cases i with
      | zero => exact absurd rfl hne
      | succ k => rfl
    | succ n =>
      simp only [updateAt] at h
      cases h' : updateAt es n f with
      | none => rw [h'] at h; simp at h
      | some rest =>
        rw [h'] at h; simp at h; subst h
        cases i with
        | zero => rfl
        | succ k => exact ih h' k (Nat.lt_of_succ_lt_succ hi) (fun hk => hne (congrArg Nat.succ hk))

theorem updateAt_get_eq {es es' : List Entry} {seq : Nat} {f : Entry → Entry}
    (h : updateAt es seq f = some es') (hi : seq < es.length) :
    es'[seq]'(by rw [updateAt_length h]; exact hi) = f (es[seq]'hi) := by
  induction es generalizing seq es' with
  | nil => cases hi
  | cons e es ih =>
    cases seq with
    | zero =>
      simp [updateAt] at h; subst h; rfl
    | succ n =>
      simp only [updateAt] at h
      cases h' : updateAt es n f with
      | none => rw [h'] at h; simp at h
      | some rest =>
        rw [h'] at h; simp at h; subst h
        exact ih h' (Nat.lt_of_succ_lt_succ hi)

theorem updateMany_length {es es' : List Entry} {seqs : List Nat} {f : Entry → Entry}
    (h : updateMany es seqs f = some es') : es'.length = es.length := by
  unfold updateMany at h
  induction seqs generalizing es with
  | nil =>
    simp [List.foldlM] at h; subst h; rfl
  | cons s ss ih =>
    simp only [List.foldlM, bind, Option.bind] at h
    cases h1 : updateAt es s f with
    | none => rw [h1] at h; simp at h
    | some mid =>
      rw [h1] at h
      rw [ih h, updateAt_length h1]

theorem updateMany_record_eq {es es' : List Entry} {seqs : List Nat} {f : Entry → Entry}
    (h : updateMany es seqs f = some es')
    (hf : ∀ e, (f e).record = e.record)
    (i : Nat) (hi : i < es.length) :
    (es'[i]'(by rw [updateMany_length h]; exact hi)).record = (es[i]'hi).record := by
  unfold updateMany at h
  induction seqs generalizing es with
  | nil =>
    simp [List.foldlM] at h; subst h; rfl
  | cons s ss ih =>
    simp only [List.foldlM, bind, Option.bind] at h
    cases h1 : updateAt es s f with
    | none => rw [h1] at h; simp at h
    | some mid =>
      rw [h1] at h
      have hmid : i < mid.length := by rw [updateAt_length h1]; exact hi
      rw [ih h hmid, updateAt_record_eq h1 hf i hi]

theorem applyAnsweredResults_length {es es' : List Entry} {csv : Option String} {rs : List RecordResult}
    (h : applyAnsweredResults es csv rs = some es') : es'.length = es.length := by
  unfold applyAnsweredResults at h
  induction rs generalizing es with
  | nil =>
    simp [List.foldlM] at h; subst h; rfl
  | cons r rs ih =>
    simp only [List.foldlM, bind, Option.bind] at h
    cases h1 : updateAt es r.seq _ with
    | none => rw [h1] at h; simp at h
    | some mid =>
      rw [h1] at h
      rw [ih h, updateAt_length h1]

theorem applyAnsweredResults_record_eq {es es' : List Entry} {csv : Option String} {rs : List RecordResult}
    (h : applyAnsweredResults es csv rs = some es')
    (i : Nat) (hi : i < es.length) :
    (es'[i]'(by rw [applyAnsweredResults_length h]; exact hi)).record = (es[i]'hi).record := by
  unfold applyAnsweredResults at h
  induction rs generalizing es with
  | nil =>
    simp [List.foldlM] at h; subst h; rfl
  | cons r rs ih =>
    simp only [List.foldlM, bind, Option.bind] at h
    cases h1 : updateAt es r.seq _ with
    | none => rw [h1] at h; simp at h
    | some mid =>
      rw [h1] at h
      have hmid : i < mid.length := by rw [updateAt_length h1]; exact hi
      rw [ih h hmid]
      exact updateAt_record_eq h1 (fun _ => rfl) i hi

/-! ### Invariant 1 & 2: No record lost, and sealed record bytes never change -/

/-- Single-step monotonicity of `entries.length`. -/
theorem step_preserves_length {j j' : Journal} {ev : Event} (h : applyEvent j ev = some j') :
    j.entries.length ≤ j'.entries.length := by
  cases ev with
  | sealed r =>
    simp only [applyEvent] at h
    split at h
    · cases h; simp
    · cases h
  | sending _ recs _ =>
    simp only [applyEvent] at h
    cases hm : updateMany j.entries recs _ with
    | none => rw [hm] at h; cases h
    | some es => rw [hm] at h; cases h; simp [updateMany_length hm]
  | failed _ code _ =>
    simp only [applyEvent] at h
    split at h
    · cases hm : updateMany j.entries j.lastMessage _ with
      | none => rw [hm] at h; cases h
      | some es => rw [hm] at h; cases h; simp [updateMany_length hm]
    · cases h; exact Nat.le_refl _
  | setAside _ _ r =>
    simp only [applyEvent] at h
    cases ht : takeResult j.entries r with
    | none => rw [ht] at h; cases h
    | some es => rw [ht] at h; cases h; unfold takeResult at ht; simp [updateAt_length ht]
  | looked _ _ r =>
    simp only [applyEvent] at h
    cases ht : takeResult j.entries r with
    | none => rw [ht] at h; cases h
    | some es => rw [ht] at h; cases h; unfold takeResult at ht; simp [updateAt_length ht]
  | stated _ r =>
    simp only [applyEvent] at h
    cases ht : takeResult j.entries r with
    | none => rw [ht] at h; cases h
    | some es =>
      rw [ht] at h; dsimp only at h
      cases hu : updateAt es r.seq (fun e => { e with stated := true }) with
      | none => rw [hu] at h; cases h
      | some es' =>
        rw [hu] at h; cases h; unfold takeResult at ht
        simp [updateAt_length hu, updateAt_length ht]
  | answered _ _ csv _ rs =>
    simp only [applyEvent] at h
    cases ha : applyAnsweredResults j.entries csv rs with
    | none => rw [ha] at h; cases h
    | some es => rw [ha] at h; cases h; simp [applyAnsweredResults_length ha]

/-- Single-step monotonicity and immutability of sealed records. -/
theorem step_preserves_records {j j' : Journal} {ev : Event} (h : applyEvent j ev = some j') :
    j.entries.length ≤ j'.entries.length ∧
    ∀ (i : Nat) (hi : i < j.entries.length),
      (j'.entries[i]'(Nat.lt_of_lt_of_le hi (step_preserves_length h))).record =
      (j.entries[i]'hi).record := by
  refine ⟨step_preserves_length h, fun i hi => ?_⟩
  cases ev with
  | sealed r =>
    simp only [applyEvent] at h
    split at h
    · cases h; simp [List.getElem_append_left hi]
    · cases h
  | sending _ recs _ =>
    simp only [applyEvent] at h
    cases hm : updateMany j.entries recs _ with
    | none => rw [hm] at h; cases h
    | some es => rw [hm] at h; cases h; exact updateMany_record_eq hm (fun _ => rfl) i hi
  | failed _ code _ =>
    simp only [applyEvent] at h
    split at h
    · cases hm : updateMany j.entries j.lastMessage _ with
      | none => rw [hm] at h; cases h
      | some es => rw [hm] at h; cases h; exact updateMany_record_eq hm (fun _ => rfl) i hi
    · cases h; rfl
  | setAside _ _ r =>
    simp only [applyEvent] at h
    cases ht : takeResult j.entries r with
    | none => rw [ht] at h; cases h
    | some es => rw [ht] at h; cases h; unfold takeResult at ht; exact updateAt_record_eq ht (fun _ => rfl) i hi
  | looked _ _ r =>
    simp only [applyEvent] at h
    cases ht : takeResult j.entries r with
    | none => rw [ht] at h; cases h
    | some es => rw [ht] at h; cases h; unfold takeResult at ht; exact updateAt_record_eq ht (fun _ => rfl) i hi
  | stated _ r =>
    simp only [applyEvent] at h
    cases ht : takeResult j.entries r with
    | none => rw [ht] at h; cases h
    | some es =>
      rw [ht] at h; dsimp only at h
      cases hu : updateAt es r.seq (fun e => { e with stated := true }) with
      | none => rw [hu] at h; cases h
      | some es' =>
        rw [hu] at h; cases h; unfold takeResult at ht
        have hmid : i < es.length := by rw [updateAt_length ht]; exact hi
        rw [updateAt_record_eq hu (fun _ => rfl) i hmid, updateAt_record_eq ht (fun _ => rfl) i hi]
  | answered _ _ csv _ rs =>
    simp only [applyEvent] at h
    cases ha : applyAnsweredResults j.entries csv rs with
    | none => rw [ha] at h; cases h
    | some es => rw [ha] at h; cases h; exact applyAnsweredResults_record_eq ha i hi

/-- Multi-step sequence of events applied to an arbitrary starting journal `j₁`. -/
inductive Steps : Journal → List Event → Journal → Prop where
  | nil (j : Journal) : Steps j [] j
  | cons {j₁ j₂ j₃ : Journal} {ev : Event} {evs : List Event} :
      Step j₁ ev j₂ → Steps j₂ evs j₃ → Steps j₁ (ev :: evs) j₃

/-- Theorem (Orden HAC/1177/2024, arts. 4.d, 16.1; RD 1007/2023, art. 16):
    Over any sequence of events (lost answers, crashes, duplicates, refusals, set-asides,
    consultations, person statements), no sealed record is ever lost. -/
theorem no_record_lost {j₁ j₂ : Journal} {evs : List Event} (h : Steps j₁ evs j₂) :
    j₁.entries.length ≤ j₂.entries.length := by
  induction h with
  | nil _ => exact Nat.le_refl _
  | cons hstep _ ih =>
    exact Nat.le_trans (step_preserves_records hstep.2).1 ih

/-- Theorem (RD 1007/2023, art. 16; Orden HAC/1177/2024, art. 16.1):
    Over any sequence of events, the bytes (fields, XML, hash) of every sealed record
    never change. -/
theorem sealed_bytes_immutable {j₁ j₂ : Journal} {evs : List Event} (h : Steps j₁ evs j₂)
    (i : Nat) (hi : i < j₁.entries.length) :
    (j₂.entries[i]'(Nat.lt_of_lt_of_le hi (no_record_lost h))).record = (j₁.entries[i]'hi).record := by
  induction h with
  | nil _ => rfl
  | cons hstep hrest ih =>
    have h1 := step_preserves_records hstep.2
    have hi2 : i < _ := Nat.lt_of_lt_of_le hi h1.1
    rw [ih hi2, h1.2 i hi]

/-! ### Invariant 3: No ungrounded acceptance -/

/-- Whether an event trace contains an AEAT answer (`Answered` or `Looked`) that reported
    acceptance status `st` for record `seq`. -/
def AeatReportedAccepted (evs : List Event) (seq : Nat) (st : Status) : Prop :=
  ∃ ev ∈ evs,
    (∃ t w csv sha rs, ev = .answered t w csv sha rs ∧ ∃ r ∈ rs, r.seq = seq ∧ r.status = st) ∨
    (∃ t sha r, ev = .looked t sha r ∧ r.seq = seq ∧ r.status = st)

/-- Whether an event trace contains a person's statement (`Stated`) that reported
    `accepted` for record `seq`. -/
def PersonReportedAccepted (evs : List Event) (seq : Nat) : Prop :=
  ∃ ev ∈ evs, ∃ t r, ev = .stated t r ∧ r.seq = seq ∧ r.status = .accepted

/-- Combined grounding invariant carried inductively over reachable states:
    1. `prior` is always pending (`queued` or `unknown`).
    2. Whenever `status` is `accepted` or `acceptedWithErrors`, either:
       - `stated = false` and an AEAT answer (`Answered` or `Looked`) in `evs` reported it, or
       - `stated = true`, `status = accepted`, and a `Stated` event in `evs` reported it. -/
def Grounded (evs : List Event) (j : Journal) : Prop :=
  ∀ (i : Nat) (hi : i < j.entries.length),
    let e := j.entries[i]'hi
    e.prior.isPending = true ∧
    (e.status.isAccepted = true →
      (e.stated = false ∧ AeatReportedAccepted evs i e.status) ∨
      (e.stated = true ∧ e.status = .accepted ∧ PersonReportedAccepted evs i))

private theorem aeatReported_mono {evs : List Event} {ev : Event} {seq : Nat} {st : Status}
    (h : AeatReportedAccepted evs seq st) : AeatReportedAccepted (evs ++ [ev]) seq st := by
  obtain ⟨e, he, hbody⟩ := h
  exact ⟨e, List.mem_append_left [ev] he, hbody⟩

private theorem personReported_mono {evs : List Event} {ev : Event} {seq : Nat}
    (h : PersonReportedAccepted evs seq) : PersonReportedAccepted (evs ++ [ev]) seq := by
  obtain ⟨e, he, hbody⟩ := h
  exact ⟨e, List.mem_append_left [ev] he, hbody⟩

private theorem updateMany_sending_preserves_grounded {es es' : List Entry} {recs : List Nat}
    (hvalid : ∀ seq ∈ recs, ∃ h : seq < es.length, (es[seq]'h).status.isPending = true)
    (hm : updateMany es recs (fun e => { e with prior := e.status, status := .unknown }) = some es')
    (hprior : ∀ (i : Nat) (hi : i < es.length), (es[i]'hi).prior.isPending = true)
    (evs : List Event) (ev : Event)
    (hacc : ∀ (i : Nat) (hi : i < es.length),
      (es[i]'hi).status.isAccepted = true →
        ((es[i]'hi).stated = false ∧ AeatReportedAccepted evs i (es[i]'hi).status) ∨
        ((es[i]'hi).stated = true ∧ (es[i]'hi).status = .accepted ∧ PersonReportedAccepted evs i)) :
    ∀ (i : Nat) (hi : i < es'.length),
      (es'[i]'hi).prior.isPending = true ∧
      ((es'[i]'hi).status.isAccepted = true →
        ((es'[i]'hi).stated = false ∧ AeatReportedAccepted (evs ++ [ev]) i (es'[i]'hi).status) ∨
        ((es'[i]'hi).stated = true ∧ (es'[i]'hi).status = .accepted ∧ PersonReportedAccepted (evs ++ [ev]) i)) := by
  unfold updateMany at hm
  induction recs generalizing es with
  | nil =>
    simp [List.foldlM] at hm; subst hm
    intro i hi
    refine ⟨hprior i hi, fun hst => ?_⟩
    cases hacc i hi hst with
    | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
    | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
  | cons s ss ih =>
    simp only [List.foldlM, bind, Option.bind] at hm
    cases h1 : updateAt es s (fun e => { e with prior := e.status, status := .unknown }) with
    | none => rw [h1] at hm; simp at hm
    | some mid =>
      rw [h1] at hm
      have hlen : mid.length = es.length := updateAt_length h1
      have hvalid_ss : ∀ seq ∈ ss, ∃ h : seq < mid.length, (mid[seq]'h).status.isPending = true := by
        intro seq hseq
        obtain ⟨hseq_lt, hseq_pend⟩ := hvalid seq (List.Mem.tail s hseq)
        refine ⟨by rw [hlen]; exact hseq_lt, ?_⟩
        by_cases heq : seq = s
        · subst heq
          rw [updateAt_get_eq h1 hseq_lt]
          rfl
        · rw [updateAt_get_ne h1 seq hseq_lt heq]
          exact hseq_pend
      have hprior_mid : ∀ (i : Nat) (hi : i < mid.length), (mid[i]'hi).prior.isPending = true := by
        intro i hi
        have hi' : i < es.length := by rw [← hlen]; exact hi
        by_cases heq : i = s
        · subst heq
          rw [updateAt_get_eq h1 hi']
          obtain ⟨_, hs_pend⟩ := hvalid i (List.Mem.head ss)
          exact hs_pend
        · rw [updateAt_get_ne h1 i hi' heq]
          exact hprior i hi'
      have hacc_mid : ∀ (i : Nat) (hi : i < mid.length),
          (mid[i]'hi).status.isAccepted = true →
            ((mid[i]'hi).stated = false ∧ AeatReportedAccepted evs i (mid[i]'hi).status) ∨
            ((mid[i]'hi).stated = true ∧ (mid[i]'hi).status = .accepted ∧ PersonReportedAccepted evs i) := by
        intro i hi hst
        have hi' : i < es.length := by rw [← hlen]; exact hi
        by_cases heq : i = s
        · subst heq
          rw [updateAt_get_eq h1 hi'] at hst
          simp [Status.isAccepted] at hst
        · rw [updateAt_get_ne h1 i hi' heq] at hst ⊢
          exact hacc i hi' hst
      exact ih hvalid_ss hm hprior_mid hacc_mid

private theorem updateMany_restore_preserves_grounded {es es' : List Entry} {seqs : List Nat}
    (hm : updateMany es seqs (fun e => { e with status := e.prior }) = some es')
    (hprior : ∀ (i : Nat) (hi : i < es.length), (es[i]'hi).prior.isPending = true)
    (evs : List Event) (ev : Event)
    (hacc : ∀ (i : Nat) (hi : i < es.length),
      (es[i]'hi).status.isAccepted = true →
        ((es[i]'hi).stated = false ∧ AeatReportedAccepted evs i (es[i]'hi).status) ∨
        ((es[i]'hi).stated = true ∧ (es[i]'hi).status = .accepted ∧ PersonReportedAccepted evs i)) :
    ∀ (i : Nat) (hi : i < es'.length),
      (es'[i]'hi).prior.isPending = true ∧
      ((es'[i]'hi).status.isAccepted = true →
        ((es'[i]'hi).stated = false ∧ AeatReportedAccepted (evs ++ [ev]) i (es'[i]'hi).status) ∨
        ((es'[i]'hi).stated = true ∧ (es'[i]'hi).status = .accepted ∧ PersonReportedAccepted (evs ++ [ev]) i)) := by
  unfold updateMany at hm
  induction seqs generalizing es with
  | nil =>
    simp [List.foldlM] at hm; subst hm
    intro i hi
    refine ⟨hprior i hi, fun hst => ?_⟩
    cases hacc i hi hst with
    | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
    | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
  | cons s ss ih =>
    simp only [List.foldlM, bind, Option.bind] at hm
    cases h1 : updateAt es s (fun e => { e with status := e.prior }) with
    | none => rw [h1] at hm; simp at hm
    | some mid =>
      rw [h1] at hm
      have hlen : mid.length = es.length := updateAt_length h1
      have hprior_mid : ∀ (i : Nat) (hi : i < mid.length), (mid[i]'hi).prior.isPending = true := by
        intro i hi
        have hi' : i < es.length := by rw [← hlen]; exact hi
        by_cases heq : i = s
        · subst heq; rw [updateAt_get_eq h1 hi']; exact hprior i hi'
        · rw [updateAt_get_ne h1 i hi' heq]; exact hprior i hi'
      have hacc_mid : ∀ (i : Nat) (hi : i < mid.length),
          (mid[i]'hi).status.isAccepted = true →
            ((mid[i]'hi).stated = false ∧ AeatReportedAccepted evs i (mid[i]'hi).status) ∨
            ((mid[i]'hi).stated = true ∧ (mid[i]'hi).status = .accepted ∧ PersonReportedAccepted evs i) := by
        intro i hi hst
        have hi' : i < es.length := by rw [← hlen]; exact hi
        by_cases heq : i = s
        · subst heq
          rw [updateAt_get_eq h1 hi'] at hst
          have hp := hprior i hi'
          cases hst_p : (es[i]'hi').prior <;> simp [hst_p, Status.isPending, Status.isAccepted] at hp hst
        · rw [updateAt_get_ne h1 i hi' heq] at hst ⊢
          exact hacc i hi' hst
      exact ih hm hprior_mid hacc_mid

private theorem applyAnsweredResults_preserves_grounded
    {es es' : List Entry} {t w : Int} {csv : Option String} {sha : String}
    {rs allRs : List RecordResult} {evs : List Event}
    (hsub : ∀ r ∈ rs, r ∈ allRs)
    (ha : applyAnsweredResults es csv rs = some es')
    (hprior : ∀ (i : Nat) (hi : i < es.length), (es[i]'hi).prior.isPending = true)
    (hacc : ∀ (i : Nat) (hi : i < es.length),
      (es[i]'hi).status.isAccepted = true →
        ((es[i]'hi).stated = false ∧
          AeatReportedAccepted (evs ++ [.answered t w csv sha allRs]) i (es[i]'hi).status) ∨
        ((es[i]'hi).stated = true ∧ (es[i]'hi).status = .accepted ∧
          PersonReportedAccepted (evs ++ [.answered t w csv sha allRs]) i)) :
    ∀ (i : Nat) (hi : i < es'.length),
      (es'[i]'hi).prior.isPending = true ∧
      ((es'[i]'hi).status.isAccepted = true →
        ((es'[i]'hi).stated = false ∧
          AeatReportedAccepted (evs ++ [.answered t w csv sha allRs]) i (es'[i]'hi).status) ∨
        ((es'[i]'hi).stated = true ∧ (es'[i]'hi).status = .accepted ∧
          PersonReportedAccepted (evs ++ [.answered t w csv sha allRs]) i)) := by
  unfold applyAnsweredResults at ha
  induction rs generalizing es with
  | nil =>
    simp [List.foldlM] at ha; subst ha
    intro i hi
    exact ⟨hprior i hi, hacc i hi⟩
  | cons r rs ih =>
    simp only [List.foldlM, bind, Option.bind] at ha
    cases h1 : updateAt es r.seq _ with
    | none => rw [h1] at ha; simp at ha
    | some mid =>
      rw [h1] at ha
      have hlen : mid.length = es.length := updateAt_length h1
      have hprior_mid : ∀ (i : Nat) (hi : i < mid.length), (mid[i]'hi).prior.isPending = true := by
        intro i hi
        have hi' : i < es.length := by rw [← hlen]; exact hi
        by_cases heq : i = r.seq
        · subst heq; rw [updateAt_get_eq h1 hi']; exact hprior r.seq hi'
        · rw [updateAt_get_ne h1 i hi' heq]; exact hprior i hi'
      have hacc_mid : ∀ (i : Nat) (hi : i < mid.length),
          (mid[i]'hi).status.isAccepted = true →
            ((mid[i]'hi).stated = false ∧
              AeatReportedAccepted (evs ++ [.answered t w csv sha allRs]) i (mid[i]'hi).status) ∨
            ((mid[i]'hi).stated = true ∧ (mid[i]'hi).status = .accepted ∧
              PersonReportedAccepted (evs ++ [.answered t w csv sha allRs]) i) := by
        intro i hi hst
        have hi' : i < es.length := by rw [← hlen]; exact hi
        by_cases heq : i = r.seq
        · subst heq
          rw [updateAt_get_eq h1 hi'] at hst ⊢
          left
          refine ⟨rfl, .answered t w csv sha allRs, List.mem_append_right evs (List.Mem.head []), ?_⟩
          left
          exact ⟨t, w, csv, sha, allRs, rfl, r, hsub r (List.Mem.head rs), rfl, rfl⟩
        · rw [updateAt_get_ne h1 i hi' heq] at hst ⊢
          exact hacc i hi' hst
      exact ih (fun x hx => hsub x (List.Mem.tail r hx)) ha hprior_mid hacc_mid

/-- Main grounding theorem (Orden HAC/1177/2024, art. 4.d):
    In every reachable journal state, no record is reported `accepted` or `acceptedWithErrors`
    without either an AEAT answer (`Answered` or `Looked`, with `stated = false`) or a person's
    explicit statement (`Stated`, with `stated = true` and `status = accepted`). -/
theorem no_ungrounded_acceptance {evs : List Event} {j : Journal} (h : Reachable evs j) :
    Grounded evs j := by
  induction h with
  | init =>
    intro i hi
    simp [Journal.empty] at hi
  | @step evs j j' ev _ hstep ih =>
    obtain ⟨hvalid, happly⟩ := hstep
    cases ev with
    | sealed r =>
      simp only [applyEvent] at happly
      split at happly
      · cases happly
        intro i hi
        by_cases hlt : i < j.entries.length
        · simp only [List.getElem_append_left hlt]
          have ⟨hp, ha⟩ := ih i hlt
          refine ⟨hp, fun hst => ?_⟩
          cases ha hst with
          | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
          | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
        · have heq : i = j.entries.length := by
            simp at hi; omega
          subst heq
          simp [Status.isPending, Status.isAccepted]
      · cases happly
    | sending t recs inc =>
      simp only [applyEvent] at happly
      cases hm : updateMany j.entries recs _ with
      | none => rw [hm] at happly; cases happly
      | some es =>
        rw [hm] at happly; cases happly
        exact updateMany_sending_preserves_grounded hvalid.2 hm
          (fun i hi => (ih i hi).1) evs (.sending t recs inc) (fun i hi => (ih i hi).2)
    | failed t code detail =>
      simp only [applyEvent] at happly
      split at happly
      · cases hm : updateMany j.entries j.lastMessage _ with
        | none => rw [hm] at happly; cases happly
        | some es =>
          rw [hm] at happly; cases happly
          exact updateMany_restore_preserves_grounded hm
            (fun i hi => (ih i hi).1) evs (.failed t code detail) (fun i hi => (ih i hi).2)
      · cases happly
        intro i hi
        have ⟨hp, ha⟩ := ih i hi
        refine ⟨hp, fun hst => ?_⟩
        cases ha hst with
        | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
        | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
    | setAside t sha r =>
      simp only [applyEvent] at happly
      cases ht : takeResult j.entries r with
      | none => rw [ht] at happly; cases happly
      | some es =>
        rw [ht] at happly; cases happly
        unfold takeResult at ht
        have hlen : es.length = j.entries.length := updateAt_length ht
        intro i hi
        have hi' : i < j.entries.length := by rw [← hlen]; exact hi
        by_cases heq : i = r.seq
        · subst heq
          rw [updateAt_get_eq ht hi']
          refine ⟨(ih r.seq hi').1, fun hst => ?_⟩
          cases hvalid with
          | inl hr => simp [hr, Status.isAccepted] at hst
          | inr hr => simp [hr, Status.isAccepted] at hst
        · rw [updateAt_get_ne ht i hi' heq]
          have ⟨hp, ha⟩ := ih i hi'
          refine ⟨hp, fun hst => ?_⟩
          cases ha hst with
          | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
          | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
    | looked t sha r =>
      simp only [applyEvent] at happly
      cases ht : takeResult j.entries r with
      | none => rw [ht] at happly; cases happly
      | some es =>
        rw [ht] at happly; cases happly
        unfold takeResult at ht
        have hlen : es.length = j.entries.length := updateAt_length ht
        intro i hi
        have hi' : i < j.entries.length := by rw [← hlen]; exact hi
        by_cases heq : i = r.seq
        · subst heq
          rw [updateAt_get_eq ht hi']
          refine ⟨(ih r.seq hi').1, fun _ => ?_⟩
          left
          refine ⟨rfl, .looked t sha r, List.mem_append_right evs (List.Mem.head []), ?_⟩
          right
          exact ⟨t, sha, r, rfl, rfl, rfl⟩
        · rw [updateAt_get_ne ht i hi' heq]
          have ⟨hp, ha⟩ := ih i hi'
          refine ⟨hp, fun hst => ?_⟩
          cases ha hst with
          | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
          | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
    | stated t r =>
      simp only [applyEvent] at happly
      cases ht : takeResult j.entries r with
      | none => rw [ht] at happly; cases happly
      | some es =>
        rw [ht] at happly; dsimp only at happly
        cases hu : updateAt es r.seq (fun e => { e with stated := true }) with
        | none => rw [hu] at happly; cases happly
        | some es' =>
          rw [hu] at happly; cases happly
          unfold takeResult at ht
          have hlen1 : es.length = j.entries.length := updateAt_length ht
          have hlen2 : es'.length = es.length := updateAt_length hu
          intro i hi
          have hi_es : i < es.length := by rw [← hlen2]; exact hi
          have hi' : i < j.entries.length := by rw [← hlen1]; exact hi_es
          by_cases heq : i = r.seq
          · subst heq
            rw [updateAt_get_eq hu hi_es, updateAt_get_eq ht hi']
            refine ⟨(ih r.seq hi').1, fun hst => ?_⟩
            cases hvalid.2 with
            | inl hacc =>
              right
              refine ⟨rfl, hacc, .stated t r, List.mem_append_right evs (List.Mem.head []), ?_⟩
              exact ⟨t, r, rfl, rfl, hacc⟩
            | inr hrej => simp [hrej, Status.isAccepted] at hst
          · rw [updateAt_get_ne hu i hi_es heq, updateAt_get_ne ht i hi' heq]
            have ⟨hp, ha⟩ := ih i hi'
            refine ⟨hp, fun hst => ?_⟩
            cases ha hst with
            | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
            | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩
    | answered t w csv sha rs =>
      simp only [applyEvent] at happly
      cases ha : applyAnsweredResults j.entries csv rs with
      | none => rw [ha] at happly; cases happly
      | some es =>
        rw [ha] at happly; cases happly
        refine applyAnsweredResults_preserves_grounded (fun _ h => h) ha
          (fun i hi => (ih i hi).1) ?_
        intro i hi hst
        cases (ih i hi).2 hst with
        | inl h => exact Or.inl ⟨h.1, aeatReported_mono h.2⟩
        | inr h => exact Or.inr ⟨h.1, h.2.1, personReported_mono h.2.2⟩

/-! ### Invariant 4: Generation-order sending and documented set-aside rotation -/

/-- All pending entries in the journal, in journal order. -/
def pendingQueue (j : Journal) : List Entry :=
  j.entries.filter (fun e => e.status.isPending)

/-- Index of the first element in `xs` satisfying `p`, or `0` if none does. -/
def firstPosOrZero {α : Type} (p : α → Bool) (xs : List α) : Nat :=
  match xs.findIdx? p with
  | some idx => idx
  | none => 0

/-- Next batch of records selected for sending (Orden HAC/1177/2024, arts. 16.1 and 16.2).
    Normally takes the first `j.batch` pending records in generation order. Only when at least
    `MAX_SET_ASIDE` consecutive unreadable records have been set aside and a lone record `r` was
    refused does it rotate past `r` so a readable later record can clear the blockage. -/
def selectBatch (j : Journal) : List Entry :=
  let q := pendingQueue j
  let skip :=
    if j.setAside ≥ MAX_SET_ASIDE then
      match j.refused with
      | some r => firstPosOrZero (fun e => e.record.seq > r) q
      | none => 0
    else
      0
  (q.drop skip).take j.batch

/-- Strictly ascending list of natural numbers (order preservation predicate). -/
def StrictlySorted : List Nat → Prop
  | [] => True
  | [_] => True
  | a :: b :: rest => a < b ∧ StrictlySorted (b :: rest)

/-- `entries[i].record.seq = i` holds in every reachable journal state. -/
theorem seq_matches_index {evs : List Event} {j : Journal} (h : Reachable evs j) :
    ∀ (i : Nat) (hi : i < j.entries.length), (j.entries[i]'hi).record.seq = i := by
  induction h with
  | init =>
    intro i hi; simp [Journal.empty] at hi
  | @step evs j j' ev _ hstep ih =>
    obtain ⟨hvalid, happly⟩ := hstep
    have hpres := step_preserves_records happly
    intro i hi
    by_cases hlt : i < j.entries.length
    · rw [hpres.2 i hlt]
      exact ih i hlt
    · cases ev with
      | sealed r =>
        simp only [applyEvent] at happly
        split at happly
        · cases happly
          have heq : i = j.entries.length := by simp at hi; omega
          subst heq
          simp
          exact hvalid
        · cases happly
      | sending _ recs _ =>
        simp only [applyEvent] at happly
        cases hm : updateMany j.entries recs _ with
        | none => rw [hm] at happly; cases happly
        | some es => rw [hm] at happly; cases happly; rw [updateMany_length hm] at hi; exact absurd hi hlt
      | failed _ code _ =>
        simp only [applyEvent] at happly
        split at happly
        · cases hm : updateMany j.entries j.lastMessage _ with
          | none => rw [hm] at happly; cases happly
          | some es => rw [hm] at happly; cases happly; rw [updateMany_length hm] at hi; exact absurd hi hlt
        · cases happly; exact absurd hi hlt
      | setAside _ _ r =>
        simp only [applyEvent] at happly
        cases ht : takeResult j.entries r with
        | none => rw [ht] at happly; cases happly
        | some es => rw [ht] at happly; cases happly; unfold takeResult at ht; rw [updateAt_length ht] at hi; exact absurd hi hlt
      | looked _ _ r =>
        simp only [applyEvent] at happly
        cases ht : takeResult j.entries r with
        | none => rw [ht] at happly; cases happly
        | some es => rw [ht] at happly; cases happly; unfold takeResult at ht; rw [updateAt_length ht] at hi; exact absurd hi hlt
      | stated _ r =>
        simp only [applyEvent] at happly
        cases ht : takeResult j.entries r with
        | none => rw [ht] at happly; cases happly
        | some es =>
          rw [ht] at happly; dsimp only at happly
          cases hu : updateAt es r.seq (fun e => { e with stated := true }) with
          | none => rw [hu] at happly; cases happly
          | some es' =>
            rw [hu] at happly; cases happly; unfold takeResult at ht
            rw [updateAt_length hu, updateAt_length ht] at hi; exact absurd hi hlt
      | answered _ _ csv _ rs =>
        simp only [applyEvent] at happly
        cases ha : applyAnsweredResults j.entries csv rs with
        | none => rw [ha] at happly; cases happly
        | some es => rw [ha] at happly; cases happly; rw [applyAnsweredResults_length ha] at hi; exact absurd hi hlt

private theorem strictlySorted_of_indexed {xs : List Entry}
    (h : ∀ (i j : Nat) (hi : i < xs.length) (hj : j < xs.length), i < j → (xs[i]'hi).record.seq < (xs[j]'hj).record.seq) :
    StrictlySorted (xs.map (fun e => e.record.seq)) := by
  induction xs with
  | nil => trivial
  | cons x xs ih =>
    cases xs with
    | nil => trivial
    | cons y ys =>
      constructor
      · exact h 0 1 (by simp) (by simp) (by omega)
      · apply ih
        intro i j hi hj hij
        exact h (i + 1) (j + 1) (Nat.succ_lt_succ hi) (Nat.succ_lt_succ hj) (Nat.succ_lt_succ hij)

private theorem strictlySorted_filter {xs : List Entry} (p : Entry → Bool)
    (h : StrictlySorted (xs.map (fun e => e.record.seq))) :
    StrictlySorted ((xs.filter p).map (fun e => e.record.seq)) := by
  -- Stronger helper: also preserves lower bound.
  have go : ∀ (l : List Entry), StrictlySorted (l.map (fun e => e.record.seq)) →
      StrictlySorted ((l.filter p).map (fun e => e.record.seq)) ∧
      ∀ (k : Nat), (∀ e ∈ l, k < e.record.seq) → ∀ e ∈ l.filter p, k < e.record.seq := by
    intro l hl
    refine ⟨?_, fun k hk e he => hk e (List.mem_filter.mp he).1⟩
    induction l with
    | nil => trivial
    | cons x xs ih =>
      simp only [List.filter_cons]
      have hxs : StrictlySorted (xs.map (fun e => e.record.seq)) := by
        cases xs with
        | nil => trivial
        | cons y ys => exact hl.2
      have hlt_all : ∀ e ∈ xs, x.record.seq < e.record.seq := by
        clear ih hxs
        induction xs generalizing x with
        | nil => intro _ hm; cases hm
        | cons y ys ihy =>
          intro e hm
          cases hm with
          | head => exact hl.1
          | tail _ hmem =>
            exact Nat.lt_trans hl.1 (ihy y hl.2 e hmem)
      split
      · have ih_res := ih hxs
        cases hfilt : xs.filter p with
        | nil => trivial
        | cons y ys =>
          simp only [List.map_cons]
          refine ⟨hlt_all y (List.mem_filter.mp (hfilt ▸ List.Mem.head ys)).1, ?_⟩
          rw [hfilt] at ih_res
          exact ih_res
      · exact ih hxs
  exact (go xs h).1

private theorem strictlySorted_drop {xs : List Nat} (n : Nat) (h : StrictlySorted xs) :
    StrictlySorted (xs.drop n) := by
  induction n generalizing xs with
  | zero => exact h
  | succ k ih =>
    cases xs with
    | nil => trivial
    | cons x xs =>
      simp only [List.drop_succ_cons]
      cases xs with
      | nil => exact ih trivial
      | cons y ys => exact ih h.2

private theorem strictlySorted_take {xs : List Nat} (n : Nat) (h : StrictlySorted xs) :
    StrictlySorted (xs.take n) := by
  induction n generalizing xs with
  | zero => trivial
  | succ k ih =>
    cases xs with
    | nil => trivial
    | cons x xs =>
      cases k with
      | zero => trivial
      | succ m =>
        cases xs with
        | nil => trivial
        | cons y ys =>
          exact ⟨h.1, ih h.2⟩

/-- Theorem (Orden HAC/1177/2024, art. 16.1):
    For every reachable journal state, `selectBatch j` is always strictly ordered by generation
    sequence number `seq`. -/
theorem batch_strictly_ordered {evs : List Event} {j : Journal} (h : Reachable evs j) :
    StrictlySorted ((selectBatch j).map (fun e => e.record.seq)) := by
  have hall : StrictlySorted (j.entries.map (fun e => e.record.seq)) := by
    apply strictlySorted_of_indexed
    intro a b ha hb hab
    rw [seq_matches_index h a ha, seq_matches_index h b hb]
    exact hab
  have hq : StrictlySorted ((pendingQueue j).map (fun e => e.record.seq)) :=
    strictlySorted_filter _ hall
  unfold selectBatch
  rw [List.map_take, List.map_drop]
  exact strictlySorted_take _ (strictlySorted_drop _ hq)

/-- Theorem (Orden HAC/1177/2024, art. 16.1):
    Whenever the queue is not in the documented set-aside rotation mode (`setAside < MAX_SET_ASIDE`
    or `refused = none`), `selectBatch j` selects the exact prefix of pending records in generation
    order (strict FIFO up to `j.batch`). -/
theorem batch_fifo_when_normal (j : Journal)
    (h : j.setAside < MAX_SET_ASIDE ∨ j.refused = none) :
    selectBatch j = (pendingQueue j).take j.batch := by
  unfold selectBatch
  cases h with
  | inl hlt =>
    have hnot : ¬ (j.setAside ≥ MAX_SET_ASIDE) := Nat.not_le.mpr hlt
    simp [hnot]
  | inr hnone =>
    simp [hnone]

end Verifactu.Queue
