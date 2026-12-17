#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
# Downloads the pinned PDFium binaries (bblanchon/pdfium-binaries, Apache-2.0/BSD-3)
# that are embedded into the Sayfix executable at build time.
set -euo pipefail
TAG="chromium/8193"
LINUX_SHA="36c4e0662cd8189e43a67632dc39ed895ff80d68d51213058f17cc2d186845d3"
WIN_SHA="7af887b8d1644395b5b2f536c67e58c8901e6cd5d3ae78b6d1aa94e6cb92017f"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/vendor/pdfium"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
fetch() {
  local name="$1" sha="$2" dir="$3"
  if [ -d "$DEST/$dir" ]; then echo "$dir already present"; return; fi
  curl -fsSL -o "$TMP/$name" "https://github.com/bblanchon/pdfium-binaries/releases/download/$TAG/$name"
  echo "$sha  $TMP/$name" | sha256sum -c -
  mkdir -p "$DEST/$dir"
  tar xzf "$TMP/$name" -C "$DEST/$dir"
}
fetch pdfium-linux-x64.tgz "$LINUX_SHA" linux-x64
fetch pdfium-win-x64.tgz "$WIN_SHA" win-x64
echo "PDFium $TAG ready in $DEST"
