#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="$ROOT/build"
TEST="$BUILD_DIR/audio-timing-test"

mkdir -p "$BUILD_DIR"
xcrun clang -std=c11 -Wall -Wextra -Werror \
  "$ROOT/audio_timing_contract.c" \
  "$ROOT/audio_timing_test.c" \
  -o "$TEST"
"$TEST"
printf '%s\n' "Audio timing and segment-boundary contract passed."
