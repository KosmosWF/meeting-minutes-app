#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

"$ROOT/audio-permission-contract/verify.sh"
"$ROOT/audio-timing-contract/verify.sh"
"$ROOT/audio-engine-boundary-contract/verify.sh"
"$ROOT/windows-audio-contract/verify-interface.sh"
"$ROOT/macos-audio-contract/build-probe.sh"
"$ROOT/macos-audio-contract/safety-audit.sh"

printf '%s\n' "All permitted audio static contracts passed."
printf '%s\n' "No permission request, capture start, real recording, or Windows SDK compilation was performed."
