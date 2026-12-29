import Lean.Data.Json
import Verifactu
import Oracle.Sha256

/-!
# Executable Lean 4 Oracle for VERI*FACTU Differential Testing

Reads one JSON request per line on stdin and writes one JSON response per line on stdout.
Supported `"op"` values:
- `"alta_hash"`: computes `altaCanonical` and its uppercase SHA-256 digest.
- `"cancel_hash"`: computes `cancelCanonical` and its uppercase SHA-256 digest.
- `"verify_chain"`: runs `Verifactu.Chain.verifyChain Oracle.Sha256.sha256HexUpper` on a list of records.
- `"queue_replay"`: replays a list of `Verifactu.Queue.Event`s from `Journal.empty`, returning final
  entry statuses, `stated` flags, `batch`, `setAside`, `refused`, and `selectedBatch` seqs.
- `"go_live"`: evaluates `admits` (test & production) and `attemptGoLive`.
-/

open Lean
open Verifactu.Hash
open Verifactu.Chain
open Verifactu.Queue
open Verifactu.Store
open Verifactu.GoLive
open Oracle.Sha256

private def getStr (j : Json) (k : String) : Except String String :=
  j.getObjValAs? String k

private def getOptStr (j : Json) (k : String) : Except String (Option String) :=
  match j.getObjVal? k with
  | .error _ => .ok none
  | .ok Json.null => .ok none
  | .ok v => v.getStr?.map some

private def getInt (j : Json) (k : String) : Except String Int :=
  j.getObjValAs? Int k

private def getNat (j : Json) (k : String) : Except String Nat :=
  j.getObjValAs? Nat k

private def getBool (j : Json) (k : String) : Except String Bool :=
  j.getObjValAs? Bool k

private def parseAltaFields (j : Json) : Except String AltaFields := do
  return {
    issuer      := ← getStr j "issuer"
    number      := ← getStr j "number"
    date        := ← getStr j "date"
    kind        := ← getStr j "kind"
    tax         := ← getStr j "tax"
    total       := ← getStr j "total"
    previous    := ← getStr j "previous"
    generatedAt := ← getStr j "at"
  }

private def parseCancelFields (j : Json) : Except String CancelFields := do
  return {
    issuer      := ← getStr j "issuer"
    number      := ← getStr j "number"
    date        := ← getStr j "date"
    previous    := ← getStr j "previous"
    generatedAt := ← getStr j "at"
  }

private def parseChainRecord (j : Json) : Except String ChainRecord := do
  let op ← getStr j "recordKind"
  let body ← match op with
    | "alta" => RecordBody.alta <$> parseAltaFields j
    | "cancel" => RecordBody.cancel <$> parseCancelFields j
    | other => .error s!"unknown recordKind: {other}"
  let storedHash ← getStr j "storedHash"
  return { body, storedHash }

private def parseOperation (s : String) : Except String Operation :=
  match s with
  | "alta" => .ok .alta
  | "cancel" => .ok .cancel
  | other => .error s!"unknown operation: {other}"

private def parseStatus (s : String) : Except String Status :=
  match s with
  | "queued" => .ok .queued
  | "unknown" => .ok .unknown
  | "accepted" => .ok .accepted
  | "accepted_with_errors" => .ok .acceptedWithErrors
  | "rejected" => .ok .rejected
  | "needs_review" => .ok .needsReview
  | other => .error s!"unknown status: {other}"

private def statusToStr : Status → String
  | .queued => "queued"
  | .unknown => "unknown"
  | .accepted => "accepted"
  | .acceptedWithErrors => "accepted_with_errors"
  | .rejected => "rejected"
  | .needsReview => "needs_review"

private def parseRecordResult (j : Json) : Except String RecordResult := do
  let seq ← getNat j "seq"
  let statusStr ← getStr j "status"
  let status ← parseStatus statusStr
  let code ← getOptStr j "code"
  let message ← getOptStr j "message"
  return { seq, status, code, message }

private def parseSealedRecord (j : Json) : Except String SealedRecord := do
  let seq ← getNat j "seq"
  let requestId ← getStr j "requestId"
  let requestSha256 ← getStr j "requestSha256"
  let opStr ← getStr j "operation"
  let operation ← parseOperation opStr
  let issuer ← getStr j "issuer"
  let number ← getStr j "number"
  let issueDate ← getStr j "issueDate"
  let sealedAt ← getInt j "sealedAt"
  let hash ← getStr j "hash"
  let xml ← getStr j "xml"
  return { seq, requestId, requestSha256, operation, issuer, number, issueDate, sealedAt, hash, xml }

private def parseEvent (j : Json) : Except String Event := do
  let ty ← getStr j "type"
  match ty with
  | "sealed" =>
    let recJson ← j.getObjVal? "record"
    return .sealed (← parseSealedRecord recJson)
  | "sending" =>
    let ts ← getInt j "at"
    let recsJson ← j.getObjValAs? (Array Nat) "records"
    let incident ← getBool j "incident"
    return .sending ts recsJson.toList incident
  | "failed" =>
    let ts ← getInt j "at"
    let code ← getStr j "code"
    let detail ← getStr j "detail"
    return .failed ts code detail
  | "setAside" =>
    let ts ← getInt j "at"
    let sha ← getStr j "answerSha256"
    let resJson ← j.getObjVal? "result"
    return .setAside ts sha (← parseRecordResult resJson)
  | "stated" =>
    let ts ← getInt j "at"
    let resJson ← j.getObjVal? "result"
    return .stated ts (← parseRecordResult resJson)
  | "looked" =>
    let ts ← getInt j "at"
    let sha ← getStr j "answerSha256"
    let resJson ← j.getObjVal? "result"
    return .looked ts sha (← parseRecordResult resJson)
  | "answered" =>
    let ts ← getInt j "at"
    let waitSeconds ← getInt j "waitSeconds"
    let csv ← getOptStr j "csv"
    let sha ← getStr j "answerSha256"
    let resArr ← j.getObjValAs? (Array Json) "results"
    let results ← resArr.toList.mapM parseRecordResult
    return .answered ts waitSeconds csv sha results
  | other => .error s!"unknown event type: {other}"

private def handleRequest (j : Json) : Except String Json := do
  let op ← getStr j "op"
  match op with
  | "alta_hash" =>
    let f ← parseAltaFields j
    let canon := altaCanonical f
    let hash := sha256HexUpper canon
    return Json.mkObj [("canonical", Json.str canon), ("hash", Json.str hash)]
  | "cancel_hash" =>
    let f ← parseCancelFields j
    let canon := cancelCanonical f
    let hash := sha256HexUpper canon
    return Json.mkObj [("canonical", Json.str canon), ("hash", Json.str hash)]
  | "verify_chain" =>
    let arr ← j.getObjValAs? (Array Json) "records"
    let recs ← arr.toList.mapM parseChainRecord
    let valid := verifyChain sha256HexUpper recs
    return Json.mkObj [("valid", Json.bool valid)]
  | "queue_replay" =>
    let arr ← j.getObjValAs? (Array Json) "events"
    let evs ← arr.toList.mapM parseEvent
    let rec go (st : Journal) : List Event → Option Journal
      | [] => some st
      | e :: es =>
        match applyEvent st e with
        | none => none
        | some st' => go st' es
    match go Journal.empty evs with
    | none => return Json.mkObj [("ok", Json.bool false)]
    | some final =>
      let entriesJson := final.entries.map fun e =>
        Json.mkObj [
          ("seq", Json.num e.record.seq),
          ("status", Json.str (statusToStr e.status)),
          ("stated", Json.bool e.stated),
          ("hash", Json.str e.record.hash)
        ]
      let selected := (selectBatch final).map fun e => Json.num e.record.seq
      let refusedJson := match final.refused with
        | none => Json.null
        | some n => Json.num n
      return Json.mkObj [
        ("ok", Json.bool true),
        ("entries", Json.arr entriesJson.toArray),
        ("batch", Json.num final.batch),
        ("setAside", Json.num final.setAside),
        ("refused", refusedJson),
        ("selectedBatch", Json.arr selected.toArray)
      ]
  | "go_live" =>
    let currentVersion ← getStr j "currentVersion"
    let declJson ← j.getObjVal? "declaration"
    let decl : Declaration := {
      nif           := ← getOptStr declJson "nif"
      address       := ← getOptStr declJson "address"
      signedOn      := ← getOptStr declJson "signedOn"
      place         := ← getOptStr declJson "place"
      signedVersion := ← getOptStr declJson "signedVersion"
    }
    let testEventsArr ← j.getObjValAs? (Array Json) "testEvents"
    let testEvents ← testEventsArr.toList.mapM parseEvent
    let rec replay (st : Journal) : List Event → Option Journal
      | [] => some st
      | e :: es => (applyEvent st e).bind (replay · es)
    let testJournal ← match replay Journal.empty testEvents with
      | some tj => .ok tj
      | none => .error "invalid testEvents"
    let live ← getOptStr j "live"
    let accepted ← getBool j "accepted"
    let st : InstallState := { currentVersion, declaration := decl, testJournal, live }
    let admitsTest := admits st .test
    let admitsProd := admits st .production
    let goLiveRes := attemptGoLive st accepted
    let (goLiveOk, liveAfter) := match goLiveRes with
      | none => (false, st.live)
      | some st' => (true, st'.live)
    let liveAfterJson := match liveAfter with
      | none => Json.null
      | some v => Json.str v
    return Json.mkObj [
      ("admitsTest", Json.bool admitsTest),
      ("admitsProduction", Json.bool admitsProd),
      ("goLiveOk", Json.bool goLiveOk),
      ("liveAfter", liveAfterJson)
    ]
  | other => .error s!"unknown op: {other}"

def main : IO Unit := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  repeat do
    let line ← stdin.getLine
    if line.isEmpty then break
    let trimmed := line.trimAscii.toString
    if trimmed.isEmpty then continue
    let response : Json :=
      match Json.parse trimmed with
      | .error e => Json.mkObj [("error", Json.str s!"json parse error: {e}")]
      | .ok req =>
        match handleRequest req with
        | .error e => Json.mkObj [("error", Json.str e)]
        | .ok res => res
    stdout.putStrLn response.compress
    stdout.flush
