#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PROBE="$ROOT/build/macos-audio-contract-probe"

forbidden_source_patterns='CGRequestScreenCaptureAccess|requestAccessForMediaType|startCaptureWithCompletionHandler|startAndReturnError|installTapOnBus'
forbidden_binary_symbols='CGRequestScreenCaptureAccess|requestAccessForMediaType|startCaptureWithCompletionHandler|startAndReturnError|installTapOnBus'

if grep -En "$forbidden_source_patterns" "$ROOT/macos_audio_contract.m" "$ROOT/probe_main.m"; then
  printf '%s\n' "Safety audit failed: forbidden request/capture API found in probe source." >&2
  exit 1
fi

if [ -f "$PROBE" ] && nm -u "$PROBE" | grep -E "$forbidden_binary_symbols"; then
  printf '%s\n' "Safety audit failed: forbidden request/capture symbol found in probe binary." >&2
  exit 1
fi

printf '%s\n' "Safety audit passed: no permission-request or capture-start API references found."
