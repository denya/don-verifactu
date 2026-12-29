/-!
# Series and running numbers

A model of `agent/src/series.rs`, which also runs in the oracle.

Sources: RD 1619/2012, art. 6.1.a («la numeración de las facturas dentro de cada serie será correlativa») and 7.1.a.

The series of an invoice is that of its first record. Records of earlier versions may not keep one: what their numbers can
mean is part of the model.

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

/-- The digits that follow a series in the number of an invoice that keeps that series. -/
def counter (series : String) (k : Kept) : Option (List Char) :=
  if k.series = some series then (rest series k.number).filter digits else none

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

/-- The records with the first one of the next invoice, if this is one: corrections and cancellations count nothing. -/
def see (seen : List Kept) (k : Kept) : List Kept :=
  if k.alta && !seen.any (·.number == k.number) then seen ++ [k] else seen

/-- The first record of each invoice. -/
def originals (ks : List Kept) : List Kept := ks.foldl see []

/-- Every series that a number can be of: what goes before its last digits and, unless those begin with a zero, what ends
    among them in a year or before a run of zeros. -/
def readings (number : String) : List String :=
  let base := seriesOf number
  let tail := number.toList.drop base.toList.length
  if tail.head? = some '0' then [base]
  else base :: ((List.range tail.length).drop 1).filterMap fun i =>
    let head := tail.take i
    let year := i == 4 && (head.take 2 == ['1', '9'] || head.take 2 == ['2', '0'])
    let filled := decide (1 < i) && tail[i]? == some '0' && head.getLast? != some '0' && decide (2 < tail.length - i)
    if year || filled then some (base ++ String.ofList head) else none

/-- The series that an invoice whose records keep none can be of, as far as the invoices after it tell: one that was given
    the number following it settles it, and one that was given a number not after it rules that series out. -/
def possible (number : String) (later : List Kept) : List String :=
  let fits := (readings number).filterMap fun s =>
    ((rest s number).filter digits).map fun own => (s, value own, (later.filterMap (counter s)).map value)
  match fits.filter fun (_, own, theirs) => theirs.any (· == own + 1) with
  | [] => (fits.filter fun (_, own, theirs) => !theirs.any fun v => decide (v ≤ own)).map (·.1)
  | followed => followed.map (·.1)

inductive Standing where
  | no | sure | maybe
deriving DecidableEq, Repr

/-- Whether an invoice is of a series, given those after it. -/
def standing (series : String) (k : Kept) (later : List Kept) : Standing :=
  match k.series with
  | some own => if own = series then .sure else .no
  | none =>
    let among := possible k.number later
    if !among.contains series then .no else if among.all (· == series) then .sure else .maybe

/-- The digits of the invoices that stand so to a series. -/
def pick (wanted : Standing) (series : String) : List Kept → List (List Char)
  | [] => []
  | k :: later =>
    (if standing series k later = wanted then ((rest series k.number).filter digits).toList else []) ++
      pick wanted series later

/-- The invoices that are of a series for certain: their digits. -/
def counts (ks : List Kept) (series : String) : List (List Char) := pick .sure series (originals ks)

/-- The one of two that counts further; of two alike, the first one. -/
def further (best : Option (List Char)) (c : List Char) : Option (List Char) :=
  match best with
  | none => some c
  | some b => if value b < value c then some c else some b

def last (ks : List Kept) (series : String) : Option (List Char) := (counts ks series).foldl further none

/-- The invoices that may be of a series or not, and would come after the last one. -/
def doubts (ks : List Kept) (series : String) : List (List Char) :=
  (pick .maybe series (originals ks)).filter fun d => (last ks series).all fun l => decide (value l < value d)

def nextIn (ks : List Kept) (series : String) : Option (List Char) := (last ks series).map after

/-- The digits that a person may give: after the last one, or after one that may be the last. -/
def followers (ks : List Kept) (series : String) : List (List Char) :=
  ((last ks series).toList ++ doubts ks series).map after

inductive Refusal where
  | number | numberUsed | notNext | ambiguous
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
      let wrong := (last ks series).isSome && (followers ks series).all fun next => value asked != value next
      if wrong && !ks.any (alike number ·.number) then .error .notNext else .ok (number, series)

/-- A record of the series, as far as its text says, whose number cannot be read. -/
def unreadable (series : String) (k : Kept) : Bool :=
  k.series.isNone && (rest series k.number).any fun cs => cs.head?.any Char.isDigit && !cs.getLast?.any Char.isDigit

def automatic (ks : List Kept) (series : String) : Except Refusal (String × String) :=
  if ks.any (unreadable series) then .error .notNext
  else if !(doubts ks series).isEmpty then .error .ambiguous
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
        by_cases hbc : value b < value c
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

private theorem pick_digits {w : Standing} {series : String} : ∀ {ks : List Kept} {c : List Char},
    c ∈ pick w series ks → digits c = true := by
  intro ks
  induction ks with
  | nil => intro c h; cases h
  | cons k later ih =>
    intro c h
    simp only [pick, List.mem_append] at h
    rcases h with h | h
    · split at h
      · exact (Option.filter_eq_some_iff.mp (Option.mem_toList.mp h)).2
      · cases h
    · exact ih h

private theorem last_spec {ks : List Kept} {series : String} {m : List Char} (h : last ks series = some m) :
    m ∈ counts ks series ∧ ∀ c ∈ counts ks series, value c ≤ value m := by
  have hf := foldl_further (counts ks series) none
  unfold last at h
  rw [h] at hf
  dsimp only at hf
  refine ⟨?_, hf.2.2⟩
  rcases hf.1 with h | h
  · cases h
  · exact h

private theorem last_none {ks : List Kept} {series : String} (h : last ks series = none) : counts ks series = [] := by
  have hf := foldl_further (counts ks series) none
  unfold last at h
  rw [h] at hf
  exact hf.2

private theorem doubts_spec {ks : List Kept} {series : String} {d : List Char} (h : d ∈ doubts ks series) :
    digits d = true ∧ ∀ c ∈ counts ks series, value c < value d := by
  obtain ⟨h1, h2⟩ := List.mem_filter.mp h
  refine ⟨pick_digits h1, fun c hc => ?_⟩
  cases hl : last ks series with
  | none => rw [last_none hl] at hc; cases hc
  | some l =>
    have := (last_spec hl).2 c hc
    simp only [hl, Option.all_some, decide_eq_true_eq] at h2
    omega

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

/-- What is meant by a number that follows in its series: it is after all of the series, and one more than one of them, or
    than an old invoice that may be of it. -/
def Follows (ks : List Kept) (series number : String) : Prop :=
  ∃ c, rest series number = some c ∧ digits c = true ∧ (∀ d ∈ counts ks series, value d < value c) ∧
    (counts ks series = [] ∨ ∃ d ∈ counts ks series ++ doubts ks series, value c = value d + 1)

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
      (last ks s = none ∨ ∃ next ∈ followers ks s, value c = value next) → Follows ks s n := by
    intro c h1 h2 h3
    refine ⟨c, h1, h2, ?_⟩
    rcases h3 with h3 | ⟨next, h3, hv⟩
    · rw [last_none h3]; simp
    · obtain ⟨d, hd, rfl⟩ := List.mem_map.mp h3
      rcases List.mem_append.mp hd with hd | hd
      · have hl := last_spec (Option.mem_toList.mp hd)
        have ha := (value_after (pick_digits hl.1)).1
        exact ⟨fun x hx => by have := hl.2 x hx; omega, Or.inr ⟨d, List.mem_append_left _ hl.1, by omega⟩⟩
      · have hs := doubts_spec hd
        have ha := (value_after hs.1).1
        exact ⟨fun x hx => by have := hs.2 x hx; omega, Or.inr ⟨d, List.mem_append_right _ hd, by omega⟩⟩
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
              cases hl : last ks s with
              | none => exact Or.inl rfl
              | some l =>
                right
                simp only [hl, Option.isSome_some, Bool.true_and, ha, Bool.not_false, Bool.and_true, Bool.not_eq_true,
                  List.all_eq_false, bne_iff_ne, ne_eq, Decidable.not_not] at hw
                exact hw
  | none =>
    simp only [bind, Except.bind] at h
    split at h
    · cases h
    · rename_i p hp
      obtain ⟨rfl, rfl, _⟩ := unlike _ _ h
      unfold automatic at hp
      split at hp
      · cases hp
      · split at hp
        · cases hp
        · dsimp only at hp
          split at hp
          · cases hp
          · cases hp
            right
            refine follows _ (rest_append _ _) ?_ ?_
            · cases hl : last ks (stated.getD usual) with
              | none => simp only [nextIn, hl]; decide
              | some l =>
                simp only [nextIn, hl, Option.map_some, Option.getD_some]
                exact (value_after (pick_digits (last_spec hl).1)).2.1
            · cases hl : last ks (stated.getD usual) with
              | none => exact Or.inl rfl
              | some l => exact Or.inr ⟨after l, by simp [followers, hl], by simp [nextIn, hl]⟩

/-- **No guess.** While an invoice of an earlier version may be the last one of a series or of another one, the program
    gives no number of it: the person says one. -/
theorem no_number_in_doubt {ks : List Kept} {usual : String} {stated : Option String} {n s : String}
    (h : number ks usual stated none = .ok (n, s)) : doubts ks s = [] := by
  unfold number at h
  simp only [bind, Except.bind] at h
  split at h
  · cases h
  · rename_i p hp
    split at h
    · cases h
    · cases h
      unfold automatic at hp
      split at hp
      · cases hp
      · split at hp
        · cases hp
        · rename_i hd
          dsimp only at hp
          split at hp
          · cases hp
          · cases hp; simpa using hd

/-- The records of an environment whose new invoices are all numbered by `number` (`verifactu issue`). -/
inductive Ledger : List Kept → Prop where
  | empty : Ledger []
  | new {ks : List Kept} {usual n s : String} {stated asked : Option String} :
      Ledger ks → number ks usual stated asked = .ok (n, s) → (∀ k ∈ ks, k.number ≠ n) →
      Ledger (ks ++ [{ alta := true, number := n, series := some s }])
  /-- A correction or a cancellation of an invoice that has a record: the same number, in the same series. -/
  | again {ks : List Kept} {k : Kept} (alta : Bool) : Ledger ks → k ∈ ks → k.alta = true → Ledger (ks ++ [{ k with alta }])

private theorem pick_append {w : Standing} {series : String} {ls : List Kept} : ∀ {ks : List Kept},
    (∀ k ∈ ks, k.series ≠ none) → pick w series (ks ++ ls) = pick w series ks ++ pick w series ls := by
  intro ks
  induction ks with
  | nil => intro _; rfl
  | cons k later ih =>
    intro h
    have same : standing series k (later ++ ls) = standing series k later := by
      have := h k (by simp)
      unfold standing
      split
      · rfl
      · rename_i hn; exact absurd hn this
    simp only [List.cons_append, pick, same, ih fun k hk => h k (by simp [hk]), List.append_assoc]

private theorem originals_append (ks : List Kept) (k : Kept) : originals (ks ++ [k]) = see (originals ks) k := by
  simp [originals, List.foldl_append]

/-- Every record keeps its series, and every invoice has its first record. -/
private theorem ledger_facts {ks : List Kept} (h : Ledger ks) : (∀ k ∈ ks, k.series ≠ none) ∧
    (∀ k ∈ originals ks, k ∈ ks) ∧ ∀ k ∈ ks, k.alta = true → (originals ks).any (·.number == k.number) = true := by
  induction h with
  | empty => simp [originals]
  | @new ks usual n s stated asked hl hn hu ih =>
    obtain ⟨h1, h2, h3⟩ := ih
    have fresh : (originals ks).any (·.number == n) = false := by
      rw [List.any_eq_false]; intro k hk; simpa using hu k (h2 k hk)
    have he : originals (ks ++ [{ alta := true, number := n, series := some s }]) =
        originals ks ++ [{ alta := true, number := n, series := some s }] := by
      rw [originals_append]; simp [see, fresh]
    refine ⟨?_, ?_, ?_⟩
    · intro k hk
      rcases List.mem_append.mp hk with hk | hk
      · exact h1 k hk
      · rw [List.mem_singleton.mp hk]; simp
    · intro k hk
      rw [he] at hk
      rcases List.mem_append.mp hk with hk | hk
      · exact List.mem_append_left _ (h2 k hk)
      · exact List.mem_append_right _ hk
    · intro k hk ha
      rw [he, List.any_append]
      rcases List.mem_append.mp hk with hk | hk
      · rw [h3 k hk ha]; rfl
      · rw [List.mem_singleton.mp hk]; simp
  | @again ks k alta hl hk ha ih =>
    obtain ⟨h1, h2, h3⟩ := ih
    have he : originals (ks ++ [{ k with alta }]) = originals ks := by
      rw [originals_append]; simp [see, h3 k hk ha]
    refine ⟨?_, ?_, ?_⟩
    · intro l hl
      rcases List.mem_append.mp hl with hl | hl
      · exact h1 l hl
      · rw [List.mem_singleton.mp hl]; exact h1 k hk
    · intro l hl; rw [he] at hl; exact List.mem_append_left _ (h2 l hl)
    · intro l hl hb
      rw [he]
      rcases List.mem_append.mp hl with hl | hl
      · exact h3 l hl hb
      · rw [List.mem_singleton.mp hl]; exact h3 k hk ha

private theorem no_doubts {ks : List Kept} (h : Ledger ks) (series : String) : doubts ks series = [] := by
  obtain ⟨h1, h2, _⟩ := ledger_facts h
  have : ∀ ls : List Kept, (∀ k ∈ ls, k.series ≠ none) → pick .maybe series ls = [] := by
    intro ls
    induction ls with
    | nil => intro _; rfl
    | cons k later ih =>
      intro hs
      have : standing series k later ≠ .maybe := by
        unfold standing
        split
        · split <;> simp
        · rename_i hn; exact absurd hn (hs k (by simp))
      simp [pick, this, ih fun k hk => hs k (by simp [hk])]
  unfold doubts
  rw [this _ fun k hk => h1 k (h2 k hk)]; rfl

private theorem counts_new {ks : List Kept} (h : Ledger ks) {n s : String} (hu : ∀ k ∈ ks, k.number ≠ n) (series : String) :
    counts (ks ++ [{ alta := true, number := n, series := some s }]) series =
      counts ks series ++ (counter series { alta := true, number := n, series := some s }).toList := by
  obtain ⟨h1, h2, _⟩ := ledger_facts h
  have fresh : (originals ks).any (·.number == n) = false := by
    rw [List.any_eq_false]; intro k hk; simpa using hu k (h2 k hk)
  have he : originals (ks ++ [{ alta := true, number := n, series := some s }]) =
      originals ks ++ [{ alta := true, number := n, series := some s }] := by
    rw [originals_append]; simp [see, fresh]
  unfold counts
  rw [he, pick_append fun k hk => h1 k (h2 k hk)]
  congr 1
  by_cases hs : s = series <;> simp [pick, standing, counter, hs]

private theorem counts_again {ks : List Kept} (h : Ledger ks) {k : Kept} (hk : k ∈ ks) (ha : k.alta = true) (alta : Bool)
    (series : String) : counts (ks ++ [{ k with alta }]) series = counts ks series := by
  unfold counts
  rw [originals_append]; simp [see, (ledger_facts h).2.2 k hk ha]

/-- What a record of the series has after it is in the count. -/
private theorem counted {ks : List Kept} (h : Ledger ks) (series : String) :
    ∀ k ∈ ks, ∀ c, counter series k = some c → c ∈ counts ks series := by
  induction h with
  | empty => intro k hk; cases hk
  | @new ks usual n s stated asked hl hn hu ih =>
    intro k hk c hc
    rw [counts_new hl hu]
    rcases List.mem_append.mp hk with hk | hk
    · exact List.mem_append_left _ (ih k hk c hc)
    · rw [List.mem_singleton.mp hk] at hc; exact List.mem_append_right _ (by simp [hc])
  | @again ks k alta hl hk ha ih =>
    intro l hl' c hc
    rw [counts_again hl hk ha]
    rcases List.mem_append.mp hl' with h | h
    · exact ih l h c hc
    · rw [List.mem_singleton.mp h] at hc; exact ih k hk c hc

private theorem follows_new {ks : List Kept} (h : Ledger ks) {usual n s : String} {stated asked : Option String}
    (hn : number ks usual stated asked = .ok (n, s)) (hu : ∀ k ∈ ks, k.number ≠ n) (series : String) :
    (series ≠ s ∧ counter series { alta := true, number := n, series := some s } = none) ∨
    (series = s ∧ ∃ c, counter series { alta := true, number := n, series := some s } = some c ∧
      (∀ d ∈ counts ks series, value d < value c) ∧ (counts ks series = [] ∨ ∃ d ∈ counts ks series, value c = value d + 1)) := by
  have hf : Follows ks s n := by
    rcases number_follows hn with ⟨k, hk, he⟩ | hf
    · exact absurd he (hu k hk)
    · exact hf
  by_cases hs : series = s
  · subst hs
    obtain ⟨c, h1, h2, h3⟩ := hf
    rw [no_doubts h, List.append_nil] at h3
    exact Or.inr ⟨rfl, c, by simp [counter, h1, h2], h3⟩
  · exact Or.inl ⟨hs, by simp [counter, Ne.symm hs]⟩

/-- **No gaps.** Between two numbers of a series, every one in between is there. -/
theorem no_gaps {ks : List Kept} (h : Ledger ks) (series : String) {c d : List Char} (hc : c ∈ counts ks series)
    (hd : d ∈ counts ks series) {v : Nat} (h1 : value c ≤ v) (h2 : v ≤ value d) : ∃ e ∈ counts ks series, value e = v := by
  induction h generalizing c d with
  | empty => cases hc
  | @new ks usual n s stated asked hl hn hu ih =>
    rw [counts_new hl hu] at hc hd ⊢
    rcases follows_new hl hn hu series with ⟨_, h⟩ | ⟨_, x, hx, h3, h4⟩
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
    rw [counts_again hl hk ha] at hc hd ⊢
    exact ih hc hd h1 h2

/-- **No repetition.** Two records of a series with the same place in the count are of the same invoice. -/
theorem one_invoice_each {ks : List Kept} (h : Ledger ks) (series : String) {k l : Kept} (hk : k ∈ ks) (hl : l ∈ ks)
    {c d : List Char} (hc : counter series k = some c) (hd : counter series l = some d) (hv : value c = value d) :
    k.number = l.number := by
  induction h generalizing k l c d with
  | empty => cases hk
  | @new ks usual n s stated asked hs hn hu ih =>
    have low : ∀ k' ∈ ks, ∀ c' d', counter series k' = some c' →
        counter series { alta := true, number := n, series := some s } = some d' → value c' < value d' := by
      intro k' hk' c' d' h1 h2
      rcases follows_new hs hn hu series with ⟨_, h⟩ | ⟨_, x, hx, h3, _⟩
      · rw [h] at h2; cases h2
      · rw [hx] at h2; cases h2; exact h3 c' (counted hs series k' hk' c' h1)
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
    · have := ih (l := o) hk ho hc hd hv; exact this
    · have := ih (k := o) ho hl hc hd hv; exact this
    · rfl

end Verifactu.Series
