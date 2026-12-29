import Verifactu.Chain
import Verifactu.Series

/-!
# The journal and what the program decides from it

A model of `agent/src/{journal,seal,send,answer,leave}.rs`, as functions that also run in the oracle (`Oracle/Main.lean`), where
the tests compare them with the program step by step.

Sources: Orden HAC/1177/2024, art. 4.d (answers of the AEAT), 7 (chain), 10 and 11 (records), 16.1 and 16.2 (order, at most
1000 records in a message, the pause that the AEAT asks for), 16.4 (incidents), 17 (leaving);
`contracts/aeat/RespuestaSuministro.xsd` (what an answer says of each record).

Rules of this program, not of the law: the 60 and 180 seconds, how a message that cannot be read is divided, and when a
record is set aside.
-/

namespace Verifactu.Journal

open Verifactu.Chain

inductive Status where
  | queued | unknown | accepted | acceptedWithErrors | rejected | needsReview
deriving DecidableEq, Repr

/-- It is still to be sent, or to be sent again. -/
def Status.pending (s : Status) : Bool := s == .queued || s == .unknown

/-- The AEAT holds it. -/
def Status.held (s : Status) : Bool := s == .accepted || s == .acceptedWithErrors

/-- Nothing more will be done about it. -/
def Status.settled (s : Status) : Bool := s.held || s == .rejected

inductive Op where
  | alta | cancel
deriving DecidableEq, Repr

/-- What a record says of the earlier ones of its invoice (`Subsanacion`, `RechazoPrevio`, `SinRegistroPrevio`). -/
inductive Mark where
  | first
  | correctsHeld
  | correctsNotHeld
  | correctsAgain
  | cancels (held again : Bool)
deriving DecidableEq, Repr

/-- A sealed record: its XML (`body`) and what the journal keeps beside it. -/
structure Record where
  seq       : Nat
  requestId : String
  /-- Digest of the request that made it. -/
  request   : String
  op        : Op
  mark      : Mark
  sealedAt  : Int
  /-- Version of the program that made it: the XML says it. -/
  version   : String
  /-- The series that the invoice was issued in. -/
  series    : Option String
  body      : Rec
deriving DecidableEq, Repr

structure Result where
  seq    : Nat
  status : Status
  code   : Option String
deriving DecidableEq, Repr

structure Entry where
  record : Record
  status : Status
  /-- The status before the last message. -/
  prior  : Status
  csv    : Option String
  code   : Option String
  /-- The status is the word of a person. -/
  stated : Bool
deriving DecidableEq, Repr

/-- Why a message has no answer record by record. -/
inductive Fault where
  /-- The AEAT cannot read some record. -/
  | unreadable (code : String)
  | refusedMessage
  | refusedCertificate
  /-- No answer, or one that is not of the service: the message may have arrived. -/
  | noAnswer
deriving DecidableEq, Repr

/-- With this fault the AEAT took nothing of the message. -/
def Fault.tookNothing (f : Fault) : Bool :=
  match f with
  | .noAnswer => false
  | _ => true

/-- A line of the journal. -/
inductive Event where
  | sealed (r : Record)
  /-- `leaving`: the year whose end the message gives as the last day as VERI*FACTU. -/
  | sending (now : Int) (recs : List Nat) (incident : Bool) (leaving : Option Int)
  /-- The person's notice that the end of a year is the last day (art. 17.3). -/
  | leaving (year : Int)
  /-- The person has opened the real service again, in this year. -/
  | resumed (year : Int)
  | failed (f : Fault)
  | setAside (r : Result)
  | stated (r : Result)
  | looked (r : Result)
  | answered (wait : Int) (csv : Option String) (results : List Result)
deriving DecidableEq, Repr

/-- A notice to leave, by the year that it ends with. -/
structure Notice where
  year      : Int
  /-- A message with it left, or was about to. -/
  carried   : Bool
  /-- The AEAT accepted a record of such a message. -/
  confirmed : Bool
deriving DecidableEq, Repr

structure Journal where
  entries     : List Entry
  lastSent    : Option Int
  wait        : Int
  batch       : Nat
  lastMessage : List Nat
  asideCount  : Nat
  refused     : Option Nat
  notices     : List Notice
  /-- The year that the last message gave. -/
  carrying    : Option Int
deriving DecidableEq, Repr

/-- Art. 16.2: at most 1000 records in a message. -/
def maxRecords : Nat := 1000
def maxAside : Nat := 2

def Journal.empty : Journal :=
  { entries := [], lastSent := none, wait := 60, batch := maxRecords, lastMessage := [], asideCount := 0, refused := none,
    notices := [], carrying := none }

def take (r : Result) (e : Entry) : Entry := { e with status := r.status, code := r.code, stated := false }

/-- What an event does to the entry at a place. It never touches the record. -/
def touch (j : Journal) (ev : Event) (i : Nat) (e : Entry) : Entry :=
  match ev with
  | .sealed _ => e
  | .leaving _ | .resumed _ => e
  | .sending _ recs _ _ => if i ∈ recs then { e with prior := e.status, status := .unknown } else e
  | .failed f => if f.tookNothing ∧ i ∈ j.lastMessage then { e with status := e.prior } else e
  | .setAside r | .looked r => if i = r.seq then take r e else e
  | .stated r => if i = r.seq then { take r e with stated := true } else e
  | .answered _ csv results =>
      match results.find? (·.seq == i) with
      | none => e
      | some r => { take r e with csv := if r.status.held then csv else e.csv }

def fresh (r : Record) : Entry :=
  { record := r, status := .queued, prior := .queued, csv := none, code := none, stated := false }

/-- Changes the notice of a year, which is there from now on. -/
def note (year : Int) (f : Notice → Notice) (ns : List Notice) : List Notice :=
  if ns.any (·.year == year) then ns.map fun n => if n.year = year then f n else n
  else ns ++ [f { year, carried := false, confirmed := false }]

/-- The AEAT accepted a record of a message that gave this year. A notice that a new go-live has done with stays done with,
    however late the answer is taken in. -/
def confirm (year : Int) (ns : List Notice) : List Notice :=
  ns.map fun n => if n.year = year then { n with confirmed := true } else n

/-- `Journal::apply`: the state is what the lines add up to. -/
def apply (j : Journal) (ev : Event) : Journal :=
  let entries := j.entries.mapIdx (touch j ev) ++ (match ev with | .sealed r => [fresh r] | _ => [])
  match ev with
  | .sealed _ | .stated _ | .looked _ => { j with entries }
  | .leaving year => { j with entries, notices := note year id j.notices }
  | .resumed year => { j with entries, notices := j.notices.filter (year ≤ ·.year) }
  | .sending now recs _ leaving =>
      { j with entries, lastSent := some now, lastMessage := recs, carrying := leaving,
               notices := match leaving with
                 | none => j.notices
                 | some year => note year (fun n => { n with carried := true }) j.notices }
  | .failed (.unreadable _) => { j with entries, batch := (j.lastMessage.length + 1) / 2 }
  | .failed .refusedMessage =>
      { j with entries, refused := match j.lastMessage with | [seq] => some seq | _ => j.refused }
  | .failed _ => { j with entries }
  | .setAside _ => { j with entries, batch := maxRecords, asideCount := j.asideCount + 1 }
  | .answered wait _ results =>
      { j with entries, wait, batch := maxRecords, asideCount := 0, refused := none,
               notices := match j.carrying with
                 | none => j.notices
                 | some year =>
                     if results.any (·.status.held) then confirm year j.notices
                     else j.notices }

/-! ### Sending -/

def pendingAt (j : Journal) (i : Nat) : Bool := j.entries[i]?.any (·.status.pending)

/-- The places of the records to send, the oldest first. -/
def queue (j : Journal) : List Nat := (List.range j.entries.length).filter (pendingAt j)

/-- After two set aside in a row, each message starts after the last one refused: see `choice`. -/
def rotated (j : Journal) : Bool := decide (maxAside ≤ j.asideCount) && j.refused.isSome

/-- The records of the next message. In order, except that while lone records are refused one after another each turn tries
    the next one. -/
def choice (j : Journal) : List Nat :=
  let q := queue j
  let rest :=
    match j.refused with
    | some r => if maxAside ≤ j.asideCount then q.dropWhile (· ≤ r) else q
    | none => q
  (if rest.isEmpty then q else rest).take j.batch

inductive Next where
  | idle
  | wait (seconds : Int)
  | send (recs : List Nat) (incident : Bool)
deriving DecidableEq, Repr

/-- Seconds still to wait (art. 16.2). A last message more than a minute in the future means that the clock was set back. -/
def left (j : Journal) (now : Int) : Int :=
  match j.lastSent with
  | none => 0
  | some t => if t - now ≤ 60 then max 0 (t + j.wait - now) else 0

/-- Whether a record leaves late or for the second time (art. 16.4). -/
def late (j : Journal) (now : Int) (i : Nat) : Bool :=
  j.entries[i]?.any fun e => e.status == .unknown || decide (now - e.record.sealedAt > 180)

/-- The first half of `send::turn`. -/
def next (j : Journal) (now : Int) : Next :=
  let recs := choice j
  if recs = [] then .idle
  else if left j now > 0 then .wait (left j now)
  else .send recs (recs.any (late j now))

/-! ### Leaving (art. 17 of the Order) -/

/-- `leave::carried`: the notice of a year goes with every message of that year. -/
def carried (j : Journal) (year : Int) : Option Int := if j.notices.any (·.year == year) then some year else none

/-- `leave::admits`, the other way round: a notice of a past year left with a message. -/
def gone (j : Journal) (year : Int) : Bool := j.notices.any fun n => decide (n.year < year) && n.carried

/-! ### Answers -/

inductive Verdict where
  | correct | correctWithErrors | incorrect | other
deriving DecidableEq, Repr

/-- `RespuestaLinea`. The schema demands the invoice and the operation, not `RefExterna`. -/
structure Line where
  issuer  : String
  number  : String
  date    : String
  op      : Option Op
  ref     : Option String
  verdict : Verdict
  code    : Option String
deriving DecidableEq, Repr

/-- The line speaks of this record. -/
def Line.names (l : Line) (r : Record) : Bool :=
  l.issuer == r.body.issuer && l.number == r.body.number && l.date == r.body.date && l.op == some r.op &&
    (match l.ref with | none => true | some s => s == toString r.seq)

/-- The AEAT says that it already has the invoice (3000) or its cancellation (3001). -/
def alreadyHeld (code : Option String) : Bool := code == some "3000" || code == some "3001"

def verdict (e : Entry) (l : Line) : Result :=
  let status :=
    match l.verdict with
    | .correct => .accepted
    | .correctWithErrors => .acceptedWithErrors
    | .incorrect => if alreadyHeld l.code ∨ e.prior = .unknown then .needsReview else .rejected
    | .other => .needsReview
  { seq := e.record.seq, status, code := l.code }

/-- What the lines say of one record: nothing, one thing, or a contradiction, which goes to a person. -/
def resultOf (lines : List Line) (e : Entry) : Option Result :=
  match (lines.filter (·.names e.record)).map (verdict e) with
  | [] => none
  | r :: others =>
      if others.any fun o => o.status != r.status || o.code != r.code then
        some { seq := e.record.seq, status := .needsReview, code := none }
      else some r

inductive Answer where
  | fault (f : Fault)
  | lines (wait : Option Int) (csv : Option String) (ls : List Line)
deriving DecidableEq, Repr

/-- The second half of `send::turn`: the line that the answer to the message with `recs` leaves in the journal. -/
def conclude (j : Journal) (recs : List Nat) (a : Answer) : Event :=
  match a with
  | .lines wait csv ls =>
      let results := recs.filterMap fun i => (j.entries[i]?).bind (resultOf ls)
      let wait := min 86400 (max 0 (wait.getD 60))
      .answered (if results.length < recs.length then max wait 60 else wait) csv results
  | .fault (.unreadable code) =>
      match recs with
      | [seq] =>
          if j.asideCount < maxAside then
            let arrived := j.entries[seq]?.any (·.prior == .unknown)
            .setAside { seq, status := if arrived then .needsReview else .rejected, code := some code }
          else .failed .refusedMessage
      | _ => .failed (.unreadable code)
  | .fault f => .failed f

/-! ### Asking what the AEAT holds -/

inductive Held where
  | correct | withErrors | cancelled | other
deriving DecidableEq, Repr

/-- `RegistroRespuestaConsultaFactuSistemaFacturacion`: the digest is optional. -/
structure Found where
  issuer : String
  number : String
  date   : String
  digest : Option String
  state  : Held
  code   : Option String
deriving DecidableEq, Repr

inductive Said where
  | nothing | unclear | known (r : Result)
deriving DecidableEq, Repr

/-- `answer::held`: what the answer of one month says of a record. -/
def heldBy (e : Entry) (found : List Found) : Said :=
  let r := e.record
  match found.find? fun f => f.issuer == r.body.issuer && f.number == r.body.number && f.date == r.body.date with
  | none => .nothing
  | some f =>
      let ours : Bool := f.digest == some r.body.digest
      let known status code := Said.known { seq := r.seq, status, code }
      match r.op, f.state with
      | .cancel, .cancelled => known .accepted none
      | .cancel, .correct | .cancel, .withErrors =>
          if alreadyHeld e.code then .unclear else known .rejected e.code
      | .alta, .other | .cancel, .other => .unclear
      | .alta, state =>
          if ours then
            match state with
            | .correct => known .accepted none
            | .withErrors => known .acceptedWithErrors f.code
            | _ => .unclear
          else if f.digest.isSome then known .rejected (some "3000") else .unclear

/-- `send::look`: one answer for each month that is asked about. -/
def look (e : Entry) : List (List Found) → Bool → Option Result
  | [], nothing =>
      if nothing && !alreadyHeld e.code then some { seq := e.record.seq, status := .rejected, code := e.code } else none
  | m :: ms, nothing =>
      match heldBy e m with
      | .known r => some r
      | .unclear => look e ms false
      | .nothing => look e ms nothing

/-! ### Sealing -/

structure History where
  held      : Bool
  cancelled : Bool
  last      : Option (Op × Status)
deriving DecidableEq, Repr

def History.add (h : History) (e : Entry) : History :=
  let h := if e.status.held then { h with held := e.record.op == .alta, cancelled := e.record.op == .cancel } else h
  { h with held := h.held || e.code == some "3000", last := some (e.record.op, e.status) }

def ofNumber (j : Journal) (number : String) : List Entry := j.entries.filter (·.record.body.number == number)

def history (j : Journal) (number : String) : History :=
  (ofNumber j number).foldl History.add { held := false, cancelled := false, last := none }

inductive Refusal where
  | requestChanged | numberUsed | unknownInvoice | notSettled | cancelled | clock | series
deriving DecidableEq, Repr

/-- `History::settled`: what came of the last record of the invoice. -/
def settled (h : History) : Except Refusal (Op × Status) :=
  match h.last with
  | none => .error .unknownInvoice
  | some (op, s) =>
      if !s.settled then .error .notSettled else if h.cancelled then .error .cancelled else .ok (op, s)

structure Request where
  requestId : String
  request   : String
  op        : Op
  corrects  : Bool
  version   : String
  /-- The series that the person states. -/
  series    : Option String
  content   : Content

def markOf (h : History) (q : Request) : Except Refusal Mark :=
  match q.op, q.corrects with
  | .cancel, _ => (settled h).map fun last => .cancels h.held (last == (.cancel, .rejected))
  | .alta, false => if h.last.isNone then .ok .first else .error .numberUsed
  | .alta, true =>
      (settled h).map fun last =>
        if last == (.alta, .rejected) && h.held then .correctsAgain
        else if h.held then .correctsHeld else .correctsNotHeld

/-- The time of a new record, or a refusal while the clock lags more than a minute behind the last one. -/
def stamp (j : Journal) (now : Int) : Option Int :=
  match j.entries.getLast? with
  | none => some now
  | some e => if e.record.sealedAt - now > 60 then none else some (max now e.record.sealedAt)

def Record.kept (r : Record) : Series.Kept := { alta := r.op == .alta, number := r.body.number, series := r.series }

def ledger (j : Journal) : List Series.Kept := j.entries.map (·.record.kept)

/-- The series of a new record: decided with the first one of the invoice, and carried by the later ones. -/
def seriesFor (j : Journal) (h : History) (q : Request) : Except Refusal (Option String) :=
  let number := q.content.number
  let own := Series.ofInvoice (ledger j) number
  match q.op with
  | .cancel => .ok own
  | .alta =>
      if h.last.isNone then
        match Series.ofNumber (ledger j) q.series number with
        | none => .error .series
        | some s => .ok (if s = number then none else some s)
      else if q.series.isSome && own != q.series then .error .series else .ok own

inductive Decision where
  | done (r : Record)
  | refuse (why : Refusal)
  | new (r : Record)

/-- `seal::alta` and `seal::cancel`, once the environment is open (`Installation.lean`) and the invoice itself is right. -/
def judge (H : String → String) (j : Journal) (q : Request) (now : Int) : Decision :=
  match j.entries.find? (·.record.requestId == q.requestId) with
  | some e => if e.record.request == q.request then .done e.record else .refuse .requestChanged
  | none =>
      -- An invoice with a wrong clock is refused before its number is looked at; a cancellation, after.
      if q.op = .alta ∧ stamp j now = none then .refuse .clock
      else if (ofNumber j q.content.number).any (·.record.body.date != q.content.date) then .refuse .numberUsed
      else
        let h := history j q.content.number
        match seriesFor j h q, markOf h q, stamp j now with
        | .error why, _, _ | .ok _, .error why, _ => .refuse why
        | .ok _, .ok _, none => .refuse .clock
        | .ok series, .ok mark, some time =>
            .new { seq := j.entries.length, requestId := q.requestId, request := q.request, op := q.op, mark,
                   sealedAt := time, version := q.version, series, body := sealed H (j.entries.map (·.record.body)) q.content }

end Verifactu.Journal
