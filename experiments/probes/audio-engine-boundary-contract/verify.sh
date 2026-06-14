#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="$ROOT/build"
TEST="$BUILD_DIR/audio-engine-boundary-test"
ORCHESTRATION_TEST="$BUILD_DIR/lifecycle-orchestration-test"

mkdir -p "$BUILD_DIR"
"$ROOT/safety-audit.sh"

xcrun clang \
  -std=c11 \
  -Wall \
  -Wextra \
  -Werror \
  "$ROOT/audio_engine_boundary_contract.c" \
  "$ROOT/audio_engine_boundary_test.c" \
  -o "$TEST"

"$TEST"

xcrun clang \
  -std=c11 \
  -Wall \
  -Wextra \
  -Werror \
  "$ROOT/audio_engine_boundary_contract.c" \
  "$ROOT/lifecycle_orchestration_contract.c" \
  "$ROOT/lifecycle_orchestration_test.c" \
  -o "$ORCHESTRATION_TEST"

"$ORCHESTRATION_TEST"
printf '%s\n' "Audio engine ownership, backpressure, lifecycle, and drain contract passed."
printf '%s\n' "Lifecycle compensation and emergency-stop orchestration contract passed."
