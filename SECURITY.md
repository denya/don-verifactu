# Security

## What is protected

| Against | How |
|---|---|
| The assistant or program that calls this one learns the password or the key | The person types the password in the terminal or in a macOS dialog. It goes to the Keychain through standard input. No answer, error or log carries it |
| The certificate ends up in the books or in a repository | A file inside a vault or a git repository is refused |
| Records go to someone else | Two fixed addresses, HTTPS only, no redirects, certificates checked against the Mozilla roots |
| A crash or a power cut | The journal is flushed to disk before a record is acknowledged; a line cut in half was never acknowledged and is dropped |
| An answer that never arrived | The same bytes are sent again; «duplicate» after an unanswered attempt means accepted |
| Changes to old records | Each journal line carries the digest of the one before, and `verify` recomputes the chain from the XML |
| Two programs at once | A lock on the journal, and another so that only one sends |
| Hostile text in an invoice | Types admit only what the AEAT admits; XML is escaped; unknown JSON fields are refused |

## What is not

- **Programs that run as the same user.** They can read the certificate file and ask the Keychain for the password: the item was made by `/usr/bin/security`, which can read it back without asking. Use a separate macOS user if that matters.
- **The owner of the computer** rewriting the whole journal. The AEAT holds the records already sent.
- **A lost disk.** Back up the folder that `verifactu setup` returns as `home`. It holds the customers' names and tax ids, and no certificate or password. Do not go on from an old copy: records sealed after it would be missing from the chain.

## Reporting

Report a vulnerability through GitHub's private advisories of this repository, not in an issue.
