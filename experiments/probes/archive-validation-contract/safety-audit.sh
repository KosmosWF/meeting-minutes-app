#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

forbidden_patterns='remove[[:space:]]*\(|unlink[[:space:]]*\(|rmdir[[:space:]]*\(|rename[[:space:]]*\(|system[[:space:]]*\(|exec|spawn|DELETE FROM|rm -'

if grep -En "$forbidden_patterns" \
    "$ROOT/archive_validation_contract.h" \
    "$ROOT/archive_validation_contract.c" \
    "$ROOT/archive_validation_test.c"; then
  printf '%s\n' "Safety audit failed: archive test stub references mutation or deletion APIs." >&2
  exit 1
fi

printf '%s\n' "Archive validation safety audit passed: no filesystem mutation or deletion API references."
