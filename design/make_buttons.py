#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""Generates the download buttons of the README files as SVG.

Same look as the application's main buttons: a pill in a category colour with
ink text and border, and a white disc with a download arrow."""
import pathlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "docs" / "buttons"
INK, PAPER, RING = "#15172B", "#FFFFFF", "#FFFFFF"
FONT = "'Segoe UI',-apple-system,'Noto Sans','DejaVu Sans',Helvetica,Arial,sans-serif"
# name: (colour, text, width of the text)
BUTTONS = {
    "windows-en": ("#4D82FF", "Download for Windows", 174),
    "linux-en": ("#FFB224", "Download for Linux", 149),
    "windows-tr": ("#4D82FF", "Windows için indir", 136),
    "linux-tr": ("#FFB224", "Linux için indir", 112),
}


def button(color, text, length):
    width = length + 60
    line = f'fill="none" stroke="{INK}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="40" viewBox="0 0 {width} 40" role="img" aria-label="{text}">'
        # The light ring keeps the ink border visible on dark pages.
        f'<rect x="0.5" y="0.5" width="{width - 1}" height="39" rx="19.5" fill="{RING}" fill-opacity="0.9"/>'
        f'<rect x="2" y="2" width="{width - 4}" height="36" rx="18" fill="{color}" stroke="{INK}" stroke-width="2"/>'
        f'<circle cx="21" cy="20" r="11" fill="{PAPER}" stroke="{INK}" stroke-width="2"/>'
        f'<path d="M21 14V22M17.5 19L21 22.5L24.5 19M16.5 26H25.5" {line}/>'
        f'<text x="40" y="25" font-family="{FONT}" font-size="15" font-weight="700" fill="{INK}" textLength="{length}" lengthAdjust="spacingAndGlyphs">{text}</text>'
        "</svg>\n"
    )


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for name, values in BUTTONS.items():
        (OUT / f"download-{name}.svg").write_text(button(*values), encoding="utf-8")
    print(len(BUTTONS), "buttons")
