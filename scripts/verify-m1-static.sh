#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

step() {
  printf '\n==> %s\n' "$1"
}

step "Frontend contracts"
npm run test:frontend

step "Frontend production build"
npm run build

step "Rust application tests"
cargo test --locked --manifest-path src-tauri/Cargo.toml

step "SQLite metadata contract"
bash tests/sqlite-contract/run.sh

step "Read-only recovery file contract"
bash tests/sqlite-contract/run_file_verification.sh

step "Portable audio engine boundary contract"
bash experiments/probes/audio-engine-boundary-contract/verify.sh

step "Unified permission mapping contract"
bash experiments/probes/audio-permission-contract/verify.sh

step "Audio timing and segment-boundary contract"
bash experiments/probes/audio-timing-contract/verify.sh

step "macOS static audio contract"
bash experiments/probes/macos-audio-contract/verify-all.sh

step "Windows portable interface contract"
bash experiments/probes/windows-audio-contract/verify-interface.sh

printf '\nStatic M1 verification completed successfully.\n'
