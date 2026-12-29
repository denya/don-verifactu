import Lean.Data.Json
import Verifactu
import Oracle.Sha256

/-!
# The model, running

`agent/src/tests/model.rs` makes the program and this one take the same steps and compares what they decide and what their
journals then hold. One JSON request for each line of the input, one JSON answer for each line of the output. The functions
that decide are those of `Verifactu.*`, about which the theorems speak; here they only get a real SHA-256 and a memory.
-/

open Lean
open Verifactu Verifactu.Journal Verifactu.Installation

namespace Oracle

def H : String → String := Sha256.sha256HexUpper

structure Memory where
  test : Journal := .empty
  real : Journal := .empty
  live : Option String := none
  kept : Option (String × String) := none

def Memory.journal (m : Memory) (env : String) : Journal := if env = "production" then m.real else m.test

def Memory.put (m : Memory) (env : String) (j : Journal) : Memory :=
  if env = "production" then { m with real := j } else { m with test := j }

abbrev Read := Except String

def str (j : Json) (k : String) : Read String := j.getObjValAs? String k
def int (j : Json) (k : String) : Read Int := j.getObjValAs? Int k
def nat (j : Json) (k : String) : Read Nat := j.getObjValAs? Nat k
def bool (j : Json) (k : String) : Read Bool := j.getObjValAs? Bool k

def opt {α : Type} [FromJson α] (j : Json) (k : String) : Read (Option α) :=
  match j.getObjVal? k with
  | .error _ | .ok .null => .ok none
  | .ok v => some <$> fromJson? v

def list {α : Type} (j : Json) (k : String) (f : Json → Read α) : Read (List α) := do
  (← (← j.getObjVal? k).getArr?).toList.mapM f

def ofOpt {α : Type} [ToJson α] : Option α → Json
  | none => .null
  | some a => toJson a

def op (s : String) : Read Op :=
  match s with
  | "alta" => .ok .alta
  | "cancel" => .ok .cancel
  | other => .error s!"op {other}"

def opName : Op → String
  | .alta => "alta"
  | .cancel => "cancel"

def statusName : Status → String
  | .queued => "queued"
  | .unknown => "unknown"
  | .accepted => "accepted"
  | .acceptedWithErrors => "accepted_with_errors"
  | .rejected => "rejected"
  | .needsReview => "needs_review"

def refusalName : Refusal → String
  | .requestChanged => "request_changed"
  | .numberUsed => "number_used"
  | .unknownInvoice => "unknown_invoice"
  | .notSettled => "not_settled"
  | .cancelled => "cancelled"
  | .clock => "clock"
  | .series => "series"

/-- The flags of the record: `Subsanacion`, `RechazoPrevio`, `SinRegistroPrevio`. -/
def flags : Mark → List String
  | .first => []
  | .correctsHeld => ["Subsanacion=S", "RechazoPrevio=N"]
  | .correctsNotHeld => ["Subsanacion=S", "RechazoPrevio=X"]
  | .correctsAgain => ["Subsanacion=S", "RechazoPrevio=S"]
  | .cancels held again =>
      (if held then [] else ["SinRegistroPrevio=S"]) ++ (if again then ["RechazoPrevio=S"] else [])

def kind (j : Json) : Read Chain.Kind := do
  match ← op (← str j "op") with
  | .alta => return .alta (← str j "kind") (← str j "tax") (← str j "total")
  | .cancel => return .cancel

/-- The state of a journal, as far as the program shows it. -/
def shown (j : Journal) : Json :=
  let entry (e : Entry) : Json := .mkObj [
    ("seq", toJson e.record.seq), ("requestId", e.record.requestId), ("op", opName e.record.op),
    ("flags", toJson (flags e.record.mark)), ("sealedAt", toJson e.record.sealedAt), ("series", ofOpt e.record.series),
    ("issuer", e.record.body.issuer), ("number", e.record.body.number), ("date", e.record.body.date),
    ("time", e.record.body.time), ("version", e.record.version),
    ("link", match e.record.body.link with
      | none => .null
      | some n => toJson [n.issuer, n.number, n.date, n.digest]),
    ("digest", e.record.body.digest), ("status", statusName e.status), ("prior", statusName e.prior),
    ("csv", ofOpt e.csv), ("code", ofOpt e.code), ("stated", toJson e.stated)]
  .mkObj [
    ("entries", toJson (j.entries.map entry)), ("lastSent", ofOpt j.lastSent), ("wait", toJson j.wait),
    ("batch", toJson j.batch), ("aside", toJson j.asideCount), ("refused", ofOpt j.refused),
    ("notices", toJson (j.notices.map fun n => Json.mkObj [
      ("year", toJson n.year), ("carried", toJson n.carried), ("confirmed", toJson n.confirmed)])),
    ("problems", toJson (Chain.problems H (j.entries.map (·.record.body))))]

/-- The gate as the program sees it: under the lock of the real journal a yes for something else is forgotten first. -/
def enter (m : Memory) (env : String) (declared : Option String) (version : String) : Memory :=
  if env = "production" then { m with kept := forget m.kept declared version } else m

def sealRecord (m : Memory) (j : Json) : Read (Memory × Json) := do
  let env ← str j "env"
  let (version, declared, year) := (← str j "version", ← opt (α := String) j "declared", ← int j "year")
  let m := enter m env declared version
  let journal := m.journal env
  let now ← int j "now"
  -- How a time is written is not in the model: the caller says it for each time that the record may take.
  let clock ← list j "clock" fun p => return (← int p "at", ← str p "text")
  let time := ((stamp journal now).bind fun t => (clock.find? (·.1 == t)).map (·.2)).getD "?"
  let q : Request := {
    requestId := ← str j "requestId", request := ← str j "request", op := ← op (← str j "op"),
    corrects := ← bool j "corrects", version, series := ← opt j "series",
    content := { issuer := ← str j "issuer", number := ← str j "number", date := ← str j "date", kind := ← kind j, time,
                 rest := "" } }
  let says (s : String) := Json.mkObj [("says", s)]
  let shut := if env = "production" then gate m.test m.real m.live m.kept declared version year else none
  match judge H journal q now, shut with
  | .done r, _ => return (m, .mkObj [("says", "done"), ("seq", toJson r.seq)])
  | .refuse .requestChanged, _ => return (m, says "request_changed")
  | _, some .notLive => return (m, says "not_live")
  | _, some .left => return (m, says "left")
  | .refuse why, none => return (m, says (refusalName why))
  | .new r, none => return (m.put env (apply journal (.sealed r)), .mkObj [("says", "new"), ("seq", toJson r.seq)])

/-- The first half of a turn. -/
def choose (m : Memory) (j : Json) : Read (Memory × Json) := do
  let env ← str j "env"
  let (journal, now, year) := (m.journal env, ← int j "now", ← int j "year")
  match next journal now with
  | .idle => return (m, .mkObj [("says", "idle")])
  | .wait s => return (m, .mkObj [("says", "wait"), ("seconds", toJson s)])
  | .send recs incident =>
      let leaving := carried journal year
      return (m.put env (apply journal (.sending now recs incident leaving)),
        .mkObj [("says", "send"), ("records", toJson recs), ("incident", toJson incident), ("leaving", ofOpt leaving)])

def line (j : Json) : Read Line := do
  let verdict : Verdict := match ← str j "verdict" with
    | "Correcto" => .correct
    | "AceptadoConErrores" => .correctWithErrors
    | "Incorrecto" => .incorrect
    | _ => .other
  let operation := match ← str j "operation" with
    | "Alta" => some Op.alta
    | "Anulacion" => some Op.cancel
    | _ => none
  return { issuer := ← str j "issuer", number := ← str j "number", date := ← str j "date", op := operation,
           ref := ← opt j "ref", verdict, code := ← opt j "code" }

def answer (j : Json) : Read Answer := do
  match ← str j "answer" with
  | "lines" => return .lines (← opt j "wait") (← opt j "csv") (← list j "lines" line)
  | "unreadable" => return .fault (.unreadable (← str j "code"))
  | "message" => return .fault .refusedMessage
  | "certificate" => return .fault .refusedCertificate
  | "none" => return .fault .noAnswer
  | other => .error s!"answer {other}"

def found (j : Json) : Read Found := do
  let state : Held := match ← str j "state" with
    | "Correcto" => .correct
    | "AceptadoConErrores" => .withErrors
    | "Anulado" => .cancelled
    | _ => .other
  return { issuer := ← str j "issuer", number := ← str j "number", date := ← str j "date", digest := ← opt j "digest",
           state, code := ← opt j "code" }

def entryOf (j : Journal) (requestId : String) : Read Entry :=
  match j.entries.find? (·.record.requestId == requestId) with
  | some e => .ok e
  | none => .error s!"no request {requestId}"

def number (m : Memory) (j : Json) : Read Json := do
  let ks ← match j.getObjVal? "records" with
    | .error _ => pure (ledger (m.journal (← str j "env")))
    | .ok rs => (← rs.getArr?).toList.mapM fun r =>
        return ({ alta := ← (← r.getObjVal? "alta").getBool?, number := ← str r "number", series := ← opt r "series" } : Series.Kept)
  match Series.number ks (← str j "usual") (← opt j "series") (← opt j "number") with
  | .ok (n, s) => return .mkObj [("says", "ok"), ("number", n), ("series", s)]
  | .error .number => return .mkObj [("says", "number")]
  | .error .numberUsed => return .mkObj [("says", "number_used")]
  | .error .notNext => return .mkObj [("says", "not_next")]
  | .error .ambiguous => return .mkObj [("says", "ambiguous_series")]

def chainRecord (j : Json) : Read Chain.Rec := do
  let link : Option Chain.Named ← match j.getObjVal? "link" with
    | .error _ | .ok .null => pure none
    | .ok l => some <$> (return { issuer := ← str l "issuer", number := ← str l "number", date := ← str l "date",
                                  digest := ← str l "digest" })
  return { issuer := ← str j "issuer", number := ← str j "number", date := ← str j "date", kind := ← kind j,
           time := ← str j "time", link, digest := ← str j "digest", rest := "" }

def step (m : Memory) (j : Json) : Read (Memory × Json) := do
  let ok (m : Memory) : Read (Memory × Json) := return (m, .mkObj [("says", "ok")])
  match ← str j "do" with
  | "reset" => ok {}
  | "seal" => sealRecord m j
  | "turn" => choose m j
  | "answered" => do
      let env ← str j "env"
      let recs ← list j "records" fun n => n.getNat?
      let a ← answer j
      ok (m.put env (apply (m.journal env) (conclude (m.journal env) recs a)))
  | "look" => do
      let env ← str j "env"
      let e ← entryOf (m.journal env) (← str j "requestId")
      let months ← list j "months" fun month => do (← month.getArr?).toList.mapM found
      match look e months true with
      | some r => return (m.put env (apply (m.journal env) (.looked r)), .mkObj [("says", "known")])
      | none => return (m, .mkObj [("says", "unclear")])
  | "person" => do
      let env ← str j "env"
      let e ← entryOf (m.journal env) (← str j "requestId")
      if e.status != .needsReview then return (m, .mkObj [("says", "not_in_review")])
      let status := if ← bool j "held" then Status.accepted else .rejected
      ok (m.put env (apply (m.journal env) (.stated { seq := e.record.seq, status, code := e.code })))
  | "leave" => do
      let year ← int j "year"
      if gone m.real year then return (m, .mkObj [("says", "left")])
      if m.real.entries.isEmpty then return (m, .mkObj [("says", "nothing_to_leave")])
      ok { m with real := apply m.real (.leaving year) }
  | "blockers" => do
      let version ← str j "version"
      return (m, .mkObj [("says", toJson (blockers m.test m.live m.kept (← opt j "declared") version))])
  | "forget" => do ok { m with kept := forget m.kept (← opt j "declared") (← str j "version") }
  | "keep" => do
      -- Files that another version left there.
      let kept ← match ← opt (α := String) j "keptVersion" with
        | none => pure none
        | some v => pure (some (v, ← str j "keptDigest"))
      ok { m with live := ← opt j "live", kept }
  | "yes" => do
      let (version, declared) := (← str j "version", ← opt (α := String) j "declared")
      match (blockers m.test m.live m.kept declared version).filter (· != "go-live"), declared with
      | [], some digest =>
          ok { m with live := some version, kept := some (version, digest), real := apply m.real (.resumed (← int j "year")) }
      | _, _ => return (m, .mkObj [("says", "not_ready")])
  | "number" => return (m, ← number m j)
  | "state" => return (m, .mkObj [("test", shown m.test), ("production", shown m.real), ("live", ofOpt m.live),
      ("kept", match m.kept with | none => .null | some (v, d) => toJson [v, d])])
  | "chain" => return (m, .mkObj [("problems", toJson (Chain.problems H (← list j "records" chainRecord)))])
  | "text" => do
      let r ← chainRecord j
      return (m, .mkObj [("text", Chain.text r), ("digest", H (Chain.text r))])
  | other => .error s!"do {other}"

end Oracle

partial def serve (input output : IO.FS.Stream) (m : Oracle.Memory) : IO Unit := do
  let request ← input.getLine
  if request.isEmpty then return
  let (m, out) := match Json.parse request >>= Oracle.step m with
    | .ok r => r
    | .error e => (m, .mkObj [("error", e)])
  output.putStrLn out.compress
  output.flush
  serve input output m

def main : IO Unit := do serve (← IO.getStdin) (← IO.getStdout) {}
