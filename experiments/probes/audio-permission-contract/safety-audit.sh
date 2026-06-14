#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

forbidden_patterns='AVCaptureDevice|authorizationStatusForMediaType|requestAccessForMediaType|CGPreflightScreenCaptureAccess|CGRequestScreenCaptureAccess|ScreenCaptureKit|AVFoundation|AudioObjectGetProperty|CoInitializeEx|CoCreateInstance|ActivateAudioInterfaceAsync|windows\.h'

if grep -En "$forbidden_patterns" \
    "$ROOT/audio_permission_contract.h" \
    "$ROOT/audio_permission_contract.c" \
    "$ROOT/permission_mapping_test.c"; then
  printf '%s\n' "Safety audit failed: permission contract references OS permission/device APIs." >&2
  exit 1
fi

printf '%s\n' "Permission contract safety audit passed: synthetic values only; no OS permission/device API references."
