#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

forbidden_patterns='AVCaptureDevice|ScreenCaptureKit|AVAudioEngine|AudioObjectGetProperty|CGRequestScreenCaptureAccess|requestAccessForMediaType|CoInitializeEx|CoCreateInstance|IAudioClient|windows\.h'

if grep -En "$forbidden_patterns" \
    "$ROOT/audio_engine_boundary_contract.h" \
    "$ROOT/audio_engine_boundary_contract.c" \
    "$ROOT/audio_engine_boundary_test.c" \
    "$ROOT/lifecycle_orchestration_contract.h" \
    "$ROOT/lifecycle_orchestration_contract.c" \
    "$ROOT/lifecycle_orchestration_test.c"; then
  printf '%s\n' "Safety audit failed: engine boundary contract references platform audio APIs." >&2
  exit 1
fi

printf '%s\n' "Audio engine boundary safety audit passed: synthetic data only; no platform audio API references."
