<p align="center"><a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>Català</b> · <a href="README.ru.md">Русский</a></p>

<div align="center">

# Don Verifactu

Digues al teu agent d’IA a qui factures i què. Et fa la factura: numerada, en PDF amb el codi QR,<br>
registrada a VERI\*FACTU i enviada a l’AEAT des del teu ordinador, amb el teu certificat.

Per a autònoms i petites empreses, i per a qui estigui fent un agent de comptabilitat.<br>
Sense subscripció, sense servidors nostres i amb el codi obert.

[![Release](https://img.shields.io/github/v/release/denya/don-verifactu?style=flat-square&color=163d35&labelColor=0e2a24&label=versi%C3%B3)](https://github.com/denya/don-verifactu/releases/latest) [![Checks](https://img.shields.io/github/actions/workflow/status/denya/don-verifactu/ci.yml?branch=main&style=flat-square&labelColor=0e2a24&label=proves)](https://github.com/denya/don-verifactu/actions/workflows/ci.yml?query=branch%3Amain) [![Lean 4 + Kani](https://img.shields.io/badge/Lean%204%20%2B%20Kani-demostracions-163d35?style=flat-square&color=163d35&labelColor=0e2a24)](formal/README.md) [![Apple](https://img.shields.io/badge/Apple-notaritzat-163d35?style=flat-square&color=163d35&labelColor=0e2a24&logo=apple&logoColor=white)](https://github.com/denya/don-verifactu/releases/latest) [![Apache-2.0](https://img.shields.io/badge/llic%C3%A8ncia-Apache--2.0-163d35?style=flat-square&color=163d35&labelColor=0e2a24)](LICENSE)

[Comença](#comença-amb-un-missatge) · [Factures d’exemple](#què-en-treus) · [Escaneja un QR](#escanejal-tu) · [Factures reals](#factures-reals-en-tres-passos) · [Referència](docs/reference.md) · [Per a agents](AGENTS.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-ca-dark.png">
  <img src="assets/hero-ca-light.png" alt="Demana la factura, l’agent te la fa: un missatge a un agent d’IA i tres factures de prova fetes amb Don Verifactu">
</picture>

### Baixa’l

<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-aarch64-apple-darwin.tar.gz"><img src="https://img.shields.io/badge/macOS-Apple%20silicon-163d35?style=for-the-badge&labelColor=0e2a24&logo=apple&logoColor=white" alt="macOS Apple silicon"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-apple-darwin.tar.gz"><img src="https://img.shields.io/badge/macOS-Intel-163d35?style=for-the-badge&labelColor=0e2a24&logo=apple&logoColor=white" alt="macOS Intel"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-pc-windows-msvc.zip"><img src="https://img.shields.io/badge/Windows-x64-163d35?style=for-the-badge&labelColor=0e2a24&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iI2ZmZiI%2BPHBhdGggZD0iTTEgMy42IDEwLjMgMi4zdjkuMUgxek0xMS40IDIuMiAyMyAuNnYxMC44SDExLjR6TTEgMTIuNmg5LjN2OS4xTDEgMjAuNHpNMTEuNCAxMi42SDIzdjEwLjhsLTExLjYtMS42eiIvPjwvc3ZnPg%3D%3D" alt="Windows x64"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-unknown-linux-musl.tar.gz"><img src="https://img.shields.io/badge/Linux-x64-163d35?style=for-the-badge&labelColor=0e2a24&logo=linux&logoColor=white" alt="Linux x64"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-aarch64-unknown-linux-musl.tar.gz"><img src="https://img.shields.io/badge/Linux-arm64-163d35?style=for-the-badge&labelColor=0e2a24&logo=linux&logoColor=white" alt="Linux arm64"></a>

[Novetats](https://github.com/denya/don-verifactu/releases/latest) · [Totes les versions](https://github.com/denya/don-verifactu/releases) · [SHA256SUMS](https://github.com/denya/don-verifactu/releases/latest/download/SHA256SUMS)

L’agent tria tot sol el fitxer que toca: n’hi ha prou amb [un missatge](#comença-amb-un-missatge).

</div>

## Comença amb un missatge

Enganxa això a Claude Code, Codex, Claude Desktop o l’app d’escriptori de ChatGPT:

```text
Instal·la https://github.com/denya/don-verifactu en aquest ordinador,
connecta-te’l com diu l’AGENTS.md i fes-me una factura de prova.
```

L’agent instal·la el programa (`verifactu`), se’l connecta i et pregunta qui emet les factures. Després li parles:

- «Factura a Cliente de Prueba 2,5 hores de consultoria a 80 € més el 21 % d’IVA. Ensenya’m abans el total».
- «A la F2026-0007 vaig cobrar 100 € de més. Fes-ne una rectificativa».
- «Vaig fer la F2026-0008 per error i no la vaig arribar a lliurar. Anul·la-la».
- «Fes-me la llista de les factures d’aquest any. En queda alguna per enviar?».

## Què en treus

Quatre factures de prova amb dades inventades. Clica’n una per obrir-ne el PDF.

<table>
  <tr>
    <td width="25%"><a href="assets/showcase/F2026-0001.pdf"><img src="assets/showcase/F2026-0001.png" alt="Factura amb logotip, IBAN i IRPF"></a></td>
    <td width="25%"><a href="assets/showcase/S2026-0001.pdf"><img src="assets/showcase/S2026-0001.png" alt="Factura simplificada"></a></td>
    <td width="25%"><a href="assets/showcase/R2026-0001.pdf"><img src="assets/showcase/R2026-0001.png" alt="Factura rectificativa"></a></td>
    <td width="25%"><a href="assets/showcase/F2026-0002.pdf"><img src="assets/showcase/F2026-0002.png" alt="Factura amb disseny propi"></a></td>
  </tr>
  <tr>
    <td align="center">Amb el teu logotip, el teu color, l’IBAN i l’IRPF</td>
    <td align="center">Simplificada, amb dos tipus d’IVA</td>
    <td align="center">Rectificativa</td>
    <td align="center">Dibuixada per l’agent i comprovada amb <code>check-pdf</code></td>
  </tr>
</table>

Les [peticions de cadascuna](assets/showcase/samples) són fitxers JSON curts que escriu l’agent.

## Escaneja’l tu

<a href="https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30"><img src="assets/showcase/scan.png" alt="Factura DEMO-0001 amb un codi QR gran i un mòbil amb la resposta de l’entorn de proves de l’AEAT: Encontrada"></a>

Apunta amb el mòbil al codi QR o [obre la pàgina de l’AEAT on porta](https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30). Don Verifactu va fer aquesta [factura de demostració](assets/showcase/DEMO-0001.pdf) i en va enviar el registre a l’entorn de proves de l’AEAT, que el va acceptar el 30 de desembre de 2026 i respon «Encontrada» (trobada).

## Què fa

- **Funciona amb qualsevol agent o programa de comptabilitat,** per MCP o amb una línia d’ordres que parla JSON. Un programa que ja numera i imprimeix les seves factures fa servir `seal`: les registra i en torna el codi QR.
- **Cada factura real l’aproves tu.** L’agent t’ensenya el número, el client, les línies i el total. Per MCP, el programa t’ho torna a preguntar en una finestra seva.
- **El PDF, com el vulguis.** Posa-hi el logotip, un color i l’IBAN. O deixa que l’agent en faci un disseny propi: `check-pdf` el compara amb el registre.
- **Factures simplificades, IRPF, inversió del subjecte passiu, exempcions i clients estrangers.**
- **macOS, Linux i Windows.** El programa per a macOS està signat i notaritzat per Apple.

### Amb demostracions, no només amb proves

Un model en [Lean 4](formal/README.md) de la cadena de registres, la cua d’enviament i la numeració té teoremes comprovats per ordinador. Dos d’ells: cap número no es repeteix ni se salta, i res no va al servei real sense la teva declaració, una prova acceptada i el teu sí. Les proves executen alhora el programa i el model i els comparen a cada pas. [Kani](core/src/proofs.rs) demostra quatre propietats del codi mateix: les sumes, l’IVA del 21 %, les dates i la lectura del NIF.

Això no demostra que el programa compleixi la llei.

## Prova-ho sense conseqüències

Una factura de prova no necessita certificat i porta la marca de prova. Si la fas sense certificat, o dius «no l’enviïs», no surt de l’ordinador. El nivell següent és l’entorn de proves de l’AEAT, amb el teu certificat. El tercer és el real.

## Factures reals en tres passos

Digues «Vull fer factures reals». L’agent et guia i el programa obre una finestra per a cada pas que has de fer tu.

1. **Certificat.** Tria el fitxer `.p12` o `.pfx` i escriu-ne la contrasenya. [Com aconseguir el fitxer](docs/certificate.md) (en anglès).
2. **Declaració.** El programa omple la teva *declaración responsable* i la signes en una finestra. [Què hi diu](docs/reference.md#who-signs-the-declaración-responsable) (en anglès).
3. **En marxa.** El programa es prova a l’entorn de proves de l’AEAT, tu confirmes i la pròxima factura ja pot ser real.

Fins al 6 d’octubre de 2028 ho pots deixar quan vulguis: l’AEAT en diu [període de prova](docs/reference.md#the-commitment). A partir d’aleshores, VERI\*FACTU continua actiu fins al 31 de desembre de cada any que el facis servir.

**Per actualitzar-lo,** digues «Actualitza Don Verifactu». L’agent instal·la la versió nova i tu confirmes un cop, en una finestra.

## On es desen les factures

Una carpeta conté els registres, les respostes de l’AEAT i els PDF. Les de prova i les reals van en subcarpetes diferents.

| Sistema | Carpeta |
|---|---|
| macOS | `~/Library/Application Support/verifactu` |
| Linux | `~/.local/share/verifactu` |
| Windows | `%USERPROFILE%\.verifactu` |

Hi ha la numeració i la cadena de registres. Per tant:

- **Fes-ne còpia de seguretat.** No continuïs mai des d’una còpia antiga: es repetirien números. Abans de cada factura real, el programa pregunta a l’AEAT si el número és lliure.
- **Una carpeta, en un sol ordinador, per a cada contribuent.** Una carpeta sincronitzada crea dues cadenes.
- **No l’editis.**

Els números van seguits dins de cada sèrie. Si no dius res més, són `F2026-0001`, `S2026-…` per a les simplificades, `R2026-…` per a les rectificatives i `RS2026-…` per a les rectificatives de simplificades. L’any és el de la factura: el 2027 comença a `F2027-0001`. Aquesta forma la tria el programa, no la llei.

## Si ja factures amb un altre programa

Don Verifactu no veu aquelles factures, i un número no es pot fer servir dues vegades. Tria una d’aquestes opcions:

- **Una sèrie a part.** El més senzill mentre facis servir tots dos programes. Si l’altre no numera mai `F2026-…`, no has de fer res. Si ho fa, digues-ne una altra: «Numera aquí les factures com a DV2026- i les rectificatives com a DVR2026-». Les rectificatives necessiten una sèrie pròpia.
- **Continuar la teva sèrie.** Digues-ho un cop: «Continua la meva sèrie A2026-. L’últim número que vaig fer servir és A2026-0041». El programa segueix amb la `A2026-0042`. L’altre programa ha de deixar de fer servir aquesta sèrie.

El programa no recorda quina sèrie prefereixes: s’ha de dir a cada factura. Demana a l’agent que se l’apunti i mira el número a la vista prèvia abans de dir que sí. El número va al final: `2026/15`, no `15/2026`.

## Abans de fer-lo servir

- El que llegeix l’agent (clients, NIF, imports) arriba al seu proveïdor.
- No escriguis mai la contrasenya del certificat al xat.
- Funciona al teu ordinador. ChatGPT al navegador no el pot executar, i una màquina al núvol serveix [només per a factures de prova](docs/cloud.md).
- No és per a tu si portes els llibres d’IVA pel SII o tributes al País Basc, Navarra, les Canàries, Ceuta o Melilla.
- No fa factures amb recàrrec d’equivalència ni de règims especials, com ara el criteri de caixa.
- Si no es pot connectar amb l’AEAT, el registre s’espera i ningú no l’envia després tot sol. Demana a l’agent que enviï el que hi hagi pendent.

## Més detalls

- [CONFORMITY.md](CONFORMITY.md): cada requisit legal i on es compleix (en castellà).
- [Referència](docs/reference.md): les ordres a mà, els estats, els errors, com deixar VERI\*FACTU i com es comprova el programa.
- [Per a agents](AGENTS.md) i [l’skill](skills/verifactu/SKILL.md): el que segueix el teu agent.
- [Seguretat](SECURITY.md): què està protegit i què no.
- [La llei, fila a fila](formal/TRACEABILITY.md), també amb el que hi falta.
- [Versions](https://github.com/denya/don-verifactu/releases).

Tret de CONFORMITY.md, aquests documents són en anglès. L’agent te’ls explica en català.

Apache-2.0.
