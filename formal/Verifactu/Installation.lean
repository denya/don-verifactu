import Verifactu.Sealed

/-!
# One installation: two environments, and what opens the real one

A model of `agent/src/{config,leave}.rs` and of the commands `declare`, `go-live` and `leave` of `main.rs`.

What the law asks and what this program adds:
- a declaration of the producer for the version in use: **law** (RD 1007/2023, art. 13; Orden HAC/1177/2024, art. 15);
- nothing recorded as VERI*FACTU after the last day of which the AEAT was told: **law** (Orden, art. 17);
- an accepted record of this version in the test service of the AEAT, and the person's yes to this version and to this
  declaration: **safeguards of this program**. No rule that we know of asks for them.

Taken as given: which declaration is complete and signed is decided and tested in Rust (`agent/src/tests/declare.rs`); here
`declared` changes at will. Whoever writes `go-live.json` or a journal by hand is outside of the model. So is who presses
the button: the program cannot tell a person from another program with their session.
-/

namespace Verifactu.Installation

open Verifactu.Journal Verifactu.Queue

/-- A yes of the person: the version and the declaration that the question named, and the year in which it was asked. -/
structure Yes where
  version : String
  digest  : String
  year    : Int
deriving DecidableEq, Repr

structure State where
  test : Queue.State
  real : Queue.State
  /-- The digest of the declaration that counts for each version, if there is one. -/
  declared : String → Option String
  /-- `live` of `config.json`. -/
  live : Option String
  /-- `go-live.json`. -/
  kept : Option (String × String)
  /-- Questions on the screen. -/
  asked : List Yes
  year : Int
  /-- History, not in the program: every yes. -/
  said : List Yes

def start (year : Int) : State :=
  { test := Queue.start, real := Queue.start, declared := fun _ => none, live := none, kept := none, asked := [], year, said := [] }

/-- `Config::tested` -/
def tested (test : Journal) (version : String) : Bool :=
  test.entries.any fun e => e.status == .accepted && !e.stated && e.record.version == version

/-- `Config::accepted` -/
def accepted (live : Option String) (kept : Option (String × String)) (declared : Option String) (version : String) : Bool :=
  live == some version && kept.any fun k => k.1 == version && declared == some k.2

/-- `keep_yes_only_for` -/
def forget (kept : Option (String × String)) (declared : Option String) (version : String) : Option (String × String) :=
  kept.filter fun k => k.1 == version && declared == some k.2

/-- `Config::blockers`: what is missing, in its order. -/
def blockers (test : Journal) (live : Option String) (kept : Option (String × String)) (declared : Option String)
    (version : String) : List String :=
  (if declared.isNone then ["declaration"] else []) ++ (if tested test version then [] else ["test"]) ++
    (if accepted live kept declared version then [] else ["go-live"])

inductive Shut where
  | notLive | left
deriving DecidableEq, Repr

/-- `Config::admits` and `still_here`: what keeps a new record out of the real service, if anything does. -/
def gate (test real : Journal) (live : Option String) (kept : Option (String × String)) (declared : Option String)
    (version : String) (year : Int) : Option Shut :=
  if blockers test live kept declared version ≠ [] then some .notLive
  else if gone real year then some .left else none

/-- What each step of the real environment needs; `version` is that of the program that takes it. -/
def Allowed (s : State) (version : String) : Label → Prop
  | .sealed r => r.version = version ∧
      gate s.test.journal s.real.journal s.live s.kept (s.declared version) version s.year = none
  | .chose year => year = s.year
  -- The question may have waited into a later year.
  | .noticed year => year ≤ s.year
  -- Only a new yes does this.
  | .resumed _ => False
  | .other => True

inductive Step (H : String → String) : State → State → Prop where
  | test (s : State) (l : Label) (t : Queue.State) : Queue.Step H s.test l t → Step H s { s with test := t }
  | real (s : State) (version : String) (l : Label) (t : Queue.State) :
      Queue.Step H s.real l t → Allowed s version l → Step H s { s with real := t }
  /-- Somebody signs, changes or removes a declaration. -/
  | declare (s : State) (declared : String → Option String) : Step H s { s with declared }
  /-- A program of some version opens the real journal, and ends a yes that is not for it. -/
  | forget (s : State) (version : String) : Step H s { s with kept := forget s.kept (s.declared version) version }
  | ask (s : State) (version digest : String) :
      s.declared version = some digest → tested s.test.journal version = true →
      Step H s { s with asked := { version, digest, year := s.year } :: s.asked }
  /-- The person says yes. The declaration must still be the one that the question named. -/
  | yes (s : State) (y : Yes) (t : Queue.State) :
      y ∈ s.asked → s.declared y.version = some y.digest → Queue.Step H s.real (.resumed y.year) t →
      Step H s { s with real := t, live := some y.version, kept := some (y.version, y.digest), said := y :: s.said }
  /-- The program dies between keeping the yes and forgetting the notices, or in the middle of keeping it. -/
  | yesCut (s : State) (y : Yes) (saved : Bool) :
      y ∈ s.asked → s.declared y.version = some y.digest →
      Step H s { s with live := if saved then some y.version else s.live, kept := some (y.version, y.digest),
                        said := y :: s.said }
  | year (s : State) (year : Int) : s.year ≤ year → Step H s { s with year }

inductive Reachable (H : String → String) : State → Prop where
  | start (year : Int) : Reachable H (start year)
  | step {s t : State} : Reachable H s → Step H s t → Reachable H t

inductive Later (H : String → String) : State → State → Prop where
  | now (s : State) : Later H s s
  | step {s t u : State} : Later H s t → Step H t u → Later H s u

/-- **Tests and the real service never mix**: each environment is a journal of its own, about which everything in
    `Queue.lean` and `Sealed.lean` holds. -/
theorem each_environment {H : String → String} {s : State} (h : Reachable H s) :
    Queue.Reachable H s.test ∧ Queue.Reachable H s.real := by
  induction h with
  | start => exact ⟨.start, .start⟩
  | step _ st ih =>
    cases st with
    | test l t st => exact ⟨ih.1.step st, ih.2⟩
    | real v l t st => exact ⟨ih.1, ih.2.step st⟩
    | yes y t _ _ st => exact ⟨ih.1, ih.2.step st⟩
    | _ => exact ih

/-- The yes that is kept was said, about that version and that declaration. -/
private theorem kept_was_said {H : String → String} {s : State} (h : Reachable H s) {v d : String}
    (hk : s.kept = some (v, d)) : ∃ y ∈ s.said, y.version = v ∧ y.digest = d := by
  induction h with
  | start => cases hk
  | step _ st ih =>
    cases st with
    | forget version =>
      exact ih (Option.filter_eq_some_iff.mp hk).1
    | yes y t _ _ st =>
      cases hk; exact ⟨y, by simp, rfl, rfl⟩
    | yesCut y _ _ _ => cases hk; exact ⟨y, by simp, rfl, rfl⟩
    | _ => exact ih hk

/-- What was so when a real record went in. -/
structure Opened (s : State) (r : Record) : Prop where
  /-- It was not there yet. -/
  new : r ∉ Sealed.records s.real
  /-- There was a declaration for the version of the record, and the person had said yes to that version and that very
      declaration. -/
  declared : ∃ y ∈ s.said, y.version = r.version ∧ s.declared r.version = some y.digest
  /-- The AEAT's test service had accepted a record of that version, which had been sent; nobody's word was taken for it. -/
  tested : ∃ e ∈ s.test.journal.entries, e.record.version = r.version ∧ e.status = .accepted ∧ e.stated = false ∧
    Grounds s.test e
  /-- No notice of a year that was over had left. -/
  staying : gone s.real.journal s.year = false

/-- `blockers` says nothing exactly when all three are there. -/
theorem blockers_none_iff {test : Journal} {live : Option String} {kept : Option (String × String)}
    {declared : Option String} {v : String} : blockers test live kept declared v = [] ↔
      (∃ d, declared = some d) ∧ tested test v = true ∧ accepted live kept declared v = true := by
  unfold blockers
  simp only [List.append_eq_nil_iff]
  constructor
  · rintro ⟨⟨h1, h2⟩, h3⟩
    refine ⟨?_, ?_, ?_⟩
    · cases h : declared
      · rw [h] at h1; cases h1
      · exact ⟨_, rfl⟩
    · by_cases h : tested test v = true
      · exact h
      · simp [h] at h2
    · by_cases h : accepted live kept declared v = true
      · exact h
      · simp [h] at h3
  · rintro ⟨⟨d, h1⟩, h2, h3⟩
    subst h1; simp [h2, h3]

private theorem gate_none {test real : Journal} {live : Option String} {kept : Option (String × String)}
    {declared : Option String} {v : String} {year : Int} (h : gate test real live kept declared v year = none) :
    blockers test live kept declared v = [] ∧ gone real year = false := by
  unfold gate at h
  split at h
  · cases h
  · rename_i h1
    split at h
    · cases h
    · rename_i h2; exact ⟨by simpa using h1, by simpa using h2⟩

private theorem opened {H : String → String} {s : State} (h : Reachable H s) {t : Queue.State} {r : Record}
    (st : Queue.Step H s.real (.sealed r) t) (ha : Allowed s r.version (.sealed r)) : Opened s r := by
  obtain ⟨hopen, hgone⟩ := gate_none ha.2
  obtain ⟨_, h2, h3⟩ := blockers_none_iff.mp hopen
  refine ⟨?_, ?_, ?_, hgone⟩
  · intro hr
    have hin := each_environment h
    cases st with
    | sealNew q now _ crash hj =>
      obtain ⟨_, _, _, _, _, _, _, _, hr'⟩ := judge_new hj
      obtain ⟨e, he, hre⟩ := List.mem_map.mp hr
      obtain ⟨i, hi⟩ := List.getElem?_of_mem he
      have hp := hin.2.inv.place i e hi
      have := (List.getElem?_eq_some_iff.mp hi).1
      have hs : r.seq = s.real.journal.entries.length := by rw [hr']
      rw [hre] at hp; omega
  · unfold accepted at h3
    simp only [Bool.and_eq_true] at h3
    obtain ⟨_, h3⟩ := h3
    obtain ⟨⟨v, d⟩, hk, h3⟩ := (Option.any_eq_true _ _).mp h3
    simp only [Bool.and_eq_true, beq_iff_eq] at h3
    obtain ⟨y, hy, h4, h5⟩ := kept_was_said h hk
    exact ⟨y, hy, by rw [h4, h3.1], by rw [h3.2, h5]⟩
  · obtain ⟨e, he, h⟩ := List.any_eq_true.mp h2
    simp only [Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true'] at h
    exact ⟨e, he, h.2, h.1.1, h.1.2, accepted_has_grounds (each_environment ‹_›).1 he (by rw [h.1.1]; rfl)⟩

theorem Later.trans_step {H : String → String} {s t u : State} (h : Later H s t) (st : Step H t u) : Later H s u := .step h st

/-- **Nothing goes in for real before its time.** For every record of the real service there was an earlier moment, before
    it was sealed, at which its version had a declaration, the person had said yes to that version under that declaration,
    the AEAT's test service had itself accepted a record of that version, and no notice of leaving had taken effect. -/
theorem every_real_record_was_let_in {H : String → String} {s : State} (h : Reachable H s) {r : Record}
    (hr : r ∈ Sealed.records s.real) : ∃ before, Reachable H before ∧ Later H before s ∧ Opened before r := by
  induction h with
  | start => simp [start, Queue.start, Journal.empty, Sealed.records] at hr
  | @step s t hs st ih =>
    have same : r ∈ Sealed.records s.real → ∃ before, Reachable H before ∧ Later H before t ∧ Opened before r := by
      intro h; obtain ⟨b, h1, h2, h3⟩ := ih h; exact ⟨b, h1, h2.step st, h3⟩
    have old : ∀ {l : Label} {q : Queue.State}, Queue.Step H s.real l q → (∀ x, l ≠ .sealed x) →
        r ∈ Sealed.records q → r ∈ Sealed.records s.real := by
      intro l q sq hl hq
      cases sq with
      | sealNew _ _ x _ _ => exact absurd rfl (hl x)
      | conclude f a _ _ =>
        unfold Sealed.records at *
        dsimp only at hq
        rw [records_apply, conclude_unsealed] at hq; simpa using hq
      | sealAgain => exact hq
      | leave => exact hq
      | crash => exact hq
      | _ =>
        unfold Sealed.records at *
        dsimp only at hq
        rw [records_apply] at hq; simpa [isSealed] using hq
    cases st with
    | test => exact same hr
    | declare => exact same hr
    | forget => exact same hr
    | ask => exact same hr
    | year => exact same hr
    | yesCut => exact same hr
    | yes y q _ _ sq => exact same (old sq (by simp) hr)
    | real v l q sq ha =>
      by_cases hl : ∃ x, l = .sealed x
      · obtain ⟨x, rfl⟩ := hl
        by_cases hx : r ∈ Sealed.records s.real
        · exact same hx
        · have : r = x := by
            cases sq with
            | sealNew _ _ _ _ _ =>
              unfold Sealed.records at hr hx
              dsimp only at hr
              rw [records_apply] at hr
              rcases List.mem_append.mp hr with h | h
              · exact absurd h hx
              · simpa [isSealed] using h
          subst this
          have hv : r.version = v := ha.1
          subst hv
          exact ⟨s, hs, (Later.now s).step (.real s _ _ _ sq ha), opened hs sq ha⟩
      · exact same (old sq (fun x h => hl ⟨x, h⟩) hr)

/-! ### Leaving -/

/-- A notice of this year left with a message. -/
def Told (j : Journal) (year : Int) : Prop := ∃ n ∈ j.notices, n.year = year ∧ n.carried = true

private theorem told_note {year y : Int} {f : Notice → Notice} {ns : List Notice}
    (hf : ∀ n, (f n).year = n.year ∧ (n.carried = true → (f n).carried = true))
    (h : ∃ n ∈ ns, n.year = y ∧ n.carried = true) : ∃ n ∈ note year f ns, n.year = y ∧ n.carried = true := by
  obtain ⟨n, hn, h1, h2⟩ := h
  unfold note
  split
  · refine ⟨if n.year = year then f n else n, List.mem_map.mpr ⟨n, hn, rfl⟩, ?_⟩
    split
    · exact ⟨by rw [(hf n).1, h1], (hf n).2 h2⟩
    · exact ⟨h1, h2⟩
  · exact ⟨n, by simp [hn], h1, h2⟩

private theorem told_apply {j : Journal} {ev : Event} {y : Int} (h : Told j y)
    (hr : ∀ year, ev = .resumed year → year ≤ y) : Told (apply j ev) y := by
  unfold Told at *
  cases ev with
  | resumed year =>
    obtain ⟨n, hn, h1, h2⟩ := h
    exact ⟨n, by simp only [apply]; exact List.mem_filter.mpr ⟨hn, by have := hr year rfl; simp; omega⟩, h1, h2⟩
  | leaving year => exact told_note (fun _ => ⟨rfl, id⟩) h
  | sending now recs inc leaving =>
    cases leaving with
    | none => exact h
    | some year => exact told_note (f := fun n => { n with carried := true }) (fun _ => ⟨rfl, fun _ => rfl⟩) h
  | answered wait csv results =>
    simp only [apply]
    split
    · exact h
    · split
      · rename_i year _ _
        obtain ⟨n, hn, h1, h2⟩ := h
        refine ⟨if n.year = year then { n with confirmed := true } else n, List.mem_map.mpr ⟨n, hn, rfl⟩, ?_⟩
        split <;> exact ⟨h1, h2⟩
      · exact h
  | failed f => cases f <;> exact h
  | _ => exact h

private theorem told_step {H : String → String} {s t : Queue.State} {l : Label} (st : Queue.Step H s l t) {y : Int}
    (h : Told s.journal y) (hr : ∀ year, l = .resumed year → year ≤ y) : Told t.journal y := by
  cases st with
  | resume year => exact told_apply h (by intro _ e; cases e; exact hr _ rfl)
  | conclude f a _ _ =>
    refine told_apply h ?_
    intro year e
    unfold conclude at e
    repeat' split at e
    all_goals cases e
  | sealAgain => exact h
  | leave => exact h
  | crash => exact h
  | _ => exact told_apply h (by intro _ e; cases e)

private theorem gone_of_told {j : Journal} {y year : Int} (h : Told j y) (hy : y < year) : gone j year = true := by
  obtain ⟨n, hn, h1, h2⟩ := h
  exact List.any_eq_true.mpr ⟨n, hn, by simp [h1, h2, hy]⟩

/-- From a message that told the AEAT of a year on: either that still stands, or the person has said yes in a later year. -/
private theorem told_or_yes {H : String → String} {s t : State} (l : Later H s t) {y : Int} (h : Told s.real.journal y) :
    ∃ new, t.said = new ++ s.said ∧ (Told t.real.journal y ∨ ∃ x ∈ new, y < x.year) := by
  induction l with
  | now => exact ⟨[], rfl, Or.inl h⟩
  | step _ st ih =>
    obtain ⟨new, h1, h2⟩ := ih
    cases st with
    | real v l q sq ha =>
      refine ⟨new, h1, h2.imp (fun h => told_step sq h ?_) id⟩
      intro year e; subst e; exact ha.elim
    | yes x q _ _ sq =>
      refine ⟨x :: new, by simp [h1], ?_⟩
      by_cases hx : y < x.year
      · exact Or.inr ⟨x, by simp, hx⟩
      · exact h2.imp (fun h => told_step sq h (by intro _ e; cases e; omega)) fun ⟨z, hz, h⟩ => ⟨z, by simp [hz], h⟩
    | yesCut x _ _ _ => exact ⟨x :: new, by simp [h1], h2.imp id fun ⟨z, hz, h⟩ => ⟨z, by simp [hz], h⟩⟩
    | _ => exact ⟨new, h1, h2⟩

/-- **After the last day (arts. 17.1 and 17.3).** The person has given notice for a year, and in that year a message is
    chosen. From then on, once the year is over, no new record is let into the real service unless the person has meanwhile
    said yes to it again, in a later year. -/
theorem nothing_real_after_leaving {H : String → String} {s s' t : State} {year : Int} {q : Queue.State}
    (notice : s.real.journal.notices.any (·.year == year) = true) (message : Queue.Step H s.real (.chose year) q)
    (hs' : s' = { s with real := q }) (later : Later H s' t) (over : year < t.year) {r : Record} {v : String}
    (allowed : Allowed t v (.sealed r)) :
    ∃ new, t.said = new ++ s.said ∧ ∃ y ∈ new, year < y.year := by
  have ht : Told s'.real.journal year := by
    subst hs'
    cases message with
    | choose now _ recs inc hf hn =>
      obtain ⟨n, hn, hy⟩ := List.any_eq_true.mp notice
      have hy : n.year = year := by simpa using hy
      refine ⟨{ n with carried := true }, ?_, hy, rfl⟩
      simp only [apply, carried, notice, ite_true, note]
      exact List.mem_map.mpr ⟨n, hn, by simp [hy]⟩
  obtain ⟨new, h1, h2⟩ := told_or_yes later ht
  refine ⟨new, by rw [h1, hs'], ?_⟩
  rcases h2 with h2 | h2
  · have := gone_of_told h2 over
    rw [(gate_none allowed.2).2] at this; cases this
  · exact h2

end Verifactu.Installation
