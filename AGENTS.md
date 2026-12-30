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

Do not wait for the new session: the commands work now. Follow [skills/verifactu/SKILL.md](skills/verifactu/SKILL.md); its hard rules hold through MCP too. Ask who issues (tax id, name as the AEAT has it, postal address), run `setup`, make a test invoice and give the person the path of its PDF. One installation serves one taxpayer, so never set it up with made-up data. To look without anybody's data: `sh scripts/try.sh`, which keeps everything in `target/trial`.

## 4. Lead the person to real invoices

One step at a time. `verifactu doctor` (MCP: `doctor`) says what is missing and who acts.

| Step | Command, MCP tool | What the person does |
|---|---|---|
| Certificate | `cert`, `choose_certificate` | picks the `.p12` / `.pfx` and types its password in the program's own windows ([how to get the file](docs/certificate.md)) |
| Declaración responsable | `declare`, `declare` | reads all of it, then signs in the program's window |
| Test sending | `rehearse`, `rehearse` | nothing; go on only if the AEAT accepted it |
| Real service | `go-live --accept`, `go_live` | hears the commitment, then confirms in the program's window |

Never ask for the password or open the certificate file. Never say yes for the person.

# To change the program

`cargo fmt --check && cargo clippy --all-targets && cargo test && cargo deny check`. Tests need `xmllint`, `openssl` and `pdftotext`, `pdftoppm` (poppler). `core` holds the rules and does no I/O. JSON contract 1 and the binary's name are used by other programs. The repository is public: no real tax id, name, certificate or secret, in any commit. Never test against the AEAT with a real certificate or the user's own `home`: set `VERIFACTU_HOME`.
