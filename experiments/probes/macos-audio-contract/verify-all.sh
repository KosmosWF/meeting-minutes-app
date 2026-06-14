#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

"$ROOT/safety-audit.sh"
"$ROOT/build-probe.sh"
"$ROOT/safety-audit.sh"
"$ROOT/readonly-check.sh"
"$ROOT/safety-audit.sh"
