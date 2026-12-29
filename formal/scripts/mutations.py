#!/usr/bin/env python3
"""Breaks the program on purpose, one change at a time, and says whether the comparison with the model notices.

    python3 formal/scripts/mutations.py [name ...]

It works on a copy of the sources in a new folder and leaves it there. Build the model first (formal/scripts/diff-test.sh).
Each change takes up to a minute, so this is not part of the CI.
"""
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
SEND, JOURNAL, ANSWER = "agent/src/send.rs", "agent/src/journal.rs", "agent/src/answer.rs"
SEAL, CONFIG, LEAVE, SERIES = "agent/src/seal.rs", "agent/src/config.rs", "agent/src/leave.rs", "agent/src/series.rs"

# Name, what it breaks, file, text, replacement.
MUTATIONS = [
    ("reverse", "the newest record goes first", SEND, "queue.into_iter().skip(skip)", "queue.into_iter().rev().skip(skip)"),
    ("stated", "a person's word counts as an accepted test", CONFIG, "&& !e.stated &&", "&&"),
    ("dup", "«duplicate» counts as accepted", ANSWER, "Some(DUPLICATE | ALREADY_CANCELLED)) => Status::NeedsReview",
     "Some(DUPLICATE | ALREADY_CANCELLED)) => Status::Accepted"),
    ("zero_wait", "the pause of the AEAT is ignored", JOURNAL, "self.wait_seconds = wait_seconds;", "self.wait_seconds = wait_seconds.min(0);"),
    ("xml", "sending loses the sealed bytes", JOURNAL, "entry.prior = entry.status;", "entry.prior = entry.status; entry.record.xml.clear();"),
    ("split", "a message is divided by three", JOURNAL, "self.last_message.len().div_ceil(2)", "self.last_message.len().div_ceil(3)"),
    ("link", "the link to the record before is not checked", SEAL, "previous.is_some() && link != previous", "previous.is_some() && link.is_none()"),
    ("trim", "the hashed text keeps the blanks of the number", "core/src/chain.rs", "self.number.trim(),\n            self.date.trim(),\n            self.kind", "self.number,\n            self.date.trim(),\n            self.kind"),
    ("acceptlost", "a message without an answer counts as accepted", JOURNAL, "entry.status = Status::Unknown;", "entry.status = Status::Accepted;"),
    ("line_op", "an answer about another operation counts", ANSWER,
     '&& child(**l, "Operacion").and_then(|o| text(o, "TipoOperacion")) == Some(operation)', "&& !operation.is_empty()"),
    ("line_ref", "an answer with another reference counts", ANSWER, "is_none_or(|r| r == reference)", "is_none_or(|r| !r.is_empty() && !reference.is_empty())"),
    ("contradiction", "of two answers that differ the first one counts", ANSWER, "if matched.any(|other|", "if false && matched.any(|other|"),
    ("prior", "a refusal hides that an earlier message may have arrived", ANSWER, "if entry.prior == Status::Unknown", "if entry.prior == Status::Accepted"),
    ("lookup", "any digest that the AEAT holds counts as ours", ANSWER, "let ours = hash == Some(entry.record.hash.as_str());", "let ours = hash.is_some();"),
    ("late", "a message sent again does not say that it is late", SEND, "e.status == Status::Unknown || now", "now"),
    ("aside", "three records in a row are set aside, not two", SEND, "const MAX_SET_ASIDE: usize = 2;", "const MAX_SET_ASIDE: usize = 3;"),
    ("review", "an invoice is corrected before its last record is settled", SEAL, "Status::Queued | Status::Unknown | Status::NeedsReview", "Status::Queued | Status::Unknown"),
    ("cancelled", "a cancelled invoice gets another record", SEAL, "Some(_) if self.cancelled =>", "Some(_) if self.cancelled && !self.cancelled =>"),
    ("repeat", "a request with other data gets the old record", SEAL, "if e.record.request_sha256 == digest =>", "if !digest.is_empty() =>"),
    ("clock", "a clock ten minutes behind is let through", SEAL, "if lag > 60 {", "if lag > 600 {"),
    ("digest", "the yes outlives the declaration that it was given to", CONFIG, "&& declared == Some(k.declaration.as_str()))", "&& declared.is_some() && !k.declaration.is_empty())"),
    ("version", "a test of another version opens the real service", CONFIG, "&& e.record.xml.contains(&version))", "&& !version.is_empty())"),
    ("year", "nothing is recorded in the last year itself", LEAVE, "**year < this && n.carried", "**year <= this && n.carried"),
    ("unsent", "a notice that never left closes the real service", LEAVE, "|(year, n)| **year < this && n.carried", "|(year, _)| **year < this"),
    ("restart", "a new yes forgets the notice of this year", JOURNAL, "self.notices.retain(|year, _| *year >= now);", "self.notices.retain(|year, _| *year > now);"),
    ("next", "a number skips one", SERIES, "char::from_digit(n.saturating_add(1), 10)", "char::from_digit(n.saturating_add(2), 10)"),
    ("follow", "a number by hand need not follow", SERIES, "old.is_none() && value(asked) != value(&next)", "old.is_none() && value(asked) < value(&next)"),
    ("guess", "a series goes on by itself after an old invoice that begins like it", SERIES, "if let Some(old) = unsettled(journal, &series) {", "if let Some(old) = unsettled(journal, &series).filter(|old| old.is_empty()) {"),
    ("alone", "after such an invoice a number is taken without its series", SERIES, "old.filter(|_| !stated)", "old.filter(|old| !stated && old.is_empty())"),
    ("back", "after such an invoice a number may go back", SERIES, "old.is_some() && value(asked) <= value(last)", "old.is_some() && value(asked) < value(last) && series.is_empty()"),
    ("settled", "a later invoice of the series does not settle it", SERIES, "Some(own) if own == series => open = None,", "Some(own) if own == series && own.is_empty() => open = None,"),
]


def main() -> int:
    wanted = sys.argv[1:]
    unknown = set(wanted) - {m[0] for m in MUTATIONS}
    if unknown:
        sys.exit(f"no such change: {sorted(unknown)}")
    copy = pathlib.Path(tempfile.mkdtemp(prefix="verifactu-mutations-"))
    for name in ["agent", "core", "contracts", "declarations", "assets", "Cargo.toml", "Cargo.lock"]:
        source = ROOT / name
        if source.is_dir():
            # New times: with the old ones cargo may take what an earlier run left in the target folder for up to date.
            shutil.copytree(source, copy / name, copy_function=shutil.copy)
        elif source.exists():
            shutil.copy(source, copy / name)
    for extra in ROOT.glob(".cargo"):
        shutil.copytree(extra, copy / extra.name)
    target = os.environ.get("MUTATIONS_TARGET", str(copy / "target"))
    oracle = str(ROOT / "formal/.lake/build/bin/verifactu-oracle")
    env = {**os.environ, "CARGO_TARGET_DIR": target, "VERIFACTU_ORACLE": oracle}
    command = ["cargo", "test", "--locked", "-p", "verifactu", "tests::model", "--", "--ignored"]
    before = subprocess.run(command, cwd=copy, env=env, capture_output=True, text=True, timeout=600)
    if before.returncode != 0 or "8 passed" not in before.stdout:
        sys.exit(f"the comparison fails before any change:\n{before.stdout[-2000:]}{before.stderr[-2000:]}")
    survived = 0
    print("| Change | What it breaks | Noticed by |\n|---|---|---|", flush=True)
    for name, what, file, text, other in MUTATIONS:
        if wanted and name not in wanted:
            continue
        path = copy / file
        whole = path.read_text()
        if whole.count(text) != 1:
            print(f"| `{name}` | {what} | ERROR: the text is there {whole.count(text)} times |", flush=True)
            survived += 1
            continue
        path.write_text(whole.replace(text, other))
        done = subprocess.run(command, cwd=copy, env=env, capture_output=True, text=True, timeout=400)
        path.write_text(whole)
        failed = sorted(set(re.findall(r"^test tests::model::(\S+) \.\.\. FAILED", done.stdout, re.M)))
        if "could not compile" in done.stderr:
            verdict = "ERROR: it does not compile"
        else:
            verdict = ", ".join(f"`{f}`" for f in failed) if failed else "**nobody**"
        survived += not failed
        print(f"| `{name}` | {what} | {verdict} |", flush=True)
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
