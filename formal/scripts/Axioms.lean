import Lean
import Verifactu

/-!
Run by `formal/scripts/check-axioms.sh`.
Fails if any listed theorem is missing from the build, or if ANY theorem in `Verifactu.*`
uses an axiom outside Lean's three standard axioms (`propext`, `Classical.choice`, `Quot.sound`).
In particular, any `sorry` (`sorryAx`) or custom `axiom` fails the check.
-/

open Lean Elab Command

def listed : List Name := [
  -- Verifactu.Hash
  `Verifactu.Hash.alta_canonical_injective,
  `Verifactu.Hash.cancel_canonical_injective,
  `Verifactu.Hash.alta_cancel_canonical_disjoint,
  `Verifactu.Hash.unrestricted_fields_collide,
  -- Verifactu.Chain
  `Verifactu.Chain.canonical_injective,
  `Verifactu.Chain.verifyChain_iff,
  `Verifactu.Chain.chain_unique_by_tip,
  `Verifactu.Chain.tamper_detected_or_collision,
  `Verifactu.Chain.modify_detected_or_collision,
  `Verifactu.Chain.remove_detected_or_collision,
  `Verifactu.Chain.insert_detected_or_collision,
  `Verifactu.Chain.reorder_detected_or_collision,
  `Verifactu.Chain.local_modify_detected_or_collision,
  -- Verifactu.Queue
  `Verifactu.Queue.no_record_lost,
  `Verifactu.Queue.sealed_bytes_immutable,
  `Verifactu.Queue.no_ungrounded_acceptance,
  `Verifactu.Queue.seq_matches_index,
  `Verifactu.Queue.batch_strictly_ordered,
  `Verifactu.Queue.batch_fifo_when_normal,
  -- Verifactu.Store
  `Verifactu.Store.test_never_affects_production,
  `Verifactu.Store.production_never_affects_test,
  `Verifactu.Store.environments_isolated,
  `Verifactu.Store.seal_idempotent,
  `Verifactu.Store.seal_refuses_changed_request,
  `Verifactu.Store.seal_refuses_reused_number,
  -- Verifactu.GoLive
  `Verifactu.GoLive.production_admits_iff,
  `Verifactu.GoLive.goLive_requires_all_three,
  `Verifactu.GoLive.person_statement_never_satisfies_test,
  `Verifactu.GoLive.upgrade_closes_production
]

def allowed : List Name := [`propext, `Classical.choice, `Quot.sound]

run_cmd do
  let env ← getEnv
  for n in listed do
    match env.find? n with
    | some (.thmInfo _) => logInfo m!"{n}: {(← liftCoreM (collectAxioms n)).toList}"
    | _ => logError m!"{n}: not a theorem in the build"
  let ours (n : Name) : Bool := match env.getModuleIdxFor? n with
    | some i => (`Verifactu).isPrefixOf env.header.moduleNames[i.toNat]!
    | none => false
  let theorems : List Name := env.constants.fold (init := []) fun l n info =>
    if info matches .thmInfo _ then (if ours n then n :: l else l) else l
  let mut count : Nat := 0
  for n in theorems do
    count := count + 1
    for a in ← liftCoreM (collectAxioms n) do
      unless allowed.contains a do logError m!"{n} uses forbidden axiom {a}"
  if count == 0 then
    logError "Verifactu: no theorems checked"
  logInfo m!"{count} theorems checked, {listed.length} of them listed; all axioms within {allowed}"
