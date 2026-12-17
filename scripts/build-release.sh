#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
# Builds the single-file release executable for the host (Linux x64) or,
# with --windows, for Windows x64 (cross-compiled with MinGW).
#
# Linux: the C++ runtime used by Tesseract and libgcc are linked statically,
# so the binary only needs glibc (libc, libm) and libgcc_s, which every
# desktop Linux has. Wayland/X11 and OpenGL libraries are loaded at run time.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
"$ROOT/scripts/fetch-pdfium.sh" >/dev/null
mkdir -p dist
# Replace the folders of the build machine in the executables (source paths in
# panic and assertion messages) with neutral names.
CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
# Tesseract's shared cache may hold objects built without these flags, so
# release builds use their own.
export TESSERACT_RS_CACHE_DIR="${TESSERACT_RS_CACHE_DIR:-$ROOT/target/tesseract-release}"
REMAP_RUST="--remap-path-prefix=$HOME=/build --remap-path-prefix=$CARGO_DIR=/cargo --remap-path-prefix=$ROOT=/sayfix"
REMAP_C="-ffile-prefix-map=$HOME=/build -ffile-prefix-map=$ROOT=/sayfix"
# The license texts travel with the executables.
cp LICENSE THIRD_PARTY_LICENSES.md THIRD_PARTY_NOTICES.txt dist/
if [[ "${1:-}" == "--windows" ]]; then
  TARGET=x86_64-pc-windows-gnu
  export CXXSTDLIB_x86_64_pc_windows_gnu="static=stdc++"
  # The posix thread model provides std::thread/std::mutex for Tesseract;
  # winpthread and the C++ runtime are linked statically (-static).
  CXX_BIN=x86_64-w64-mingw32-g++-posix
  LIBDIR="$(dirname "$($CXX_BIN -print-file-name=libstdc++.a)")"
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$LIBDIR -C link-arg=-static -C link-arg=-static-libgcc -C link-arg=-static-libstdc++ $REMAP_RUST"
  export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix CXX_x86_64_pc_windows_gnu=$CXX_BIN
  # MinGW only defines M_PI (used by Tesseract) with _USE_MATH_DEFINES.
  export CFLAGS_x86_64_pc_windows_gnu="-D_USE_MATH_DEFINES $REMAP_C" CXXFLAGS_x86_64_pc_windows_gnu="-D_USE_MATH_DEFINES $REMAP_C"
  # Tesseract links "Ws2_32"; MinGW ships it lower-case. Provide a
  # case-matching link inside target/ (Linux file systems are case-sensitive).
  COMPAT="$ROOT/target/mingw-compat"
  mkdir -p "$COMPAT"
  ln -sf /usr/x86_64-w64-mingw32/lib/libws2_32.a "$COMPAT/libWs2_32.a"
  export SAYFIX_MINGW_COMPAT="$COMPAT"
  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="$CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS -L native=$COMPAT"
  export CMAKE_TOOLCHAIN_FILE_x86_64_pc_windows_gnu="$ROOT/scripts/mingw-toolchain.cmake"
  # On MinGW, Leptonica's CMake names its static archive
  # "libleptonica-<ver>.dll" and Tesseract adds its version
  # ("libtesseract55.a"); expose them under the names tesseract-rs links.
  link_compat() {
    local base="$TESSERACT_RS_CACHE_DIR"
    local lept tess
    lept="$(find "$base" -path "*$TARGET*/leptonica/lib/libleptonica-*" -name "*.dll" 2>/dev/null | head -1)"
    tess="$(find "$base" -path "*$TARGET*/tesseract/lib/*" -name "libtesseract*.a" 2>/dev/null | head -1)"
    [[ -n "$lept" ]] && ln -sf "$lept" "$COMPAT/libleptonica.a"
    [[ -n "$tess" ]] && ln -sf "$tess" "$COMPAT/libtesseract.a"
    [[ -n "$lept" && -n "$tess" ]]
  }
  # Links from an earlier build may point to another cache.
  rm -f "$COMPAT/libleptonica.a" "$COMPAT/libtesseract.a"
  link_compat || true
  if ! cargo build --release -p sayfix --target "$TARGET" "${@:2}"; then
    # The first build compiles Tesseract; link its archives and finish.
    link_compat
    cargo build --release -p sayfix --target "$TARGET" "${@:2}"
  fi
  cp "target/$TARGET/release/sayfix.exe" dist/sayfix-windows-x64.exe
  echo "dist/sayfix-windows-x64.exe"
else
  export CXXSTDLIB_x86_64_unknown_linux_gnu="static=stdc++"
  LIBDIR="$(dirname "$(g++ -print-file-name=libstdc++.a)")"
  export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-L native=$LIBDIR -C link-arg=-static-libgcc $REMAP_RUST"
  export CFLAGS_x86_64_unknown_linux_gnu="$REMAP_C" CXXFLAGS_x86_64_unknown_linux_gnu="$REMAP_C"
  cargo build --release -p sayfix "$@"
  cp target/release/sayfix dist/sayfix-linux-x64
  echo "dist/sayfix-linux-x64"
fi
