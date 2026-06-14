#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="$ROOT/build"
CONSUMER="$BUILD_DIR/windows-audio-contract-consumer"

mkdir -p "$BUILD_DIR"

xcrun clang \
  -std=c11 \
  -Wall \
  -Wextra \
  -Werror \
  "$ROOT/contract_constants.c" \
  "$ROOT/contract_consumer.c" \
  -o "$CONSUMER"

"$CONSUMER"

if grep -En 'CoInitializeEx|CoCreateInstance|ActivateAudioInterfaceAsync|IAudioClient[0-9]*::Start|GetBuffer|ReleaseBuffer' \
    "$ROOT/windows_type_probe.cpp"; then
  printf '%s\n' "Static audit failed: Windows type probe contains runtime activation/capture calls." >&2
  exit 1
fi

printf '%s\n' "Portable C ABI validation passed on macOS."
printf '%s\n' "Windows WASAPI SDK type probe was not compiled on macOS."
