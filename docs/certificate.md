# The certificate file

`verifactu` needs the certificate **with its private key** as a `.p12` or `.pfx` file, and the password of that file. `verifactu cert` opens the system's file window; run it again at any time to choose another file (after a renewal, or when it has moved). The file stays where it is: the program keeps only its path. Keep it out of git repositories: the program refuses a file inside one.

If the certificate is already installed in the computer, export it to a file first. The password asked for during the export is the one `verifactu cert` asks for.

| Where it is now | How to export |
|---|---|
| macOS Keychain | Keychain Access → «Mis certificados» → select it → File → Export Items → `.p12` ([FNMT](https://www.sede.fnmt.gob.es/preguntas-frecuentes/exp-imp-y-elim-de-certificados/-/asset_publisher/EwGOMAWPq4DV/content/1379-como-puedo-exportar-mi-certificado-desde-el-llavero-de-mac-), [Apple](https://support.apple.com/guide/keychain-access/import-and-export-keychain-items-kyca35961/mac)). A dimmed «Export Items» means that the key cannot be exported |
| Firefox | Settings → Privacy & Security → Certificates → View Certificates → «Your Certificates» → Backup ([FNMT](https://www.sede.fnmt.gob.es/preguntas-frecuentes/exp-imp-y-elim-de-certificados/-/asset_publisher/EwGOMAWPq4DV/content/1399-como-puedo-exportar-mi-certificado-con-mozilla-firefox-), [Mozilla](https://support.mozilla.org/en-US/kb/certificate-manager-backup-your-personal-certificates)) |
| Windows | `certmgr.msc` → Personal → Certificates → right-click → All Tasks → Export → «Yes, export the private key» → PFX, include all certificates in the path → password ([Microsoft](https://learn.microsoft.com/en-us/windows-server/identity/ad-cs/export-certificate-private-key)) |

**A card does not work.** The private keys of a DNIe cannot be taken out of the card ([DNIe](https://www.dnielectronico.es/PortalDNIe/PRF1_Cons02.action?pag=REF_1010)), and neither can those of other card certificates ([FNMT](https://www.sede.fnmt.gob.es/preguntas-frecuentes/acerca-de-las-tarjetas-inteligentes/-/asset_publisher/kL4tmWBYhjzW/content/1208-puedo-exportar-un-certificado-y-su-clave-privada-obtenido-en-tarjeta-)). The same holds for any key marked as not exportable: a certificate in a file is needed.
