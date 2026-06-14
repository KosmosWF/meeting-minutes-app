#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="$ROOT/build"
TEST="$BUILD_DIR/permission-mapping-test"

mkdir -p "$BUILD_DIR"

"$ROOT/safety-audit.sh"

xcrun clang \
  -std=c11 \
  -Wall \
  -Wextra \
  -Werror \
  "$ROOT/audio_permission_contract.c" \
  "$ROOT/permission_mapping_test.c" \
  -o "$TEST"

"$TEST"
printf '%s\n' "Unified audio permission mapping contract passed."
