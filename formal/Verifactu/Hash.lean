/-!
# Canonical hash string of VERI*FACTU billing records

Legal and technical sources:
- Orden HAC/1177/2024, art. 6.a and art. 13 (generation of the SHA-256 fingerprint / huella).
- AEAT, «Especificaciones técnicas para generación de la huella o "hash" de los registros de
  facturación», v0.1.2, sections 2.1 (RegistroAlta) and 2.2 (RegistroAnulacion).
- `contracts/aeat/SuministroInformacion.xsd`: field formats and lengths.

This module defines the canonical text that is fed into SHA-256 for both `RegistroAlta` and
`RegistroAnulacion`, and proves that:
1. Two valid `AltaFields` with the same canonical text have identical hashed fields.
2. Two valid `CancelFields` with the same canonical text have identical hashed fields.
3. No `AltaFields` and `CancelFields` ever share a canonical text (domain separation).
4. If the field separator `'&'` were allowed inside arbitrary fields, two distinct records
   could collide on the exact same canonical string.
-/

namespace Verifactu.Hash

/-- ASCII whitespace characters stripped from field boundaries per AEAT hash specification v0.1.2
    ("eliminar espacios en blanco al principio y al final"). -/
def isAsciiSpace (c : Char) : Bool :=
  c == ' ' || c == '\t' || c == '\n' || c == '\r'

/-- Drop leading ASCII whitespace from a list of characters. -/
def dropLeadingSpaces : List Char → List Char
  | [] => []
  | c :: cs => if isAsciiSpace c then dropLeadingSpaces cs else c :: cs

/-- Trim leading and trailing ASCII whitespace, matching AEAT hash specification v0.1.2. -/
def trimStr (s : String) : String :=
  String.ofList (dropLeadingSpaces (dropLeadingSpaces s.toList).reverse).reverse

/-- Hashed fields of a `RegistroAlta` record.
    Source: AEAT «Especificaciones técnicas para generación de la huella» v0.1.2, §2.1;
    Orden HAC/1177/2024, art. 13.1.a. -/
structure AltaFields where
  issuer   : String
  number   : String
  date     : String
  kind     : String
  tax      : String
  total    : String
  previous    : String
  generatedAt : String
deriving DecidableEq, Repr

/-- Hashed fields of a `RegistroAnulacion` record.
    Source: AEAT «Especificaciones técnicas para generación de la huella» v0.1.2, §2.2;
    Orden HAC/1177/2024, art. 13.1.b. -/
structure CancelFields where
  issuer   : String
  number   : String
  date     : String
  previous    : String
  generatedAt : String
deriving DecidableEq, Repr

/-- Canonical text hashed for a `RegistroAlta` record.
    Source: AEAT «Especificaciones técnicas para generación de la huella» v0.1.2, §2.1. -/
def altaCanonical (f : AltaFields) : String :=
  "IDEmisorFactura=" ++ trimStr f.issuer ++
  "&NumSerieFactura=" ++ trimStr f.number ++
  "&FechaExpedicionFactura=" ++ trimStr f.date ++
  "&TipoFactura=" ++ trimStr f.kind ++
  "&CuotaTotal=" ++ trimStr f.tax ++
  "&ImporteTotal=" ++ trimStr f.total ++
  "&Huella=" ++ trimStr f.previous ++
  "&FechaHoraHusoGenRegistro=" ++ trimStr f.generatedAt

/-- Canonical text hashed for a `RegistroAnulacion` record.
    Source: AEAT «Especificaciones técnicas para generación de la huella» v0.1.2, §2.2. -/
def cancelCanonical (f : CancelFields) : String :=
  "IDEmisorFacturaAnulada=" ++ trimStr f.issuer ++
  "&NumSerieFacturaAnulada=" ++ trimStr f.number ++
  "&FechaExpedicionFacturaAnulada=" ++ trimStr f.date ++
  "&Huella=" ++ trimStr f.previous ++
  "&FechaHoraHusoGenRegistro=" ++ trimStr f.generatedAt

/-- A field value is canonical-safe when it is already trimmed and contains no `'&'` separator.
    All VERI*FACTU fields satisfy this under `verifactu`'s input types (`Nif`, `SeriesNumber`,
    `Date`, `Kind`, `Cents`, `Hash`, `Stamp`), which exclude `'&'`, `'='`, and boundary whitespace. -/
def ValidField (s : String) : Prop :=
  trimStr s = s ∧ '&' ∉ s.toList

/-- Validity predicate for the 8 hashed fields of a `RegistroAlta`. -/
def ValidAlta (f : AltaFields) : Prop :=
  ValidField f.issuer ∧
  ValidField f.number ∧
  ValidField f.date ∧
  ValidField f.kind ∧
  ValidField f.tax ∧
  ValidField f.total ∧
  ValidField f.previous ∧
  ValidField f.generatedAt

/-- Validity predicate for the 5 hashed fields of a `RegistroAnulacion`. -/
def ValidCancel (f : CancelFields) : Prop :=
  ValidField f.issuer ∧
  ValidField f.number ∧
  ValidField f.date ∧
  ValidField f.previous ∧
  ValidField f.generatedAt

/-- Core list lemma: splitting at the first occurrence of delimiter `c` is unambiguous when
    neither prefix contains `c`. -/
theorem list_split_inj {α : Type} {c : α} {a₁ a₂ b₁ b₂ : List α}
    (h₁ : c ∉ a₁) (h₂ : c ∉ a₂)
    (heq : a₁ ++ c :: b₁ = a₂ ++ c :: b₂) :
    a₁ = a₂ ∧ b₁ = b₂ := by
  induction a₁ generalizing a₂ with
  | nil =>
    cases a₂ with
    | nil =>
      simp only [List.nil_append, List.cons.injEq, true_and] at heq
      exact ⟨rfl, heq⟩
    | cons y ys =>
      simp only [List.nil_append, List.cons_append, List.cons.injEq] at heq
      have : c ∈ y :: ys := heq.1 ▸ List.Mem.head ys
      exact absurd this h₂
  | cons x xs ih =>
    cases a₂ with
    | nil =>
      simp only [List.cons_append, List.nil_append, List.cons.injEq] at heq
      have : c ∈ x :: xs := heq.1.symm ▸ List.Mem.head xs
      exact absurd this h₁
    | cons y ys =>
      simp only [List.cons_append, List.cons.injEq] at heq
      have hx : x = y := heq.1
      have hxs : c ∉ xs := fun hm => h₁ (List.Mem.tail x hm)
      have hys : c ∉ ys := fun hm => h₂ (List.Mem.tail y hm)
      have ⟨hxy, hb⟩ := ih hxs hys heq.2
      exact ⟨by rw [hx, hxy], hb⟩

/-- Prefix cancellation on lists. -/
theorem list_append_left_cancel {α : Type} {p a b : List α}
    (h : p ++ a = p ++ b) : a = b := by
  induction p with
  | nil => exact h
  | cons x xs ih =>
    simp only [List.cons_append, List.cons.injEq] at h
    exact ih h.2

/-- Helper: extract one field before a `'&'`-prefixed key from a list equation. -/
private theorem peel_field {v₁ v₂ r₁ r₂ : List Char} (key : List Char)
    (h₁ : '&' ∉ v₁) (h₂ : '&' ∉ v₂)
    (heq : v₁ ++ ('&' :: (key ++ r₁)) = v₂ ++ ('&' :: (key ++ r₂))) :
    v₁ = v₂ ∧ r₁ = r₂ := by
  have ⟨hv, hrest⟩ := list_split_inj h₁ h₂ heq
  exact ⟨hv, list_append_left_cancel hrest⟩

private theorem string_eq_of_toList_eq {s₁ s₂ : String} (h : s₁.toList = s₂.toList) : s₁ = s₂ := by
  have h1 := String.ofList_toList (s := s₁)
  have h2 := String.ofList_toList (s := s₂)
  rw [← h1, ← h2, h]

private theorem toList_append (s₁ s₂ : String) : (s₁ ++ s₂).toList = s₁.toList ++ s₂.toList := by
  simp

/-- Unambiguity of `RegistroAlta` canonical hash string (AEAT hash spec v0.1.2, §2.1;
    Orden HAC/1177/2024, art. 13.1.a): two valid `AltaFields` that produce the same canonical
    string have identical values in all 8 hashed fields. -/
theorem alta_canonical_injective {a b : AltaFields}
    (ha : ValidAlta a) (hb : ValidAlta b)
    (heq : altaCanonical a = altaCanonical b) : a = b := by
  obtain ⟨⟨ha1t, ha1a⟩, ⟨ha2t, ha2a⟩, ⟨ha3t, ha3a⟩, ⟨ha4t, ha4a⟩,
          ⟨ha5t, ha5a⟩, ⟨ha6t, ha6a⟩, ⟨ha7t, ha7a⟩, ⟨ha8t, _⟩⟩ := ha
  obtain ⟨⟨hb1t, hb1a⟩, ⟨hb2t, hb2a⟩, ⟨hb3t, hb3a⟩, ⟨hb4t, hb4a⟩,
          ⟨hb5t, hb5a⟩, ⟨hb6t, hb6a⟩, ⟨hb7t, hb7a⟩, ⟨hb8t, _⟩⟩ := hb
  unfold altaCanonical at heq
  rw [ha1t, ha2t, ha3t, ha4t, ha5t, ha6t, ha7t, ha8t,
      hb1t, hb2t, hb3t, hb4t, hb5t, hb6t, hb7t, hb8t] at heq
  have hlist := congrArg String.toList heq
  simp only [toList_append, List.append_assoc] at hlist
  have h1 := list_append_left_cancel hlist
  have ⟨e1, h2⟩ := peel_field "NumSerieFactura=".toList ha1a hb1a h1
  have ⟨e2, h3⟩ := peel_field "FechaExpedicionFactura=".toList ha2a hb2a h2
  have ⟨e3, h4⟩ := peel_field "TipoFactura=".toList ha3a hb3a h3
  have ⟨e4, h5⟩ := peel_field "CuotaTotal=".toList ha4a hb4a h4
  have ⟨e5, h6⟩ := peel_field "ImporteTotal=".toList ha5a hb5a h5
  have ⟨e6, h7⟩ := peel_field "Huella=".toList ha6a hb6a h6
  have ⟨e7, e8⟩ := peel_field "FechaHoraHusoGenRegistro=".toList ha7a hb7a h7
  cases a; cases b
  simp only [AltaFields.mk.injEq]
  exact ⟨string_eq_of_toList_eq e1, string_eq_of_toList_eq e2, string_eq_of_toList_eq e3,
         string_eq_of_toList_eq e4, string_eq_of_toList_eq e5, string_eq_of_toList_eq e6,
         string_eq_of_toList_eq e7, string_eq_of_toList_eq e8⟩

/-- Unambiguity of `RegistroAnulacion` canonical hash string (AEAT hash spec v0.1.2, §2.2;
    Orden HAC/1177/2024, art. 13.1.b): two valid `CancelFields` that produce the same canonical
    string have identical values in all 5 hashed fields. -/
theorem cancel_canonical_injective {a b : CancelFields}
    (ha : ValidCancel a) (hb : ValidCancel b)
    (heq : cancelCanonical a = cancelCanonical b) : a = b := by
  obtain ⟨⟨ha1t, ha1a⟩, ⟨ha2t, ha2a⟩, ⟨ha3t, ha3a⟩, ⟨ha4t, ha4a⟩, ⟨ha5t, _⟩⟩ := ha
  obtain ⟨⟨hb1t, hb1a⟩, ⟨hb2t, hb2a⟩, ⟨hb3t, hb3a⟩, ⟨hb4t, hb4a⟩, ⟨hb5t, _⟩⟩ := hb
  unfold cancelCanonical at heq
  rw [ha1t, ha2t, ha3t, ha4t, ha5t, hb1t, hb2t, hb3t, hb4t, hb5t] at heq
  have hlist := congrArg String.toList heq
  simp only [toList_append, List.append_assoc] at hlist
  have h1 := list_append_left_cancel hlist
  have ⟨e1, h2⟩ := peel_field "NumSerieFacturaAnulada=".toList ha1a hb1a h1
  have ⟨e2, h3⟩ := peel_field "FechaExpedicionFacturaAnulada=".toList ha2a hb2a h2
  have ⟨e3, h4⟩ := peel_field "Huella=".toList ha3a hb3a h3
  have ⟨e4, e5⟩ := peel_field "FechaHoraHusoGenRegistro=".toList ha4a hb4a h4
  cases a; cases b
  simp only [CancelFields.mk.injEq]
  exact ⟨string_eq_of_toList_eq e1, string_eq_of_toList_eq e2, string_eq_of_toList_eq e3,
         string_eq_of_toList_eq e4, string_eq_of_toList_eq e5⟩

/-- Domain separation (AEAT hash spec v0.1.2, §2.1 vs §2.2): no `RegistroAlta` can ever produce
    the same canonical hash string as a `RegistroAnulacion`, regardless of field contents, because
    the leading key differs (`IDEmisorFactura=` vs `IDEmisorFacturaAnulada=`). -/
theorem alta_cancel_canonical_disjoint (a : AltaFields) (c : CancelFields) :
    altaCanonical a ≠ cancelCanonical c := by
  intro heq
  unfold altaCanonical cancelCanonical at heq
  have hlist := congrArg String.toList heq
  simp only [toList_append, List.append_assoc] at hlist
  -- Character index 15 is '=' in "IDEmisorFactura=" and 'A' in "IDEmisorFacturaAnulada=".
  have h15 := congrArg (fun l => l[15]?) hlist
  simp at h15

/-- Why excluding `'&'` is necessary: if arbitrary strings containing `'&'` are allowed in fields,
    two distinct `AltaFields` produce the exact same canonical hash string. -/
theorem unrestricted_fields_collide :
    ∃ a b : AltaFields, a ≠ b ∧ altaCanonical a = altaCanonical b := by
  let a : AltaFields := {
    issuer := "89890001K",
    number := "1&FechaExpedicionFactura=01-01-2025",
    date := "02-01-2025",
    kind := "F1",
    tax := "21.00",
    total := "121.00",
    previous := "",
    generatedAt := "2025-01-02T10:00:00+01:00"
  }
  let b : AltaFields := {
    issuer := "89890001K",
    number := "1",
    date := "01-01-2025&FechaExpedicionFactura=02-01-2025",
    kind := "F1",
    tax := "21.00",
    total := "121.00",
    previous := "",
    generatedAt := "2025-01-02T10:00:00+01:00"
  }
  exact ⟨a, b, by decide, by decide⟩

end Verifactu.Hash
