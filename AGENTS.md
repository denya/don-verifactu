# For agents

**Somebody gave you this repository and asked you to install it and connect it?** Do the steps below, in order. You need not read the source. Answer in the person's language.

The program issues Spanish invoices and records them in VERI\*FACTU with the taxpayer's own certificate. It runs on the computer where you run commands. If that is not the person's own computer (a cloud task, a code sandbox), read [docs/cloud.md](docs/cloud.md) first: there it is for test invoices only.

## 1. Install

`verifactu info`: any JSON answer, `not_set_up` included, means it is installed. Otherwise, from a clone of this repository:

- macOS, Linux: `sh scripts/install.sh`. Windows: `powershell -ExecutionPolicy Bypass -File scripts\install.ps1`. Both take the released build, check its checksum and print its path.
- Releases cover macOS and Linux on arm64 and x86_64, and Windows on x86_64. On another machine the scripts say so. Then build it: `cargo install --locked --path agent` (Rust 1.89 or later and a C compiler, on Windows the MSVC build tools). If Rust is missing, say what you would install and ask first.

If the folder is not on `PATH` (`~/.local/bin` or `~/.cargo/bin`), use the full path.

## 2. Connect yourself

**Say this to the person first, and go on only after their yes:** through MCP you will be able to list and read all their invoices, the real ones too, with customers' names, tax ids and amounts, and what you read goes to your provider.

`verifactu connect <client>` changes nothing: it shows the file and the entry. Show them to the person, then repeat with `--write`. The file is kept as a backup, and `--remove --write` undoes it. If another `verifactu` entry is already there, the command refuses: replace it (`--replace --write`) only if the person says so; `--remove --write` then brings theirs back.

| You are | `<client>` | Then |
|---|---|---|
| Claude Code | `claude-code` | a new session |
| Claude Desktop | `claude-desktop` | the person quits and reopens the app |
| Codex (CLI or IDE) | `codex` | a new session |
| ChatGPT desktop app | `chatgpt` | the person quits and reopens it; the file is shared with Codex |

Another MCP client: command = the full path of `verifactu`, arguments `["mcp"]`. If your sandbox refuses the write, give the person the command to run.

## 3. A first test invoice, without a certificate

Do not wait for the new session: the commands work now. Follow [skills/verifactu/SKILL.md](skills/verifactu/SKILL.md); its hard rules hold through MCP too. Ask who issues (tax id, name as the AEAT has it, postal address), and whether they keep their VAT books through the SII or are taxed by the Basque Country, Navarre, the Canary Islands, Ceuta or Melilla: the program is not for them. Then run `setup`, make a test invoice and give the person the path of its PDF. One installation serves one taxpayer, so never set it up with made-up data. To look without anybody's data: `sh scripts/try.sh`, which keeps everything in `target/trial`.

## 4. Lead the person to real invoices

One step at a time. `verifactu doctor` (MCP: `doctor`) says what is missing and who acts.

| Step | Command, MCP tool | What the person does |
|---|---|---|
| Certificate | `cert`, `choose_certificate` | picks the `.p12` / `.pfx` and types its password in the program's own windows ([how to get the file](docs/certificate.md)) |
| Declaración responsable | `declare`, `declare` | reads all of it, then signs in the program's window |
| Real service | `go-live --accept`, `go_live` | hears the commitment, then confirms in the program's window; before that the program sends a made-up invoice to the AEAT's test service by itself |

Never ask for the password or open the certificate file. Never say yes for the person.

**To update:** get the latest version of this repository, run the install script again, then `go-live --accept` (`go_live` with `accept`). Say in one sentence that a window will open: they confirm once, and the real service stays open.

# To change the program

**What it is, and no more:** it issues invoices, walks their series, records and sends them, and the same request always gives the same invoice. It is not accounting software and does not manage anybody's files: no exports for an accountant, no list of customers, no recurring invoices, no tracking of payments. All that belongs in the assistant, in a skill or in the program that calls this one.

Before every push: `scripts/check.sh`, the same file that the CI runs. If the change touches numbering, the journal, the queue, sending, leaving or `formal/`: `scripts/check.sh model`, which also compares the program with the Lean model. On a machine that is in use, put `CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1` before it. If you rename or move a function or a test, its row in `formal/TRACEABILITY.md` moves with it, in the same commit. Kani, Windows and Intel macOS are left to the CI; it does not run the tests on arm64 macOS, so run them on such a Mac if the change depends on the system.

The CI runs on pushes to `main` and `feat/**` and on pull requests. A branch with another name needs a pull request (a draft will do) or `gh workflow run ci --ref <branch>`. Merge a `feat/` branch into `main` only when the run of its last commit is green. On a branch, a new push cancels the run of the one before; on `main` every run goes to its end, because the README's badge shows a cancelled run as «failing». If `main` is red, repair it before anything else: visitors see it. A macOS job that ends after 15 minutes with the annotation «The job was not acquired by Runner» never ran: GitHub had no machine. If it is the only one that did not pass and its commit is still the last of the branch, run `gh run rerun <run> --failed` once, by hand; if that finds no machine either, say so and wait. Read the log of any other failure before you rerun anything.

To release: put the new version in `Cargo.toml`, `agent/Cargo.toml` (`verifactu-core`), `Cargo.lock` and `agent/src/tests/declare.rs`, and push the tag `v<version>`. The workflow `release` builds the programs and leaves them in a draft. Then, on the author's Mac, `scripts/notarize.sh v<version>` signs the macOS ones, has Apple notarize them and publishes the release. Set its notes with `gh release edit`.

The README exists in four languages: `README.md` (English, the one GitHub shows), `README.es.md`, `README.ca.md` and `README.ru.md`, with the same sections, links and pictures. Change one, change all four in the same commit; write each from the meaning, not word by word. The download buttons lead to `releases/latest/download/<file>`, so a release needs no change there as long as its files keep their names. The headers `assets/hero-*.png` come from `assets/render.py`.

Tests need `xmllint`, `openssl` and `pdftotext`, `pdftoppm`, `pdfimages`, `pdffonts` (poppler). `core` holds the rules and does no I/O. JSON contract 1 and the binary's name are used by other programs. The repository is public: no real tax id, name, certificate or secret, in any commit (the one exception, `DEMO-0001` in `assets/showcase`, is the author's own choice). Never test against the AEAT with a real certificate or the user's own `home`: set `VERIFACTU_HOME`.
