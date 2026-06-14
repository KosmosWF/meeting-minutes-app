#!/usr/bin/env bash
set -euo pipefail

# Pure read-only reference verifier for Phase 1 recovery tests.
# It never writes SQLite, renames, deletes, repairs, or claims a segment is ready.

if test "$#" -ne 5; then
  echo "usage: verify_file_readonly.sh SESSION_ROOT FORMAL_PATH PART_PATH EXPECTED_SIZE EXPECTED_SHA256" >&2
  exit 2
fi

session_root="$1"
formal_path="$2"
part_path="$3"
expected_size="$4"
expected_sha256="$5"

emit() {
  local classification="$1"
  local verification_performed="$2"
  local reason_code="$3"
  printf 'classification=%s\n' "$classification"
  printf 'file_verification_performed=%s\n' "$verification_performed"
  printf 'reason_code=%s\n' "$reason_code"
  printf 'ready=false\n'
  printf 'mutation_performed=false\n'
}

physical_parent() {
  local path="$1"
  local parent
  parent="$(dirname "$path")"
  test -d "$parent" || return 1
  (cd "$parent" && pwd -P)
}

root_physical="$(cd "$session_root" 2>/dev/null && pwd -P)" || {
  emit "rejected_path" "false" "session_root_unavailable"
  exit 0
}

for candidate in "$formal_path" "$part_path"; do
  parent_physical="$(physical_parent "$candidate" 2>/dev/null)" || {
    emit "rejected_path" "false" "candidate_parent_unavailable"
    exit 0
  }
  case "$parent_physical/" in
    "$root_physical/"*) ;;
    *)
      emit "rejected_path" "false" "candidate_outside_session"
      exit 0
      ;;
  esac
  if test -L "$candidate"; then
    emit "rejected_path" "false" "candidate_symlink"
    exit 0
  fi
done

if test -e "$formal_path"; then
  actual_size="$(stat -f '%z' "$formal_path")"
  actual_sha256="$(shasum -a 256 "$formal_path" | awk '{print $1}')"
  if test "$actual_size" = "$expected_size" && test "$actual_sha256" = "$expected_sha256"; then
    emit "verified_candidate" "true" "formal_metadata_match"
  else
    emit "corrupt_candidate" "true" "formal_metadata_mismatch"
  fi
  exit 0
fi

if test -e "$part_path"; then
  emit "part_present_unverified" "false" "part_requires_media_validation"
  exit 0
fi

emit "missing_candidate" "true" "formal_and_part_missing"
