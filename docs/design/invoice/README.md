# A4 invoice layout for pdf-writer

Design studies with synthetic test data. Open a PNG for the intended appearance or edit its SVG with Noto Sans installed. The PNGs use the invoice branch’s Noto Sans Regular and SemiBold glyphs. The [actual program output](../../../assets/showcase/S2026-0001.pdf) still uses the earlier layout.

| Case | Preview | Editable |
|---|---|---|
| F1 with IRPF, payment and seller mark | [Normal](normal.png) | [SVG](normal.svg) |
| 31 lines, one total | [First](long-1.png) · [Last](long-2.png) | [First](long-1.svg) · [Last](long-2.svg) |
| R1 by differences | [Credit](credit.png) | [SVG](credit.svg) |
| F2 without customer or logo | [Simplified](simple.png) | [SVG](simple.svg) |
| Spanish and Cyrillic | [Bilingual](bilingual.png) | [SVG](bilingual.svg) |

## Geometry

All dimensions are points from the top left of a 595.3 × 841.9 white page. Text positions are baselines. Convert y to 841.9 − y for PDF text, subtract the rectangle height too for filled boxes. Round once to the existing tenths of a point. Use x = 46…549, content bottom 772. Positions below describe the test layout with short values. Flow later blocks down by the extra measured height of earlier ones.

1. Draw the QR first. Centre the black 12 pt labels “QR tributario:” and “VERI*FACTU” at x 95.5, y 36 and 183. The black matrix starts at (46, 57), 99 pt square (34.9 mm, keep within 30–40 mm). Preserve at least 17.1 pt of white on all sides. Use the record’s actual QR URL, ECC M. Compute each edge as round(990 × index / module count) in tenths, using shared edges rather than rounding each width. Do not copy a sample matrix. Keep other elements outside the quiet zone.
2. Header right edge 549, left limit 182. Optional seller logo inside (453, 28), 96 × 39, proportional, right aligned. Use a single embedded image or simple filled paths. No placeholder when absent. Set the exact invoice type from `title()` at 12/600 y 92, “N.º ” and full number at 26/600 y 126, issue date at 10/400 y 154 and operation date y 170 if different. Wrap a long number at 31 pt leading.
3. On every test page paint a 503 × 24 red band at x 46, first y 199, with centred white 10/600 “FACTURA DE PRUEBA — NO ES REAL — SIN VALIDEZ FISCAL”. Paint “PRUEBA · SIN VALIDEZ” behind body text, 44/600 at (82, 746), −60° in these coordinates. Keep the existing empty ActualText for the watermark. For production omit both and reclaim 24 pt.
4. Seller and customer start at x 46 and 307, widths 242. Labels 9/600 y 250, names 13/600 y 270, IDs and addresses 9.5/400 y 286 and 300, optional email and phone 9/400 y 314. Preserve the existing foreign ID type, country and unregistered-ID handling. Omit an absent customer. Start the table below the taller column with at least 15 pt clearance.
5. Table rule y 329, 1 pt. Headings 8.5/600 at +17. Description starts at 46. Right-align quantity, unit price, discount, IVA and line amount at 292, 361, 414, 462 and 549. Keep 6 pt gutters. Rows start at y 354, minimum 25 high, baseline +16, 9.5/400 except amount 600. Add 14 per wrapped line. Draw 0.5 pt separators. Preserve decimals, minus signs, euro symbols, discounts and the ISP, No suj. and Exento labels.
6. Start the summary 24 below the last rule. Optional transfer details use x 46…273, label 9/600, IBAN, due date and reference 9.5/400 at +19, +35, +51. Show only supplied values. The contact, payment and logo slots are design options, not new JSON fields. Never infer bank details or duplicate notes.
7. Totals at x 294…549, labels 9.5/400 and values 10/400, step 17. Retain every base and quota grouped by treatment/rate from `totals()`. With IRPF show Total factura then signed Retención IRPF and highlight Total a pagar. Otherwise highlight Total factura. Use a 264 × 39 tint at x 285, top 14 after the last baseline. Label 11/600 x 294, value 16/600 right edge 539, both at +25. Use the document’s integer amounts. The QR total is before withholding.
8. Start further paragraphs 32 below the deeper of payment and total. Keep every original invoice number and date, the complete differences sentence from `reason()` for R1–R5, explanation, every applicable `mentions()` string (S2, N1, both N2 cases, E1–E6), then all notes in order. Never paraphrase these in the painter. Use 10/400 with 15 leading, first correction line 600. Footer rule y 790, number and “página i de n” at y 810, 9/400 on opposite sides.

## Type and colour

Use the embedded Noto Sans 400 and 600 faces and existing Unicode maps for selection and extraction. Measure and draw with the same advances. Preflight every glyph, including notes, accents, Cyrillic and punctuation. Report unsupported text before issuance. Never silently drop a glyph.

Ink #162924, secondary #485E59, rules #C9D8D4, accent #006453, total background #E6F3EE. A custom accent applies only to headings, the top rule and highlighted total. Use the default if the accent’s sRGB contrast is below 4.5:1 on white or the tint. Test red #B51424 and watermark #FCE6E7 stay fixed. All hierarchy survives monochrome printing.

## Overflow and page breaks

- Measure before painting. Wrap at spaces, then at character boundaries without detaching combining marks. For long identifiers preserve all characters. Reserve extra footer lines upward before pagination.
- Measure numeric columns across all lines. Borrow width from description down to 130 pt. If still too wide, put the description above its values and use the full width for numbers. For pathological widths stack labelled values full width. Never round to fit. Move a long total label above its amount and enlarge the tint.
- Keep a heading with its first line, a normal row intact and the last row with totals where they fit on a fresh page. For a taller-than-page row split only its description and print its amounts once. Repeat the compact type, number and date at y 45, test band y 61, then the table header at y 106 on continuation pages with items. The QR stays on page one.
- Show totals once. If a summary cannot fit a fresh page, split between tax groups and keep withholding with the final total. Flow correction paragraphs and notes onto further pages as needed. Never trim data for a one-page fit. Compute page counts after layout.
