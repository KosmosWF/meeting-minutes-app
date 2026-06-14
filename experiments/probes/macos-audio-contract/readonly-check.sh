#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

RUN_READONLY_PROBE=1 "$ROOT/build-probe.sh"
