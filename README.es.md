<p align="center"><a href="README.md">English</a> · <b>Español</b> · <a href="README.ca.md">Català</a> · <a href="README.ru.md">Русский</a></p>

<div align="center">

# Don Verifactu

Dile a tu agente de IA a quién le facturas y qué. Te hace la factura: numerada, en PDF con el código QR,<br>
registrada en VERI\*FACTU y enviada a la AEAT desde tu ordenador, con tu propio certificado.

Para autónomos y pequeñas empresas, y para quien esté montando un agente de contabilidad.<br>
Sin suscripción, sin servidores nuestros y con el código abierto.

[![Release](https://img.shields.io/github/v/release/denya/don-verifactu?style=flat-square&color=163d35&labelColor=0e2a24&label=versi%C3%B3n)](https://github.com/denya/don-verifactu/releases/latest) [![Checks](https://img.shields.io/github/actions/workflow/status/denya/don-verifactu/ci.yml?branch=main&style=flat-square&labelColor=0e2a24&label=pruebas)](https://github.com/denya/don-verifactu/actions/workflows/ci.yml?query=branch%3Amain) [![Lean 4 + Kani](https://img.shields.io/badge/Lean%204%20%2B%20Kani-demostraciones-163d35?style=flat-square&color=163d35&labelColor=0e2a24)](formal/README.md) [![Apple](https://img.shields.io/badge/Apple-notarizado-163d35?style=flat-square&color=163d35&labelColor=0e2a24&logo=apple&logoColor=white)](https://github.com/denya/don-verifactu/releases/latest) [![Apache-2.0](https://img.shields.io/badge/licencia-Apache--2.0-163d35?style=flat-square&color=163d35&labelColor=0e2a24)](LICENSE)

[Empezar](#empieza-con-un-mensaje) · [Facturas de ejemplo](#qué-te-da) · [Escanear un QR](#escanéalo-tú) · [Facturas reales](#facturas-reales-en-tres-pasos) · [Referencia](docs/reference.md) · [Para agentes](AGENTS.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-es-dark.png">
  <img src="assets/hero-es-light.png" alt="Pide la factura, tu agente la hace: un mensaje a un agente de IA y tres facturas de prueba hechas con Don Verifactu">
</picture>

### Descargar

<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-aarch64-apple-darwin.tar.gz"><img src="https://img.shields.io/badge/macOS-Apple%20silicon-163d35?style=for-the-badge&labelColor=0e2a24&logo=apple&logoColor=white" alt="macOS Apple silicon"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-apple-darwin.tar.gz"><img src="https://img.shields.io/badge/macOS-Intel-163d35?style=for-the-badge&labelColor=0e2a24&logo=apple&logoColor=white" alt="macOS Intel"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-pc-windows-msvc.zip"><img src="https://img.shields.io/badge/Windows-x64-163d35?style=for-the-badge&labelColor=0e2a24&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iI2ZmZiI%2BPHBhdGggZD0iTTEgMy42IDEwLjMgMi4zdjkuMUgxek0xMS40IDIuMiAyMyAuNnYxMC44SDExLjR6TTEgMTIuNmg5LjN2OS4xTDEgMjAuNHpNMTEuNCAxMi42SDIzdjEwLjhsLTExLjYtMS42eiIvPjwvc3ZnPg%3D%3D" alt="Windows x64"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-unknown-linux-musl.tar.gz"><img src="https://img.shields.io/badge/Linux-x64-163d35?style=for-the-badge&labelColor=0e2a24&logo=linux&logoColor=white" alt="Linux x64"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-aarch64-unknown-linux-musl.tar.gz"><img src="https://img.shields.io/badge/Linux-arm64-163d35?style=for-the-badge&labelColor=0e2a24&logo=linux&logoColor=white" alt="Linux arm64"></a>

[Novedades](https://github.com/denya/don-verifactu/releases/latest) · [Todas las versiones](https://github.com/denya/don-verifactu/releases) · [SHA256SUMS](https://github.com/denya/don-verifactu/releases/latest/download/SHA256SUMS)

Tu agente elige solo el archivo que toca: basta con [un mensaje](#empieza-con-un-mensaje).

</div>

## Empieza con un mensaje

Pega esto en Claude Code, Codex, Claude Desktop o la app de escritorio de ChatGPT:

```text
Instala https://github.com/denya/don-verifactu en este ordenador,
conéctalo contigo como dice su AGENTS.md y hazme una factura de prueba.
```

El agente instala el programa (`verifactu`), lo conecta y te pregunta quién emite las facturas. Después le hablas:

- «Factura a Cliente de Prueba 2,5 horas de consultoría a 80 € más 21 % de IVA. Enséñame antes el total».
- «En la F2026-0007 cobré 100 € de más. Haz una rectificativa».
- «Hice la F2026-0008 por error y no llegué a entregarla. Anúlala».
- «Dame la lista de facturas de este año. ¿Queda algo por enviar?».

## Qué te da

Cuatro facturas de prueba con datos inventados. Haz clic en una para abrir el PDF.

<table>
  <tr>
    <td width="25%"><a href="assets/showcase/F2026-0001.pdf"><img src="assets/showcase/F2026-0001.png" alt="Factura con logotipo, IBAN e IRPF"></a></td>
    <td width="25%"><a href="assets/showcase/S2026-0001.pdf"><img src="assets/showcase/S2026-0001.png" alt="Factura simplificada"></a></td>
    <td width="25%"><a href="assets/showcase/R2026-0001.pdf"><img src="assets/showcase/R2026-0001.png" alt="Factura rectificativa"></a></td>
    <td width="25%"><a href="assets/showcase/F2026-0002.pdf"><img src="assets/showcase/F2026-0002.png" alt="Factura con diseño propio"></a></td>
  </tr>
  <tr>
    <td align="center">Con tu logotipo, tu color, tu IBAN e IRPF</td>
    <td align="center">Simplificada, con dos tipos de IVA</td>
    <td align="center">Rectificativa</td>
    <td align="center">Dibujada por el agente y comprobada con <code>check-pdf</code></td>
  </tr>
</table>

Las [peticiones de cada una](assets/showcase/samples) son archivos JSON cortos que escribe el agente.

## Escanéalo tú

<a href="https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30"><img src="assets/showcase/scan.png" alt="Factura DEMO-0001 con un código QR grande y un móvil con la respuesta del entorno de pruebas de la AEAT: Encontrada"></a>

Apunta con el móvil al código QR o [abre la página de la AEAT a la que lleva](https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30). Don Verifactu hizo esta [factura de demostración](assets/showcase/DEMO-0001.pdf) y envió su registro al entorno de pruebas de la AEAT, que lo aceptó el 30 de diciembre de 2026 y responde «Encontrada».

## Qué hace

- **Funciona con cualquier agente o programa de contabilidad,** por MCP o con una línea de comandos que habla JSON. Un programa que ya numera e imprime sus facturas usa `seal`: las registra y devuelve el código QR.
- **Cada factura real la apruebas tú.** El agente te enseña el número, el cliente, las líneas y el total. Por MCP, el programa te lo pregunta otra vez en su propia ventana.
- **El PDF, a tu gusto.** Pon tu logotipo, un color y tu IBAN. O deja que el agente haga su propio diseño: `check-pdf` lo compara con el registro.
- **Facturas simplificadas, IRPF, inversión del sujeto pasivo, exenciones y clientes extranjeros.**
- **macOS, Linux y Windows.** El programa para macOS está firmado y notarizado por Apple.

### Con demostraciones, no solo con pruebas

Un modelo en [Lean 4](formal/README.md) de la cadena de registros, la cola de envío y la numeración tiene teoremas comprobados por ordenador. Dos de ellos: ningún número se repite ni se salta, y nada va al servicio real sin tu declaración, una prueba aceptada y tu sí. Las pruebas ejecutan a la vez el programa y el modelo y los comparan en cada paso. [Kani](core/src/proofs.rs) demuestra cuatro propiedades del propio código: las sumas, el IVA del 21 %, las fechas y la lectura del NIF.

Esto no demuestra que el programa cumpla la ley.

## Pruébalo sin consecuencias

Una factura de prueba no necesita certificado y lleva la marca de prueba. Si la haces sin certificado, o dices «no la envíes», no sale de tu ordenador. El siguiente nivel es el entorno de pruebas de la AEAT, con tu certificado. El tercero es el real.

## Facturas reales en tres pasos

Di «Quiero hacer facturas reales». El agente te guía y el programa abre una ventana para cada paso que te toca a ti.

1. **Certificado.** Elige el archivo `.p12` o `.pfx` y escribe su contraseña. [Cómo conseguir el archivo](docs/certificate.md) (en inglés).
2. **Declaración.** El programa rellena tu *declaración responsable* y la firmas en una ventana. [Qué dice](docs/reference.md#who-signs-the-declaración-responsable) (en inglés).
3. **En marcha.** El programa se prueba en el entorno de pruebas de la AEAT, tú confirmas y la próxima factura ya puede ser real.

Hasta el 6 de octubre de 2028 puedes dejarlo cuando quieras: la AEAT lo llama [período de prueba](docs/reference.md#the-commitment). Desde entonces, VERI\*FACTU sigue activo hasta el 31 de diciembre de cada año en que lo uses.

**Para actualizar,** di «Actualiza Don Verifactu». El agente instala la versión nueva y tú confirmas una vez, en una ventana.

## Dónde se guardan tus facturas

Una carpeta contiene los registros, las respuestas de la AEAT y los PDF. Las de prueba y las reales van en subcarpetas distintas.

| Sistema | Carpeta |
|---|---|
| macOS | `~/Library/Application Support/verifactu` |
| Linux | `~/.local/share/verifactu` |
| Windows | `%USERPROFILE%\.verifactu` |

Ahí están la numeración y la cadena de registros, así que:

- **Haz copia de seguridad.** No sigas nunca desde una copia antigua: se repetirían números. Antes de cada factura real, el programa pregunta a la AEAT si el número está libre.
- **Una carpeta, en un solo ordenador, para cada contribuyente.** Una carpeta sincronizada crea dos cadenas.
- **No la edites.**

Los números van seguidos dentro de cada serie. Si no dices otra cosa, son `F2026-0001`, `S2026-…` para las simplificadas, `R2026-…` para las rectificativas y `RS2026-…` para las rectificativas de simplificadas. El año es el de la factura: 2027 empieza en `F2027-0001`. Esta forma la elige el programa, no la ley.

## Si ya facturas con otro programa

Don Verifactu no ve esas facturas, y un número no se puede usar dos veces. Elige una de estas opciones:

- **Una serie aparte.** Lo más sencillo mientras uses los dos. Si tu otro programa nunca numera `F2026-…`, no tienes que hacer nada. Si lo hace, di otra: «Numera aquí las facturas como DV2026- y las rectificativas como DVR2026-». Las rectificativas necesitan una serie propia.
- **Seguir con tu serie.** Dilo una vez: «Sigue con mi serie A2026-. El último número que usé es A2026-0041». El programa sigue en la `A2026-0042`. El otro programa tiene que dejar de usar esa serie.

El programa no recuerda qué serie prefieres: hay que decirla en cada factura. Pide a tu agente que la apunte y mira el número en la vista previa antes de decir que sí. El número va al final: `2026/15`, no `15/2026`.

## Antes de usarlo

- Lo que lee el agente (clientes, NIF, importes) llega a su proveedor.
- No escribas nunca la contraseña del certificado en el chat.
- Funciona en tu ordenador. ChatGPT en el navegador no puede ejecutarlo, y una máquina en la nube sirve [solo para facturas de prueba](docs/cloud.md).
- No es para ti si llevas los libros de IVA por el SII o tributas en el País Vasco, Navarra, Canarias, Ceuta o Melilla.
- No hace facturas con recargo de equivalencia ni de regímenes especiales, como el criterio de caja.
- Si no se puede conectar con la AEAT, el registro espera y nadie lo envía después por su cuenta. Pide al agente que envíe lo pendiente.

## Más detalles

- [CONFORMITY.md](CONFORMITY.md): cada requisito legal y dónde se cumple (en español).
- [Referencia](docs/reference.md): los comandos a mano, los estados, los fallos, cómo dejar VERI\*FACTU y cómo se comprueba el programa.
- [Para agentes](AGENTS.md) y [la skill](skills/verifactu/SKILL.md): lo que sigue tu agente.
- [Seguridad](SECURITY.md): qué está protegido y qué no.
- [La ley, fila a fila](formal/TRACEABILITY.md), también con lo que falta.
- [Versiones](https://github.com/denya/don-verifactu/releases).

Salvo CONFORMITY.md, estos documentos están en inglés. Tu agente te los explica en español.

Apache-2.0.
