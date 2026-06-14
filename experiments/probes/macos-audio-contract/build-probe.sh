#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="$ROOT/build"
PROBE="$BUILD_DIR/macos-audio-contract-probe"

mkdir -p "$BUILD_DIR"

xcrun clang -x c \
  -std=c11 \
  -Wall \
  -Wextra \
  -Werror \
  -mmacosx-version-min=13.0 \
  -c "$ROOT/contract_consumer.c" \
  -o "$BUILD_DIR/contract_consumer.o"

xcrun clang \
  -x objective-c \
  -fobjc-arc \
  -Wall \
  -Wextra \
  -Werror \
  -mmacosx-version-min=13.0 \
  -c "$ROOT/macos_audio_contract.m" \
  -o "$BUILD_DIR/macos_audio_contract.o"

xcrun clang \
  -x objective-c \
  -fobjc-arc \
  -Wall \
  -Wextra \
  -Werror \
  -mmacosx-version-min=13.0 \
  -c "$ROOT/probe_main.m" \
  -o "$BUILD_DIR/probe_main.o"

xcrun clang \
  -mmacosx-version-min=13.0 \
  "$BUILD_DIR/contract_consumer.o" \
  "$BUILD_DIR/macos_audio_contract.o" \
  "$BUILD_DIR/probe_main.o" \
  -framework Foundation \
  -framework ScreenCaptureKit \
  -framework AVFoundation \
  -framework AVFAudio \
  -framework CoreAudio \
  -framework AudioToolbox \
  -framework CoreMedia \
  -framework CoreGraphics \
  -o "$PROBE"

file "$PROBE"
vtool -show-build "$PROBE"

if [ "${RUN_READONLY_PROBE:-0}" = "1" ]; then
  "$PROBE"
else
  printf '%s\n' "Built successfully. Runtime probe not executed."
  printf '%s\n' "Set RUN_READONLY_PROBE=1 to run read-only capability and device queries."
fi
