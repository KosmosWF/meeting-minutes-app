#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="$ROOT/build"
TEST="$BUILD_DIR/archive-validation-test"

mkdir -p "$BUILD_DIR"
"$ROOT/safety-audit.sh"

xcrun clang \
  -std=c11 \
  -Wall \
  -Wextra \
  -Werror \
  "$ROOT/archive_validation_contract.c" \
  "$ROOT/archive_validation_test.c" \
  -o "$TEST"

"$TEST"
printf '%s\n' "Archive validation and phase-one no-delete gate contract passed."
