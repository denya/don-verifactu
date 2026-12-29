/-!
# Series and running numbers

A model of `agent/src/series.rs`, which also runs in the oracle.

Sources: RD 1619/2012, art. 6.1.a («la numeración de las facturas dentro de cada serie será correlativa») and 7.1.a.

Left out, and tested in Rust (`agent/src/tests/issue.rs`): which sorts of invoice may share a series, and the warnings.
-/

namespace Verifactu.Series

/-- What the journal keeps of a record for the count. -/
structure Kept where
  /-- It registers an invoice (it is not a cancellation). -/
  alta   : Bool
  number : String
  /-- The series that the invoice was issued in; records of an earlier version do not say it. -/
  series : Option String
deriving DecidableEq, Repr

def digits (cs : List Char) : Bool := !cs.isEmpty && cs.all Char.isDigit

def strip : List Char → List Char → Option (List Char)
  | [], cs => some cs
  | _ :: _, [] => none
  | p :: ps, c :: cs => if p = c then strip ps cs else none

/-- What follows a series in a number. -/
def rest (series number : String) : Option (List Char) := strip series.toList number.toList

/-- What goes before the digits at the end of a number: its series when nobody has named one. -/
def seriesOf (number : String) : String := String.ofList (number.toList.reverse.dropWhile Char.isDigit).reverse

/-- The digits that follow a series in the number of an invoice of it. -/
def counter (series : String) (k : Kept) : Option (List Char) :=
  if k.alta && k.series.all (· == series) then (rest series k.number).filter digits else none

/-! ### Digits. The program compares and adds them as text, so none is too long; here they have their value. -/

def digit (c : Char) : Nat := c.toNat - '0'.toNat

/-- The value of digits written from the last one to the first. -/
def valueRev : List Char → Nat
  | [] => 0
  | c :: cs => digit c + 10 * valueRev cs

def value (cs : List Char) : Nat := valueRev cs.reverse

/-- One more, on digits written from the last one to the first. -/
def bump : List Char → List Char
  | [] => ['1']
  | c :: cs => if c = '9' then '0' :: bump cs else Char.ofNat (c.toNat + 1) :: cs

/-- The digits after these, at least as wide. -/
def after (cs : List Char) : List Char := (bump cs.reverse).reverse

/-! ### The next number -/

/-- The one of two that counts further; of two alike, the later one. -/
def further (best : Option (List Char)) (c : List Char) : Option (List Char) :=
  match best with
  | none => some c
  | some b => if value b ≤ value c then some c else some b

def last (ks : List Kept) (series : String) : Option (List Char) := (ks.filterMap (counter series)).foldl further none

def nextIn (ks : List Kept) (series : String) : Option (List Char) := (last ks series).map after

inductive Refusal where
  | number | numberUsed | notNext
deriving DecidableEq, Repr

/-- The series of a number that somebody else chose: the one that they state, or else the longest one known that the number
    continues, or else what goes before its last digits. `none`: the number does not fit the one stated. -/
def ofNumber (ks : List Kept) (stated : Option String) (number : String) : Option String :=
  match stated with
  | some s => if (rest s number).any digits then some s else none
  | none =>
      let known := (ks.filterMap (·.series)).filter fun s => (rest s number).any digits
      some ((known.foldl (fun best s => match best with
        | none => some s
        | some b => if b.length ≤ s.length then some s else some b) none).getD (seriesOf number))

/-- The series of an invoice that already has a record: that of the first one. -/
def ofInvoice (ks : List Kept) (number : String) : Option String :=
  (ks.find? fun k => k.number == number && k.alta).bind (·.series)

/-- The same file name on a system that does not tell capitals from small letters. -/
def alike (a b : String) : Bool := a.toLower == b.toLower

/-- A number that the person gives, and its series. -/
def byHand (ks : List Kept) (stated : Option String) (number : String) : Except Refusal (String × String) :=
  match ofNumber ks stated number with
  | none => .error .number
  | some series =>
    match (rest series number).filter digits with
    | none => .error .number
    | some asked =>
      let wrong := (nextIn ks series).any fun next => value asked != value next
      if wrong && !ks.any (alike number ·.number) then .error .notNext else .ok (number, series)

/-- A record of the series, as far as its text says, whose number cannot be read. -/
def unreadable (series : String) (k : Kept) : Bool :=
  k.series.isNone && (rest series k.number).any fun cs => cs.head?.any Char.isDigit && !cs.getLast?.any Char.isDigit

def automatic (ks : List Kept) (series : String) : Except Refusal (String × String) :=
  if ks.any (unreadable series) then .error .notNext
  else
    let number := series ++ String.ofList ((nextIn ks series).getD "0001".toList)
    if ks.any (·.number == number) then .error .numberUsed else .ok (number, series)

/-- The number that an invoice takes, and its series. `usual` is the series when the person names nothing. -/
def number (ks : List Kept) (usual : String) (stated asked : Option String) : Except Refusal (String × String) := do
  let (number, series) ← match asked with
    | some n => byHand ks stated n
    | none => automatic ks (stated.getD usual)
  if ks.any fun k => k.number != number && alike number k.number then .error .numberUsed else .ok (number, series)

/-! ### What holds of it -/

private theorem digit_succ {c : Char} (h : c.isDigit = true) (h9 : c ≠ '9') :
    digit (Char.ofNat (c.toNat + 1)) = digit c + 1 ∧ (Char.ofNat (c.toNat + 1)).isDigit = true := by
  have key : ∀ n : Fin 58, 48 ≤ n.val → n.val ≠ 57 → 
      digit (Char.ofNat (n.val + 1)) = (n.val - 48) + 1 ∧ (Char.ofNat (n.val + 1)).isDigit = true := by decide
  have hb : 48 ≤ c.toNat ∧ c.toNat ≤ 57 := by
    simp only [Char.isDigit, Bool.and_eq_true, decide_eq_true_eq, UInt32.le_iff_toNat_le] at h
    exact h
  have hn : c.toNat ≠ 57 := by
    intro hc; apply h9
    apply Char.ext; apply UInt32.toNat_inj.mp; exact hc
  exact key ⟨c.toNat, by omega⟩ hb.1 hn

private theorem bump_spec : ∀ cs : List Char, cs.all Char.isDigit = true →
    valueRev (bump cs) = valueRev cs + 1 ∧ digits (bump cs) = true ∧ cs.length ≤ (bump cs).length := by
  intro cs
  induction cs with
  | nil => intro _; decide
  | cons c cs ih =>
    intro h
    simp only [List.all_cons, Bool.and_eq_true] at h
    obtain ⟨h1, h2⟩ := h
    have ih := ih h2
    unfold bump
    split
    · rename_i hc
      subst hc
      refine ⟨?_, ?_, by simp [ih.2.2]⟩
      · have e0 : digit '0' = 0 := by decide
        have e9 : digit '9' = 9 := by decide
        simp only [valueRev, ih.1, e0, e9]; omega
      · have := ih.2.1
        simp only [digits, Bool.and_eq_true] at this
        simp [digits, this.2]
    · rename_i hc
      have hs := digit_succ h1 hc
      refine ⟨by simp only [valueRev, hs.1]; omega, ?_, by simp⟩
      simp [digits, hs.2, h2]

/-- The digits after some digits are worth one more, and are not fewer. -/
theorem value_after {cs : List Char} (h : digits cs = true) :
    value (after cs) = value cs + 1 ∧ digits (after cs) = true ∧ cs.length ≤ (after cs).length := by
  simp only [digits, Bool.and_eq_true] at h
  have hb := bump_spec cs.reverse (by simpa using h.2)
  unfold value after
  rw [List.reverse_reverse]
  refine ⟨hb.1, ?_, by simpa using hb.2.2⟩
  have := hb.2.1
  simp only [digits] at this ⊢
  simpa using this

private theorem foldl_further (cs : List (List Char)) (best : Option (List Char)) :
    match cs.foldl further best with
    | none => best = none ∧ cs = []
    | some m => (best = some m ∨ m ∈ cs) ∧ (∀ b, best = some b → value b ≤ value m) ∧ ∀ c ∈ cs, value c ≤ value m := by
  induction cs generalizing best with
  | nil => cases best <;> simp
  | cons c cs ih =>
    rw [List.foldl_cons]
    have ih := ih (further best c)
    split at ih
    · rename_i h
      cases best <;> simp [further] at ih
      split at ih <;> simp at ih
    · rename_i m h
      obtain ⟨h1, h2, h3⟩ := ih
      cases best with
      | none =>
        simp only [further] at h1 h2
        have := h2 c rfl
        refine ⟨Or.inr ?_, by simp, ?_⟩
        · rcases h1 with h1 | h1
          · cases h1; simp
          · simp [h1]
        · intro d hd; rcases List.mem_cons.mp hd with rfl | hd
          · exact this
          · exact h3 d hd
      | some b =>
        simp only [further] at h1 h2
        by_cases hbc : value b ≤ value c
        · simp only [hbc, ite_true, Option.some.injEq] at h1 h2
          have hc := h2 c rfl
          refine ⟨Or.inr ?_, ?_, ?_⟩
          · rcases h1 with h1 | h1
            · simp [h1]
            · simp [h1]
          · intro b' hb'; cases hb'; omega
          · intro d hd; rcases List.mem_cons.mp hd with rfl | hd
            · exact hc
            · exact h3 d hd
        · simp only [hbc, ite_false, Option.some.injEq] at h1 h2
          have hb := h2 b rfl
          refine ⟨?_, ?_, ?_⟩
          · rcases h1 with h1 | h1
            · exact Or.inl (by rw [h1])
            · exact Or.inr (by simp [h1])
          · intro b' hb'; cases hb'; exact hb
          · intro d hd; rcases List.mem_cons.mp hd with rfl | hd
            · omega
            · exact h3 d hd

/-- The records of a series that count: their digits. -/
def counts (ks : List Kept) (series : String) : List (List Char) := ks.filterMap (counter series)

private theorem counts_digits {ks : List Kept} {series : String} {c : List Char} (h : c ∈ counts ks series) :
    digits c = true := by
  obtain ⟨k, _, hk⟩ := List.mem_filterMap.mp h
  unfold counter at hk
  split at hk
  · exact (Option.filter_eq_some_iff.mp hk).2
  · cases hk

/-- The next number of a series is one more than one that is there, and more than all of them. -/
theorem nextIn_spec {ks : List Kept} {series : String} {n : List Char} (h : nextIn ks series = some n) :
    digits n = true ∧ (∃ c ∈ counts ks series, value n = value c + 1) ∧ ∀ c ∈ counts ks series, value c < value n := by
  unfold nextIn at h
  obtain ⟨m, hm, rfl⟩ := Option.map_eq_some_iff.mp h
  have hf := foldl_further (counts ks series) none
  unfold last at hm
  unfold counts at hf
  rw [hm] at hf
  dsimp only at hf
  have hmem : m ∈ counts ks series := by
    rcases hf.1 with h | h
    · cases h
    · exact h
  have hv := value_after (counts_digits hmem)
  exact ⟨hv.2.1, ⟨m, hmem, hv.1⟩, fun c hc => by have := hf.2.2 c hc; omega⟩

theorem nextIn_none {ks : List Kept} {series : String} (h : nextIn ks series = none) : counts ks series = [] := by
  unfold nextIn at h
  have hf := foldl_further (counts ks series) none
  unfold last at h
  unfold counts at hf ⊢
  rw [Option.map_eq_none_iff.mp h] at hf
  exact hf.2

private theorem strip_append (ps cs : List Char) : strip ps (ps ++ cs) = some cs := by
  induction ps with
  | nil => rfl
  | cons p ps ih => simp [strip, ih]

private theorem rest_append (series : String) (cs : List Char) : rest series (series ++ String.ofList cs) = some cs := by
  unfold rest
  rw [String.toList_append, String.toList_ofList]; exact strip_append _ _

theorem rest_self (series : String) : rest series series = some [] := by
  have := strip_append series.toList []
  unfold rest; simpa using this

/-- What is meant by a number that follows in its series. -/
def Follows (ks : List Kept) (series number : String) : Prop :=
  ∃ c, rest series number = some c ∧ digits c = true ∧ (∀ d ∈ counts ks series, value d < value c) ∧
    (counts ks series = [] ∨ ∃ d ∈ counts ks series, value c = value d + 1)

/-- **Correlative numbering (art. 6.1.a).** A number that the program gives or lets through is either one that already has
    a record, which `Journal.judge` refuses, or it follows in its series: it is one more than the last one, whichever the
    order in which the records came. -/
theorem number_follows {ks : List Kept} {usual : String} {stated asked : Option String} {n s : String}
    (h : number ks usual stated asked = .ok (n, s)) : (∃ k ∈ ks, k.number = n) ∨ Follows ks s n := by
  have unlike : ∀ (n' s' : String), (if ks.any fun k => k.number != n' && alike n' k.number then
      (Except.error Refusal.numberUsed : Except Refusal (String × String)) else .ok (n', s')) = .ok (n, s) →
      n' = n ∧ s' = s ∧ (ks.any (alike n ·.number) = true → ∃ k ∈ ks, k.number = n) := by
    intro n' s' h
    split at h
    · cases h
    · rename_i hc
      cases h
      refine ⟨rfl, rfl, fun ha => ?_⟩
      obtain ⟨k, hk, ha⟩ := List.any_eq_true.mp ha
      refine ⟨k, hk, ?_⟩
      by_cases he : k.number = n
      · exact he
      · exact absurd (List.any_eq_true.mpr ⟨k, hk, by simp [he, ha]⟩) hc
  have follows : ∀ (c : List Char), rest s n = some c → digits c = true →
      (∀ next, nextIn ks s = some next → value c = value next) → Follows ks s n := by
    intro c h1 h2 h3
    refine ⟨c, h1, h2, ?_⟩
    cases hn : nextIn ks s with
    | none => rw [nextIn_none hn]; simp
    | some next =>
      rw [h3 next hn]
      have := nextIn_spec hn
      exact ⟨this.2.2, Or.inr this.2.1⟩
  unfold number at h
  cases asked with
  | some a =>
    simp only [bind, Except.bind] at h
    split at h
    · cases h
    · rename_i p hp
      obtain ⟨rfl, rfl, hu⟩ := unlike _ _ h
      obtain ⟨n, s⟩ := p
      unfold byHand at hp
      split at hp
      · cases hp
      · dsimp only at hp
        split at hp
        · cases hp
        · rename_i c hc
          split at hp
          · cases hp
          · rename_i hw
            cases hp
            obtain ⟨h1, h2⟩ := Option.filter_eq_some_iff.mp hc
            by_cases ha : ks.any (alike a ·.number) = true
            · exact Or.inl (hu ha)
            · right
              apply follows c h1 h2
              intro next hnext
              by_cases hv : value c = value next
              · exact hv
              · exact absurd (by simp [hnext, hv, ha]) hw
  | none =>
    simp only [bind, Except.bind] at h
    split at h
    · cases h
    · rename_i p hp
      obtain ⟨rfl, rfl, _⟩ := unlike _ _ h
      unfold automatic at hp
      split at hp
      · cases hp
      · dsimp only at hp
        split at hp
        · cases hp
        · cases hp
          right
          refine follows _ (rest_append _ _) ?_ ?_
          · cases hn : nextIn ks (stated.getD usual) with
            | none => decide
            | some next => exact (nextIn_spec hn).1
          · intro next hn; rw [hn]; rfl

/-- The records of an environment whose new invoices are all numbered by `number` (`verifactu issue`). -/
inductive Ledger : List Kept → Prop where
  | empty : Ledger []
  | new {ks : List Kept} {usual n s : String} {stated asked : Option String} :
      Ledger ks → number ks usual stated asked = .ok (n, s) → (∀ k ∈ ks, k.number ≠ n) →
      Ledger (ks ++ [{ alta := true, number := n, series := some s }])
  /-- A correction or a cancellation of an invoice that has a record: the same number, in the same series. -/
  | again {ks : List Kept} {k : Kept} (alta : Bool) : Ledger ks → k ∈ ks → k.alta = true → Ledger (ks ++ [{ k with alta }])

private theorem counts_append (ks : List Kept) (k : Kept) (series : String) :
    counts (ks ++ [k]) series = counts ks series ++ (counter series k).toList := by
  unfold counts
  rw [List.filterMap_append]
  congr 1

private theorem counter_new {ks : List Kept} {n s : String} (hf : Follows ks s n) (series : String) :
    (series ≠ s ∧ counter series { alta := true, number := n, series := some s } = none) ∨
    (series = s ∧ ∃ c, counter series { alta := true, number := n, series := some s } = some c ∧
      (∀ d ∈ counts ks series, value d < value c) ∧ (counts ks series = [] ∨ ∃ d ∈ counts ks series, value c = value d + 1)) := by
  by_cases h : series = s
  · subst h
    obtain ⟨c, h1, h2, h3⟩ := hf
    exact Or.inr ⟨rfl, c, by simp [counter, h1, h2], h3⟩
  · exact Or.inl ⟨h, by simp [counter, Ne.symm h]⟩

private theorem counter_again {ks : List Kept} {k : Kept} (hk : k ∈ ks) (ha : k.alta = true) (alta : Bool) (series : String) :
    ∀ c, counter series { k with alta } = some c → counter series k = some c ∧ c ∈ counts ks series := by
  intro c hc
  have : counter series k = some c := by
    unfold counter at hc ⊢
    cases alta
    · simp at hc
    · simpa [ha] using hc
  exact ⟨this, List.mem_filterMap.mpr ⟨k, hk, this⟩⟩

/-- **No gaps.** Between two numbers of a series, every one in between is there. -/
theorem no_gaps {ks : List Kept} (h : Ledger ks) (series : String) {c d : List Char} (hc : c ∈ counts ks series)
    (hd : d ∈ counts ks series) {v : Nat} (h1 : value c ≤ v) (h2 : v ≤ value d) : ∃ e ∈ counts ks series, value e = v := by
  induction h generalizing c d with
  | empty => cases hc
  | @new ks usual n s stated asked hl hn hu ih =>
    have hf : Follows ks s n := by
      rcases number_follows hn with ⟨k, hk, he⟩ | hf
      · exact absurd he (hu k hk)
      · exact hf
    rw [counts_append] at hc hd ⊢
    rcases counter_new hf series with ⟨_, h⟩ | ⟨_, x, hx, h3, h4⟩
    · rw [h] at hc hd ⊢
      simp only [Option.toList_none, List.append_nil] at hc hd ⊢
      exact ih hc hd h1 h2
    · rw [hx] at hc hd ⊢
      simp only [Option.toList_some, List.mem_append, List.mem_singleton] at hc hd ⊢
      by_cases hv : v = value x
      · exact ⟨x, Or.inr rfl, hv.symm⟩
      · have hd' : ∃ d' ∈ counts ks series, v ≤ value d' := by
          rcases hd with hd | rfl
          · exact ⟨d, hd, h2⟩
          · rcases h4 with h4 | ⟨d', hd', he⟩
            · rcases hc with hc | rfl
              · rw [h4] at hc; cases hc
              · omega
            · exact ⟨d', hd', by omega⟩
        obtain ⟨d', hd', h2'⟩ := hd'
        rcases hc with hc | rfl
        · obtain ⟨e, he, hv⟩ := ih hc hd' h1 h2'
          exact ⟨e, Or.inl he, hv⟩
        · have := h3 d' hd'; omega
  | @again ks k alta hl hk ha ih =>
    have old : ∀ x, x ∈ counts (ks ++ [{ k with alta }]) series → x ∈ counts ks series := by
      intro x hx
      rw [counts_append, List.mem_append] at hx
      rcases hx with hx | hx
      · exact hx
      · exact (counter_again hk ha alta series x (by simpa using hx)).2
    obtain ⟨e, he, hv⟩ := ih (old c hc) (old d hd) h1 h2
    exact ⟨e, by rw [counts_append]; simp [he], hv⟩

/-- **No repetition.** Two records of a series with the same place in the count are of the same invoice. -/
theorem one_invoice_each {ks : List Kept} (h : Ledger ks) (series : String) {k l : Kept} (hk : k ∈ ks) (hl : l ∈ ks)
    {c d : List Char} (hc : counter series k = some c) (hd : counter series l = some d) (hv : value c = value d) :
    k.number = l.number := by
  induction h generalizing k l c d with
  | empty => cases hk
  | @new ks usual n s stated asked hs hn hu ih =>
    have hf : Follows ks s n := by
      rcases number_follows hn with ⟨k, hk, he⟩ | hf
      · exact absurd he (hu k hk)
      · exact hf
    have low : ∀ k' ∈ ks, ∀ c' d', counter series k' = some c' →
        counter series { alta := true, number := n, series := some s } = some d' → value c' < value d' := by
      intro k' hk' c' d' h1 h2
      rcases counter_new hf series with ⟨_, h⟩ | ⟨_, x, hx, h3, _⟩
      · rw [h] at h2; cases h2
      · rw [hx] at h2; cases h2; exact h3 c' (List.mem_filterMap.mpr ⟨k', hk', h1⟩)
    simp only [List.mem_append, List.mem_singleton] at hk hl
    rcases hk with hk | rfl <;> rcases hl with hl | rfl
    · exact ih hk hl hc hd hv
    · have := low k hk c d hc hd; omega
    · have := low l hl d c hd hc; omega
    · rfl
  | @again ks o alta hs ho ha ih =>
    simp only [List.mem_append, List.mem_singleton] at hk hl
    rcases hk with hk | rfl <;> rcases hl with hl | rfl
    · exact ih hk hl hc hd hv
    · have := ih (l := o) hk ho hc (counter_again ho ha alta series d hd).1 hv; exact this
    · have := ih (k := o) ho hl (counter_again ho ha alta series c hc).1 hd hv; exact this
    · rfl

end Verifactu.Series
