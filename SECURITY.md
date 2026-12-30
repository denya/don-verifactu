# Security

## What is protected

| Against | How |
|---|---|
| The assistant or program that calls this one learns the password or the key | The person types the password in the terminal or in the system's own window. The program hands it to the Keychain (macOS), the Credential Manager (Windows) or the Secret Service (Linux) itself, never as a command-line argument. No answer, error or log of the program carries it. A `VERIFACTU_PASSWORD_COMMAND` that spells out a password shows it in the process list: make it read the password from somewhere |
| The certificate ends up in the books or in a repository | A file inside a vault or a git repository is refused |
| Records go to someone else | Two fixed addresses, HTTPS only, no redirects, certificates checked against the Mozilla roots. No proxy, with one exception: the test service with a certificate from a variable ([docs/cloud.md](docs/cloud.md)) goes through `HTTPS_PROXY`, which only tunnels |
| A crash or a power cut | The journal is flushed to disk before a record is acknowledged; a line cut in half was never acknowledged and is dropped |
| An answer that never arrived | The same bytes are sent again. If the AEAT says «duplicate», the program asks what it holds and compares the hash |
| Changes to old records | Each journal line carries its own digest and that of the line before, and `verify` recomputes the chain from the XML |
| Two programs at once | A lock on the journal, and another so that only one sends |
| Hostile text in an invoice | Lengths, characters, countries and tax ids are checked first; XML is escaped; unknown JSON fields are refused. The PDF is drawn glyph by glyph from checked text: nothing in it is run or interpreted. A record that the AEAT still cannot read is set apart, and the rest go on ([reference](docs/reference.md#records-that-the-aeat-cannot-read)) |
| A file from elsewhere | A logo (PNG, or SVG of filled paths) and a font are size-limited and read by Rust libraries; only a copy is used afterwards. `check-pdf` hands the PDF to poppler's `pdftotext` and `pdftoppm`: keep poppler up to date |
| A changed account to pay into | The IBAN is printed, not recorded. The preview (`issue --check`) shows it, and the window of `verifactu mcp` before a real invoice does too |

## What is not

- **Programs that run as the same user.** They can read the certificate file, and they can run this program, which uses the saved password without asking. On Windows and Linux they can also read the password itself from the system's store. On macOS the Keychain item is made by this program and not by `/usr/bin/security`, so macOS should ask before another program reads it; this has not been checked live. The released macOS programs carry their developer's signature (team `9734E5N739`, notarized by Apple), so macOS knows the next version as the same program. One that you build yourself is recognised by its exact content: expect one question after each build. Use a separate user account if that matters.
- **An assistant that gets past the question.** `declare --accept`, `go-live --accept` and `leave --accept` ask the person in the system's own window (or the terminal), so the flag alone signs and opens nothing. Through MCP only the window counts. That does not stop a program that can click or type on this computer (screen control, a terminal that it drives), that writes the files in `home` itself (the declaration and `go-live.json` are plain files), or that changes this program. A debug build takes the answer from `VERIFACTU_TEST_CONSENT`: run a release build. A signature or `go-live.json` that is changed and put back by hand while no record was to go in is not noticed. `approved` ties a real invoice to what `issue --check` showed; it does not prove that a person saw it.
- **An assistant that issues or cancels a real invoice unasked.** Through MCP the program asks in its own window before each one. On the command line it asks nobody: the skill requires the person's yes to each, so check what your assistant runs. An assistant connected through MCP that also has a shell is not bound by MCP.
- **A certificate from a variable** (test service only, off unless asked for). Every program on that machine can read it, and whoever holds it and its password can act for the person, far beyond invoices.
- **The assistant and its provider.** Connected through MCP, the assistant can list and read all invoices, real ones too, with customers' names, tax ids and amounts, without asking; what it reads goes to its provider, under that provider's privacy terms.
- **Copies of the assistant's settings.** `connect` keeps the file as it was beside it (and, with `--replace`, what it replaced), keys of other programs included. A new copy is readable by you alone; a backup keeps the access of the original.
- **The owner of the computer** rewriting the whole journal. The AEAT holds the records already sent.
- **A lost disk.** Back up the folder that `verifactu setup` returns as `home`. It holds the customers' names, tax ids and addresses, what was invoiced to them (journals and PDFs), and the declaration with its signer's data; no certificate or password. Do not go on from an old copy: records sealed after it would be missing from the chain.

## Reporting

Report a vulnerability through GitHub's private advisories of this repository, not in an issue.
