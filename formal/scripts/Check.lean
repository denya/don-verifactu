import Lean
import Verifactu
import Oracle.Main

/-!
Run by `formal/scripts/check-proofs.sh`. It fails when

- any declaration of ours, theorem or not, rests on `sorry` or on an axiom that Lean itself does not bring;
- a theorem of the list is gone, or says something else than `formal/statements.txt`;
- a definition that those statements speak of is not the one of `formal/statements.txt`.

So a weaker statement, or a definition that makes one empty, shows in the diff of that file. With `UPDATE=1` it is written
anew: read what changed.
-/

open Lean Elab Command

/-- The theorems that the documents name. -/
def listed : List Name := [
  `Verifactu.Hash.alta_canonical_injective,
  `Verifactu.Hash.cancel_canonical_injective,
  `Verifactu.Hash.alta_cancel_canonical_disjoint,
  `Verifactu.Hash.unrestricted_fields_collide,
  `Verifactu.Chain.problems_none_iff,
  `Verifactu.Chain.same_tip_same_chain_or_collision,
  `Verifactu.Chain.tampering_that_keeps_the_tip_is_found,
  `Verifactu.Chain.a_rewritten_tail_verifies,
  `Verifactu.Chain.the_rest_is_not_protected,
  `Verifactu.Series.number_follows,
  `Verifactu.Series.no_number_in_doubt,
  `Verifactu.Series.said_once,
  `Verifactu.Series.no_gaps,
  `Verifactu.Series.one_invoice_each,
  `Verifactu.Queue.sealed_records_stay,
  `Verifactu.Queue.what_was_acknowledged_stays,
  `Verifactu.Queue.messages_carry_what_was_sealed,
  `Verifactu.Queue.settled_is_final,
  `Verifactu.Queue.accepted_has_grounds,
  `Verifactu.Queue.no_record_overtakes,
  `Verifactu.Queue.a_message_is_in_order,
  `Verifactu.Queue.pending_is_never_idle,
  `Verifactu.Queue.a_message_waits,
  `Verifactu.Sealed.chain_is_good,
  `Verifactu.Sealed.a_request_seals_once,
  `Verifactu.Sealed.a_repeated_request,
  `Verifactu.Sealed.a_number_is_used_once,
  `Verifactu.Sealed.later_records_of_an_invoice,
  `Verifactu.Sealed.times_do_not_go_back,
  `Verifactu.Sealed.issuing_keeps_the_ledger,
  `Verifactu.Installation.each_environment,
  `Verifactu.Installation.every_real_record_was_let_in,
  `Verifactu.Installation.nothing_real_after_leaving
]

def allowed : List Name := [`propext, `Classical.choice, `Quot.sound]

def ours (env : Environment) (n : Name) : Bool :=
  match env.getModuleIdxFor? n with
  | some i => let m := env.header.moduleNames[i.toNat]!; (`Verifactu).isPrefixOf m || (`Oracle).isPrefixOf m
  | none => false

/-- Our definitions that some names speak of, directly or through other definitions. Proofs do not count. -/
partial def reach (env : Environment) (todo : List Name) (seen : NameSet) : NameSet :=
  match todo with
  | [] => seen
  | n :: todo =>
    if seen.contains n || !ours env n then reach env todo seen else
    match env.find? n with
    | none | some (.thmInfo _) => reach env todo seen
    | some info => reach env (info.getUsedConstantsAsSet.toList ++ todo) (seen.insert n)

run_cmd do
  let env ← getEnv
  let mut count : Nat := 0
  for (n, _) in env.constants.toList do
    if ours env n then
      count := count + 1
      for a in ← liftCoreM (collectAxioms n) do
        unless allowed.contains a do logError m!"{n} rests on {a}"
  if count < 500 then logError m!"only {count} declarations were looked at"
  let mut out := "Written by formal/scripts/check-proofs.sh. Not by hand.\n"
  let mut spoken : List Name := []
  for n in listed do
    match env.find? n with
    | some (.thmInfo t) =>
      let said ← liftTermElabM (withOptions (pp.fullNames.set · true) (Meta.ppExpr t.type))
      out := out ++ s!"\ntheorem {n} :\n{said.pretty 118}\n"
      spoken := t.type.getUsedConstants.toList ++ spoken
    | _ => logError m!"{n} is not a theorem here"
  out := out ++ "\nThe definitions that they speak of:\n\n"
  for n in (reach env spoken {}).toList.toArray.qsort (·.toString < ·.toString) do
    let some info := env.find? n | continue
    let body := match info with
      | .inductInfo i => toString (i.ctors.map fun c => (env.find? c).map (toString ·.type))
      | _ => toString ((info.value? (allowOpaque := true)).map toString)
    let digest := Oracle.Sha256.sha256HexUpper (toString info.type ++ body)
    out := out ++ s!"{digest.take 16} {n}\n"
  if (← IO.getEnv "UPDATE") == some "1" then
    IO.FS.writeFile "statements.txt" out
    logInfo "formal/statements.txt is written"
  else
    let before ← IO.FS.readFile "statements.txt"
    if before != out then
      let was := before.splitOn "\n"
      let new := (out.splitOn "\n").filter (!was.contains ·)
      logError m!"formal/statements.txt says something else. New here:\n{"\n".intercalate (new.take 40)}"
  unless (← get).messages.hasErrors do
    logInfo m!"{count} declarations rest on nothing but {allowed}; {listed.length} theorems say what the list says"
