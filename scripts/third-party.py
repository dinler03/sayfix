#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""Writes THIRD_PARTY_LICENSES.md (the list) and THIRD_PARTY_NOTICES.txt (the
full license texts, embedded in the application): Rust crates linked into the
sayfix executable (normal dependencies, Linux and Windows) plus bundled native
components, fonts and data.

Texts come from the crate sources, vendor/pdfium (scripts/fetch-pdfium.sh) and
licenses/upstream (texts that the published packages leave out). The script
fails if a component has no license text."""
import html, json, pathlib, re, subprocess, sys

def deps_for(target):
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--filter-platform", target]))
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = next(p["id"] for p in meta["packages"] if p["name"] == "sayfix")
    seen, stack = set(), [root]
    while stack:
        cur = stack.pop()
        if cur in seen:
            continue
        seen.add(cur)
        for d in nodes[cur]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                stack.append(d["pkg"])
    return {(pkgs[i]["name"], pkgs[i]["version"], pkgs[i].get("license") or "see crate", pkgs[i].get("repository") or "", pkgs[i]["manifest_path"]) for i in seen if pkgs[i]["name"] not in ("sayfix", "sayfix-core")}

crates = deps_for("x86_64-unknown-linux-gnu") | deps_for("x86_64-pc-windows-msvc")
out = ["# Third-party licenses", "",
"Sayfix itself is licensed under GPL-3.0-or-later (see `LICENSE`); the components below keep their own licenses. Their full license texts and copyright notices are in `THIRD_PARTY_NOTICES.txt`, which the application also shows under Settings > About > Show licenses.", "",
"## Bundled native components, fonts and data", "",
"| Component | Version | License | Where |", "|---|---|---|---|",
"| PDFium (bblanchon/pdfium-binaries) | chromium/8230 | BSD-3-Clause / Apache-2.0 (PDFium) with third-party notices in `vendor/pdfium/*/LICENSE` | embedded in the executable, unpacked to the user cache |",
"| Tesseract OCR | 5.x via tesseract-rs 0.6.1 | Apache-2.0 | statically linked |",
"| Leptonica | via tesseract-rs | BSD-2-Clause | statically linked |",
"| tessdata_fast `eng`, `tur` | pinned by tesseract-rs | Apache-2.0 | embedded |",
"| Noto Sans Regular/Bold | system copy, 2020 | SIL OFL 1.1 (`assets/fonts/OFL.txt`) | embedded; subsets embedded in generated PDFs |",
"| Bricolage Grotesque 800 (Latin, Latin-ext) | Fontsource | SIL OFL 1.1 (`assets/fonts/ui/Bricolage-OFL.txt`) | embedded (UI headings) |",
"| Atkinson Hyperlegible Next 400/700 (Latin, Latin-ext) | Fontsource | SIL OFL 1.1 (`assets/fonts/ui/Atkinson-OFL.txt`) | embedded (UI text) |",
"| DejaVu Sans | 2.37 | Bitstream Vera license + public domain changes (`assets/fonts/DejaVu-LICENSE.txt`) | embedded (UI symbols) |",
"| egui default fonts: Ubuntu Light, Hack, Noto Emoji, emoji-icon-font | from epaint_default_fonts 0.38 | Ubuntu Font Licence 1.0, MIT/Bitstream Vera, SIL OFL 1.1, MIT | embedded (UI) |",
"| Rust standard library | toolchain | MIT OR Apache-2.0, with third-party notices | statically linked |",
"| MinGW-w64 runtime, winpthreads | toolchain | Public domain, MIT, BSD and others (`licenses/upstream/mingw-w64-COPYRIGHT.txt`) | statically linked in the MinGW Windows build |",
"| GNU C++ runtime (libstdc++), libgcc | toolchain | GPL-3.0 with GCC Runtime Library Exception | statically linked in the Linux build and the MinGW Windows build (permitted by the exception) |",
"", "## Rust crates", "",
"Crates linked into the executable (build-only tools such as the downloader used by tesseract-rs at build time are not included). Where a crate offers several licenses (`A OR B`), Sayfix uses it under the permissive option (e.g. `self_cell`: Apache-2.0).", "",
"| Crate | Version | License |", "|---|---|---|"]
for name, ver, lic, repo, _ in sorted(crates):
    out.append(f"| {name} | {ver} | {lic} |")
open("THIRD_PARTY_LICENSES.md", "w").write("\n".join(out) + "\n")

UP = pathlib.Path("licenses/upstream")
PDFIUM = pathlib.Path("vendor/pdfium/linux-x64")
FONTS = pathlib.Path("assets/fonts")
APACHE = UP / "egui-LICENSE-APACHE.txt"
EGUI = [UP / "egui-LICENSE-MIT.txt", APACHE]
# Published without a license file; texts taken from the crate's repository.
MISSING = {
    "accesskit": sorted(UP.glob("accesskit-*")),
    "alloc-stdlib": [UP / "alloc-stdlib-LICENSE.txt"],
    "clipboard-win": [UP / "clipboard-win-LICENSE.txt"],
    "cms": [APACHE],  # used under Apache-2.0
    "pdfium-render": [APACHE],  # ships only a pointer; used under Apache-2.0
    "profiling": [UP / "profiling-LICENSE-MIT.txt"],
    **{c: EGUI for c in ("ecolor", "eframe", "egui", "egui-wgpu", "egui-winit", "egui_glow", "emath", "epaint", "epaint_default_fonts")},
}
IS_LICENSE = re.compile(r"(?i)(un)?licen[sc]e|copying|copyright|notice|ofl|ufl")

def crate_files(name, manifest):
    root = pathlib.Path(manifest).parent
    files = [f for f in sorted(root.rglob("*")) if f.is_file() and IS_LICENSE.match(f.name) and f.suffix.lower() not in (".rs", ".html", ".toml", ".json", ".py") and not {"tests", "benches", "examples"} & set(f.relative_to(root).parts)]
    if name == "epaint_default_fonts":
        files += sorted((root / "fonts").glob("*.txt"))
    # Dual-licensed crates are used under the permissive option.
    files = [f for f in files if "gpl" not in f.name.lower()]
    return list(dict.fromkeys(files + MISSING.get(name, [])))

parts = [
    ("PDFium", "https://pdfium.googlesource.com/pdfium/", [PDFIUM / "LICENSE", *sorted((PDFIUM / "licenses").iterdir())]),
    ("Tesseract OCR and tessdata_fast", "https://github.com/tesseract-ocr", [UP / "tesseract-LICENSE.txt"]),
    ("Leptonica", "https://github.com/DanBloomberg/leptonica", [UP / "leptonica-LICENSE.txt"]),
    ("Noto Sans", "https://github.com/notofonts", [FONTS / "OFL.txt"]),
    ("Bricolage Grotesque", "https://github.com/ateliertriay/bricolage", [FONTS / "ui/Bricolage-OFL.txt"]),
    ("Atkinson Hyperlegible Next", "https://github.com/googlefonts/atkinson-hyperlegible-next", [FONTS / "ui/Atkinson-OFL.txt"]),
    ("DejaVu Sans", "https://dejavu-fonts.github.io/", [FONTS / "DejaVu-LICENSE.txt"]),
    ("Rust standard library", "https://github.com/rust-lang/rust", [UP / "rust-std-COPYRIGHT.txt", *EGUI[1:]]),
    ("GNU C++ runtime, libgcc (GPL-3.0 with this exception; GPL text in LICENSE)", "https://gcc.gnu.org/", [UP / "GCC-exception-3.1.txt"]),
    ("MinGW-w64 runtime, winpthreads (Windows build)", "https://www.mingw-w64.org/", [UP / "mingw-w64-COPYRIGHT.txt"]),
]
parts += [(f"{name} {ver} ({lic})", repo or f"https://crates.io/crates/{name}", crate_files(name, manifest)) for name, ver, lic, repo, manifest in sorted(crates)]

FULL_TEXT = ("permission is hereby granted", "redistribution and use", "1. definitions", "permission to use, copy", "permission is granted", "free and unencumbered", "gcc runtime library exception")

APACHE_TERMS = re.compile(r"TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION.*?END OF TERMS AND CONDITIONS", re.S)

def html_to_text(page):
    """Plain text of a license page; later copies of identical Apache-2.0 terms become a reference."""
    page = re.sub(r"(?s)<(style|script|title)[^>]*>.*?</\1>", "", page)
    page = html.unescape(re.sub(r"<[^>]+>", "", re.sub(r"<li[^>]*>", "- ", page)))
    seen = set()
    def once(match):
        key = " ".join(match.group().split())
        if key in seen:
            return "[Terms and conditions of the Apache License 2.0, identical to the text above.]"
        seen.add(key)
        return match.group()
    return re.sub(r"\n\s*\n+", "\n\n", APACHE_TERMS.sub(once, page))

def read(path):
    raw = path.read_bytes()
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = raw.decode("latin-1")
    if path.suffix.lower() == ".html":
        text = html_to_text(text)
    return text.replace("\r\n", "\n").replace("\f", "\n").expandtabs(4).strip("\n")

texts = {}  # normalized text -> (text, users)
for label, _, files in parts:
    if not any(k in " ".join(read(f).lower().split()) for f in files for k in FULL_TEXT):
        sys.exit(f"no full license text for {label}; add it to licenses/upstream")
    for f in files:
        text = read(f)
        key = " ".join(text.split())
        if not key:
            sys.exit(f"empty license text: {f}")
        users = texts.setdefault(key, (text, []))[1]
        if label not in users:
            users.append(label)

rule = "=" * 78
notes = ["Sayfix - third-party notices", "",
"Sayfix itself: Copyright (C) 2026 dinler03, GPL-3.0-or-later (see LICENSE).",
"The components below are part of the Sayfix executable or its source and keep",
"their own licenses. Generated by scripts/third-party.py.", "",
"COMPONENTS AND WHERE TO GET THEIR SOURCE", ""]
notes += [f"- {label}\n  {url}" for label, url, _ in parts]
for text, users in texts.values():
    notes += ["", rule, "Applies to:", *(f"- {u}" for u in users), rule, "", text]
pathlib.Path("THIRD_PARTY_NOTICES.txt").write_text("\n".join(notes) + "\n", encoding="utf-8")
print(len(crates), "crates,", len(parts), "components,", len(texts), "license texts")
