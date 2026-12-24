English | [Türkçe](CHANGELOG.tr.md)

# Changelog

Notable changes in each version of Sayfix. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.3] - 2026-12-24

### Changed

- All dependencies updated to their latest compatible versions, including the interface (egui 0.38.1) and the PDF engine (PDFium 8230).
- Release files are now checked before publishing: the Linux file is built on Ubuntu 22.04 LTS and needs at most glibc 2.35, and the Windows file needs no Visual C++ runtime.

## [0.1.2] - 2026-12-17

### Added

- About button in the top bar: version, license and the address of the project page, with a button that opens it in the browser. Settings show the same. Sayfix itself still makes no connection.

## [0.1.1] - 2026-12-17

### Added

- Excel to PDF: converts `.xlsx` workbooks with their number formats, colours, borders and merged cells.

## [0.1.0] - 2026-12-17

First version.

### Added

- 38 PDF tools in five groups: Edit (14), Convert (8), Optimize (6), Secure (7) and Create (3). The full list is in [docs/FEATURES.md](docs/FEATURES.md).
- PDF viewer with thumbnails, zoom, text selection and printing.
- Redaction that removes the marked content from the file.
- OCR in Turkish and English, with the models embedded.
- Offline signature verification against root certificates that you add.
- English and Turkish interface, light and dark themes.
- Single-file programs for Linux and Windows (x64).

### Known limits

- The Windows version has not been tested by running it yet.
- Other limits are listed in the [README](README.md#known-limits).

[Unreleased]: https://github.com/dinler03/sayfix/compare/v0.1.3...HEAD
[0.1.3]: https://github.com/dinler03/sayfix/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/dinler03/sayfix/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/dinler03/sayfix/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/dinler03/sayfix/releases/tag/v0.1.0
