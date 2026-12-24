#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
# Downloads the pinned PDFium binaries (bblanchon/pdfium-binaries, Apache-2.0/BSD-3)
# that are embedded into the Sayfix executable at build time.
set -euo pipefail
TAG="chromium/8230"
LINUX_SHA="c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8"
WIN_SHA="87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa"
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
