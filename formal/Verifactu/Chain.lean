import Verifactu.Hash

/-!
# The chain of records

Sources:
- Orden HAC/1177/2024, art. 7.a (a record carries the issuer, the number, the date and the first 64 characters of the
  digest of the record before), 7.b (the first one has none and says that it is the first), art. 13 (the digest).
- AEAT, «Especificaciones técnicas para generación de la huella», v0.1.2: which fields are hashed.

`H` is any function on texts. Nothing is assumed of it except, where it says so, that a digest is never the empty text
(SHA-256 gives 64 digits). SHA-256 does have collisions, as any function from all texts to 256 bits; so no theorem here
says «there is no collision» or «there is one somewhere». They say where to find one: among the texts of the two chains
that are compared.
-/

namespace Verifactu.Chain

open Verifactu.Hash

/-- How the next record names one: its invoice and its digest (art. 7.a). -/
structure Named where
  issuer : String
  number : String
  date   : String
  digest : String
deriving DecidableEq, Repr

/-- What the hashed text takes from a record, apart from the link and the time. -/
inductive Kind where
  | alta (kind tax total : String)
  | cancel
deriving DecidableEq, Repr

/-- A record as its XML says it. `rest` is everything that the AEAT leaves out of the hash: the description, the
    recipient, the lines, the system. -/
structure Rec where
  issuer : String
  number : String
  date   : String
  kind   : Kind
  time   : String
  /-- `none`: `PrimerRegistro`. `some`: `RegistroAnterior`. -/
  link   : Option Named
  digest : String
  rest   : String
deriving DecidableEq, Repr

/-- The digest of the record before, as the hashed text carries it: empty in the first record. -/
def previous (r : Rec) : String :=
  match r.link with
  | none => ""
  | some n => n.digest

/-- The hashed text of a record. -/
def text (r : Rec) : String :=
  match r.kind with
  | .alta kind tax total =>
      altaCanonical { issuer := r.issuer, number := r.number, date := r.date, kind, tax, total,
                      previous := previous r, generatedAt := r.time }
  | .cancel =>
      cancelCanonical { issuer := r.issuer, number := r.number, date := r.date,
                        previous := previous r, generatedAt := r.time }

/-- No hashed field has a separator or a blank at its ends. The types of the program see to it (`SeriesNumber`, `Nif`…). -/
def Clean (r : Rec) : Prop :=
  match r.kind with
  | .alta kind tax total =>
      ValidAlta { issuer := r.issuer, number := r.number, date := r.date, kind, tax, total,
                  previous := previous r, generatedAt := r.time }
  | .cancel =>
      ValidCancel { issuer := r.issuer, number := r.number, date := r.date,
                    previous := previous r, generatedAt := r.time }

def named (r : Rec) : Named :=
  { issuer := r.issuer, number := r.number, date := r.date, digest := r.digest }

/-- The places of the records that do not fit, as `verifactu verify` tells them. -/
def problemsFrom (H : String → String) : Nat → Option Named → List Rec → List Nat
  | _, _, [] => []
  | i, before, r :: rs =>
      (if r.digest = H (text r) ∧ r.link = before then [] else [i]) ++ problemsFrom H (i + 1) (some (named r)) rs

def problems (H : String → String) (c : List Rec) : List Nat := problemsFrom H 0 none c

/-- Arts. 7.a, 7.b and 13 for a whole chain, written from its newest record to its first one. -/
def Linked (H : String → String) : List Rec → Prop
  | [] => True
  | r :: before => r.digest = H (text r) ∧ r.link = before.head?.map named ∧ Linked H before

/-- A chain is good when each digest is that of its text and each record names the one before it. -/
def Good (H : String → String) (c : List Rec) : Prop := Linked H c.reverse

/-- The verifier says that nothing is wrong exactly when the chain is good. -/
theorem problems_none_iff (H : String → String) (c : List Rec) : problems H c = [] ↔ Good H c := by
  suffices h : ∀ (rs before : List Rec) (i : Nat), Linked H before →
      (problemsFrom H i (before.head?.map named) rs = [] ↔ Linked H (rs.reverse ++ before)) by
    simpa [problems, Good] using h c [] 0 trivial
  intro rs
  induction rs with
  | nil => intro before i hb; simp [problemsFrom, hb]
  | cons r rs ih =>
    intro before i hb
    simp only [problemsFrom, List.append_eq_nil_iff, List.reverse_cons, List.append_assoc, List.singleton_append]
    constructor
    · rintro ⟨h1, h2⟩
      have hr : r.digest = H (text r) ∧ r.link = before.head?.map named := by
        by_cases h : r.digest = H (text r) ∧ r.link = before.head?.map named
        · exact h
        · simp [h] at h1
      exact (ih (r :: before) (i + 1) ⟨hr.1, hr.2, hb⟩).mp h2
    · intro h
      have hall : ∀ a : List Rec, Linked H (a ++ r :: before) → Linked H (r :: before) := by
        intro a
        induction a with
        | nil => exact id
        | cons x a iha => exact fun h => iha h.2.2
      have hr := hall _ h
      exact ⟨by simp [hr.1, hr.2.1], (ih (r :: before) (i + 1) hr).mpr h⟩

/-- What the digest protects of a record. -/
def hashed (r : Rec) : Rec := { r with rest := "" }

/-- Two different texts with one digest, one from each chain: what a forger would need to have found. -/
def CollisionBetween (H : String → String) (c d : List Rec) : Prop :=
  ∃ r ∈ c, ∃ s ∈ d, text r ≠ text s ∧ H (text r) = H (text s)

/-- Two clean records with one hashed text agree in every hashed field. -/
theorem same_text {r s : Rec} (hr : Clean r) (hs : Clean s) (h : text r = text s) :
    r.issuer = s.issuer ∧ r.number = s.number ∧ r.date = s.date ∧ r.kind = s.kind ∧ r.time = s.time ∧
      previous r = previous s := by
  unfold Clean at hr hs
  unfold text at h
  split at h <;> split at h
  · rename_i k t o hk _ k' t' o' hk'
    rw [hk] at hr; rw [hk'] at hs
    have e := alta_canonical_injective hr hs h
    simp only [AltaFields.mk.injEq] at e
    simp_all
  · exact absurd h (alta_cancel_canonical_disjoint _ _)
  · exact absurd h.symm (alta_cancel_canonical_disjoint _ _)
  · rename_i hk _ hk'
    rw [hk] at hr; rw [hk'] at hs
    have e := cancel_canonical_injective hr hs h
    simp only [CancelFields.mk.injEq] at e
    simp_all

private theorem linked_same_tip {H : String → String} (hne : ∀ t, H t ≠ "") :
    ∀ (c d : List Rec), Linked H c → Linked H d → (∀ r ∈ c, Clean r) → (∀ s ∈ d, Clean s) →
      c.head?.map (·.digest) = d.head?.map (·.digest) →
      c.map hashed = d.map hashed ∨ CollisionBetween H c d := by
  intro c
  induction c with
  | nil =>
    intro d _ _ _ _ ht
    cases d with
    | nil => exact Or.inl rfl
    | cons => simp at ht
  | cons r c ih =>
    intro d hc hd hcc hcd ht
    cases d with
    | nil => simp at ht
    | cons s d =>
      obtain ⟨hr, hrl, hc⟩ := hc
      obtain ⟨hs, hsl, hd⟩ := hd
      have hdig : r.digest = s.digest := by simpa using ht
      by_cases htext : text r = text s
      · have e := same_text (hcc r (by simp)) (hcd s (by simp)) htext
        have hprev : c.head?.map (·.digest) = d.head?.map (·.digest) := by
          have hp := e.2.2.2.2.2
          unfold previous at hp
          rw [hrl, hsl] at hp
          cases c with
          | nil =>
            cases d with
            | nil => rfl
            | cons y d => simp [named] at hp; exact absurd (hd.1.symm.trans hp) (hne _)
          | cons x c =>
            cases d with
            | nil => simp [named] at hp; exact absurd (hc.1.symm.trans hp) (hne _)
            | cons y d => simpa [named] using hp
        rcases ih d hc hd (fun r h => hcc r (by simp [h])) (fun s h => hcd s (by simp [h])) hprev with h | h
        · left
          have hl : r.link = s.link := by
            rw [hrl, hsl]
            cases c <;> cases d <;> simp_all [hashed, named]
          obtain ⟨h1, h2, h3, h4, h5, _⟩ := e
          simp only [List.map_cons, List.cons.injEq, h, and_true]
          simp [hashed, h1, h2, h3, h4, h5, hl, hdig]
        · obtain ⟨x, hx, y, hy, hh⟩ := h
          exact Or.inr ⟨x, by simp [hx], y, by simp [hy], hh⟩
      · exact Or.inr ⟨r, by simp, s, by simp, htext, by rw [← hr, ← hs, hdig]⟩

/-- **Same tip.** Two good chains whose last records have the same digest are the same chain in every hashed field,
    record by record and in length; or else the two chains themselves hold two different texts with one digest.

    So whoever keeps the last digest (the AEAT does, of every record that it holds) and later gets another chain that
    verifies and ends in it, has in hand either the same records or a collision. The condition on the tip is essential:
    see `a_rewritten_tail_verifies`. -/
theorem same_tip_same_chain_or_collision {H : String → String} (hne : ∀ t, H t ≠ "") {c d : List Rec}
    (hc : Good H c) (hd : Good H d) (cleanC : ∀ r ∈ c, Clean r) (cleanD : ∀ r ∈ d, Clean r)
    (tip : c.getLast?.map (·.digest) = d.getLast?.map (·.digest)) :
    c.map hashed = d.map hashed ∨ CollisionBetween H c d := by
  have h := linked_same_tip hne c.reverse d.reverse hc hd (by simpa using cleanC) (by simpa using cleanD)
    (by simpa [List.head?_reverse] using tip)
  rcases h with h | ⟨r, hr, s, hs, h⟩
  · left
    have := congrArg List.reverse h
    simpa [List.map_reverse] using this
  · exact Or.inr ⟨r, by simpa using hr, s, by simpa using hs, h⟩

/-- **Changed, removed, inserted or reordered, with the same tip.** A copy that differs from a good chain in a hashed
    field of any record, in their number or in their order, and keeps the last digest, fails verification at some place,
    unless the two chains hold a collision. -/
theorem tampering_that_keeps_the_tip_is_found {H : String → String} (hne : ∀ t, H t ≠ "") {c d : List Rec}
    (hc : Good H c) (cleanC : ∀ r ∈ c, Clean r) (cleanD : ∀ r ∈ d, Clean r)
    (tip : c.getLast?.map (·.digest) = d.getLast?.map (·.digest))
    (differ : c.map hashed ≠ d.map hashed) :
    problems H d ≠ [] ∨ CollisionBetween H c d := by
  by_cases h : problems H d = []
  · exact Or.inr ((same_tip_same_chain_or_collision hne hc ((problems_none_iff H d).mp h) cleanC cleanD tip).resolve_left differ)
  · exact Or.inl h

/-- What a person can choose in a record: all but its link and its digest. -/
structure Content where
  issuer : String
  number : String
  date   : String
  kind   : Kind
  time   : String
  rest   : String

/-- The record that is sealed after a chain (arts. 7.a, 7.b and 13). -/
def sealed (H : String → String) (c : List Rec) (x : Content) : Rec :=
  let r : Rec := { issuer := x.issuer, number := x.number, date := x.date, kind := x.kind, time := x.time,
                   link := c.getLast?.map named, digest := "", rest := x.rest }
  { r with digest := H (text r) }

theorem sealed_number (H : String → String) (c : List Rec) (x : Content) : (sealed H c x).number = x.number := rfl
theorem sealed_date (H : String → String) (c : List Rec) (x : Content) : (sealed H c x).date = x.date := rfl

theorem good_append_sealed {H : String → String} {c : List Rec} (x : Content) (h : Good H c) :
    Good H (c ++ [sealed H c x]) := by
  unfold Good
  simp only [List.reverse_append, List.reverse_cons, List.reverse_nil, List.nil_append, List.singleton_append]
  refine ⟨?_, by simp [sealed, List.head?_reverse], h⟩
  simp only [sealed, text, previous]

/-- **A changed tip.** From any good chain, whoever holds the program can seal any other contents again, one after another,
    and the result verifies. So the chain alone does not show that its whole tail was written anew: only a copy of a
    digest kept elsewhere does, such as the one that the AEAT holds. -/
theorem a_rewritten_tail_verifies (H : String → String) (kept : List Rec) (contents : List Content)
    (h : Good H kept) : problems H (contents.foldl (fun c x => c ++ [sealed H c x]) kept) = [] := by
  rw [problems_none_iff]
  induction contents generalizing kept with
  | nil => exact h
  | cons x xs ih => exact ih _ (good_append_sealed x h)

/-- **What the hash leaves out.** The rest of a record (the description, the recipient, the lines) can change without any
    problem in the chain: the AEAT's specification does not hash it. -/
theorem the_rest_is_not_protected (H : String → String) (a b : List Rec) (r : Rec) (other : String)
    (h : Good H (a ++ r :: b)) : Good H (a ++ { r with rest := other } :: b) := by
  have key : ∀ x y : List Rec, Linked H (x ++ r :: y) → Linked H (x ++ { r with rest := other } :: y) := by
    intro x
    induction x with
    | nil =>
      rintro y ⟨h1, h2, h3⟩
      exact ⟨h1, h2, h3⟩
    | cons z x ih =>
      rintro y ⟨h1, h2, h3⟩
      refine ⟨h1, ?_, ih y h3⟩
      rw [h2]
      cases x <;> rfl
  unfold Good at *
  simp only [List.reverse_append, List.reverse_cons, List.append_assoc, List.singleton_append] at *
  exact key _ _ h

end Verifactu.Chain
