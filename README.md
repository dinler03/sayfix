English | [Türkçe](README.tr.md)

# Sayfix

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later" align="middle"></a>
  <a href="https://github.com/dinler03/sayfix/actions/workflows/build.yml"><img src="https://github.com/dinler03/sayfix/actions/workflows/build.yml/badge.svg" alt="Build and test" align="middle"></a>
  <a href="https://github.com/dinler03/sayfix/releases/latest/download/sayfix-windows-x64.exe"><img src="docs/buttons/download-windows-en.svg" alt="Download for Windows" height="40" align="middle"></a>
  <a href="https://github.com/dinler03/sayfix/releases/latest/download/sayfix-linux-x64"><img src="docs/buttons/download-linux-en.svg" alt="Download for Linux" height="40" align="middle"></a>
</p>

**PDF tools that stay private on your computer.** Sayfix is a desktop PDF application for Windows and Linux. It is a single file, works completely offline, and has an English and Turkish interface.

![Sayfix home screen with the 39 tools in five categories](docs/screenshots/en/home-light.png)

## Screenshots

| | |
|---|---|
| ![Home screen, dark theme](docs/screenshots/en/home-dark.png)<br>Home screen, dark theme | ![PDF viewer](docs/screenshots/en/viewer.png)<br>PDF viewer |
| ![Merge PDF](docs/screenshots/en/merge.png)<br>Merge PDF | ![Compress PDF result](docs/screenshots/en/compress.png)<br>Compress PDF result |
| ![Excel to PDF](docs/screenshots/en/excel-to-pdf.png)<br>Excel to PDF | ![PDF made from an Excel workbook](docs/screenshots/en/excel-result.png)<br>The PDF made from the workbook |
| ![Edit PDF](docs/screenshots/en/edit.png)<br>Edit PDF | ![Make Fillable](docs/screenshots/en/make-fillable.png)<br>Fillable form with detected fields |
| ![Invoice](docs/screenshots/en/invoice.png)<br>Invoice | ![Settings](docs/screenshots/en/settings.png)<br>Settings |

## Privacy

- No file or data leaves your computer. The application does not connect to the internet and sends no telemetry.
- JavaScript inside PDFs never runs (PDFium is built without V8). Links are not opened automatically.
- Passwords are not written to disk or logs.
- The output history keeps only the file's location, size, tool and time. It holds at most 50 entries, and you can turn it off or clear it in Settings.
- The locations of the last 12 PDFs you opened or added to a tool are kept for the "Recent files" list. Clear them in Settings > Recent files and tools.
- Settings, the output history, the recent files and tools, the last folder used and your trusted certificates are in `~/.config/sayfix` or `%APPDATA%\Sayfix`.

## Tools (39)

| Category | Tools |
|---|---|
| Edit (14) | View PDF, Merge PDF, Split PDF, Edit PDF, Make Fillable, Sign PDF, Watermark, Delete Pages, Page Numbers, Reorder Pages, Rotate Pages, Extract Pages, Crop, Header & Footer |
| Convert (9) | Create PDF, Image to PDF, PDF to Image, PDF to Word, Word to PDF, Excel to PDF, PowerPoint to PDF, Extract Text / OCR, Extract Images |
| Optimize (6) | Compress PDF, Flatten PDF, Repair PDF, Compare PDF, Remove Blank Pages, Batch Processing |
| Secure (7) | Verify Signatures, Protect PDF, Unlock PDF, Document Info, Remove Hidden Info, Remove Comments, Clean Up |
| Create (3) | Invoice, Receipt, Quote |

- Extract Text reads the text layer or uses OCR (Turkish and English). OCR reads the first 10 pages unless you raise "Pages to read".
- Protect encrypts with AES-256.
- Batch Processing runs any of 13 operations on many files and saves the results as a ZIP file.
- Edit PDF can also redact: the marked content is removed from the file, not just covered.

The full feature list with acceptance criteria is in [docs/FEATURES.md](docs/FEATURES.md). Architecture and development rules are in [CONTRIBUTING.md](CONTRIBUTING.md). Changes in each version are in [CHANGELOG.md](CHANGELOG.md). To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Known limits

- **Word → PDF:** Text, line breaks, tabs, tables (cell text and borders), page breaks, bold text, font size, colour and alignment are kept. Original fonts (Noto Sans is used instead), italics, images, text boxes, headers, footers and footnotes are not. Numbered lists get bullets instead of numbers.
- **Excel → PDF:**
  - Kept: cell values with their number and date formats, column widths and row heights (enlarged where the text needs more room), merged cells, fills, borders, bold text, font size, colour, alignment, print area and page breaks.
  - Not kept: original fonts (Noto Sans is used instead), italics, charts, pictures, conditional formatting, table styles, comments, headers, footers and repeated title rows.
  - Very long text in one cell is cut where Excel's largest row height ends.
  - Macro workbooks (.xlsm) open too, but macros never run.
  - Formulas are not calculated; the last saved result is shown. Old .xls files and workbooks with an opening password cannot be read.
  - Decimal separators and month names follow the interface language.
- **PowerPoint → PDF:** Pages use the slide's own aspect ratio. Text, shapes, pictures (PNG/JPEG/GIF/BMP/TIFF/WebP), tables (text and grid lines), plain backgrounds and template decorations are drawn. Shapes other than ellipses and lines become rectangles. Theme fonts, fills and outlines that come only from a shape's theme style, italics, table cell fills, gradient fills, rotation, charts, SmartArt, EMF/WMF pictures, notes and animations are not drawn.
- **PDF → Word:** Only text is transferred (one paragraph per line, page breaks kept). Layout and images are not.
- **Editing existing text:** The selected line is covered with a box in the background colour and the new text is written on top. The old text stays hidden in the file, so a text search can still find it. To remove text for good, use Redact.
- **Redaction:** Pages with marks become images, so the file grows and those pages are less sharp when zoomed in. The rest of the page stays searchable through OCR, which can make mistakes. Bookmarks and document properties are not changed.
- **Password-protected PDFs:** You can work on them after entering the password, but the changed file is saved without a password. Use Protect PDF to set one again.
- **Crop:** The cut edges are only hidden. Their content stays in the file and another program can show it again. To remove content for good, use Redact.
- **Selecting text in the viewer:** Scanned pages have no text layer, so nothing can be selected there. The viewer does not enforce a PDF's "copying not allowed" setting.
- **Sign PDF:** Adds a visible signature that you draw, type or load as an image. It is not a certificate-based digital signature.
- **Signature verification:**
  - The trust chain is checked against the root certificates you add in Settings.
  - Revocation (CRL/OCSP) is not checked, because the application is offline.
  - Timestamps are not verified.
  - RSA (PKCS#1 v1.5) and ECDSA P-256/P-384 signatures are supported. A signature with another algorithm, such as RSA-PSS, is shown as invalid even if it is intact.
- **Field detection:** Suggestions come from lines, boxes and "Label:" texts. Review every suggestion.
- **Compare PDF:** Only the text of the pages is compared. Changes in images or layout are not reported.
- **File size:** Files larger than 1 GB cannot be opened. For Office files the limit is 128 MB.

## Download

These links always point to the latest version. There is one file per platform:

- [`sayfix-linux-x64`](https://github.com/dinler03/sayfix/releases/latest/download/sayfix-linux-x64): needs glibc 2.35 or newer (for example Ubuntu 22.04). The only other library it is linked to is libgcc_s, which every desktop Linux has. It also needs a desktop with OpenGL, and an XDG desktop portal (or zenity) for the file dialogs. X11 and Wayland are supported. Make it executable and open it: `chmod +x sayfix-linux-x64 && ./sayfix-linux-x64`.
- [`sayfix-windows-x64.exe`](https://github.com/dinler03/sayfix/releases/latest/download/sayfix-windows-x64.exe): needs no installation. The file is not digitally signed, so Windows may show a warning.
- [`SHA256SUMS.txt`](https://github.com/dinler03/sayfix/releases/latest/download/SHA256SUMS.txt): checksums of both files.

The changes in each version are in [CHANGELOG.md](CHANGELOG.md).

The PDFium library and the OCR models are embedded in the file. They are unpacked to the user's cache folder (`~/.cache/sayfix` or `%LOCALAPPDATA%\Sayfix`) when they are first needed. The SHA-256 sum of PDFium is checked before every load.

To open a PDF from the command line: `./sayfix-linux-x64 file.pdf` or `.\sayfix-windows-x64.exe file.pdf`. On Linux, `--version` prints the version and `--help` a short help text.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl+O | Open or add a file |
| Ctrl+K or Ctrl+F | Search tools |
| Ctrl+, | Settings |
| Esc | Back to the tools |
| Ctrl+Enter | Run the tool (not in Edit PDF, Make Fillable and Sign PDF) |
| Ctrl+S | Save the result, if it is a single file |
| Ctrl+P | Print (viewer) |
| Ctrl + / Ctrl − or Ctrl + mouse wheel | Zoom in and out (viewer) |
| PgUp / PgDn, ← / →, Home / End | Move between pages (viewer) |
| Ctrl+A / Ctrl+C | Select all text / copy the selection (viewer) |
| Ctrl+Z / Ctrl+Y | Undo / redo (editors) |
| Del or Backspace | Delete the selected item (editors) |
| Arrow keys | Move the selected item (editors); with Shift, by 10 pt |

Printing:

- **Linux:** sends the file to the default printer with the CUPS `lp` command.
- **Windows:** uses the system print dialog (GDI).

## Building from source

You need stable Rust (edition 2024), a C/C++ compiler, **CMake** (for Tesseract) and an internet connection. The connection is used only **while building**, to download the PDFium binaries, the Tesseract sources and the OCR models. The system packages for Debian and Ubuntu are listed in [CONTRIBUTING.md](CONTRIBUTING.md#setup).

```bash
./scripts/fetch-pdfium.sh              # pinned PDFium binaries, checked with SHA-256
cargo test --workspace                 # all tests
cargo run -p sayfix                    # development build
./scripts/build-release.sh             # dist/sayfix-linux-x64 (static C++ runtime)
./scripts/build-release.sh --windows   # dist/sayfix-windows-x64.exe, cross-compiled with MinGW
```

- **Windows from Linux:** first install MinGW with `sudo apt install g++-mingw-w64-x86-64` and the Rust target with `rustup target add x86_64-pc-windows-gnu`.
- **Quick build without OCR:** `cargo build -p sayfix --no-default-features`
- **On Windows (MSVC), in Git Bash:** run `./scripts/fetch-pdfium.sh` first, then `RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p sayfix`. [The CI workflow](.github/workflows/build.yml) uses the same settings.
- **Checks:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo deny check`, `cargo audit --deny unsound --deny yanked`

## Architecture

- `core/` (`sayfix-core`): PDF operations, independent of the interface.
  - PDF structure: lopdf
  - Rendering and text: PDFium (pdfium-render)
  - OCR: Tesseract (tesseract-rs)
  - Office files: own parsers
  - Font embedding: Noto Sans
- `app/` (`sayfix`): the egui/eframe interface.
  - Long operations run on a background thread, with progress and cancelling.
  - Output goes to a temporary file first and is then moved into place.
  - Input files are never overwritten.

## License

Copyright (C) 2026 dinler03

Sayfix is free software, licensed under **GPL-3.0-or-later** (GNU General Public License, version 3 or later). The full text is in [LICENSE](LICENSE).

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the license text for details.

- List of third-party components: [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)
- Full license texts and copyright notices: [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)
- In the application: Settings > About > Show licenses, or the About button in the top bar
