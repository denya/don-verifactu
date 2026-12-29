# For agents

**To use `verifactu`** (issue an invoice, record it, send it to the AEAT): follow [skills/verifactu/SKILL.md](skills/verifactu/SKILL.md). JSON examples are in `contracts/`.

**To change it:** `cargo fmt --check && cargo clippy --all-targets && cargo test && cargo deny check`. Tests need `xmllint`, `openssl` and `pdftotext`, `pdftoppm` (poppler). `core` holds the rules and does no I/O. JSON contract 1 and the binary's name are used by other programs. The repository is public: no real tax id, name, certificate or secret, in any commit. Never test against the AEAT with a real certificate or the user's own `home`: set `VERIFACTU_HOME`.
