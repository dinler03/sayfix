#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""Generates the Sayfix icon set (39 tools + app icon) as SVG.

Grid 24x24. Every tool icon = category-coloured tile (r=6) + ink glyph
(stroke 1.6, round joins) with white paper shapes. Pages always carry the
folded top-right corner, Sayfix's signature."""
import os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "icons")
INK = "#15172B"; PAPER = "#FFFFFF"
CAT = {"edit": "#4D82FF", "convert": "#FFB224", "optimize": "#27C795", "secure": "#A586FF", "create": "#FF6B8E"}
SW = 1.6
A = f'stroke="{INK}" stroke-width="{SW}" stroke-linejoin="round" stroke-linecap="round"'

def page(x, y, w, h, f=3, fill=PAPER, dash=False):
    d = f"M{x} {y}H{x+w-f}L{x+w} {y+f}V{y+h}H{x}Z"
    extra = ' stroke-dasharray="2 1.6"' if dash else ""
    fold = f'<path d="M{x+w-f} {y}V{y+f}H{x+w}" fill="none" {A}/>' if not dash else ""
    return f'<path d="{d}" fill="{fill}" {A}{extra}/>' + fold

def line(x1, y1, x2, y2, w=SW, c=INK):
    return f'<path d="M{x1} {y1}L{x2} {y2}" stroke="{c}" stroke-width="{w}" stroke-linecap="round"/>'

def p(d, fill="none"):
    return f'<path d="{d}" fill="{fill}" {A}/>'

def arrow_r(x, y, l=4):  # small right arrow centred at y
    return p(f"M{x} {y}H{x+l}") + p(f"M{x+l-1.6} {y-1.6}L{x+l} {y}L{x+l-1.6} {y+1.6}")

def picture(x, y, w, h):
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="1" fill="{PAPER}" {A}/>'
            + p(f"M{x+0.8} {y+h-1}L{x+w*0.4} {y+h*0.45}L{x+w*0.65} {y+h*0.75}L{x+w*0.78} {y+h*0.6}L{x+w-0.8} {y+h-1}")
            + f'<circle cx="{x+w*0.72}" cy="{y+h*0.3}" r="1" fill="{INK}"/>')

def doc(x, y, w, h):  # word-processor document: rounded, no fold, text lines
    s = f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="1.2" fill="{PAPER}" {A}/>'
    for i in range(3):
        yy = y + 2.6 + i * 2.6
        s += line(x + 1.8, yy, x + w - (1.8 if i < 2 else 3.6), yy, 1.3)
    return s

def sheet(x, y, w, h):  # spreadsheet: head row and grid
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="1.2" fill="{PAPER}" {A}/>'
            + f'<rect x="{x}" y="{y}" width="{w}" height="3.2" rx="1.2" fill="{INK}"/>'
            + line(x + w * 0.42, y + 3.2, x + w * 0.42, y + h, 1.2)
            + line(x, y + (h + 3.2) / 2, x + w, y + (h + 3.2) / 2, 1.2))

def slide(x, y, w, h):
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="1" fill="{PAPER}" {A}/>'
            + p(f"M{x+w/2} {y+h}V{y+h+2}") + p(f"M{x+w/2-2} {y+h+2}H{x+w/2+2}")
            + f'<path d="M{x+w/2-1.2} {y+h/2-1.6}L{x+w/2+1.8} {y+h/2}L{x+w/2-1.2} {y+h/2+1.6}Z" fill="{INK}"/>')

def lock(open_=False):
    shackle = "M8.5 11V8.5a3.5 3.5 0 0 1 7 0V11" if not open_ else "M8.5 11V8.5a3.5 3.5 0 0 1 6.6-1.6"
    return (p(shackle) + f'<rect x="6.5" y="11" width="11" height="8" rx="1.6" fill="{PAPER}" {A}/>'
            + f'<circle cx="12" cy="14.6" r="1.2" fill="{INK}"/>' + line(12, 15.4, 12, 16.8))

def eye(hidden=False):
    s = p("M4 12C7 7.2 17 7.2 20 12C17 16.8 7 16.8 4 12Z", PAPER) + f'<circle cx="12" cy="12" r="2.4" fill="{INK}"/>'
    if hidden:
        s += line(5.5, 18.5, 18.5, 5.5, 2.4, PAPER) + line(5.5, 18.5, 18.5, 5.5)
    return s

G = {
 # ---- Edit
 "view": ("edit", eye()),
 "merge": ("edit", page(4, 4, 9, 12) + page(9.5, 8, 9, 12) + line(14, 14, 14, 17.4) + line(12.3, 15.7, 15.7, 15.7)),
 "split": ("edit", page(6, 3.5, 12, 7, f=2.5) + p("M6 14.5H18V20.5H6Z", PAPER) + p("M4 12H6M8 12H10M14 12H16M18 12H20")),
 "edit": ("edit", page(5, 4, 11, 15) + p("M11 17.5L12 14.5L18.5 8L20.5 10L14 16.5Z", INK) + line(7.5, 9, 11.5, 9, 1.3) + line(7.5, 11.5, 10, 11.5, 1.3)),
 "make-fillable": ("edit", page(5, 3.5, 14, 17) + f'<rect x="7.5" y="8" width="9" height="3" rx="0.6" fill="{PAPER}" {A}/>' + f'<rect x="7.5" y="13.5" width="3" height="3" rx="0.6" fill="{INK}" {A}/>' + line(12, 15, 16, 15, 1.3)),
 "sign": ("edit", p("M4 15.5C5.5 11 7 9 8 10.5C9 12 7.5 16.5 9.5 16C11.5 15.5 12 11 13.5 12C15 13 14 16 16 15.5C17 15.3 18 14 20 14") + line(4.5, 19, 19.5, 19, 1.3) + p("M5 5.5L7.5 8M7.5 5.5L5 8")),
 "watermark": ("edit", page(5, 3.5, 14, 17) + p("M12 7.5C12 7.5 8.6 11.6 8.6 14A3.4 3.4 0 0 0 15.4 14C15.4 11.6 12 7.5 12 7.5Z", INK)),
 "delete-pages": ("edit", page(5, 3.5, 14, 17) + line(9, 10, 15, 16, 2.2) + line(15, 10, 9, 16, 2.2)),
 "page-numbers": ("edit", page(5, 3.5, 14, 17) + p("M10.2 10L9.4 17M13.6 10L12.8 17M8.6 12.2H15M8.2 14.8H14.6")),
 "reorder": ("edit", f'<rect x="4" y="5" width="10" height="3.2" rx="1" fill="{PAPER}" {A}/><rect x="4" y="10.4" width="10" height="3.2" rx="1" fill="{INK}" {A}/><rect x="4" y="15.8" width="10" height="3.2" rx="1" fill="{PAPER}" {A}/>' + p("M18 5.5V18.5M15.8 7.7L18 5.5L20.2 7.7M15.8 16.3L18 18.5L20.2 16.3")),
 "rotate": ("edit", f'<g transform="rotate(-14 11 13)">{page(6.5, 7, 9, 12, f=2.6)}</g>' + p("M14 4.2A6.5 6.5 0 0 1 20 10.5") + p("M20.8 8.2L20 10.6L17.7 9.6")),
 "extract-pages": ("edit", page(4, 4, 11, 15, dash=False) + f'<rect x="6.5" y="8" width="6" height="7" rx="0.6" fill="none" stroke="{INK}" stroke-width="1.2" stroke-dasharray="1.6 1.2"/>' + page(13, 9.5, 7, 9, f=2.2) + p("M10 6.5L13.8 3.5M11.6 3.4H13.8V5.6")),
 "crop": ("edit", p("M7.5 3.5V16.5H20.5") + p("M3.5 7.5H16.5V20.5") + f'<rect x="9.5" y="9.5" width="5" height="5" fill="{PAPER}" {A}/>'),
 "header-footer": ("edit", page(5, 3.5, 14, 17) + f'<rect x="7.3" y="6.3" width="7.5" height="2.4" rx="0.6" fill="{INK}"/><rect x="7.3" y="16.2" width="9.4" height="2.4" rx="0.6" fill="{INK}"/>' + line(7.3, 12, 16.7, 12, 1.2)),
 # ---- Convert
 "make-pdf": ("convert", p("M3.5 7.5V4.5A1 1 0 0 1 4.5 3.5H7.5M16.5 3.5H19.5A1 1 0 0 1 20.5 4.5V7.5M20.5 16.5V19.5A1 1 0 0 1 19.5 20.5H16.5M7.5 20.5H4.5A1 1 0 0 1 3.5 19.5V16.5") + page(7.5, 6.5, 9, 11, f=2.6) + line(9.6, 11, 14.2, 11, 1.2) + line(9.6, 13.6, 13, 13.6, 1.2)),
 "image-to-pdf": ("convert", picture(2.8, 5.5, 8.4, 7) + arrow_r(9.6, 15.5, 3.4) + page(13.4, 7.5, 7.8, 11, f=2.4)),
 "pdf-to-image": ("convert", page(2.8, 5.5, 7.8, 11, f=2.4) + arrow_r(9.6, 15.5, 3.4) + picture(12.8, 9.5, 8.4, 7)),
 "pdf-to-word": ("convert", page(2.8, 5, 7.6, 10.5, f=2.4) + arrow_r(9.4, 16, 3.4) + doc(12.6, 8.5, 8.6, 10.5)),
 "word-to-pdf": ("convert", doc(2.8, 5, 8.6, 10.5) + arrow_r(9.8, 16.4, 3.2) + page(13.4, 8.5, 7.8, 10.5, f=2.4)),
 "excel-to-pdf": ("convert", sheet(2.6, 5, 9.2, 10) + arrow_r(9.8, 17.4, 3.2) + page(13.4, 8.5, 7.8, 10.5, f=2.4)),
 "powerpoint-to-pdf": ("convert", slide(2.5, 4.5, 10, 6.5) + arrow_r(9.2, 17, 3.4) + page(13.4, 8.5, 7.8, 10.5, f=2.4)),
 "extract-text": ("convert", p("M3.5 7.5V4.5A1 1 0 0 1 4.5 3.5H7.5M16.5 3.5H19.5A1 1 0 0 1 20.5 4.5V7.5M20.5 16.5V19.5A1 1 0 0 1 19.5 20.5H16.5M7.5 20.5H4.5A1 1 0 0 1 3.5 19.5V16.5") + line(7.5, 8, 16.5, 8, 2.4) + line(12, 8, 12, 17, 2.4)),
 "extract-images": ("convert", page(3.5, 5, 11, 15) + picture(11, 3.2, 9.5, 7.6) + p("M8 15.5L11 12.5M9 12.3H11.2V14.5")),
 # ---- Optimize
 "compress": ("optimize", page(8, 4, 8, 16, f=2.4) + p("M2.8 12H6.4M4.8 10.2L6.6 12L4.8 13.8M21.2 12H17.6M19.2 10.2L17.4 12L19.2 13.8")),
 "flatten": ("optimize", p("M12 3.8L19.5 7.5L12 11.2L4.5 7.5Z", PAPER) + p("M4.5 11L12 14.7L19.5 11") + f'<rect x="4.5" y="17.2" width="15" height="3" rx="1" fill="{INK}"/>'),
 "repair": ("optimize", page(4, 3.5, 12, 16) + p("M19.6 12.6A3.2 3.2 0 0 1 15.8 16.4L11.7 20.5A1.5 1.5 0 0 1 9.6 18.4L13.7 14.3A3.2 3.2 0 0 1 17.5 10.5L15.8 12.2L16.6 13.6L18 14.4Z", INK)),
 "compare": ("optimize", page(2.8, 4.5, 8, 11.5, f=2.4) + page(13.2, 8, 8, 11.5, f=2.4) + p("M5 19.5H9.5M8 18L9.6 19.5L8 21M19 3H14.5M16 1.5L14.4 3L16 4.5")),
 "remove-blank": ("optimize", page(5, 3.5, 14, 17, dash=True) + f'<circle cx="17.2" cy="17.4" r="4" fill="{INK}"/>' + line(15.2, 17.4, 19.2, 17.4, 1.8, PAPER)),
 "batch": ("optimize", page(9, 3, 10, 13, f=2.6) + page(6.5, 5.5, 10, 13, f=2.6) + page(4, 8, 10, 13, f=2.6) + f'<path d="M7.6 12L11.2 14.5L7.6 17Z" fill="{INK}"/>'),
 # ---- Secure
 "verify-signatures": ("secure", page(4, 3.5, 13, 17) + f'<circle cx="16" cy="15" r="4.6" fill="{PAPER}" {A}/>' + p("M14 15L15.4 16.4L18.1 13.6") + line(7, 8.5, 12.5, 8.5, 1.3)),
 "protect": ("secure", lock(False)),
 "unlock": ("secure", lock(True)),
 "metadata": ("secure", p("M4 5.5V11.2L12.8 20L20 12.8L11.2 4H5.5A1.5 1.5 0 0 0 4 5.5Z", PAPER) + f'<circle cx="8" cy="8" r="1.4" fill="{INK}"/>' + line(11.5, 11.2, 15.4, 15.1, 1.4) + line(13.2, 9.5, 14, 10.3, 1.6)),
 "remove-metadata": ("secure", eye(True)),
 "remove-annotations": ("secure", p("M4.5 6A1.5 1.5 0 0 1 6 4.5H18A1.5 1.5 0 0 1 19.5 6V14A1.5 1.5 0 0 1 18 15.5H10L6 19V15.5H6A1.5 1.5 0 0 1 4.5 14Z", PAPER) + line(9.5, 7.5, 14.5, 12.5, 2) + line(14.5, 7.5, 9.5, 12.5, 2)),
 "sanitize": ("secure", p("M15.5 3.5L11 11") + p("M8 10L14.5 13.5L12 20.5C9 20 6 18.5 4.5 16.5Z", PAPER) + p("M7.2 15.2L9.5 16.4M9.5 12.8L11.6 14") + p("M18.5 9.5V12.5M17 11H20M19 16V18M18 17H20")),
 # ---- Create
 "invoice": ("create", page(4, 3.5, 13, 17) + f'<rect x="6.5" y="6.5" width="5" height="2.2" rx="0.6" fill="{INK}"/>' + line(6.5, 11.5, 13.5, 11.5, 1.2) + line(6.5, 14, 11, 14, 1.2) + f'<circle cx="16.5" cy="16.5" r="4.4" fill="{INK}"/>' + p("M16.5 13.8V19.2M18.2 15C17.6 14.3 15 14.2 15 15.6C15 17 18.1 16.3 18.1 17.8C18.1 19 15.6 19 14.9 18.2").replace(INK, PAPER, 1)),
 "receipt": ("create", p("M6 3.5H18V20.5L16 19L14 20.5L12 19L10 20.5L8 19L6 20.5Z", PAPER) + line(8.5, 8, 15.5, 8, 1.2) + line(8.5, 10.8, 13.5, 10.8, 1.2) + p("M9 14.6L11 16.4L15 12.6")),
 "quote": ("create", page(4, 3.5, 12, 16) + line(6.5, 8.5, 11.5, 8.5, 1.2) + line(6.5, 11, 10, 11, 1.2) + p("M13 12.5H19.2L21 15.5L19.2 18.5H13Z", INK) + f'<circle cx="15" cy="15.5" r="0.9" fill="{PAPER}"/>'),
}

def tool_svg(cat, glyph, size=24):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 24 24">'
            f'<rect width="24" height="24" rx="6" fill="{CAT[cat]}"/>{glyph}</svg>\n')

def app_icon():
    """Ink tile; a fan of category-coloured sheets with a white front page
    carrying a bold S. Sheets pivot on their bottom-left corner."""
    def sheet(fill, rot, dx=0):
        x, y, w, h, f = 64 + dx, 52, 112, 148, 32
        d = f"M{x} {y}H{x+w-f}L{x+w} {y+f}V{y+h}H{x}Z"
        return (f'<g transform="rotate({rot} {x} {y+h})"><path d="{d}" fill="{fill}" stroke="{INK}" stroke-width="8" stroke-linejoin="round"/>'
                f'<path d="M{x+w-f} {y}V{y+f}H{x+w}" fill="none" stroke="{INK}" stroke-width="8" stroke-linejoin="round"/></g>')
    s = '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">'
    s += f'<rect width="256" height="256" rx="60" fill="{INK}"/>'
    s += sheet(CAT["create"], 24, 22)
    s += sheet(CAT["convert"], 14, 12)
    s += sheet(CAT["edit"], 5, 4)
    s += sheet(PAPER, -5, -6)
    s += ('<g transform="rotate(-5 58 200)"><path d="M136 100C128 90 98 90 96 107C94 124 136 122 135 142C134 162 100 164 92 151" fill="none" '
          f'stroke="{INK}" stroke-width="16" stroke-linecap="round"/></g>')
    s += '</svg>\n'
    return s

if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for name, (cat, glyph) in G.items():
        open(os.path.join(OUT, f"{name}.svg"), "w").write(tool_svg(cat, glyph))
    open(os.path.join(OUT, "app-icon.svg"), "w").write(app_icon())
    print(len(G), "tool icons + app icon")
