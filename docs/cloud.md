# On a cloud machine

A cloud task or code sandbox is a Linux machine with no screen for the program's windows, and it is usually thrown away. ChatGPT in a browser cannot run a program on your computer; a cloud machine of an assistant can run this one, within the limits below.

## What works

From a clone, one command makes a test invoice and its PDF, with made-up data, no certificate and no window:

```sh
sh scripts/try.sh
```

It builds with cargo, so the machine needs Rust and access to the crates registry. This has been run on macOS. **It has not been tried on any of the platforms below**: the table is what their documentation says (read on 29 December 2026).

| Where | Test invoice and PDF | Sending to the AEAT test service | Real invoices |
|---|---|---|---|
| Codex cloud | should work: allow the package registries | untested. `prewww1.aeat.es` must be on the domain allowlist; traffic goes through a proxy ([docs](https://learn.chatgpt.com/docs/environments/cloud-environments)) | no |
| Claude Code on the web | should work: Ubuntu with cargo | untested. «Custom» network access with `prewww1.aeat.es`; traffic goes through a proxy ([docs](https://code.claude.com/docs/en/cloud-environments)) | no |
| claude.ai code execution | only if its network settings let it fetch the build ([docs](https://support.claude.com/en/articles/12111783-create-and-edit-files-with-claude)) | untested | no |
| ChatGPT data analysis | it cannot fetch from the network, so a built program would have to be uploaded | no: it «cannot make external web requests or API calls» ([docs](https://help.openai.com/en/articles/8437071-data-analysis-with-chatgpt)) | no |

Whether the AEAT's client-certificate connection gets through any of these proxies is not stated by the vendors and has not been tried. A proxy that only tunnels keeps it intact; one that opens the TLS breaks it, and the program then refuses, because it accepts only the public roots.

## A certificate from a secret

Off unless asked for, and for the AEAT's **test** service only:

| Variable | Value |
|---|---|
| `VERIFACTU_CERTIFICATE_FROM_ENV` | `test` |
| `VERIFACTU_CERTIFICATE_P12_BASE64` or `VERIFACTU_CERTIFICATE_FILE` | the file in base64, or its path |
| `VERIFACTU_CERTIFICATE_PASSWORD` | its password |

The program reads them when it connects, and writes them nowhere. While the variable is set it records nothing in the real service.

> **Think before you do this.** Whoever holds that file and password can act for you before the AEAT and other public offices, not only send invoices. Any program on the machine can read the variables, the assistant included, and no check of this program binds a program that talks to the AEAT itself. Claude Code says that its environment variables are visible to anyone who uses the environment.

## Why real invoices stay closed

Each record carries the hash of the one before, and invoice numbers run on. Both live in the program's folder. A machine that is thrown away loses it, and the next one would start again from nothing.

The smallest safe way, **not built**: keep that folder (`VERIFACTU_HOME`) on a disk that lasts and that one machine at a time writes, such as a volume of a server you control. A repository or a synced folder will not do: two copies make two chains.

## A person's yes where there is no window

Today the program refuses: without a window or a terminal nothing is signed, opened or approved, and that stays.

- **Use both computers (works today, recommended).** The cloud assistant prepares the invoice request (without a number) and hands it over. On your computer, where the certificate and the chain are, the assistant runs `issue --check`, shows you the result, and issues it; through MCP the program's window asks you.
- **MCP elicitation** lets a server ask the client to show a question ([spec](https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation)). The spec gives the server no proof that a person answered, and a [Claude Code hook](https://code.claude.com/docs/en/hooks) can answer with no dialog. It is worth no more than a yes in the chat, so it must not open these gates.
- **A signature from your phone** (a passkey page over the `approved` digest) would show that you were there. It needs a hosted page and a key registered beforehand. Not built.
