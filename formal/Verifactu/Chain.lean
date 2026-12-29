import Verifactu.Hash

/-!
# Hash chain integrity for VERI*FACTU billing records

Legal and technical sources:
- RD 1007/2023, art. 16 (encadenamiento / inalterabilidad de los registros de facturación).
- Orden HAC/1177/2024, art. 6.a (huella), art. 7.a (PrimerRegistro), art. 7.b (RegistroAnterior),
  art. 13 (generación de la huella).

SHA-256 is NEVER axiomatised. Every theorem takes an arbitrary hash function `H : String → String`
and states collision resistance (`CollisionFree H`) and non-empty digests (`NonEmptyDigest H`)
as explicit hypotheses — or proves the disjunction `¬ ValidChain H ... ∨ HasCollision H`.
-/

namespace Verifactu.Chain

open Verifactu.Hash

/-- A billing record's hashed body: either a registration (`RegistroAlta`) or a cancellation
    (`RegistroAnulacion`). Source: Orden HAC/1177/2024, arts. 10 and 11. -/
inductive RecordBody where
  | alta (fields : AltaFields)
  | cancel (fields : CancelFields)
deriving DecidableEq, Repr

/-- Canonical string hashed for a record body. -/
def canonical : RecordBody → String
  | .alta f => altaCanonical f
  | .cancel f => cancelCanonical f

/-- The previous-record digest (`RegistroAnterior/Huella`, or `""` for `PrimerRegistro`).
    Source: Orden HAC/1177/2024, arts. 7.a and 7.b. -/
def prevHash : RecordBody → String
  | .alta f => f.previous
  | .cancel f => f.previous

/-- Validity of all hashed fields of a record body. -/
def ValidBody : RecordBody → Prop
  | .alta f => ValidAlta f
  | .cancel f => ValidCancel f

/-- Unambiguity lifted to `RecordBody`: two valid record bodies with the same canonical string
    are identical (and in particular have the same kind, Alta vs Cancel). -/
theorem canonical_injective {a b : RecordBody}
    (ha : ValidBody a) (hb : ValidBody b)
    (heq : canonical a = canonical b) : a = b := by
  cases a with
  | alta fa =>
    cases b with
    | alta fb => exact congrArg RecordBody.alta (alta_canonical_injective ha hb heq)
    | cancel fb => exact absurd heq (alta_cancel_canonical_disjoint fa fb)
  | cancel fa =>
    cases b with
    | alta fb => exact absurd heq.symm (alta_cancel_canonical_disjoint fb fa)
    | cancel fb => exact congrArg RecordBody.cancel (cancel_canonical_injective ha hb heq)

/-- A sealed record in a chain: its hashed body together with its stored digest (`Huella`). -/
structure ChainRecord where
  body       : RecordBody
  storedHash : String
deriving DecidableEq, Repr

/-- Explicit hypothesis: `H` has no distinct inputs with the same digest.
    Never assumed as a Lean axiom. -/
def CollisionFree (H : String → String) : Prop :=
  ∀ s₁ s₂, H s₁ = H s₂ → s₁ = s₂

/-- Explicit disjunction counterpart: there exist two distinct strings with the same digest. -/
def HasCollision (H : String → String) : Prop :=
  ∃ s₁ s₂, s₁ ≠ s₂ ∧ H s₁ = H s₂

/-- Explicit hypothesis: `H` never produces the empty string (true of SHA-256, whose hex digest
    always has 64 characters). Never assumed as a Lean axiom. -/
def NonEmptyDigest (H : String → String) : Prop :=
  ∀ s, H s ≠ ""

/-- All records in a chain have canonical-safe hashed fields. -/
def AllValid (records : List ChainRecord) : Prop :=
  ∀ r ∈ records, ValidBody r.body

/-- Chain verification predicate (Orden HAC/1177/2024, arts. 6.a, 7.a, 7.b, 13):
    starting from expected previous hash `prev`, each record's `prevHash` equals `prev`,
    its `storedHash` equals `H (canonical r.body)`, and the next record links to `r.storedHash`. -/
def ValidChainFrom (H : String → String) : String → List ChainRecord → Prop
  | _, [] => True
  | prev, r :: rs =>
      prevHash r.body = prev ∧
      r.storedHash = H (canonical r.body) ∧
      ValidChainFrom H r.storedHash rs

/-- A complete chain starts with an empty previous digest (`PrimerRegistro = S`). -/
def ValidChain (H : String → String) (records : List ChainRecord) : Prop :=
  ValidChainFrom H "" records

/-- Executable verifier corresponding to `ValidChainFrom`. -/
def verifyChainFrom (H : String → String) : String → List ChainRecord → Bool
  | _, [] => true
  | prev, r :: rs =>
      (prevHash r.body == prev) &&
      (r.storedHash == H (canonical r.body)) &&
      verifyChainFrom H r.storedHash rs

/-- Executable chain verifier corresponding to `ValidChain`. -/
def verifyChain (H : String → String) (records : List ChainRecord) : Bool :=
  verifyChainFrom H "" records

/-- Soundness and completeness of the executable verifier `verifyChainFrom`. -/
theorem verifyChainFrom_iff (H : String → String) (prev : String) (records : List ChainRecord) :
    verifyChainFrom H prev records = true ↔ ValidChainFrom H prev records := by
  induction records generalizing prev with
  | nil => simp [verifyChainFrom, ValidChainFrom]
  | cons r rs ih =>
    simp [verifyChainFrom, ValidChainFrom, ih, and_assoc]

/-- Soundness and completeness of `verifyChain`. -/
theorem verifyChain_iff (H : String → String) (records : List ChainRecord) :
    verifyChain H records = true ↔ ValidChain H records :=
  verifyChainFrom_iff H "" records

/-- Decomposing `ValidChainFrom` across `++ [last]`. -/
theorem validChainFrom_append_singleton {H : String → String} {prev : String}
    {xs : List ChainRecord} {last : ChainRecord} :
    ValidChainFrom H prev (xs ++ [last]) ↔
      ValidChainFrom H prev xs ∧
      prevHash last.body = (match xs.getLast? with | none => prev | some p => p.storedHash) ∧
      last.storedHash = H (canonical last.body) := by
  induction xs generalizing prev with
  | nil =>
    simp [ValidChainFrom]
  | cons x xs ih =>
    cases xs with
    | nil =>
      simp [ValidChainFrom, and_assoc]
    | cons y ys =>
      have hih := ih (prev := x.storedHash)
      simp only [List.cons_append, ValidChainFrom, List.getLast?_cons_cons] at hih ⊢
      constructor
      · intro ⟨hp, hh, hrest⟩
        have ⟨hv, hprev, hlast⟩ := hih.mp hrest
        exact ⟨⟨hp, hh, hv⟩, hprev, hlast⟩
      · intro ⟨⟨hp, hh, hv⟩, hprev, hlast⟩
        exact ⟨hp, hh, hih.mpr ⟨hv, hprev, hlast⟩⟩

/-- Helper: every record in a `ValidChainFrom` has `storedHash = H (canonical body)`. -/
theorem validChainFrom_mem_hash {H : String → String} {prev : String} {xs : List ChainRecord}
    (hv : ValidChainFrom H prev xs) {r : ChainRecord} (hr : r ∈ xs) :
    r.storedHash = H (canonical r.body) := by
  induction xs generalizing prev with
  | nil => cases hr
  | cons x xs ih =>
    obtain ⟨_, hh, hrest⟩ := hv
    cases hr with
    | head => exact hh
    | tail _ hmem => exact ih hrest hmem

/-- Helper: `AllValid` splits over `++ [last]`. -/
private theorem allValid_append_singleton {xs : List ChainRecord} {last : ChainRecord}
    (h : AllValid (xs ++ [last])) : AllValid xs ∧ ValidBody last.body := by
  constructor
  · intro r hr
    exact h r (List.mem_append_left [last] hr)
  · exact h last (List.mem_append_right xs (List.Mem.head []))

private theorem getLast?_snoc {α : Type} (xs : List α) (x : α) :
    (xs ++ [x]).getLast? = some x := by
  induction xs with
  | nil => rfl
  | cons y ys ih =>
    cases ys with
    | nil => rfl
    | cons z zs => simpa using ih

private theorem list_snoc_cases {α : Type} (xs : List α) :
    xs = [] ∨ ∃ p last, xs = p ++ [last] := by
  induction xs with
  | nil => exact Or.inl rfl
  | cons x xs ih =>
    cases ih with
    | inl h => exact Or.inr ⟨[], x, by simp [h]⟩
    | inr h =>
      obtain ⟨p, last, rfl⟩ := h
      exact Or.inr ⟨x :: p, last, rfl⟩

/-- Master theorem (RD 1007/2023 art. 16; Orden HAC/1177/2024 arts. 7.a, 7.b, 13):
    Under a collision-free, non-empty hash function `H`, two valid chains of valid records
    that end with the same tip digest are identical record-for-record. -/
theorem chain_unique_by_tip {H : String → String}
    (hcf : CollisionFree H) (hne : NonEmptyDigest H)
    {c₁ c₂ : List ChainRecord} {a b : ChainRecord}
    (hv₁ : ValidChain H (c₁ ++ [a])) (hv₂ : ValidChain H (c₂ ++ [b]))
    (ha₁ : AllValid (c₁ ++ [a])) (ha₂ : AllValid (c₂ ++ [b]))
    (htip : a.storedHash = b.storedHash) :
    c₁ ++ [a] = c₂ ++ [b] := by
  suffices hlen : ∀ (n : Nat) (c₁ c₂ : List ChainRecord) (a b : ChainRecord),
      c₁.length = n →
      ValidChain H (c₁ ++ [a]) → ValidChain H (c₂ ++ [b]) →
      AllValid (c₁ ++ [a]) → AllValid (c₂ ++ [b]) →
      a.storedHash = b.storedHash →
      c₁ ++ [a] = c₂ ++ [b] from hlen c₁.length c₁ c₂ a b rfl hv₁ hv₂ ha₁ ha₂ htip
  intro n
  induction n with
  | zero =>
    intro c₁ c₂ a b hlen hv₁ hv₂ ha₁ ha₂ htip
    have hc₁ : c₁ = [] := List.eq_nil_of_length_eq_zero hlen
    subst hc₁
    have ⟨_, hpa, hha⟩ := validChainFrom_append_singleton.mp hv₁
    have ⟨hv₂_pre, hpb, hhb⟩ := validChainFrom_append_singleton.mp hv₂
    have ⟨_, hba⟩ := allValid_append_singleton ha₁
    have ⟨_, hbb⟩ := allValid_append_singleton ha₂
    have hcan : canonical a.body = canonical b.body := hcf _ _ (by rw [← hha, ← hhb, htip])
    have hbody : a.body = b.body := canonical_injective hba hbb hcan
    have hab : a = b := by
      cases a; cases b; simp only [ChainRecord.mk.injEq] at *; exact ⟨hbody, htip⟩
    cases list_snoc_cases c₂ with
    | inl hc₂ => subst hc₂; simp [hab]
    | inr hex =>
      obtain ⟨p₂, last₂, rfl⟩ := hex
      simp only [List.getLast?_nil, getLast?_snoc] at hpa hpb
      have hlast₂ : last₂.storedHash = H (canonical last₂.body) :=
        validChainFrom_mem_hash hv₂_pre (List.mem_append_right p₂ (List.Mem.head []))
      rw [hbody] at hpa
      have hcontra : H (canonical last₂.body) = "" := by rw [← hlast₂, ← hpb, hpa]
      exact absurd hcontra (hne (canonical last₂.body))
  | succ k ih =>
    intro c₁ c₂ a b hlen hv₁ hv₂ ha₁ ha₂ htip
    cases list_snoc_cases c₁ with
    | inl hc₁ => subst hc₁; simp at hlen
    | inr hex₁ =>
      obtain ⟨p₁, last₁, rfl⟩ := hex₁
      have hp₁_len : p₁.length = k := by simp at hlen; exact hlen
      have ⟨hv₁_pre, hpa, hha⟩ := validChainFrom_append_singleton.mp hv₁
      have ⟨hv₂_pre, hpb, hhb⟩ := validChainFrom_append_singleton.mp hv₂
      have ⟨hva₁, hba⟩ := allValid_append_singleton ha₁
      have ⟨hva₂, hbb⟩ := allValid_append_singleton ha₂
      have hcan : canonical a.body = canonical b.body := hcf _ _ (by rw [← hha, ← hhb, htip])
      have hbody : a.body = b.body := canonical_injective hba hbb hcan
      have hab : a = b := by
        cases a; cases b; simp only [ChainRecord.mk.injEq] at *; exact ⟨hbody, htip⟩
      cases list_snoc_cases c₂ with
      | inl hc₂ =>
        subst hc₂
        simp only [getLast?_snoc, List.getLast?_nil] at hpa hpb
        have hlast₁ : last₁.storedHash = H (canonical last₁.body) :=
          validChainFrom_mem_hash hv₁_pre (List.mem_append_right p₁ (List.Mem.head []))
        rw [hbody] at hpa
        have hcontra : H (canonical last₁.body) = "" := by rw [← hlast₁, ← hpa, hpb]
        exact absurd hcontra (hne (canonical last₁.body))
      | inr hex₂ =>
        obtain ⟨p₂, last₂, rfl⟩ := hex₂
        simp only [getLast?_snoc] at hpa hpb
        have htip_prev : last₁.storedHash = last₂.storedHash := by
          rw [← hpa, ← hpb, hbody]
        have hpre_eq := ih p₁ p₂ last₁ last₂ hp₁_len hv₁_pre hv₂_pre hva₁ hva₂ htip_prev
        rw [hpre_eq, hab]

/-- Disjunction form of `chain_unique_by_tip` (requires no axiom beyond `Classical.choice`):
    if two distinct chains of valid records share the same tip digest, then either the second
    chain fails verification or `H` has a collision. -/
theorem tamper_detected_or_collision {H : String → String}
    (hne : NonEmptyDigest H)
    {c₁ c₂ : List ChainRecord} {a b : ChainRecord}
    (hv₁ : ValidChain H (c₁ ++ [a]))
    (ha₁ : AllValid (c₁ ++ [a])) (ha₂ : AllValid (c₂ ++ [b]))
    (htip : a.storedHash = b.storedHash)
    (hdiff : c₁ ++ [a] ≠ c₂ ++ [b]) :
    ¬ ValidChain H (c₂ ++ [b]) ∨ HasCollision H := by
  by_cases hcf : CollisionFree H
  · left
    intro hv₂
    exact hdiff (chain_unique_by_tip hcf hne hv₁ hv₂ ha₁ ha₂ htip)
  · right
    unfold CollisionFree at hcf
    -- Classical contrapositive of `∀ s₁ s₂, H s₁ = H s₂ → s₁ = s₂`.
    have hex : ∃ s₁, ¬ ∀ s₂, H s₁ = H s₂ → s₁ = s₂ := Classical.not_forall.mp hcf
    obtain ⟨s₁, hs₁⟩ := hex
    have hex₂ : ∃ s₂, ¬ (H s₁ = H s₂ → s₁ = s₂) := Classical.not_forall.mp hs₁
    obtain ⟨s₂, hs₂⟩ := hex₂
    exact ⟨s₁, s₂, fun heq => hs₂ (fun _ => heq), Classical.byContradiction fun hne' => hs₂ (fun h => absurd h hne')⟩

/-- 1. Modification detection: changing any record in a valid chain (while keeping the tip
    digest anchored) either fails verification or exhibits a hash collision. -/
theorem modify_detected_or_collision {H : String → String}
    (hne : NonEmptyDigest H)
    {pre suf : List ChainRecord} {r r' tip : ChainRecord}
    (hv : ValidChain H (pre ++ r :: suf ++ [tip]))
    (ha₁ : AllValid (pre ++ r :: suf ++ [tip]))
    (ha₂ : AllValid (pre ++ r' :: suf ++ [tip]))
    (hneq : r ≠ r') :
    ¬ ValidChain H (pre ++ r' :: suf ++ [tip]) ∨ HasCollision H := by
  have h1 : pre ++ r :: suf ++ [tip] = (pre ++ r :: suf) ++ [tip] := by simp [List.append_assoc]
  have h2 : pre ++ r' :: suf ++ [tip] = (pre ++ r' :: suf) ++ [tip] := by simp [List.append_assoc]
  rw [h1] at hv ha₁
  rw [h2] at ha₂ ⊢
  refine tamper_detected_or_collision hne hv ha₁ ha₂ rfl ?_
  intro heq
  have h3 := List.append_cancel_right heq
  have h4 := list_append_left_cancel h3
  simp only [List.cons.injEq] at h4
  exact hneq h4.1

/-- 2. Removal detection: removing any record from a valid chain (while keeping the tip
    digest anchored) either fails verification or exhibits a hash collision. -/
theorem remove_detected_or_collision {H : String → String}
    (hne : NonEmptyDigest H)
    {pre suf : List ChainRecord} {r tip : ChainRecord}
    (hv : ValidChain H ((pre ++ r :: suf) ++ [tip]))
    (ha₁ : AllValid ((pre ++ r :: suf) ++ [tip]))
    (ha₂ : AllValid ((pre ++ suf) ++ [tip])) :
    ¬ ValidChain H ((pre ++ suf) ++ [tip]) ∨ HasCollision H := by
  refine tamper_detected_or_collision hne hv ha₁ ha₂ rfl ?_
  intro heq
  have hlen := congrArg List.length heq
  simp at hlen

/-- 3. Insertion detection: inserting any record into a valid chain (while keeping the tip
    digest anchored) either fails verification or exhibits a hash collision. -/
theorem insert_detected_or_collision {H : String → String}
    (hne : NonEmptyDigest H)
    {pre suf : List ChainRecord} {r tip : ChainRecord}
    (hv : ValidChain H ((pre ++ suf) ++ [tip]))
    (ha₁ : AllValid ((pre ++ suf) ++ [tip]))
    (ha₂ : AllValid ((pre ++ r :: suf) ++ [tip])) :
    ¬ ValidChain H ((pre ++ r :: suf) ++ [tip]) ∨ HasCollision H := by
  refine tamper_detected_or_collision hne hv ha₁ ha₂ rfl ?_
  intro heq
  have hlen := congrArg List.length heq
  simp at hlen

/-- 4. Reordering detection: swapping two distinct records in a valid chain (while keeping the
    tip digest anchored) either fails verification or exhibits a hash collision. -/
theorem reorder_detected_or_collision {H : String → String}
    (hne : NonEmptyDigest H)
    {pre mid suf : List ChainRecord} {r₁ r₂ tip : ChainRecord}
    (hv : ValidChain H ((pre ++ r₁ :: mid ++ r₂ :: suf) ++ [tip]))
    (ha₁ : AllValid ((pre ++ r₁ :: mid ++ r₂ :: suf) ++ [tip]))
    (ha₂ : AllValid ((pre ++ r₂ :: mid ++ r₁ :: suf) ++ [tip]))
    (hneq : r₁ ≠ r₂) :
    ¬ ValidChain H ((pre ++ r₂ :: mid ++ r₁ :: suf) ++ [tip]) ∨ HasCollision H := by
  refine tamper_detected_or_collision hne hv ha₁ ha₂ rfl ?_
  intro heq
  have h3 := List.append_cancel_right heq
  have h3' : pre ++ (r₁ :: (mid ++ r₂ :: suf)) = pre ++ (r₂ :: (mid ++ r₁ :: suf)) := by
    simpa [List.append_assoc] using h3
  have h4 := list_append_left_cancel h3'
  simp only [List.cons.injEq] at h4
  exact hneq h4.1

/-- Local tamper detection (without fixing the tip): modifying the body of record `r` to a
    different valid body `r'` while keeping the successor record `next` unchanged immediately
    breaks `ValidChain` unless `H` has a collision. -/
theorem local_modify_detected_or_collision {H : String → String}
    {pre suf : List ChainRecord} {r r' next : ChainRecord}
    (hv : ValidChain H (pre ++ r :: next :: suf))
    (hvr : ValidBody r.body) (hvr' : ValidBody r'.body)
    (hneq : r.body ≠ r'.body) :
    ¬ ValidChain H (pre ++ r' :: next :: suf) ∨ HasCollision H := by
  by_cases hcf : CollisionFree H
  · left
    intro hv'
    -- Extract the link at `r :: next` from both chains.
    have hlink : ∀ (p : String) (xs : List ChainRecord) (a b : ChainRecord) (tl : List ChainRecord),
        ValidChainFrom H p (xs ++ a :: b :: tl) →
        a.storedHash = H (canonical a.body) ∧ prevHash b.body = a.storedHash := by
      intro p xs a b tl h
      induction xs generalizing p with
      | nil =>
        obtain ⟨_, ha, hpb, _⟩ := h
        exact ⟨ha, hpb⟩
      | cons x xs ih =>
        exact ih x.storedHash h.2.2
    have ⟨hr, hnext⟩ := hlink "" pre r next suf hv
    have ⟨hr', hnext'⟩ := hlink "" pre r' next suf hv'
    have hhash : H (canonical r.body) = H (canonical r'.body) := by
      rw [← hr, ← hr', ← hnext, hnext']
    exact hneq (canonical_injective hvr hvr' (hcf _ _ hhash))
  · right
    unfold CollisionFree at hcf
    have ⟨s₁, hs₁⟩ := Classical.not_forall.mp hcf
    have ⟨s₂, hs₂⟩ := Classical.not_forall.mp hs₁
    exact ⟨s₁, s₂, fun heq => hs₂ (fun _ => heq), Classical.byContradiction fun hne' => hs₂ (fun h => absurd h hne')⟩

end Verifactu.Chain
