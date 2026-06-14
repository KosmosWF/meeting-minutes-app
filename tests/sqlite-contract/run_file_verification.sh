#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VERIFIER="$SCRIPT_DIR/verify_file_readonly.sh"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/meeting-minutes-file-verification.XXXXXX")"
PASS_COUNT=0

cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

pass() {
  PASS_COUNT=$((PASS_COUNT + 1))
  printf 'PASS %s\n' "$1"
}

assert_contains() {
  case "$1" in
    *"$2"*) ;;
    *) echo "FAIL expected output to contain: $2" >&2; exit 1 ;;
  esac
}

assert_not_contains() {
  case "$1" in
    *"$2"*) echo "FAIL output leaked forbidden text: $2" >&2; exit 1 ;;
    *) ;;
  esac
}

snapshot_tree() {
  find "$1" -print0 | xargs -0 stat -f '%N|%HT|%z|%m' | sort
}

root="$TMP_DIR/session-private"
segment_dir="$root/segment-0001"
mkdir -p "$segment_dir"
formal="$segment_dir/microphone.wav"
part="$formal.part"

printf 'controlled-audio-bytes' > "$formal"
size="$(stat -f '%z' "$formal")"
sha="$(shasum -a 256 "$formal" | awk '{print $1}')"
before="$(snapshot_tree "$root")"
first="$("$VERIFIER" "$root" "$formal" "$part" "$size" "$sha")"
second="$("$VERIFIER" "$root" "$formal" "$part" "$size" "$sha")"
after="$(snapshot_tree "$root")"
test "$first" = "$second"
test "$before" = "$after"
assert_contains "$first" "classification=verified_candidate"
assert_contains "$first" "ready=false"
assert_contains "$first" "mutation_performed=false"
assert_not_contains "$first" "$TMP_DIR"
assert_not_contains "$first" "path="
test "$(printf '%s\n' "$first" | wc -l | tr -d ' ')" = "5"
pass "matching formal file is a non-ready verified candidate and verification is idempotent"

mismatch="$("$VERIFIER" "$root" "$formal" "$part" "99999" "$sha")"
assert_contains "$mismatch" "classification=corrupt_candidate"
assert_contains "$mismatch" "ready=false"
assert_not_contains "$mismatch" "$TMP_DIR"
pass "metadata mismatch is conservatively classified without path leakage"

printf 'unfinished-shadow-bytes' > "$part"
before_both="$(snapshot_tree "$root")"
both_result="$("$VERIFIER" "$root" "$formal" "$part" "$size" "$sha")"
after_both="$(snapshot_tree "$root")"
test "$before_both" = "$after_both"
assert_contains "$both_result" "classification=verified_candidate"
assert_contains "$both_result" "ready=false"
test -e "$formal"
test -e "$part"
pass "formal and .part coexist without deletion, rename, or ready guess"

rm "$formal"
before_part="$(snapshot_tree "$root")"
part_result="$("$VERIFIER" "$root" "$formal" "$part" "0" "$(printf '0%.0s' {1..64})")"
after_part="$(snapshot_tree "$root")"
test "$before_part" = "$after_part"
assert_contains "$part_result" "classification=part_present_unverified"
assert_contains "$part_result" "file_verification_performed=false"
assert_contains "$part_result" "ready=false"
test -e "$part"
test ! -e "$formal"
pass ".part remains untouched and cannot be guessed ready"

rm "$part"
missing="$("$VERIFIER" "$root" "$formal" "$part" "0" "$(printf '0%.0s' {1..64})")"
assert_contains "$missing" "classification=missing_candidate"
assert_contains "$missing" "ready=false"
assert_not_contains "$missing" "$TMP_DIR"
pass "missing formal and part files produce a redacted non-ready result"

outside="$TMP_DIR/outside.wav"
printf 'outside' > "$outside"
outside_result="$("$VERIFIER" "$root" "$outside" "$outside.part" "7" "$(shasum -a 256 "$outside" | awk '{print $1}')")"
assert_contains "$outside_result" "classification=rejected_path"
assert_contains "$outside_result" "reason_code=candidate_outside_session"
assert_not_contains "$outside_result" "$TMP_DIR"
pass "candidate outside session root is rejected without leaking path"

target="$segment_dir/target.wav"
printf 'target' > "$target"
symlink="$segment_dir/symlink.wav"
ln -s "$target" "$symlink"
symlink_result="$("$VERIFIER" "$root" "$symlink" "$symlink.part" "6" "$(shasum -a 256 "$target" | awk '{print $1}')")"
assert_contains "$symlink_result" "classification=rejected_path"
assert_contains "$symlink_result" "reason_code=candidate_symlink"
pass "symlink candidate is rejected before verification"

final_snapshot="$(snapshot_tree "$root")"
"$VERIFIER" "$root" "$formal" "$part" "0" "$(printf '0%.0s' {1..64})" >/dev/null
test "$final_snapshot" = "$(snapshot_tree "$root")"
pass "reference verifier never deletes, renames, repairs, or writes files"

printf '\nRead-only file verification contract passed: %s checks\n' "$PASS_COUNT"
