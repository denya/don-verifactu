import Verifactu.Queue

/-!
# The records of an environment over time

What every reachable journal says of its records: their chain, their requests, their invoices, their times, their numbers.
-/

namespace Verifactu.Sealed

open Verifactu.Chain Verifactu.Journal Verifactu.Queue

def records (s : State) : List Record := s.journal.entries.map (·.record)

theorem history_nil {j : Journal} {number : String} (h : ofNumber j number = []) :
    history j number = { held := false, cancelled := false, last := none } := by unfold history; rw [h]; rfl

theorem history_last {j : Journal} {number : String} {before : List Entry} {e : Entry}
    (h : ofNumber j number = before ++ [e]) :
    (history j number).last = some (e.record.op, e.status) ∧
      (e.status.held = true → (history j number).cancelled = (e.record.op == .cancel)) := by
  unfold history
  rw [h, List.foldl_append]
  simp only [List.foldl_cons, List.foldl_nil]
  unfold History.add
  constructor
  · rfl
  · intro hh; simp [hh]

private theorem settled_ok {h : History} {x : Op × Status} (hs : settled h = .ok x) :
    h.last = some x ∧ x.2.settled = true ∧ h.cancelled = false := by
  unfold settled at hs
  split at hs
  · cases hs
  · rename_i op st hl
    split at hs
    · cases hs
    · rename_i h1
      split at hs
      · cases hs
      · rename_i h2; cases hs; exact ⟨hl, by simpa using h1, by simpa using h2⟩

/-- A mark is given to the first record of an invoice, or once the last one is settled and has not cancelled it. -/
private theorem markOf_ok {h : History} {q : Request} {m : Mark} (hm : markOf h q = .ok m) :
    (m = .first ∧ h.last = none ∧ q.op = .alta) ∨ (m ≠ .first ∧ ∃ x, settled h = .ok x) := by
  unfold markOf at hm
  split at hm
  · right
    cases hs : settled h with
    | error e => rw [hs] at hm; cases hm
    | ok x => rw [hs] at hm; cases hm; exact ⟨by simp, x, rfl⟩
  · split at hm
    · rename_i hn; cases hm; left; exact ⟨rfl, by simpa using hn, by assumption⟩
    · cases hm
  · right
    cases hs : settled h with
    | error e => rw [hs] at hm; cases hm
    | ok x =>
      rw [hs] at hm
      refine ⟨?_, x, rfl⟩
      simp only [Except.map, Except.ok.injEq] at hm
      subst hm
      split
      · simp
      · split <;> simp

/-- What holds of two records, the earlier one first. -/
structure Order (a b : Entry) : Prop where
  request : a.record.requestId ≠ b.record.requestId
  time : a.record.sealedAt ≤ b.record.sealedAt
  date : a.record.body.number = b.record.body.number → a.record.body.date = b.record.body.date
  /-- The later one was sealed once the AEAT had answered about the earlier one, and not after a cancellation. -/
  settled : a.record.body.number = b.record.body.number →
    a.status.settled = true ∧ ¬(a.record.op = .cancel ∧ a.status.held = true)
  first : a.record.body.number = b.record.body.number → b.record.mark ≠ .first

structure Holds (H : String → String) (s : State) : Prop where
  chain : Good H (s.journal.entries.map (·.record.body))
  order : ∀ (i k : Nat) (a b : Entry), i < k → s.journal.entries[i]? = some a → s.journal.entries[k]? = some b → Order a b

/-- What `judge` has seen of the earlier records of the invoice of a new one. -/
private theorem judged {H : String → String} {s : State} (hold : Holds H s) {q : Request} {now : Int} {r : Record}
    (hj : judge H s.journal q now = .new r) (i : Nat) (a : Entry) (ha : s.journal.entries[i]? = some a) :
    Order a (fresh r) := by
  obtain ⟨hf, hd, series, mark, time, _, hm, ht, hr⟩ := judge_new hj
  have hmem := List.mem_of_getElem? ha
  have hnum : r.body.number = q.content.number ∧ r.body.date = q.content.date := by
    rw [hr]; exact ⟨sealed_number _ _ _, sealed_date _ _ _⟩
  have inOf : a.record.body.number = r.body.number → a ∈ ofNumber s.journal q.content.number := by
    intro h; exact List.mem_filter.mpr ⟨hmem, by simp [h, hnum.1]⟩
  have hset : a.record.body.number = r.body.number →
      mark ≠ .first ∧ a.status.settled = true ∧ ¬(a.record.op = .cancel ∧ a.status.held = true) := by
    intro hn
    have hin := inOf hn
    rcases List.eq_nil_or_concat (ofNumber s.journal q.content.number) with h0 | ⟨before, e, h0⟩
    · rw [h0] at hin; cases hin
    · rw [List.concat_eq_append] at h0
      obtain ⟨hl, hc⟩ := history_last h0
      rcases markOf_ok hm with ⟨_, hn, _⟩ | ⟨hne, x, hx⟩
      · rw [hl] at hn; cases hn
      · obtain ⟨h1, h2, h3⟩ := settled_ok hx
        rw [hl] at h1; cases h1
        refine ⟨hne, ?_⟩
        rw [h0] at hin
        rcases List.mem_append.mp hin with hin | hin
        · -- An earlier one than the last: it stands before it in the journal.
          have hpw : (ofNumber s.journal q.content.number).Pairwise Order := by
            unfold ofNumber
            apply List.Pairwise.filter
            rw [List.pairwise_iff_getElem]
            intro x y hx hy hxy
            exact hold.order x y _ _ hxy (List.getElem?_eq_getElem hx) (List.getElem?_eq_getElem hy)
          rw [h0] at hpw
          have ho := (List.pairwise_append.mp hpw).2.2 a hin e (by simp)
          have he : e.record.body.number = q.content.number := by
            have : e ∈ ofNumber s.journal q.content.number := by rw [h0]; simp
            simpa using (List.mem_filter.mp this).2
          exact ho.settled (by rw [hn, hnum.1, he])
        · simp only [List.mem_singleton] at hin; subst hin
          refine ⟨h2, ?_⟩
          rintro ⟨hop, hh⟩
          rw [hc hh, hop] at h3; cases h3
  refine ⟨?_, ?_, ?_, fun h => (hset h).2, ?_⟩
  · intro h
    have := List.find?_eq_none.mp hf a hmem
    apply this
    have : r.requestId = q.requestId := by rw [hr]
    simp only [fresh] at h
    simp [h, this]
  · have htime : r.sealedAt = time := by rw [hr]
    simp only [fresh]; rw [htime]
    unfold stamp at ht
    split at ht
    · rename_i hl
      rw [List.getLast?_eq_none_iff] at hl; rw [hl] at hmem; cases hmem
    · rename_i e hl
      split at ht
      · cases ht
      · cases ht
        have hle : a.record.sealedAt ≤ e.record.sealedAt := by
          rw [List.getLast?_eq_getElem?] at hl
          by_cases hik : i = s.journal.entries.length - 1
          · rw [hik, hl] at ha; cases ha; exact Int.le_refl _
          · have := (List.getElem?_eq_some_iff.mp ha).1
            exact (hold.order i _ a e (by omega) ha hl).time
        omega
  · intro h
    simp only [fresh] at h ⊢
    have := List.any_eq_false.mp hd a (inOf h)
    rw [hnum.2]; simpa using this
  · intro h
    have : r.mark = mark := by rw [hr]
    simp only [fresh] at h ⊢
    rw [this]; exact (hset h).1

/-- A change of statuses keeps the order, for a settled entry does not change. -/
private theorem order_kept {a a' b b' : Entry} (h : Order a b) (ha : a'.record = a.record) (hb : b'.record = b.record)
    (hs : a.status.settled = true → a' = a) : Order a' b' := by
  refine ⟨by rw [ha, hb]; exact h.request, by rw [ha, hb]; exact h.time, by rw [ha, hb]; exact h.date, ?_,
    by rw [ha, hb]; exact h.first⟩
  intro hn
  rw [ha, hb] at hn
  have := h.settled hn
  rw [hs this.1]; exact this

theorem holds {H : String → String} {s : State} (h : Reachable H s) : Holds H s := by
  induction h with
  | start => exact ⟨by simp [start, Journal.empty, Good, Linked], by simp [start, Journal.empty]⟩
  | @step s s' l hr st ih =>
    have inv := hr.inv
    by_cases hnew : ∃ ev, s'.journal = apply s.journal ev ∧ isSealed ev = none
    · obtain ⟨ev, he, hu⟩ := hnew
      have back : ∀ (i : Nat) (e' : Entry), s'.journal.entries[i]? = some e' →
          ∃ e, s.journal.entries[i]? = some e ∧ e'.record = e.record ∧ (e.status.settled = true → e' = e) := by
        intro i e' h'
        have h'' := h'
        rw [he, get_apply _ _ hu] at h''
        obtain ⟨e, h1, h2⟩ := Option.map_eq_some_iff.mp h''
        refine ⟨e, h1, by rw [← h2, touch_record], fun hs => ?_⟩
        have := settled_is_final_step inv st h1 hs
        rw [h'] at this; exact Option.some.inj this
      constructor
      · have : s'.journal.entries.map (·.record.body) = s.journal.entries.map (·.record.body) := by
          have := records_apply s.journal ev
          rw [hu, Option.toList_none, List.append_nil] at this
          have := congrArg (List.map (·.body)) this
          rw [he]; simpa [List.map_map, Function.comp_def] using this
        rw [this]; exact ih.chain
      · intro i k a b hik ha hb
        obtain ⟨a₀, h1, h2, h3⟩ := back i a ha
        obtain ⟨b₀, h4, h5, _⟩ := back k b hb
        exact order_kept (ih.order i k a₀ b₀ hik h1 h4) h2 h5 h3
    · cases st with
      | sealNew q now r crash hd =>
        obtain ⟨_, _, _, _, _, _, _, _, hr'⟩ := judge_new hd
        constructor
        · have : (apply s.journal (.sealed r)).entries.map (·.record.body) =
              s.journal.entries.map (·.record.body) ++ [r.body] := by
            have := congrArg (List.map (·.body)) (records_apply s.journal (.sealed r))
            simpa [List.map_map, Function.comp_def, isSealed] using this
          dsimp only
          rw [this, hr']
          exact good_append_sealed _ ih.chain
        · intro i k a b hik ha hb
          dsimp only at ha hb
          rw [get_sealed] at ha hb
          split at hb
          · rw [ite_eq_left (by omega)] at ha; exact ih.order i k a b hik ha hb
          · split at hb
            · cases hb
              rw [ite_eq_left (by omega)] at ha
              exact judged ih hd i a ha
            · cases hb
      | conclude f a hf hg => exact absurd ⟨_, rfl, conclude_unsealed _ _ _⟩ hnew
      | sealAgain => exact ⟨ih.chain, ih.order⟩
      | leave => exact ⟨ih.chain, ih.order⟩
      | crash => exact ⟨ih.chain, ih.order⟩
      | _ => refine absurd ?_ hnew; dsimp only; exact ⟨_, rfl, rfl⟩

/-- **The chain (arts. 7 and 13)** of every reachable journal is good: `verifactu verify` finds nothing, unless somebody
    has touched the disk. -/
theorem chain_is_good {H : String → String} {s : State} (h : Reachable H s) :
    problems H ((records s).map (·.body)) = [] := by
  rw [problems_none_iff]
  have := (holds h).chain
  simpa [records, List.map_map, Function.comp_def] using this

private theorem unique {H : String → String} {s : State} (h : Reachable H s) {P : Entry → Entry → Prop}
    (hp : ∀ a b, Order a b → ¬P a b ∧ ¬P b a) {i k : Nat} {a b : Entry} (ha : s.journal.entries[i]? = some a)
    (hb : s.journal.entries[k]? = some b) (hab : P a b) : i = k := by
  rcases Nat.lt_trichotomy i k with hik | hik | hik
  · exact absurd hab (hp a b ((holds h).order i k a b hik ha hb)).1
  · exact hik
  · exact absurd hab (hp b a ((holds h).order k i b a hik hb ha)).2

/-- **One record for each request.** -/
theorem a_request_seals_once {H : String → String} {s : State} (h : Reachable H s) {i k : Nat} {a b : Entry}
    (ha : s.journal.entries[i]? = some a) (hb : s.journal.entries[k]? = some b)
    (hr : a.record.requestId = b.record.requestId) : i = k :=
  unique h (P := fun a b => a.record.requestId = b.record.requestId)
    (fun _ _ o => ⟨o.request, fun e => o.request e.symm⟩) ha hb hr

/-- **A repeated request is answered with its own record**, at any time and whatever has happened since; and with other data
    it is refused. -/
theorem a_repeated_request {H : String → String} {s : State} (h : Reachable H s) {e : Entry} (he : e ∈ s.journal.entries)
    {q : Request} (hq : q.requestId = e.record.requestId) (now : Int) :
    judge H s.journal q now = if e.record.request = q.request then .done e.record else .refuse .requestChanged := by
  unfold judge
  split
  · rename_i e' hf
    have h1 := List.mem_of_find?_eq_some hf
    have h2 : e'.record.requestId = q.requestId := by simpa using List.find?_some hf
    obtain ⟨i, hi⟩ := List.getElem?_of_mem he
    obtain ⟨k, hk⟩ := List.getElem?_of_mem h1
    have := a_request_seals_once h hk hi (by rw [h2, hq])
    subst this; rw [hi] at hk; cases hk
    simp
  · rename_i hf
    exact absurd (by simp [hq]) (List.find?_eq_none.mp hf e he)

/-- **A number is used once**: one invoice has one first record, and all its records have one date. -/
theorem a_number_is_used_once {H : String → String} {s : State} (h : Reachable H s) {i k : Nat} {a b : Entry}
    (ha : s.journal.entries[i]? = some a) (hb : s.journal.entries[k]? = some b)
    (hn : a.record.body.number = b.record.body.number) :
    a.record.body.date = b.record.body.date ∧ (a.record.mark = .first → b.record.mark = .first → i = k) := by
  rcases Nat.lt_trichotomy i k with hik | rfl | hik
  · have o := (holds h).order i k a b hik ha hb
    exact ⟨o.date hn, fun _ hf => absurd hf (o.first hn)⟩
  · rw [ha] at hb; cases hb; exact ⟨rfl, fun _ _ => rfl⟩
  · have o := (holds h).order k i b a hik hb ha
    exact ⟨(o.date hn.symm).symm, fun hf _ => absurd hf (o.first hn.symm)⟩

/-- **Nothing follows an accepted cancellation**, and no record of an invoice was sealed while an earlier one of it had no
    settled answer. -/
theorem later_records_of_an_invoice {H : String → String} {s : State} (h : Reachable H s) {i k : Nat} {a b : Entry}
    (hik : i < k) (ha : s.journal.entries[i]? = some a) (hb : s.journal.entries[k]? = some b)
    (hn : a.record.body.number = b.record.body.number) :
    a.status.settled = true ∧ ¬(a.record.op = .cancel ∧ a.status.held = true) :=
  ((holds h).order i k a b hik ha hb).settled hn

/-- **Time does not go back** along the chain (art. 7.e). -/
theorem times_do_not_go_back {H : String → String} {s : State} (h : Reachable H s) {i k : Nat} {a b : Entry}
    (hik : i < k) (ha : s.journal.entries[i]? = some a) (hb : s.journal.entries[k]? = some b) :
    a.record.sealedAt ≤ b.record.sealedAt := ((holds h).order i k a b hik ha hb).time

/-! ### Numbers -/

open Verifactu.Series (Ledger Kept)

private theorem ledger_first {ks : List Kept} (h : Ledger ks) {k : Kept} (hk : k ∈ ks) :
    ∃ f ∈ ks, f.alta = true ∧ f.number = k.number := by
  induction h generalizing k with
  | empty => cases hk
  | new _ _ _ ih =>
    rcases List.mem_append.mp hk with hk | hk
    · obtain ⟨f, hf, h⟩ := ih hk; exact ⟨f, by simp [hf], h⟩
    · exact ⟨k, by simp_all, by simp_all, rfl⟩
  | @again ks o alta _ ho ha ih =>
    rcases List.mem_append.mp hk with hk | hk
    · obtain ⟨f, hf, h⟩ := ih hk; exact ⟨f, by simp [hf], h⟩
    · simp only [List.mem_singleton] at hk; subst hk
      exact ⟨o, by simp [ho], ha, rfl⟩

/-- `verifactu issue` numbers each new invoice with `Series.number`. While a journal grows only so, and by corrections and
    cancellations, `Series.no_gaps` and `Series.one_invoice_each` hold of it. -/
theorem issuing_keeps_the_ledger {H : String → String} {j : Journal} (h : Ledger (ledger j)) {q : Request} {now : Int}
    {r : Record} (hj : judge H j q now = .new r)
    (hi : r.mark = .first → ∃ usual stated asked s,
      Series.number (ledger j) usual stated asked = .ok (q.content.number, s) ∧ q.series = some s) :
    Ledger (ledger (apply j (.sealed r))) := by
  obtain ⟨_, _, series, mark, time, hs, hm, _, hr⟩ := judge_new hj
  have hl : ledger (apply j (.sealed r)) = ledger j ++ [r.kept] := by
    have := congrArg (List.map Record.kept) (records_apply j (.sealed r))
    simpa [ledger, List.map_map, Function.comp_def, isSealed] using this
  have hk : r.kept = { alta := q.op == .alta, number := q.content.number, series } := by
    rw [hr]; simp [Record.kept, sealed_number]
  rw [hl, hk]
  have none_of : ofNumber j q.content.number = [] → ∀ k ∈ ledger j, k.number ≠ q.content.number := by
    intro h0 k hk he
    obtain ⟨e, he', rfl⟩ := List.mem_map.mp hk
    have : e ∈ ofNumber j q.content.number := List.mem_filter.mpr ⟨he', by simpa [Record.kept] using he⟩
    rw [h0] at this; cases this
  rcases markOf_ok hm with ⟨hf, hn, hop⟩ | ⟨_, x, hx⟩
  · have h0 : ofNumber j q.content.number = [] := by
      rcases List.eq_nil_or_concat (ofNumber j q.content.number) with h0 | ⟨b, e, h0⟩
      · exact h0
      · rw [List.concat_eq_append] at h0; rw [(history_last h0).1] at hn; cases hn
    obtain ⟨usual, stated, asked, s, h1, h2⟩ := hi (by rw [hr]; exact hf)
    have hfollow : Series.Follows (ledger j) s q.content.number := by
      rcases Series.number_follows h1 with ⟨k, hk, he⟩ | hf
      · exact absurd he (none_of h0 k hk)
      · exact hf
    obtain ⟨c, hc, hd, _⟩ := hfollow
    have hser : series = some s := by
      unfold seriesFor at hs
      simp only [hop, hn, Option.isNone_none, ite_true, h2, Series.ofNumber, hc, Option.any_some, hd] at hs
      split at hs
      · rename_i heq
        subst heq
        rw [Series.rest_self] at hc; cases hc; cases hd
      · cases hs; rfl
    rw [hser, hop]
    exact .new h h1 (none_of h0)
  · obtain ⟨h1, _, _⟩ := settled_ok hx
    have hne : ∃ e ∈ j.entries, e.record.body.number = q.content.number := by
      rcases List.eq_nil_or_concat (ofNumber j q.content.number) with h0 | ⟨b, e, h0⟩
      · rw [history_nil h0] at h1; cases h1
      · have : e ∈ ofNumber j q.content.number := by rw [h0]; simp
        have := List.mem_filter.mp this
        exact ⟨e, this.1, by simpa using this.2⟩
    obtain ⟨e, he, hen⟩ := hne
    obtain ⟨f, hf, ha, hfn⟩ := ledger_first h (List.mem_map.mpr ⟨e, he, rfl⟩)
    have hown : ∃ g ∈ ledger j, g.alta = true ∧ g.number = q.content.number ∧
        Series.ofInvoice (ledger j) q.content.number = g.series := by
      unfold Series.ofInvoice
      cases hg : (ledger j).find? fun k => k.number == q.content.number && k.alta with
      | none =>
        have := List.find?_eq_none.mp hg f hf
        simp [ha, hfn, Record.kept, hen] at this
      | some g =>
        have := List.find?_some hg
        simp only [Bool.and_eq_true, beq_iff_eq] at this
        exact ⟨g, List.mem_of_find?_eq_some hg, this.2, this.1, rfl⟩
    obtain ⟨g, hg, hga, hgn, hgs⟩ := hown
    have hser : series = g.series := by
      unfold seriesFor at hs
      rw [h1] at hs
      dsimp only at hs
      split at hs
      · cases hs; exact hgs
      · simp only [Option.isNone_some, Bool.false_eq_true, ite_false] at hs
        split at hs
        · cases hs
        · cases hs; exact hgs
    have := Ledger.again (q.op == .alta) h hg hga
    rw [hser, ← hgn]; exact this

end Verifactu.Sealed
