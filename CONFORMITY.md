# Cumplimiento, requisito a requisito

Anexo 2.c de la declaración responsable. Artículos de la Orden HAC/1177/2024, salvo que se indique otra norma. El programa solo funciona como «VERI\*FACTU»; por eso no le son aplicables los artículos 6.b a 6.f, 7.f, 7.h a 7.j, 8 y 9 (art. 3), ni la firma de los registros (art. 16.3 RD 1007/2023).

| Requisito | Cómo se cumple | Dónde |
|---|---|---|
| 4.a, 4.c Conexión y remisión segura | SOAP 1.1 sobre TLS con certificado de cliente, a las direcciones de la AEAT y a ninguna otra; sin redirecciones | `agent/src/send.rs` |
| 4.b, 5 Certificado | Fichero PKCS#12 del obligado; se comprueba su caducidad antes de cada conexión | `agent/src/cert.rs` |
| 4.d Respuestas | Se interpretan registro a registro y se guardan íntegras. Ante un «duplicado», o un rechazo que pudo llegar después de aceptarse el registro, se consulta a la AEAT y se compara la huella. Si la consulta no basta, la persona dice lo que ve en la sede (`verifactu state`), y queda anotado como dicho por ella | `agent/src/answer.rs`, `answers/` |
| 6.a, 13 Huella | SHA-256 según el documento técnico de la AEAT; ejemplos oficiales en las pruebas | `core/src/chain.rs` |
| 7.a, 7.b Encadenamiento | Cada registro lleva los datos y la huella del anterior; el primero se identifica como tal | `core/src/record.rs` |
| 7.c, 7.d Cadena única | Una por instalación, con altas y anulaciones de todas las series; pruebas y producción nunca la comparten | `agent/src/journal.rs` |
| 7.e, 7.g Fecha, hora y huso | Hora oficial de la Península y Baleares, al segundo y con su desfase. `doctor` compara el reloj con el de la AEAT | `core/src/time.rs` |
| 10, 11 Registros de alta y de anulación | XML en UTF-8, validado en las pruebas contra los esquemas de la AEAT | `core/src/record.rs`, `core/tests/schema.rs` |
| 15 Declaración responsable; 13 RD 1007/2023 | La que traiga completa la versión publicada o, si no, la que firme la persona con `verifactu declare --accept`, confirmada por ella en un diálogo o en el terminal, con la frase que corresponde a su papel (autor, integrador o mero instalador). Se guarda en su equipo con el texto aceptado, una por versión (13.3), y ninguna aceptada se sobrescribe. `verifactu declaration` la muestra (13.2). Sin una para esa versión el entorno real no se abre | `declarations/`, `agent/src/declaration.rs` |
| 16.1, 16.2 Remisión y tiempo de espera | Por orden de generación (salvo un registro que la AEAT no puede leer, que no retiene a los demás), hasta 1000 registros por envío, con la espera que indica la AEAT en cada respuesta | `agent/src/send.rs` |
| 16.4 Incidencias | Un envío con algún registro atrasado o ya intentado lleva la marca de incidencia. `flush` y `status` dicen cuántos faltan; el programa que lo integra muestra el aviso y reintenta cada hora | `agent/src/send.rs` |
| 17.2 Permanencia (art. 16.5 RD 1007/2023): la opción «se prolongará, al menos, hasta la finalización del año natural en el que se haya producido, de forma efectiva, el primer envío» y se mantiene «al menos hasta el final del último año en que haya funcionado como tal», es decir, hasta el 31 de diciembre del año del primer envío real y de cada año posterior en que se siga usando | `go-live` lo advierte y no abre nada; solo `go-live --accept`, con la confirmación de la persona, lo abre. Vale para esa versión y esa declaración; cada envío a producción vuelve a comprobar ambas y la prueba aceptada | `verifactu go-live`, `agent/src/config.rs` |
| 17.3 Renuncia | `leave --accept`, con la confirmación de la persona, pone `FechaFinVeriFactu` = 31-12 del año en curso en la cabecera de los mensajes que se envíen hasta que acabe el año; el aviso viaja con un registro, porque el mensaje exige al menos uno. Pasado el 31 de diciembre de un aviso enviado, no se registra nada en producción hasta un nuevo `go-live` | `agent/src/leave.rs`, `agent/src/send.rs` |
| 20, 21 Código QR y frase | Nivel M, de 30 a 40 mm, al principio de la primera página, arriba a la izquierda (documento del código QR de la AEAT, apartado 3), con los textos «QR tributario:» y «VERI\*FACTU». `issue` lo imprime en su PDF; con `seal` lo imprime el programa que lo integra | `agent/src/pdf.rs`, `agent/src/main.rs` |
| Contenido de la factura (arts. 6, 7 y 15 RD 1619/2012) | Solo con `issue`: numeración correlativa dentro de cada serie (un número dado a mano solo puede abrir una serie o ser el siguiente; la serie se puede nombrar en «series»), con series propias para las rectificativas de facturas completas y, en un mismo año, para las simplificadas frente a las completas (arts. 6.1.a y 7.1.a); la simplificada, hasta 400 euros, o 3.000 en las actividades del art. 4.2, y sin las operaciones que el art. 4.4 excluye cuando la petición lo muestra (si no, aviso); un importe negativo sin ningún suministro, solo como rectificativa (art. 15); nombre, NIF y domicilio de ambos en las completas; base, tipo y cuota por separado; menciones de inversión del sujeto pasivo, exención y no sujeción; referencia a la factura rectificada, por diferencias | `agent/src/issue.rs`, `agent/src/series.rs`, `agent/src/pdf.rs` |
| Corrección de un registro (art. 15.1 RD 1619/2012) | El registro en vigor no contradice la factura impresa: `seal` rechaza una corrección que cambie lo que consta en ella. Eso se hace con una rectificativa, o anulando y expidiendo otra | `agent/src/seal.rs` |
| Salvaguarda propia, no exigida por la Orden (art. 3 excluye 7.f y 7.i) | Si el reloj va más de un minuto por detrás del último registro, no se registra nada, para que ningún registro lleve una hora anterior a la del que le precede; «doctor» avisa de un reloj que difiere del de la AEAT | `agent/src/seal.rs` |
| Identificación del destinatario | Se rechaza lo que la AEAT rechaza con los errores 1191, 1192 y 1193 (R2, R3 y emisor igual a destinatario) | `core/src/record.rs` |
| Retención de IRPF | Si la persona la indica, consta en el documento y no se resta del importe total del registro, que es la suma de bases, cuotas y recargos (regla 17 del apartado 3.1.3 del documento «Validaciones y errores» de la AEAT) | `agent/src/issue.rs` |

Además, sin que la norma lo exija a un sistema «VERI\*FACTU»: cada línea del fichero de registros lleva su propio resumen, antes de cada registro se comprueba el enlace de los dos últimos, y `verifactu verify` recalcula la cadena completa.

## Lo que todavía no hace

- Canarias, Ceuta y Melilla: no registra IGIC ni IPSI, y solo usa la hora peninsular.
- La remisión en respuesta a un requerimiento (arts. 18 y 19), propia de los sistemas que no son «VERI\*FACTU».
- Autorizaciones y resoluciones de no aplicación (art. 12), las autorizaciones de facturas simplificadas del art. 4.3 RD 1619/2012, facturas por terceros o por el destinatario, y recargo de equivalencia.
- `issue` escribe la factura solo en castellano y en euros, y no hace facturas rectificativas por sustitución ni la que sustituye a simplificadas (F3).
- Ningún registro ha llegado aún a la AEAT, ni a su entorno de pruebas. Sin uno aceptado de cada versión, el entorno real no se abre.

Un programa que numera las facturas e imprime el documento, y usa este con `seal` y `cancel`, forma con él un sistema informático de facturación y necesita su propia declaración responsable.
