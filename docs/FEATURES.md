English | [Türkçe](FEATURES.tr.md)

# Feature table

Input, options, edge cases and acceptance criteria of every tool. Module names are relative to `core/src/`. "AC" means acceptance criterion; the tests are in `core/tests/`.

## Edit (14)

| # | Tool | Input → Output | Options | Edge cases | Module | Acceptance criterion |
|---|---|---|---|---|---|---|
| 1 | View PDF | PDF → screen | zoom, go to page, thumbnails, select and copy text with the mouse (drag, double/triple click, Shift+click, Ctrl+A, Ctrl+C, context menu) | encrypted (asks for the password), damaged, 0 pages | `render`, app `viewer` | AC: a 500-page PDF opens; only visible pages are rendered; an encrypted PDF opens with the right password and gives an error with a wrong one |
| 2 | Merge PDF | N PDFs → 1 PDF | order | encrypted input (asks for the password; the merged file has none), form field name clashes | `pages::merge` | AC: 3+2 pages → 5 pages, page texts keep their order |
| 3 | Split PDF | PDF → PDF or ZIP | every N pages; new file at chosen pages; maximum MB; page selection | one part → a single PDF; a page that exceeds the limit on its own is an error | `pages::split_*` | AC: 5 pages / 2 → 3 parts (2,2,1), named `<number>-pages-<pages>.pdf`; in MB mode every part ≤ the limit |
| 4 | Edit PDF | PDF → PDF | text, image, rectangle, ellipse, line, arrow; move/resize/delete; undo/redo; form filling; retyping existing text; redaction (by selecting text, double-clicking a word or drawing a box; the content underneath is removed from the file) | rotated page, PDF with restricted permissions | `edit`, `redact` | AC: added Turkish text is found unchanged in the extracted text; shapes are in the content stream; form values are saved; the new text of a retyped line can be extracted; redacted text is in no stream of the output, pages without redactions do not change |
| 5 | Make Fillable | PDF → AcroForm PDF | text, multi-line, checkbox, radio button, drop-down; detection suggestions | overlap with an existing field | `forms` | AC: the output contains `/AcroForm`, with the 5 field types having the right `/FT` and flags; on a test page with lines and boxes the detector suggests ≥1 text field and ≥1 checkbox |
| 6 | Sign PDF | PDF + drawn/typed/image signature → PDF | page, position, size | rotated page | `edit::apply` | AC: a new image XObject on the target page, at the right position |
| 7 | Watermark | PDF → PDF | text, size, opacity (0.05–1), angle, colour, position | 0 pages is an error | `stamp::watermark` | AC: the watermark text (Turkish included) can be extracted from every page, the ExtGState opacity is set |
| 8 | Delete Pages | PDF → PDF | page selection | deleting every page is refused | `pages::delete` | AC: deleting 2,4 of 5 → 3 pages (1,3,5) |
| 9 | Page Numbers | PDF → PDF | format `{n}`/`{total}`, size, position, start/end | out of range | `stamp::page_numbers` | AC: the text "k / N" is extracted from page k, and is absent outside the range |
| 10 | Reorder Pages | PDF → PDF | new order (drag) | invalid permutation | `pages::reorder` | AC: the order [3,1,2] is confirmed by the page texts |
| 11 | Rotate Pages | PDF → PDF | 90/180/270 per page | added to the existing /Rotate | `pages::rotate` | AC: the /Rotate values are as expected, (old+new) mod 360 |
| 12 | Extract Pages | PDF → PDF | page selection | empty selection is refused | `pages::extract` | AC: 2,4 → 2 pages with the right text |
| 13 | Crop | PDF → PDF | 0–45% per edge | edge mapping on rotated pages | `pages::crop` | AC: 10% crop → CropBox width/height is 80% |
| 14 | Header & Footer | PDF → PDF | header, footer text, `{n}`/`{total}`, size 8–48, page numbers | empty footer + page numbers → "Page {n} of {total}" | `stamp::header_footer` | AC: the header and footer text are extracted from every page |

## Convert (9)

| # | Tool | Input → Output | Options | Edge cases | Module | Acceptance criterion |
|---|---|---|---|---|---|---|
| 15 | Create PDF | images → PDF | page size (A4/Letter/image), orientation, margin, order, clean-up (document/grayscale/original colours) | EXIF orientation | `convert::images_to_pdf` (with page layout options) | AC: 2 images → 2 A4 pages, image proportions are kept |
| 16 | Image to PDF | JPG/PNG/WebP/BMP/GIF/TIFF → PDF | page size, orientation, margin | damaged image is an error, EXIF | `convert::images_to_pdf` | AC: JPEG is embedded directly as DCT; PNG transparency becomes an SMask |
| 17 | PDF to Image | PDF → PNG/JPG (ZIP) | format, DPI (36–600), quality (JPG), page selection | several pages → ZIP | `render::export_images` | AC: 3 pages → 3 images, size = page×DPI/72 |
| 18 | PDF to Word | PDF → DOCX | — | no text → error | `office::pdf_to_docx::convert` | AC: the DOCX opens (valid zip+XML), with text lines and page breaks |
| 19 | Word to PDF | DOCX → PDF | — | .doc is refused, 128 MB, 4000 entries, 16 MB of XML, no text | `office::docx::to_pdf` | AC: text, line breaks, tabs, table cell text and page breaks are kept; Turkish text can be extracted |
| 20 | Excel to PDF | XLSX, XLSM → PDF | — | .xls and encrypted files are refused, 200 visible sheets, 500,000 cells, 64 MB of cell text, 1000 pages, 16 MB of XML, hidden sheets, rows and columns, wide sheets, formulas without a saved result | `office::xlsx::to_pdf` | AC: each visible sheet starts on a new page; dates, currency and percentages appear as in the cell; every row of a long sheet is on exactly one page; tight columns and rows grow to fit their text; numbers are never cut; Turkish text can be extracted |
| 21 | PowerPoint to PDF | PPTX → PDF | — | 128 MB, 250 slides | `office::pptx::to_pdf` | AC: page size = slide proportions (16:9 → 960×540 pt); slide text can be extracted |
| 22 | Extract Text / OCR | PDF → TXT | text layer / OCR; OCR page limit | warning when there is no text | `ocr::text_layer`, `ocr::ocr` | AC: the text layer is right; OCR finds a Turkish word (e.g. "Çalışma") in an image-only PDF |
| 23 | Extract Images | PDF → images (ZIP) | — | no images | `images::extract` | AC: 2 embedded images → 2 files with the same pixel size |

## Optimize (6)

| # | Tool | Input → Output | Options | Edge cases | Module | Acceptance criterion |
|---|---|---|---|---|---|---|
| 24 | Compress PDF | PDF → PDF | light/balanced/strong; rasterize | the original is kept if the result is larger | `compress` | AC: a PDF with a large JPEG gets smaller, page count and text are kept |
| 25 | Flatten PDF | PDF → PDF | — | without a form, saved as it is | `flatten` | AC: no /AcroForm fields in the output, the field value is in the page text |
| 26 | Repair PDF | PDF → PDF | — | file that cannot be opened | `repair` | AC: a file with a broken xref is repaired and opens |
| 27 | Compare PDF | 2 PDFs → report | — | different page counts | `compare` | AC: the numbers of the differing pages are right, with a similarity percentage |
| 28 | Remove Blank Pages | PDF → PDF | threshold | all pages blank → error | `blank` | AC: 1 blank page is detected and removed |
| 29 | Batch Processing | N PDFs → ZIP | 13 operations | some files fail → `errors.txt`, all fail → error; files that need a password work only with "Remove password" | `batch` | AC: each of the 13 operations runs on 2 files, the ZIP holds the outputs and errors.txt if needed |

## Secure (7)

| # | Tool | Input → Output | Options | Edge cases | Module | Acceptance criterion |
|---|---|---|---|---|---|---|
| 30 | Verify Signatures | PDF → report | password | at most 32 signatures, 4 MB per signature | `signature` | AC: the RSA, P-256 and SHA-1 format test signatures are valid; invalid once 1 byte changes or other data is hidden in the signature gap |
| 31 | Protect PDF | PDF → encrypted PDF | password (≥4) | empty/blank password is refused | `security::protect` | AC: does not open without the password, opens with the right one, same content |
| 32 | Unlock PDF | encrypted PDF → PDF | password | wrong password → error | `security::unlock` | AC: a wrong password is refused; the right one gives an output without /Encrypt |
| 33 | Document Info | PDF → PDF | title, author, subject, keywords, creator, producer; clear all | Turkish characters | `metadata` | AC: a Turkish title is written and read back |
| 34 | Remove Hidden Info | PDF → PDF | — | XMP, Info, catalog actions | `clean::remove_hidden_info` | AC: no Info; no /Metadata, /OpenAction, /AA or /ViewerPreferences in the catalog (document JavaScript and embedded files are removed by Clean Up) |
| 35 | Remove Comments | PDF → PDF | — | widgets are kept | `clean::remove_annotations` | AC: no annotations other than widgets remain, form fields stay |
| 36 | Clean Up | PDF → PDF | — | — | `clean::sanitize` | AC: 34 and 35 together; also no document JavaScript, embedded files or form field actions |

## Create (3)

| # | Tool | Input → Output | Options | Edge cases | Module | Acceptance criterion |
|---|---|---|---|---|---|---|
| 37 | Invoice | form → PDF | sender/recipient, items, currency, tax, notes, logo, due date | many items → several pages | `business` | AC: the sums are right (subtotal, tax, total), Turkish text can be extracted |
| 38 | Receipt | form → PDF | + payment method, payment date | — | `business` | AC: the title "Receipt" and the amount paid |
| 39 | Quote | form → PDF | + valid-until date | — | `business` | AC: the title "Quote" and the validity date |
