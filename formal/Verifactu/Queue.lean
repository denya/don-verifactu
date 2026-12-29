import Verifactu.Journal

/-!
# One environment over time

The journal on the disk, the message on its way, and every way in which both can move: a record is sealed, and the program
may die before or after telling the caller; a message is chosen and noted, and the program may die before it leaves; it
leaves, and the program may die before the answer is noted, or there is no answer; the AEAT is asked; a person says what
they saw. All theorems speak of every state that can be reached in this way from an empty journal.

What is taken for granted, and tested in Rust instead: a line of the journal is on the disk whole or not at all
(`a_power_cut_loses_only_what_was_never_acknowledged`), and only one sender runs at a time (the lock of `flush`).
-/

namespace Verifactu.Queue

open Verifactu.Chain
open Verifactu.Journal

/-- A message that was chosen and noted, and perhaps left. -/
structure Flight where
  recs    : List Nat
  /-- It was chosen while the queue was rotated. -/
  rotated : Bool
  /-- The year that it gives as the last one as VERI*FACTU. -/
  leaving : Option Int
  gone    : Bool

/-- A message that left. -/
structure Message where
  records : List Record
  rotated : Bool
  leaving : Option Int

/-- What the program has been told of the fate of records. -/
inductive Heard where
  /-- The answer to a message that left. -/
  | answer (m : Message) (a : Answer)
  | look (r : Record) (found : List (List Found))
  | person (r : Record) (held : Bool)

/-- `journal` is what is on the disk. The rest is not in the program: it is the history that the theorems speak of. -/
structure State where
  journal : Journal
  flight  : Option Flight
  sent    : List Message
  heard   : List Heard
  /-- Records that the caller was told of. -/
  told    : List Record

def start : State := { journal := .empty, flight := none, sent := [], heard := [], told := [] }

/-- The records of a journal at some places. -/
def at_ (j : Journal) (recs : List Nat) : List Record := recs.filterMap fun i => j.entries[i]?.map (·.record)

inductive Label where
  | sealed (r : Record)
  | chose (year : Int)
  | noticed (year : Int)
  | resumed (year : Int)
  | other
deriving DecidableEq

inductive Step (H : String → String) : State → Label → State → Prop where
  /-- A new record reaches the disk; then the caller is told, or the program dies first. -/
  | sealNew (s : State) (q : Request) (now : Int) (r : Record) (crash : Bool) :
      judge H s.journal q now = .new r →
      Step H s (.sealed r)
        { s with journal := apply s.journal (.sealed r), told := if crash then s.told else r :: s.told }
  /-- A repeated request is told the record that it made. -/
  | sealAgain (s : State) (q : Request) (now : Int) (r : Record) :
      judge H s.journal q now = .done r → Step H s .other { s with told := r :: s.told }
  /-- The message is chosen, and noted before it leaves. -/
  | choose (s : State) (now year : Int) (recs : List Nat) (incident : Bool) :
      s.flight = none → next s.journal now = .send recs incident →
      Step H s (.chose year)
        { s with journal := apply s.journal (.sending now recs incident (carried s.journal year)),
                 flight := some { recs, rotated := rotated s.journal,
                                  leaving := carried s.journal year, gone := false } }
  | leave (s : State) (f : Flight) :
      s.flight = some f → f.gone = false →
      Step H s .other
        { s with flight := some { f with gone := true },
                 sent := s.sent ++ [{ records := at_ s.journal f.recs, rotated := f.rotated, leaving := f.leaving }] }
  /-- An answer to a message that left, or its absence, is noted. -/
  | conclude (s : State) (f : Flight) (a : Answer) :
      s.flight = some f → f.gone = true →
      Step H s .other
        { s with journal := apply s.journal (conclude s.journal f.recs a), flight := none,
                 heard := .answer { records := at_ s.journal f.recs, rotated := f.rotated, leaving := f.leaving } a :: s.heard }
  | look (s : State) (i : Nat) (e : Entry) (found : List (List Found)) (r : Result) :
      s.flight = none → s.journal.entries[i]? = some e → e.status = .needsReview → look e found true = some r →
      Step H s .other
        { s with journal := apply s.journal (.looked r), heard := .look e.record found :: s.heard }
  | person (s : State) (i : Nat) (e : Entry) (held : Bool) :
      s.journal.entries[i]? = some e → e.status = .needsReview →
      Step H s .other
        { s with
          journal := apply s.journal
            (.stated { seq := e.record.seq, status := if held then .accepted else .rejected, code := e.code }),
          heard := .person e.record held :: s.heard }
  /-- The person gives notice of leaving with a year (`leave::request`). -/
  | notice (s : State) (year : Int) :
      Step H s (.noticed year) { s with journal := apply s.journal (.leaving year) }
  /-- The person has opened the real service again (`leave::restart`). -/
  | resume (s : State) (year : Int) :
      Step H s (.resumed year) { s with journal := apply s.journal (.resumed year) }
  /-- The program dies, or the computer. The journal is what is on the disk. -/
  | crash (s : State) : Step H s .other { s with flight := none }

inductive Reachable (H : String → String) : State → Prop where
  | start : Reachable H start
  | step {s s' : State} {l : Label} : Reachable H s → Step H s l s' → Reachable H s'

/-! ### Entries under an event -/

def isSealed : Event → Option Record
  | .sealed r => some r
  | _ => none

theorem entries_apply (j : Journal) (ev : Event) :
    (apply j ev).entries = j.entries.mapIdx (touch j ev) ++ ((isSealed ev).map fresh).toList := by
  cases ev with
  | failed f => cases f <;> simp [apply, isSealed]
  | _ => simp [apply, isSealed]

theorem touch_record (j : Journal) (ev : Event) (i : Nat) (e : Entry) : (touch j ev i e).record = e.record := by
  cases ev <;> simp only [touch, take] <;> split <;> rfl

theorem get_apply (j : Journal) (ev : Event) (h : isSealed ev = none) (i : Nat) :
    (apply j ev).entries[i]? = j.entries[i]?.map (touch j ev i) := by
  rw [entries_apply, h]; simp [List.getElem?_mapIdx]

theorem get_sealed (j : Journal) (r : Record) (i : Nat) :
    (apply j (.sealed r)).entries[i]? =
      if i < j.entries.length then j.entries[i]? else if i = j.entries.length then some (fresh r) else none := by
  have hm : j.entries.mapIdx (touch j (.sealed r)) = j.entries := by
    apply List.ext_getElem?; intro i; rw [List.getElem?_mapIdx]; cases j.entries[i]? <;> rfl
  rw [entries_apply, hm]
  simp only [isSealed, Option.map_some, Option.toList_some, List.getElem?_append]
  split
  · rfl
  · rename_i h
    split
    · rename_i h'; simp [h']
    · rename_i h'
      rw [List.getElem?_eq_none]; simp; omega

theorem records_apply (j : Journal) (ev : Event) :
    (apply j ev).entries.map (·.record) = j.entries.map (·.record) ++ (isSealed ev).toList := by
  rw [entries_apply, List.map_append]
  congr 1
  · apply List.ext_getElem?; intro i
    simp only [List.getElem?_map, List.getElem?_mapIdx]
    cases j.entries[i]? <;> simp [touch_record]
  · cases isSealed ev <;> simp [fresh]

/-! ### Nothing sealed is lost or changed -/

/-- The event that a step adds to the journal, if any. -/
theorem step_journal {H : String → String} {s s' : State} {l : Label} (h : Step H s l s') :
    s'.journal = s.journal ∨ ∃ ev, s'.journal = apply s.journal ev := by
  cases h <;> first | exact Or.inl rfl | (right; dsimp only; exact ⟨_, rfl⟩)

theorem step_keeps_records {H : String → String} {s s' : State} {l : Label} (h : Step H s l s') :
    s.journal.entries.map (·.record) <+: s'.journal.entries.map (·.record) := by
  rcases step_journal h with h | ⟨ev, h⟩
  · rw [h]; exact List.prefix_refl _
  · rw [h, records_apply]; exact List.prefix_append _ _

/-- `s'` comes some time after `s`. -/
inductive Later (H : String → String) : State → State → Prop where
  | now (s : State) : Later H s s
  | step {s t u : State} {l : Label} : Later H s t → Step H t l u → Later H s u

theorem Reachable.later {H : String → String} {s t : State} (h : Reachable H s) (l : Later H s t) : Reachable H t := by
  induction l with
  | now => exact h
  | step _ st ih => exact ih.step st

/-- **Nothing sealed is lost, moved or changed**, whatever happens afterwards: crashes, refusals, answers, people. -/
theorem sealed_records_stay {H : String → String} {s t : State} (l : Later H s t) :
    s.journal.entries.map (·.record) <+: t.journal.entries.map (·.record) := by
  induction l with
  | now => exact List.prefix_refl _
  | step _ st ih => exact ih.trans (step_keeps_records st)

/-- What a message or an answer to the caller names is on the disk. -/
def OnDisk (s : State) (r : Record) : Prop := s.journal.entries[r.seq]?.map (·.record) = some r

private theorem onDisk_step {H : String → String} {s s' : State} {l : Label} (h : Step H s l s') {r : Record}
    (hr : OnDisk s r) : OnDisk s' r := by
  obtain ⟨t, ht⟩ := step_keeps_records h
  unfold OnDisk at *
  rw [← List.getElem?_map] at *
  have := (List.getElem?_eq_some_iff.mp hr).1
  rw [← ht, List.getElem?_append_left this, hr]

/-! ### What holds of the journal in every reachable state -/

structure Inv (H : String → String) (s : State) : Prop where
  place : ∀ (i : Nat) (e : Entry), s.journal.entries[i]? = some e → e.record.seq = i
  told : ∀ r ∈ s.told, OnDisk s r
  sent : ∀ m ∈ s.sent, ∀ r ∈ m.records, OnDisk s r
  /-- While a message is on its way its records are `unknown`, and were pending before. -/
  flight : ∀ f, s.flight = some f → s.journal.lastMessage = f.recs ∧ f.recs ≠ [] ∧
    f.recs.length ≤ maxRecords ∧ ∀ i ∈ f.recs, ∃ e, s.journal.entries[i]? = some e ∧ e.status = .unknown ∧ e.prior.pending = true
  batch : 0 < s.journal.batch ∧ s.journal.batch ≤ maxRecords

private theorem mem_queue {j : Journal} {i : Nat} :
    i ∈ queue j ↔ ∃ e, j.entries[i]? = some e ∧ e.status.pending = true := by
  unfold queue pendingAt
  simp only [List.mem_filter, List.mem_range]
  constructor
  · rintro ⟨h, hp⟩
    rw [List.getElem?_eq_getElem h] at hp ⊢
    exact ⟨_, rfl, by simpa using hp⟩
  · rintro ⟨e, he, hp⟩
    exact ⟨(List.getElem?_eq_some_iff.mp he).1, by simp [he, hp]⟩

theorem queue_sorted (j : Journal) : (queue j).Pairwise (· < ·) := List.pairwise_lt_range.filter _

theorem choice_sublist (j : Journal) : (choice j).Sublist (queue j) := by
  unfold choice
  refine (List.take_sublist _ _).trans ?_
  cases j.refused with
  | none => simp
  | some r =>
    by_cases h : maxAside ≤ j.asideCount
    · simp only [h, ite_true]
      split
      · exact List.Sublist.refl _
      · exact List.dropWhile_sublist _
    · simp [h]

private theorem next_send {j : Journal} {now : Int} {recs : List Nat} {inc : Bool} (h : next j now = .send recs inc) :
    recs = choice j ∧ recs ≠ [] ∧ left j now ≤ 0 := by
  unfold next at h
  dsimp only at h
  split at h
  · cases h
  · split at h
    · cases h
    · rename_i h1 h2
      simp only [Next.send.injEq] at h
      exact ⟨h.1.symm, h.1 ▸ h1, by omega⟩

/-- What an answer does to one entry of the message. -/
inductive Outcome (e : Entry) (a : Answer) : Entry → Prop where
  | same : Outcome e a e
  | back : Outcome e a { e with status := e.prior }
  | aside (code : Option String) (status : Status) : status = .needsReview ∨ status = .rejected →
      Outcome e a (take { seq := e.record.seq, status, code } e)
  | told (wait : Option Int) (csv : Option String) (ls : List Line) (r : Result) (csv' : Option String) :
      a = .lines wait csv ls → resultOf ls e = some r → Outcome e a { take r e with csv := csv' }

theorem resultOf_seq {ls : List Line} {e : Entry} {r : Result} (h : resultOf ls e = some r) : r.seq = e.record.seq := by
  unfold resultOf at h
  split at h
  · cases h
  · rename_i r' others heq
    have hr : r' ∈ (ls.filter (·.names e.record)).map (verdict e) := by rw [heq]; simp
    obtain ⟨l, _, hl⟩ := List.mem_map.mp hr
    split at h <;> cases h
    · rfl
    · rw [← hl]; rfl

/-- One answer about a record, in full. -/
theorem heldBy_known {e : Entry} {m : List Found} {r : Result} (h : heldBy e m = .known r) :
    r.seq = e.record.seq ∧ (r.status = .rejected ∨
      ∃ f ∈ m, f.issuer = e.record.body.issuer ∧ f.number = e.record.body.number ∧ f.date = e.record.body.date ∧
        ((e.record.op = .alta ∧ f.digest = some e.record.body.digest) ∨ (e.record.op = .cancel ∧ f.state = .cancelled))) := by
  unfold heldBy at h
  dsimp only at h
  cases hf : m.find? fun f =>
      f.issuer == e.record.body.issuer && f.number == e.record.body.number && f.date == e.record.body.date with
  | none => rw [hf] at h; cases h
  | some f =>
    rw [hf] at h
    have hm := List.mem_of_find?_eq_some hf
    have hp := List.find?_some hf
    simp only [Bool.and_eq_true, beq_iff_eq] at hp
    dsimp only at h
    cases hop : e.record.op <;> cases hst : f.state <;> simp only [hop, hst] at h <;> (repeat' split at h) <;>
      first
        | (cases h; done)
        | (cases h; exact ⟨rfl, Or.inl rfl⟩)
        | (cases h; exact ⟨rfl, Or.inr ⟨f, hm, hp.1.1, hp.1.2, hp.2, by simp_all⟩⟩)

theorem heldBy_seq {e : Entry} {m : List Found} {r : Result} (h : heldBy e m = .known r) : r.seq = e.record.seq :=
  (heldBy_known h).1

theorem look_seq {e : Entry} {found : List (List Found)} {b : Bool} {r : Result} (h : look e found b = some r) :
    r.seq = e.record.seq := by
  induction found generalizing b with
  | nil => unfold look at h; split at h <;> cases h; rfl
  | cons m ms ih =>
    unfold look at h
    split at h
    · cases h; exact heldBy_seq (by assumption)
    · exact ih h
    · exact ih h

theorem conclude_unsealed (j : Journal) (recs : List Nat) (a : Answer) : isSealed (conclude j recs a) = none := by
  unfold conclude
  repeat' split
  all_goals rfl

/-- An answer touches the entries of the message, and no other. -/
theorem conclude_touch {j : Journal} {recs : List Nat} (a : Answer) (last : j.lastMessage = recs)
    (place : ∀ (i : Nat) (e : Entry), j.entries[i]? = some e → e.record.seq = i)
    {i : Nat} {e : Entry} (he : j.entries[i]? = some e) :
    (i ∉ recs → touch j (conclude j recs a) i e = e) ∧ Outcome e a (touch j (conclude j recs a) i e) := by
  have failed : ∀ f, (i ∉ recs → touch j (.failed f) i e = e) ∧ Outcome e a (touch j (.failed f) i e) := by
    intro f
    simp only [touch, last]
    constructor
    · intro h; simp [h]
    · split
      · exact .back
      · exact .same
  cases a with
  | lines wait csv ls =>
    simp only [conclude, touch]
    split
    · exact ⟨fun _ => rfl, .same⟩
    · rename_i r hr
      have hmem := List.mem_of_find?_eq_some hr
      have hseq : r.seq = i := by simpa using List.find?_some hr
      obtain ⟨k, hk, hb⟩ := List.mem_filterMap.mp hmem
      obtain ⟨e', he', hres⟩ := Option.bind_eq_some_iff.mp hb
      have hki : k = i := by rw [← place k e' he', ← resultOf_seq hres, hseq]
      subst hki
      rw [he] at he'; cases he'
      exact ⟨fun h => absurd hk h, .told wait csv ls r _ rfl hres⟩
  | fault f =>
    cases f with
    | unreadable code =>
      simp only [conclude]
      split
      · rename_i seq
        split
        · simp only [touch]
          constructor
          · intro h; simp at h; simp [h]
          · split
            · rename_i h
              subst h
              rw [← place i e he]
              refine .aside (some code) _ ?_
              split <;> simp
            · exact .same
        · exact failed _
      · exact failed _
    | refusedMessage => exact failed _
    | refusedCertificate => exact failed _
    | noAnswer => exact failed _

private theorem lt_of_get {j : Journal} {i : Nat} {e : Entry} (h : j.entries[i]? = some e) : i < j.entries.length :=
  (List.getElem?_eq_some_iff.mp h).1

theorem judge_new {H : String → String} {j : Journal} {q : Request} {now : Int} {r : Record}
    (h : judge H j q now = .new r) :
    j.entries.find? (·.record.requestId == q.requestId) = none ∧
    (ofNumber j q.content.number).any (·.record.body.date != q.content.date) = false ∧
    ∃ series mark time, seriesFor j (history j q.content.number) q = .ok series ∧
      markOf (history j q.content.number) q = .ok mark ∧ stamp j now = some time ∧
      r = { seq := j.entries.length, requestId := q.requestId, request := q.request, op := q.op, mark,
            sealedAt := time, version := q.version, series,
            body := sealed H (j.entries.map (·.record.body)) q.content } := by
  unfold judge at h
  split at h
  · split at h <;> cases h
  · rename_i hf
    split at h
    · cases h
    · split at h
      · cases h
      · rename_i hd
        dsimp only at h
        split at h
        · cases h
        · cases h
        · cases h
        · rename_i series mark time hs hm ht
          cases h
          exact ⟨hf, by simpa using hd, series, mark, time, hs, hm, ht, rfl⟩

theorem inv_start (H : String → String) : Inv H start where
  place := by simp [start, Journal.empty]
  told := by simp [start]
  sent := by simp [start]
  flight := by simp [start]
  batch := by simp [start, Journal.empty, maxRecords]

/-- The parts of the invariant about places, for any event but a new record. -/
private theorem place_apply {j : Journal} {ev : Event} (hu : isSealed ev = none)
    (place : ∀ (i : Nat) (e : Entry), j.entries[i]? = some e → e.record.seq = i) :
    ∀ (i : Nat) (e : Entry), (apply j ev).entries[i]? = some e → e.record.seq = i := by
  intro i e h
  rw [get_apply j ev hu] at h
  obtain ⟨e₀, he₀, rfl⟩ := Option.map_eq_some_iff.mp h
  rw [touch_record]; exact place i e₀ he₀

theorem inv_step {H : String → String} {s s' : State} {l : Label} (inv : Inv H s) (h : Step H s l s') : Inv H s' := by
  have keepTold : ∀ r ∈ s.told, OnDisk s' r := fun r hr => onDisk_step h (inv.told r hr)
  have keepSent : ∀ m ∈ s.sent, ∀ r ∈ m.records, OnDisk s' r := fun m hm r hr => onDisk_step h (inv.sent m hm r hr)
  cases h with
  | sealNew q now r crash hd =>
    obtain ⟨_, _, _, _, _, _, _, _, hr⟩ := judge_new hd
    have hseq : r.seq = s.journal.entries.length := by rw [hr]
    have new : (apply s.journal (.sealed r)).entries[r.seq]?.map (·.record) = some r := by
      rw [get_sealed]; simp [hseq, fresh]
    refine ⟨?_, ?_, keepSent, ?_, inv.batch⟩
    · intro i e he
      dsimp only at he
      rw [get_sealed] at he
      split at he
      · exact inv.place i e he
      · split at he
        · cases he; simp [fresh, *]
        · cases he
    · intro x hx
      cases crash
      · rcases List.mem_cons.mp hx with rfl | hx
        · exact new
        · exact keepTold x hx
      · exact keepTold x hx
    · intro f hf
      obtain ⟨h1, h2, h4, h3⟩ := inv.flight f hf
      refine ⟨h1, h2, h4, fun i hi => ?_⟩
      obtain ⟨e, he, hs⟩ := h3 i hi
      exact ⟨e, by dsimp only; rw [get_sealed, ite_eq_left (lt_of_get he)]; exact he, hs⟩
  | sealAgain q now r hd =>
    refine ⟨inv.place, ?_, inv.sent, inv.flight, inv.batch⟩
    intro x hx
    rcases List.mem_cons.mp hx with rfl | hx
    · unfold judge at hd
      split at hd
      · rename_i e he
        split at hd <;> cases hd
        obtain ⟨i, hi, he⟩ := List.getElem_of_mem (List.mem_of_find?_eq_some he)
        have hg : s.journal.entries[i]? = some e := by rw [List.getElem?_eq_getElem hi, he]
        show s.journal.entries[e.record.seq]?.map (·.record) = some e.record
        rw [inv.place i e hg, hg]; rfl
      · split at hd
        · cases hd
        · split at hd
          · cases hd
          · dsimp only at hd; split at hd <;> cases hd
    · exact inv.told x hx
  | choose now year recs inc hf hn =>
    obtain ⟨hc, hne, _⟩ := next_send hn
    refine ⟨place_apply rfl inv.place, keepTold, keepSent, ?_, inv.batch⟩
    intro f hf'
    cases hf'
    refine ⟨rfl, hne, ?_, fun i hi => ?_⟩
    · rw [hc]
      exact Nat.le_trans (by unfold choice; exact List.length_take_le _ _) inv.batch.2
    obtain ⟨e, he, hp⟩ := mem_queue.mp ((choice_sublist _).subset (hc ▸ hi))
    exact ⟨_, by dsimp only; rw [get_apply _ _ rfl, he]; rfl, by simp [touch, hi], by simpa [touch, hi] using hp⟩
  | leave f hf hg =>
    refine ⟨inv.place, inv.told, ?_, ?_, inv.batch⟩
    · intro m hm r hr
      rcases List.mem_append.mp hm with hm | hm
      · exact inv.sent m hm r hr
      · simp only [List.mem_singleton] at hm
        subst hm
        obtain ⟨i, _, hi⟩ := List.mem_filterMap.mp hr
        obtain ⟨e, he, rfl⟩ := Option.map_eq_some_iff.mp hi
        show s.journal.entries[e.record.seq]?.map (·.record) = some e.record
        rw [inv.place i e he, he]; rfl
    · intro f' hf'
      cases hf'
      exact inv.flight f hf
  | conclude f a hf hg =>
    refine ⟨place_apply (conclude_unsealed _ _ _) inv.place, keepTold, keepSent, by simp, ?_⟩
    obtain ⟨h1, h2, h4, _⟩ := inv.flight f hf
    have hlen : 0 < f.recs.length := List.length_pos_iff.mpr h2
    have hbatch := inv.batch
    generalize conclude s.journal f.recs a = ev
    cases ev with
    | failed f => cases f <;> simp [apply, h1] <;> first | omega | exact hbatch
    | _ => simp [apply, maxRecords] <;> exact hbatch

  | look i e found r hf he hs hl => exact ⟨place_apply rfl inv.place, keepTold, keepSent, by simp [hf], inv.batch⟩
  | person i e held he hs =>
    refine ⟨place_apply rfl inv.place, keepTold, keepSent, ?_, inv.batch⟩
    intro f hf
    obtain ⟨h1, h2, h4, h3⟩ := inv.flight f hf
    refine ⟨h1, h2, h4, fun k hk => ?_⟩
    obtain ⟨e', he', hu, hp⟩ := h3 k hk
    have hne : k ≠ e.record.seq := by
      rw [inv.place i e he]; intro h; subst h; rw [he] at he'; cases he'; rw [hs] at hu; cases hu
    exact ⟨e', by dsimp only; rw [get_apply _ _ rfl, he']; simp [touch, hne], hu, hp⟩
  | notice year | resume year =>
    refine ⟨place_apply rfl inv.place, keepTold, keepSent, ?_, inv.batch⟩
    intro f hf
    obtain ⟨h1, h2, h4, h3⟩ := inv.flight f hf
    refine ⟨h1, h2, h4, fun k hk => ?_⟩
    obtain ⟨e', he', hs⟩ := h3 k hk
    exact ⟨e', by dsimp only; rw [get_apply _ _ rfl, he']; rfl, hs⟩
  | crash => exact ⟨inv.place, inv.told, inv.sent, by simp, inv.batch⟩

theorem Reachable.inv {H : String → String} {s : State} (h : Reachable H s) : Inv H s := by
  induction h with
  | start => exact inv_start H
  | step _ st ih => exact inv_step ih st

/-- **What the caller was told of is never lost**: from then on, in every state, that very record is in its place. -/
theorem what_was_acknowledged_stays {H : String → String} {s t : State} (h : Reachable H s) (l : Later H s t)
    {r : Record} (hr : r ∈ s.told) : t.journal.entries[r.seq]?.map (·.record) = some r := by
  have h0 : OnDisk s r := h.inv.told r hr
  induction l with
  | now => exact h0
  | step _ st ih => exact onDisk_step st ih

/-- **Always the same bytes.** What any message carried under a place is what the journal holds there now. -/
theorem messages_carry_what_was_sealed {H : String → String} {s : State} (h : Reachable H s) {m : Message}
    (hm : m ∈ s.sent) {r : Record} (hr : r ∈ m.records) : s.journal.entries[r.seq]?.map (·.record) = some r :=
  h.inv.sent m hm r hr

/-! ### The word of the AEAT is final and has a source -/

/-- An entry changes only while it waits for an answer or for a person. -/
theorem settled_is_final_step {H : String → String} {s s' : State} {l : Label} (inv : Inv H s) (h : Step H s l s')
    {i : Nat} {e : Entry} (he : s.journal.entries[i]? = some e) (hs : e.status.settled = true) :
    s'.journal.entries[i]? = some e := by
  have notUnknown : e.status ≠ .unknown := by intro h; rw [h] at hs; cases hs
  have notReview : e.status ≠ .needsReview := by intro h; rw [h] at hs; cases hs
  cases h with
  | sealNew q now r crash hd => dsimp only; rw [get_sealed, ite_eq_left (lt_of_get he)]; exact he
  | sealAgain => exact he
  | choose now year recs inc hf hn =>
    dsimp only; rw [get_apply _ _ rfl, he]
    have : i ∉ recs := by
      intro hi
      obtain ⟨e', he', hp⟩ := mem_queue.mp ((choice_sublist _).subset ((next_send hn).1 ▸ hi))
      rw [he] at he'; cases he'
      revert hs hp; cases e.status <;> simp [Status.settled, Status.pending, Status.held]
    simp [touch, this]
  | leave => exact he
  | conclude f a hf hg =>
    obtain ⟨h1, _, _, h3⟩ := inv.flight f hf
    dsimp only; rw [get_apply _ _ (conclude_unsealed _ _ _), he]
    have : i ∉ f.recs := by
      intro hi; obtain ⟨e', he', hu, _⟩ := h3 i hi; rw [he] at he'; cases he'; exact notUnknown hu
    simp [(conclude_touch a h1 inv.place he).1 this]
  | look k e' found r hf hk hr hl =>
    dsimp only; rw [get_apply _ _ rfl, he]
    have : i ≠ r.seq := by
      intro hi
      have : r.seq = e'.record.seq := look_seq hl
      rw [this, inv.place k e' hk] at hi; subst hi; rw [he] at hk; cases hk; exact notReview hr
    simp [touch, this]
  | person k e' held hk hr =>
    dsimp only; rw [get_apply _ _ rfl, he]
    have : i ≠ e'.record.seq := by
      rw [inv.place k e' hk]; intro hi; subst hi; rw [he] at hk; cases hk; exact notReview hr
    simp [touch, this]
  | notice | resume => dsimp only; rw [get_apply _ _ rfl, he]; rfl
  | crash => exact he

/-- **A record that the AEAT has accepted or refused is never sent again, and what is told of it never changes.** -/
theorem settled_is_final {H : String → String} {s t : State} (h : Reachable H s) (l : Later H s t) {i : Nat} {e : Entry}
    (he : s.journal.entries[i]? = some e) (hs : e.status.settled = true) : t.journal.entries[i]? = some e := by
  induction l with
  | now => exact he
  | step l st ih => exact settled_is_final_step (h.later l).inv st ih hs

/-- A line of an answer that names this record and says this of it. -/
def LineSays (a : Answer) (r : Record) (s : Status) : Prop :=
  ∃ wait csv ls, a = .lines wait csv ls ∧ ∃ l ∈ ls, l.names r = true ∧
    l.verdict = (if s = .accepted then .correct else .correctWithErrors)

/-- The AEAT, asked, shows this very record, or that the invoice that it cancels is cancelled. -/
def Shown (found : List (List Found)) (r : Record) : Prop :=
  ∃ month ∈ found, ∃ f ∈ month, f.issuer = r.body.issuer ∧ f.number = r.body.number ∧ f.date = r.body.date ∧
    ((r.op = .alta ∧ f.digest = some r.body.digest) ∨ (r.op = .cancel ∧ f.state = .cancelled))

/-- Where an accepted status comes from. -/
def Grounds (s : State) (e : Entry) : Prop :=
  (e.stated = true ∧ .person e.record true ∈ s.heard) ∨
  (e.stated = false ∧
    ((∃ m ∈ s.sent, e.record ∈ m.records ∧ ∃ a, .answer m a ∈ s.heard ∧ LineSays a e.record e.status) ∨
     (∃ found, .look e.record found ∈ s.heard ∧ Shown found e.record)))

def WasSent (s : State) (r : Record) : Prop := ∃ m ∈ s.sent, r ∈ m.records

/-- What holds of the history. -/
structure Past (s : State) : Prop where
  gone : ∀ f, s.flight = some f → f.gone = true →
    { records := at_ s.journal f.recs, rotated := f.rotated, leaving := f.leaving } ∈ s.sent
  held : ∀ (i : Nat) (e : Entry), s.journal.entries[i]? = some e → e.status.held = true → Grounds s e
  first : ∀ (i : Nat) (e : Entry), s.journal.entries[i]? = some e → e.status.pending = false → WasSent s e.record
  line : ∀ f, s.flight = some f → f.rotated = false → ∀ i ∈ f.recs, ∀ k < i, ∀ e, s.journal.entries[k]? = some e →
    k ∈ f.recs ∨ WasSent s e.record
  order : ∀ pre m post, s.sent = pre ++ m :: post → m.rotated = false → ∀ r ∈ m.records, ∀ k < r.seq, ∀ e,
    s.journal.entries[k]? = some e → ∃ m' ∈ pre ++ [m], e.record ∈ m'.records
  sorted : ∀ m ∈ s.sent, (m.records.map (·.seq)).Pairwise (· < ·) ∧ m.records.length ≤ maxRecords
  flightSorted : ∀ f, s.flight = some f → f.recs.Pairwise (· < ·)

private theorem look_shown {e : Entry} {found : List (List Found)} {b : Bool} {r : Result} (h : look e found b = some r)
    (hr : r.status.held = true) : Shown found e.record := by
  induction found generalizing b with
  | nil => unfold look at h; split at h <;> cases h; cases hr
  | cons m ms ih =>
    have up : Shown ms e.record → Shown (m :: ms) e.record := fun ⟨x, hx, y⟩ => ⟨x, List.mem_cons_of_mem _ hx, y⟩
    unfold look at h
    split at h
    · rename_i hk
      cases h
      rcases (heldBy_known hk).2 with h | ⟨f, hf, h⟩
      · rw [h] at hr; cases hr
      · exact ⟨m, by simp, f, hf, h⟩
    · exact up (ih h)
    · exact up (ih h)

private theorem resultOf_line {wait : Option Int} {csv : Option String} {ls : List Line} {e : Entry} {r : Result}
    (h : resultOf ls e = some r) (hr : r.status.held = true) : LineSays (.lines wait csv ls) e.record r.status := by
  unfold resultOf at h
  split at h
  · cases h
  · rename_i r' others heq
    have hmem : r' ∈ (ls.filter (·.names e.record)).map (verdict e) := by rw [heq]; simp
    obtain ⟨l, hl, hv⟩ := List.mem_map.mp hmem
    obtain ⟨hl, hn⟩ := List.mem_filter.mp hl
    split at h <;> cases h
    · cases hr
    · refine ⟨wait, csv, ls, rfl, l, hl, hn, ?_⟩
      subst hv
      revert hr
      unfold verdict
      cases l.verdict <;> dsimp only <;> (try split) <;> simp_all [Status.held]

private theorem at_apply {j : Journal} (ev : Event) {recs : List Nat}
    (h : ∀ i ∈ recs, ∃ e, j.entries[i]? = some e) : at_ (apply j ev) recs = at_ j recs := by
  induction recs with
  | nil => rfl
  | cons i recs ih =>
    have ih := ih fun k hk => h k (by simp [hk])
    obtain ⟨e, he⟩ := h i (by simp)
    have hlt := lt_of_get he
    have hi : ((apply j ev).entries[i]?).map (·.record) = (j.entries[i]?).map (·.record) := by
      rw [← List.getElem?_map, ← List.getElem?_map, records_apply, List.getElem?_append_left (by simpa using hlt)]
    unfold at_ at *
    rw [List.filterMap_cons, List.filterMap_cons, hi, ih]

private theorem WasSent.mono {s s' : State} {r : Record} (h : WasSent s r) (hs : s.sent ⊆ s'.sent) : WasSent s' r :=
  let ⟨m, hm, hr⟩ := h; ⟨m, hs hm, hr⟩

private theorem Grounds.mono {s s' : State} {e : Entry} (h : Grounds s e) (hs : s.sent ⊆ s'.sent)
    (hh : s.heard ⊆ s'.heard) : Grounds s' e := by
  rcases h with ⟨h1, h2⟩ | ⟨h1, ⟨m, hm, hr, a, ha, hl⟩ | ⟨found, hf, hl⟩⟩
  · exact Or.inl ⟨h1, hh h2⟩
  · exact Or.inr ⟨h1, Or.inl ⟨m, hs hm, hr, a, hh ha, hl⟩⟩
  · exact Or.inr ⟨h1, Or.inr ⟨found, hh hf, hl⟩⟩

/-- For a journal that only grew or changed entries, an entry of the new one was there before with the same record. -/
private theorem get_old {j : Journal} {ev : Event} (hu : isSealed ev = none) {i : Nat} {e : Entry}
    (h : (apply j ev).entries[i]? = some e) : ∃ e₀, j.entries[i]? = some e₀ ∧ e = touch j ev i e₀ ∧ e.record = e₀.record := by
  rw [get_apply j ev hu] at h
  obtain ⟨e₀, he₀, rfl⟩ := Option.map_eq_some_iff.mp h
  exact ⟨e₀, he₀, rfl, touch_record _ _ _ _⟩

/-- A choice that is not rotated takes the oldest pending records. -/
private theorem choice_takes_the_oldest {j : Journal} (hr : rotated j = false) {i k : Nat} (hi : i ∈ choice j) (hk : k < i)
    (hq : k ∈ queue j) : k ∈ choice j := by
  have hc : choice j = (queue j).take j.batch := by
    unfold choice
    unfold rotated at hr
    cases h : j.refused with
    | none => simp
    | some r => rw [h] at hr; simp at hr; simp [Nat.not_le.mpr hr]
  rw [hc] at hi ⊢
  have hs := queue_sorted j
  rw [← List.take_append_drop j.batch (queue j)] at hs hq
  rcases List.mem_append.mp hq with h | h
  · exact h
  · exact absurd ((List.pairwise_append.mp hs).2.2 i hi k h) (by omega)

private theorem at_seqs {j : Journal} (place : ∀ (i : Nat) (e : Entry), j.entries[i]? = some e → e.record.seq = i)
    {recs : List Nat} (h : ∀ i ∈ recs, ∃ e, j.entries[i]? = some e) : (at_ j recs).map (·.seq) = recs := by
  induction recs with
  | nil => rfl
  | cons i recs ih =>
    obtain ⟨e, he⟩ := h i (by simp)
    have := ih (fun k hk => h k (by simp [hk]))
    unfold at_ at *
    simp [he, place i e he, this]

private theorem mem_at {j : Journal} {recs : List Nat} {i : Nat} {e : Entry} (hi : i ∈ recs) (he : j.entries[i]? = some e) :
    e.record ∈ at_ j recs := List.mem_filterMap.mpr ⟨i, hi, by rw [he]; rfl⟩

theorem past_start : Past start where
  gone := by simp [start]
  held := by simp [start, Journal.empty]
  first := by simp [start, Journal.empty]
  line := by simp [start]
  order := by simp [start]
  sorted := by simp [start]
  flightSorted := by simp [start]

/-- The parts that only a change of the journal can break, for an event that adds no record. -/
private theorem past_event {s : State} (past : Past s) (inv : Inv H s) {ev : Event} (hu : isSealed ev = none)
    {heard : List Heard} (hh : s.heard ⊆ heard) {flight : Option Flight}
    (hf : ∀ f, flight = some f → s.flight = some f)
    (change : ∀ (i : Nat) (e : Entry), s.journal.entries[i]? = some e →
      let e' := touch s.journal ev i e
      (e'.status.held = true → e.status.held = false → Grounds { s with heard } e') ∧
      (e'.status.held = true → e.status.held = true → e' = e) ∧
      (e'.status.pending = false → e.status.pending = true → WasSent s e.record)) :
    Past { s with journal := apply s.journal ev, flight, heard } where
  gone f h1 h2 := by
    have h := past.gone f (hf f h1) h2
    have h3 := (inv.flight f (hf f h1)).2.2.2
    dsimp only
    rw [at_apply ev (fun i hi => (h3 i hi).imp fun _ h => h.1)]; exact h
  held i e h hs := by
    obtain ⟨e₀, he₀, rfl, _⟩ := get_old hu h
    have c := change i e₀ he₀
    by_cases h0 : e₀.status.held = true
    · rw [c.2.1 hs h0]
      exact (past.held i e₀ he₀ h0).mono (List.Subset.refl _) hh
    · exact c.1 hs (by simpa using h0)
  first i e h hs := by
    obtain ⟨e₀, he₀, rfl, hr⟩ := get_old hu h
    rw [hr]
    by_cases h0 : e₀.status.pending = true
    · exact (change i e₀ he₀).2.2 hs h0
    · exact past.first i e₀ he₀ (by simpa using h0)
  line f h1 h2 i hi k hk e h := by
    obtain ⟨e₀, he₀, _, hr⟩ := get_old hu h
    rw [hr]; exact past.line f (hf f h1) h2 i hi k hk e₀ he₀
  order pre m post h1 h2 r hr k hk e h := by
    obtain ⟨e₀, he₀, _, hr'⟩ := get_old hu h
    rw [hr']; exact past.order pre m post h1 h2 r hr k hk e₀ he₀
  sorted := past.sorted
  flightSorted f h := past.flightSorted f (hf f h)

theorem past_step {H : String → String} {s s' : State} {l : Label} (inv : Inv H s) (past : Past s) (h : Step H s l s') :
    Past s' := by
  cases h with
  | sealNew q now r crash hd =>
    have hseq : r.seq = s.journal.entries.length := by obtain ⟨_, _, _, _, _, _, _, _, hr⟩ := judge_new hd; rw [hr]
    -- A record before some place that is taken is an old one.
    have old : ∀ (i : Nat) (e : Entry), i < s.journal.entries.length →
        (apply s.journal (.sealed r)).entries[i]? = some e → s.journal.entries[i]? = some e := by
      intro i e hi h; rwa [get_sealed, ite_eq_left hi] at h
    have split : ∀ (i : Nat) (e : Entry), (apply s.journal (.sealed r)).entries[i]? = some e →
        s.journal.entries[i]? = some e ∨ e = fresh r := by
      intro i e h
      rw [get_sealed] at h
      split at h
      · exact Or.inl h
      · split at h <;> cases h; exact Or.inr rfl
    refine ⟨?_, ?_, ?_, ?_, ?_, past.sorted, past.flightSorted⟩
    · intro f h1 h2
      have h3 := (inv.flight f h1).2.2.2
      dsimp only
      rw [at_apply _ (fun i hi => (h3 i hi).imp fun _ h => h.1)]; exact past.gone f h1 h2
    · intro i e h hs
      rcases split i e h with h | rfl
      · exact (past.held i e h hs).mono (List.Subset.refl _) (List.Subset.refl _)
      · cases hs
    · intro i e h hs
      rcases split i e h with h | rfl
      · exact past.first i e h hs
      · cases hs
    · intro f h1 h2 i hi k hk e h
      obtain ⟨e', he', _⟩ := (inv.flight f h1).2.2.2 i hi
      exact past.line f h1 h2 i hi k hk e (old k e (Nat.lt_trans hk (lt_of_get he')) h)
    · intro pre m post h1 h2 x hx k hk e h
      have hd := inv.sent m (by rw [h1]; simp) x hx
      obtain ⟨e', he', _⟩ := Option.map_eq_some_iff.mp hd
      exact past.order pre m post h1 h2 x hx k hk e (old k e (Nat.lt_trans hk (lt_of_get he')) h)
  | sealAgain q now r hd => exact ⟨past.gone, past.held, past.first, past.line, past.order, past.sorted, past.flightSorted⟩
  | choose now year recs inc hf hn =>
    obtain ⟨hc, hne, _⟩ := next_send hn
    have base := past_event (H := H) past inv (ev := .sending now recs inc (carried s.journal year)) rfl (heard := s.heard) (List.Subset.refl _)
      (flight := none) (by simp) (by
        intro i e he
        dsimp only [touch]
        split <;> simp_all [Status.held, Status.pending]
        intro h1 h2 h3; exact absurd h1 (by simp [h2, h3]))
    refine ⟨(by intro f h1 h2; cases h1; cases h2), base.held, base.first, ?_, base.order, base.sorted, ?_⟩
    · intro f h1 h2 i hi k hk e he
      cases h1
      obtain ⟨e₀, he₀, _, hr⟩ := get_old rfl he
      by_cases hp : e₀.status.pending = true
      · left
        dsimp only at hi ⊢
        rw [hc] at hi ⊢
        exact choice_takes_the_oldest h2 hi hk (mem_queue.mpr ⟨e₀, he₀, hp⟩)
      · right; rw [hr]; exact past.first k e₀ he₀ (by simpa using hp)
    · intro f h1; cases h1
      dsimp only; rw [hc]; exact (queue_sorted _).sublist (choice_sublist _)
  | leave f hf hg =>
    have h3 := (inv.flight f hf).2.2.2
    have sub : s.sent ⊆ s.sent ++ [{ records := at_ s.journal f.recs, rotated := f.rotated, leaving := f.leaving }] :=
      List.subset_append_left _ _
    have seqs := at_seqs inv.place (fun i hi => (h3 i hi).imp fun _ h => h.1)
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro f' h1 _; cases h1; simp
    · intro i e h hs; exact (past.held i e h hs).mono sub (List.Subset.refl _)
    · intro i e h hs; exact (past.first i e h hs).mono sub
    · intro f' h1 h2 i hi k hk e he
      cases h1
      exact (past.line f hf h2 i hi k hk e he).imp id fun h => h.mono sub
    · intro pre m post h1 h2 r hr k hk e he
      rcases List.append_eq_append_iff.mp h1 with ⟨as, ha, hb⟩ | ⟨bs, ha, hb⟩
      · -- The new message, or one that is not there.
        cases as with
        | nil =>
          simp only [List.nil_append, List.cons.injEq] at hb
          obtain ⟨rfl, _⟩ := hb
          have hr' : r.seq ∈ f.recs := by rw [← seqs]; exact List.mem_map_of_mem hr
          rcases past.line f hf h2 r.seq hr' k hk e he with h | ⟨m', hm', hx⟩
          · exact ⟨_, List.mem_append_right _ (List.mem_singleton.mpr rfl), mem_at h he⟩
          · exact ⟨m', by simp at ha; simp [ha, hm'], hx⟩
        | cons a as => simp at hb
      · cases bs with
        | nil =>
          simp only [List.nil_append, List.cons.injEq] at hb
          obtain ⟨rfl, _⟩ := hb
          have hr' : r.seq ∈ f.recs := by rw [← seqs]; exact List.mem_map_of_mem hr
          rcases past.line f hf h2 r.seq hr' k hk e he with h | ⟨m', hm', hx⟩
          · exact ⟨_, List.mem_append_right _ (List.mem_singleton.mpr rfl), mem_at h he⟩
          · exact ⟨m', by simp at ha; simp [← ha, hm'], hx⟩
        | cons b bs =>
          simp only [List.cons_append, List.cons.injEq] at hb
          obtain ⟨rfl, _⟩ := hb
          exact past.order pre m bs ha h2 r hr k hk e he
    · intro m hm
      rcases List.mem_append.mp hm with hm | hm
      · exact past.sorted m hm
      · simp only [List.mem_singleton] at hm; subst hm
        dsimp only
        rw [seqs]
        refine ⟨past.flightSorted f hf, ?_⟩
        have := congrArg List.length seqs
        rw [List.length_map] at this
        rw [this]; exact (inv.flight f hf).2.2.1
    · intro f' h1; cases h1; exact past.flightSorted f hf
  | conclude f a hf hg =>
    obtain ⟨h1, _, _, h3⟩ := inv.flight f hf
    have hsent := past.gone f hf hg
    refine past_event (H := H) past inv (conclude_unsealed _ _ _) (List.subset_cons_self _ _) (flight := none) (by simp) ?_
    intro i e he
    have ht := conclude_touch a h1 inv.place he
    by_cases hi : i ∈ f.recs
    · obtain ⟨e', he', hu, hp⟩ := h3 i hi
      rw [he] at he'; cases he'
      have hm := mem_at hi he
      have hw : WasSent s e.record := ⟨_, hsent, hm⟩
      refine ⟨?_, by simp [hu, Status.held], fun _ _ => hw⟩
      intro hh _
      generalize touch s.journal (conclude s.journal f.recs a) i e = e' at hh ht
      cases ht.2 with
      | same => rw [hu] at hh; cases hh
      | back => dsimp only at hh; revert hh hp; cases e.prior <;> simp [Status.held, Status.pending]
      | aside code status hs => rcases hs with rfl | rfl <;> cases hh
      | told wait csv ls r csv' hla hr =>
        exact Or.inr ⟨rfl, Or.inl ⟨_, hsent, hm, a, by simp, by rw [hla]; exact resultOf_line hr hh⟩⟩
    · dsimp only; rw [ht.1 hi]
      exact ⟨by simp_all, fun _ _ => rfl, by simp_all⟩
  | look i e found r hf he hs hl =>
    refine past_event (H := H) past inv rfl (List.subset_cons_self _ _) (fun f h => h) ?_
    intro k e' he'
    dsimp only [touch]
    split
    · rename_i hk
      rw [hk, look_seq hl, inv.place i e he, he] at he'; cases he'
      have hw : r.status.held = true → Shown found e.record := look_shown hl
      refine ⟨fun hh _ => Or.inr ⟨rfl, Or.inr ⟨found, by simp [take], hw hh⟩⟩, ?_, ?_⟩ <;>
        simp [hs, Status.held, Status.pending]
    · exact ⟨by simp_all, fun _ _ => rfl, by simp_all⟩
  | person i e held he hs =>
    refine past_event (H := H) past inv rfl (List.subset_cons_self _ _) (fun f h => h) ?_
    intro k e' he'
    dsimp only [touch]
    split
    · rename_i hk
      rw [hk, inv.place i e he, he] at he'; cases he'
      refine ⟨?_, ?_, ?_⟩
      · cases held
        · intro hh; cases hh
        · intro _ _; exact Or.inl ⟨rfl, by simp [take]⟩
      all_goals simp [hs, Status.held, Status.pending]
    · exact ⟨by simp_all, fun _ _ => rfl, by simp_all⟩
  | notice year | resume year =>
    exact past_event (H := H) past inv rfl (List.Subset.refl _) (fun f h => h)
      (fun i e he => ⟨by simp_all [touch], fun _ _ => rfl, by simp_all [touch]⟩)
  | crash => exact ⟨by simp, past.held, past.first, by simp, past.order, past.sorted, by simp⟩

theorem Reachable.past {H : String → String} {s : State} (h : Reachable H s) : Past s := by
  induction h with
  | start => exact past_start
  | step h st ih => exact past_step h.inv ih st

/-- **No record is told as accepted without a source.** Either a person said it, and the journal marks it so (`stated`);
    or a line of the answer to a message that left with this record names its issuer, its number, its date and its
    operation, and says so; or the AEAT, asked, showed this record's own digest (for a cancellation: that the invoice is
    cancelled). A lost answer, a fault, a duplicate or a line about another record never does it. -/
theorem accepted_has_grounds {H : String → String} {s : State} (h : Reachable H s) {e : Entry} (he : e ∈ s.journal.entries)
    (hs : e.status.held = true) : Grounds s e := by
  obtain ⟨i, hi⟩ := List.getElem?_of_mem he
  exact h.past.held i e hi hs

/-- **Order (art. 16.1).** When a message leaves with a record, every older record leaves with it or left before. The one
    exception is a message chosen while the queue is rotated: after two records in a row that the AEAT could not read. -/
theorem no_record_overtakes {H : String → String} {s : State} (h : Reachable H s) {before after : List Message} {m : Message}
    (hm : s.sent = before ++ m :: after) (hr : m.rotated = false) {r : Record} (h1 : r ∈ m.records) {older : Entry}
    (h2 : older ∈ s.journal.entries) (h3 : older.record.seq < r.seq) :
    ∃ m' ∈ before ++ [m], older.record ∈ m'.records := by
  obtain ⟨i, hi⟩ := List.getElem?_of_mem h2
  rw [h.inv.place i older hi] at h3
  exact h.past.order before m after hm hr r h1 i h3 older hi

/-- **A message (arts. 16.1 and 16.2)** carries its records in the order in which they were sealed, none twice, and at
    most 1000. This holds of the rotated ones too. -/
theorem a_message_is_in_order {H : String → String} {s : State} (h : Reachable H s) {m : Message} (hm : m ∈ s.sent) :
    (m.records.map (·.seq)).Pairwise (· < ·) ∧ m.records.length ≤ 1000 := h.past.sorted m hm

/-- **Nothing pending is forgotten**: while a record is pending, the program sends or says how long it waits. -/
theorem pending_is_never_idle {H : String → String} {s : State} (h : Reachable H s) {e : Entry}
    (he : e ∈ s.journal.entries) (hp : e.status.pending = true) (now : Int) : next s.journal now ≠ .idle := by
  obtain ⟨i, hi⟩ := List.getElem?_of_mem he
  have hq : i ∈ queue s.journal := mem_queue.mpr ⟨e, hi, hp⟩
  have hc : choice s.journal ≠ [] := by
    have some_of : ∀ l : List Nat, (if l.isEmpty then queue s.journal else l) ≠ [] := by
      intro l h0
      split at h0
      · rw [h0] at hq; cases hq
      · simp_all
    unfold choice
    intro h0
    rcases List.take_eq_nil_iff.mp h0 with h0 | h0
    · have := h.inv.batch.1; omega
    · exact some_of _ h0
  unfold next
  simp only [hc, ite_false]
  split <;> simp

/-- **The pause (art. 16.2).** A message is chosen only once the seconds that the AEAT asked for have gone by since the
    last one, unless the clock was set back by more than a minute. -/
theorem a_message_waits {j : Journal} {now last : Int} {recs : List Nat} {incident : Bool}
    (h : next j now = .send recs incident) (hl : j.lastSent = some last) : last + j.wait ≤ now ∨ now + 60 < last := by
  have := (next_send h).2.2
  unfold left at this
  rw [hl] at this
  dsimp only at this
  split at this <;> omega

end Verifactu.Queue
