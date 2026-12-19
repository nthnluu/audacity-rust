#!/usr/bin/env bash
set -euo pipefail

# Reproducibly fetches the Audacity 3.7.9 C++ reference source (and optional macOS binary)
# used as the differential verification oracle. Stored under gitignored reference/.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REF_SRC="$ROOT_DIR/reference/audacity"
REF_TAG="Audacity-3.7.9"

mkdir -p "$ROOT_DIR/reference"

if [[ ! -d "$REF_SRC/.git" ]]; then
  echo "Cloning Audacity $REF_TAG reference source..."
  git clone --depth 1 --branch "$REF_TAG" https://github.com/audacity/audacity.git "$REF_SRC"
else
  echo "Reference source already present at $REF_SRC"
fi

if [[ "${1:-}" == "--with-macos-app" && "$(uname -s)" == "Darwin" ]]; then
  APP_DST="$ROOT_DIR/reference/bin/Audacity.app"
  if [[ ! -d "$APP_DST" ]]; then
    mkdir -p "$ROOT_DIR/reference/bin"
    ARCH="$(uname -m)"
    DMG_URL="https://github.com/audacity/audacity/releases/download/${REF_TAG}/audacity-macOS-3.7.9-${ARCH}.dmg"
    DMG_PATH="$ROOT_DIR/reference/bin/audacity.dmg"
    MNT_DIR="/tmp/audacity_ref_mnt_$$"
    echo "Downloading Audacity $REF_TAG ($ARCH)..."
    curl -sL "$DMG_URL" -o "$DMG_PATH"
    hdiutil attach -nobrowse -readonly -mountpoint "$MNT_DIR" "$DMG_PATH" >/dev/null
    cp -R "$MNT_DIR/Audacity.app" "$APP_DST"
    hdiutil detach "$MNT_DIR" >/dev/null
    rm -f "$DMG_PATH"
    echo "Extracted $APP_DST"
  else
    echo "Reference Audacity.app already present at $APP_DST"
  fi
fi

echo "Reference setup complete."
