#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OFFICIAL_DIR="$ROOT_DIR/release/official"
OFFICIAL_DMG="$OFFICIAL_DIR/会议纪要-App-macOS-arm64.dmg"
CHECKSUM="$OFFICIAL_DMG.sha256"
INTERMEDIATE_APP="$ROOT_DIR/src-tauri/target/release/bundle/macos/会议纪要 App.app"

cd "$ROOT_DIR"

if [[ "$(uname -s)" != "Darwin" || "$(uname -m)" != "arm64" ]]; then
  printf 'This packaging entry currently supports Apple Silicon macOS only.\n' >&2
  exit 1
fi

bash scripts/verify-m1-static.sh
npm run tauri -- build --bundles app,dmg

shopt -s nullglob
dmgs=("$ROOT_DIR"/src-tauri/target/release/bundle/dmg/*.dmg)
if (( ${#dmgs[@]} == 0 )); then
  printf 'No DMG was produced by the Tauri build.\n' >&2
  exit 1
fi

latest_dmg="${dmgs[0]}"
for candidate in "${dmgs[@]}"; do
  if [[ "$candidate" -nt "$latest_dmg" ]]; then
    latest_dmg="$candidate"
  fi
done

mkdir -p "$OFFICIAL_DIR"
cp -f "$latest_dmg" "$OFFICIAL_DMG"
shasum -a 256 "$OFFICIAL_DMG" > "$CHECKSUM"

# Keep macOS application search surfaces from showing the build artifact as a
# second installed app. The official DMG remains the sole distribution entry.
rm -rf "$INTERMEDIATE_APP"

printf '\nOfficial installation entry:\n%s\n' "$OFFICIAL_DMG"
printf 'SHA-256:\n%s\n' "$CHECKSUM"
printf '\nThe intermediate .app under src-tauri/target was removed to prevent a duplicate app entry.\n'
