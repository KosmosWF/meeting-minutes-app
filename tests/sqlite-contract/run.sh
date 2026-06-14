#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
MIGRATION="$ROOT_DIR/docs/sql/0001_recording_metadata.sql"
RECOVERY_MARKER="$ROOT_DIR/docs/sql/recovery/mark_abandoned_pending.sql"
RECOVERY_CANDIDATES="$ROOT_DIR/docs/sql/recovery/list_pending_candidates.sql"
SQLITE3_BIN="${SQLITE3_BIN:-sqlite3}"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/meeting-minutes-sqlite-contract.XXXXXX")"
PASS_COUNT=0

cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

if ! command -v "$SQLITE3_BIN" >/dev/null 2>&1; then
  echo "FAIL sqlite3 is required but was not found: $SQLITE3_BIN" >&2
  exit 1
fi

pass() {
  PASS_COUNT=$((PASS_COUNT + 1))
  printf 'PASS %s\n' "$1"
}

new_db() {
  local name="$1"
  local db="$TMP_DIR/$name.db"
  "$SQLITE3_BIN" -bail "$db" < "$MIGRATION"
  printf '%s\n' "$db"
}

run_sql() {
  local db="$1"
  shift
  "$SQLITE3_BIN" -bail "$db" "PRAGMA foreign_keys = ON; $*"
}

run_recovery_marker() {
  local db="$1"
  "$SQLITE3_BIN" -bail "$db" < "$RECOVERY_MARKER"
}

list_recovery_candidates() {
  local db="$1"
  "$SQLITE3_BIN" -bail "$db" < "$RECOVERY_CANDIDATES"
}

expect_fail() {
  local db="$1"
  local label="$2"
  local sql="$3"
  if run_sql "$db" "$sql" >"$TMP_DIR/expected-failure.log" 2>&1; then
    echo "FAIL accepted invalid operation: $label" >&2
    exit 1
  fi
  pass "$label"
}

insert_session() {
  local db="$1"
  local id="$2"
  local mode="$3"
  run_sql "$db" "
    INSERT INTO recording_sessions (
      id, recording_status, source_mode, session_directory,
      segment_duration_ms, started_at, created_at, updated_at
    ) VALUES (
      '$id', 'recording', '$mode', '/app-data/$id',
      600000, '2026-06-10T00:00:00Z',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
}

insert_writing_segment() {
  local db="$1"
  local session_id="$2"
  local segment_id="$3"
  local segment_index="$4"
  run_sql "$db" "
    INSERT INTO audio_segments (
      id, session_id, segment_index, started_offset_ms,
      capture_status, created_at, updated_at
    ) VALUES (
      '$segment_id', '$session_id', $segment_index, 0,
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
}

insert_writing_file() {
  local db="$1"
  local segment_id="$2"
  local file_id="$3"
  local role="$4"
  local session_directory
  session_directory="$(run_sql "$db" "
    SELECT sess.session_directory
    FROM audio_segments AS seg
    JOIN recording_sessions AS sess ON sess.id = seg.session_id
    WHERE seg.id = '$segment_id';
  ")"
  run_sql "$db" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      '$file_id', '$segment_id', '$role',
      '$session_directory/$segment_id/$role.wav',
      '$session_directory/$segment_id/$role.wav.part',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
}

complete_file() {
  local db="$1"
  local file_id="$2"
  local channels="$3"
  local hash="$4"
  run_sql "$db" "
    UPDATE audio_segment_files
    SET temporary_file_path = NULL,
        mime_type = 'audio/wav',
        codec = 'pcm_s16le',
        sample_rate_hz = 48000,
        channel_count = $channels,
        frame_count = 48000,
        duration_ms = 1000,
        file_size_bytes = 96044,
        sha256 = '$hash',
        file_status = 'complete',
        finalized_at = '2026-06-10T00:00:01Z',
        updated_at = '2026-06-10T00:00:01Z'
    WHERE id = '$file_id';
  "
}

ready_segment() {
  local db="$1"
  local segment_id="$2"
  run_sql "$db" "
    UPDATE audio_segments
    SET duration_ms = 1000,
        capture_status = 'ready',
        finalized_at = '2026-06-10T00:00:01Z',
        updated_at = '2026-06-10T00:00:01Z'
    WHERE id = '$segment_id';
  "
}

test_single_track_commit() {
  local db
  db="$(new_db single-track)"
  insert_session "$db" "single-session" "microphone_only"
  insert_writing_segment "$db" "single-session" "single-segment" 0
  insert_writing_file "$db" "single-segment" "single-microphone" "microphone"
  complete_file "$db" "single-microphone" 1 "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  ready_segment "$db" "single-segment"
  test "$(run_sql "$db" "SELECT capture_status FROM audio_segments WHERE id = 'single-segment';")" = "ready"
  pass "normal microphone-only segment commits ready"
}

test_dual_track_commit_with_preview() {
  local db
  db="$(new_db dual-track)"
  insert_session "$db" "dual-session" "microphone_and_system"
  insert_writing_segment "$db" "dual-session" "dual-segment" 0
  insert_writing_file "$db" "dual-segment" "dual-microphone" "microphone"
  insert_writing_file "$db" "dual-segment" "dual-system" "system"
  complete_file "$db" "dual-microphone" 1 "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  complete_file "$db" "dual-system" 2 "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
  ready_segment "$db" "dual-segment"
  run_sql "$db" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, derivation_manifest_json, created_at, updated_at
    ) VALUES (
      'dual-preview', 'dual-segment', 'mixed_preview',
      '/app-data/dual-session/dual-segment/mixed-preview.wav',
      '/app-data/dual-session/dual-segment/mixed-preview.wav.part',
      'writing',
      '{\"schema_version\":1,\"source_file_ids\":[\"dual-microphone\",\"dual-system\"]}',
      '2026-06-10T00:00:01Z', '2026-06-10T00:00:01Z'
    );
  "
  complete_file "$db" "dual-preview" 2 "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
  test "$(run_sql "$db" "SELECT count(*) FROM audio_segment_files WHERE segment_id = 'dual-segment' AND file_status = 'complete';")" = "3"
  pass "normal dual-track segment and mixed preview commit"
}

test_missing_track_rejection() {
  local db
  db="$(new_db missing-track)"
  insert_session "$db" "missing-session" "microphone_and_system"
  insert_writing_segment "$db" "missing-session" "missing-segment" 0
  insert_writing_file "$db" "missing-segment" "missing-microphone" "microphone"
  complete_file "$db" "missing-microphone" 1 "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  expect_fail "$db" "dual-source ready rejects missing system track" "
    UPDATE audio_segments
    SET duration_ms = 1000, capture_status = 'ready',
        finalized_at = '2026-06-10T00:00:01Z'
    WHERE id = 'missing-segment';
  "
}

test_ready_reverse_guard() {
  local db
  db="$(new_db ready-reverse)"
  insert_session "$db" "reverse-session" "microphone_only"
  insert_writing_segment "$db" "reverse-session" "reverse-segment" 0
  insert_writing_file "$db" "reverse-segment" "reverse-microphone" "microphone"
  complete_file "$db" "reverse-microphone" 1 "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  ready_segment "$db" "reverse-segment"
  expect_fail "$db" "ready parent blocks required-file downgrade" "
    UPDATE audio_segment_files SET file_status = 'missing' WHERE id = 'reverse-microphone';
  "
  run_sql "$db" "
    UPDATE audio_segments
    SET capture_status = 'missing',
        recovery_status = 'pending',
        recovery_reason_code = 'file_missing',
        updated_at = '2026-06-10T00:02:00Z'
    WHERE id = 'reverse-segment';
    UPDATE audio_segment_files
    SET file_status = 'missing',
        recovery_status = 'pending',
        recovery_reason_code = 'file_missing',
        updated_at = '2026-06-10T00:02:00Z'
    WHERE id = 'reverse-microphone';
  "
  pass "required-file downgrade succeeds only after parent invalidation"
}

test_abnormal_recovery() {
  local db
  db="$(new_db abnormal-recovery)"
  insert_session "$db" "recovery-session" "microphone_only"
  insert_writing_segment "$db" "recovery-session" "recovery-segment" 0
  insert_writing_file "$db" "recovery-segment" "recovery-microphone" "microphone"
  run_sql "$db" "
    UPDATE recording_sessions
    SET recording_status = 'failed',
        recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_recording',
        updated_at = '2026-06-10T00:01:00Z'
    WHERE recording_status IN ('preparing', 'recording', 'paused', 'degraded', 'stopping');
    UPDATE audio_segments
    SET recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_segment_write',
        updated_at = '2026-06-10T00:01:00Z'
    WHERE capture_status = 'writing';
    UPDATE audio_segment_files
    SET recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_file_write',
        updated_at = '2026-06-10T00:01:00Z'
    WHERE file_status = 'writing';
  "
  expect_fail "$db" "recovery cannot mark segment ready before file proof" "
    UPDATE audio_segments
    SET duration_ms = 1000, capture_status = 'ready',
        finalized_at = '2026-06-10T00:00:01Z'
    WHERE id = 'recovery-segment';
  "
  run_sql "$db" "
    UPDATE audio_segment_files
    SET temporary_file_path = NULL,
        mime_type = 'audio/wav',
        codec = 'pcm_s16le',
        sample_rate_hz = 48000,
        channel_count = 1,
        frame_count = 48000,
        duration_ms = 1000,
        file_size_bytes = 96044,
        sha256 = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
        file_status = 'recovered',
        recovery_status = 'completed',
        recovery_reason_code = 'recovered_after_app_exit',
        finalized_at = '2026-06-10T00:00:01Z',
        updated_at = '2026-06-10T00:02:00Z'
    WHERE id = 'recovery-microphone';
    UPDATE audio_segments
    SET duration_ms = 1000,
        capture_status = 'recovered',
        recovery_status = 'completed',
        recovery_reason_code = 'recovered_after_app_exit',
        finalized_at = '2026-06-10T00:00:01Z',
        updated_at = '2026-06-10T00:02:00Z'
    WHERE id = 'recovery-segment';
    UPDATE audio_segments
    SET capture_status = 'ready', updated_at = '2026-06-10T00:02:01Z'
    WHERE id = 'recovery-segment';
  "
  test "$(run_sql "$db" "SELECT capture_status FROM audio_segments WHERE id = 'recovery-segment';")" = "ready"
  pass "abnormal writing records recover only after file proof"
}

test_hash_and_path_constraints() {
  local db
  db="$(new_db hash-path)"
  insert_session "$db" "path-session" "microphone_only"
  insert_writing_segment "$db" "path-session" "path-segment" 0
  expect_fail "$db" "blank formal path rejected" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      'blank-path', 'path-segment', 'microphone', '   ', '/tmp/a.part',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  expect_fail "$db" "temporary path must end in .part" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      'bad-temp', 'path-segment', 'microphone', '/tmp/a.wav', '/tmp/a.tmp',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  insert_writing_file "$db" "path-segment" "path-microphone" "microphone"
  expect_fail "$db" "duplicate formal path rejected" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      'duplicate-path', 'path-segment', 'system',
      '/app-data/path-session/path-segment/microphone.wav',
      '/app-data/path-session/path-segment/system.wav.part',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  expect_fail "$db" "invalid SHA-256 rejected on completed file" "
    UPDATE audio_segment_files
    SET temporary_file_path = NULL,
        mime_type = 'audio/wav', codec = 'pcm_s16le',
        sample_rate_hz = 48000, channel_count = 1,
        frame_count = 48000, duration_ms = 1000,
        file_size_bytes = 96044, sha256 = 'not-a-sha256',
        file_status = 'complete', finalized_at = '2026-06-10T00:00:01Z'
    WHERE id = 'path-microphone';
  "
  expect_fail "$db" "completed file requires duration" "
    UPDATE audio_segment_files
    SET temporary_file_path = NULL,
        mime_type = 'audio/wav', codec = 'pcm_s16le',
        sample_rate_hz = 48000, channel_count = 1,
        frame_count = 48000, file_size_bytes = 96044,
        sha256 = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
        file_status = 'complete', finalized_at = '2026-06-10T00:00:01Z'
    WHERE id = 'path-microphone';
  "
  expect_fail "$db" "relative session directory rejected" "
    INSERT INTO recording_sessions (
      id, recording_status, source_mode, session_directory,
      segment_duration_ms, started_at, created_at, updated_at
    ) VALUES (
      'relative-session', 'failed', 'microphone_only', 'relative/path',
      600000, NULL, '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  expect_fail "$db" "path traversal rejected" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      'traversal', 'path-segment', 'system',
      '/app-data/path-session/../escape.wav',
      '/app-data/path-session/../escape.wav.part',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  expect_fail "$db" "file outside session directory rejected" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      'outside', 'path-segment', 'system',
      '/app-data/other-session/system.wav',
      '/app-data/other-session/system.wav.part',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
}

test_cross_platform_path_gate() {
  local db
  db="$(new_db cross-platform-path)"
  run_sql "$db" "
    INSERT INTO recording_sessions (
      id, recording_status, source_mode, session_directory,
      segment_duration_ms, started_at, created_at, updated_at
    ) VALUES (
      'windows-session', 'recording', 'microphone_only',
      'C:\AppData\MeetingMinutes\windows-session',
      600000, '2026-06-10T00:00:00Z',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
    INSERT INTO audio_segments (
      id, session_id, segment_index, started_offset_ms,
      capture_status, created_at, updated_at
    ) VALUES (
      'windows-segment', 'windows-session', 0, 0, 'writing',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, created_at, updated_at
    ) VALUES (
      'windows-file', 'windows-segment', 'microphone',
      'C:\AppData\MeetingMinutes\windows-session\segment-0000\microphone.wav',
      'C:\AppData\MeetingMinutes\windows-session\segment-0000\microphone.wav.part',
      'writing', '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  test "$(run_sql "$db" "SELECT count(*) FROM audio_segment_files WHERE id = 'windows-file';")" = "1"
  pass "coarse path gate accepts contained Windows absolute paths"
}

test_secret_json_guards() {
  local db
  db="$(new_db secret-json)"
  insert_session "$db" "secret-session" "microphone_only"
  expect_fail "$db" "interruption JSON rejects API key field" "
    INSERT INTO audio_segments (
      id, session_id, segment_index, started_offset_ms, capture_status,
      interruption_json, created_at, updated_at
    ) VALUES (
      'secret-segment', 'secret-session', 0, 0, 'writing',
      '[{\"api_key\":\"must-not-persist\"}]',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  insert_writing_segment "$db" "secret-session" "safe-segment" 0
  expect_fail "$db" "derivation JSON rejects authorization field" "
    INSERT INTO audio_segment_files (
      id, segment_id, file_role, file_path, temporary_file_path,
      file_status, derivation_manifest_json, created_at, updated_at
    ) VALUES (
      'secret-preview', 'safe-segment', 'mixed_preview',
      '/app-data/secret-session/safe-segment/mixed-preview.wav',
      '/app-data/secret-session/safe-segment/mixed-preview.wav.part',
      'writing', '{\"authorization\":\"must-not-persist\"}',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
}

test_frozen_defaults() {
  local db
  db="$(new_db frozen-defaults)"
  expect_fail "$db" "legacy microphone source value rejected" "
    INSERT INTO recording_sessions (
      id, recording_status, source_mode, session_directory,
      segment_duration_ms, started_at, created_at, updated_at
    ) VALUES (
      'legacy', 'recording', 'microphone', '/app-data/legacy',
      600000, '2026-06-10T00:00:00Z',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
  expect_fail "$db" "non-frozen segment duration rejected" "
    INSERT INTO recording_sessions (
      id, recording_status, source_mode, session_directory,
      segment_duration_ms, started_at, created_at, updated_at
    ) VALUES (
      'seven-minutes', 'recording', 'microphone_only', '/app-data/seven',
      420000, '2026-06-10T00:00:00Z',
      '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
    );
  "
}

test_phase_one_delete_guards() {
  local db
  db="$(new_db delete-guards)"
  insert_session "$db" "delete-session" "microphone_only"
  insert_writing_segment "$db" "delete-session" "delete-segment" 0
  insert_writing_file "$db" "delete-segment" "delete-microphone" "microphone"
  expect_fail "$db" "phase-one audio file metadata deletion rejected" "
    DELETE FROM audio_segment_files WHERE id = 'delete-microphone';
  "
  expect_fail "$db" "phase-one segment deletion rejected" "
    DELETE FROM audio_segments WHERE id = 'delete-segment';
  "
  expect_fail "$db" "phase-one session deletion rejected" "
    DELETE FROM recording_sessions WHERE id = 'delete-session';
  "
}

test_schema_integrity() {
  local db
  db="$(new_db schema-integrity)"
  test "$(run_sql "$db" "PRAGMA user_version;")" = "1"
  test "$(run_sql "$db" "PRAGMA integrity_check;")" = "ok"
  test "$(run_sql "$db" "
    SELECT count(*)
    FROM sqlite_schema
    WHERE type = 'table'
      AND name IN ('recording_sessions', 'audio_segments', 'audio_segment_files');
  ")" = "3"
  test "$(run_sql "$db" "
    SELECT count(*)
    FROM (
      SELECT name FROM pragma_table_info('recording_sessions')
      UNION ALL SELECT name FROM pragma_table_info('audio_segments')
      UNION ALL SELECT name FROM pragma_table_info('audio_segment_files')
    )
    WHERE lower(name) GLOB '*api_key*'
       OR lower(name) GLOB '*secret*'
       OR lower(name) GLOB '*token*'
       OR lower(name) GLOB '*credential*'
       OR lower(name) GLOB '*password*'
       OR lower(name) GLOB '*authorization*'
       OR lower(name) GLOB '*access_key*';
  ")" = "0"
  pass "schema version, integrity, three-table boundary, and no-secret columns"
}

test_migration_repeat_strategy() {
  local db before_schema after_schema
  db="$(new_db migration-repeat)"
  insert_session "$db" "repeat-session" "microphone_only"
  before_schema="$(run_sql "$db" "SELECT count(*) FROM sqlite_schema;")"
  if "$SQLITE3_BIN" -bail "$db" < "$MIGRATION" >"$TMP_DIR/repeat.log" 2>&1; then
    echo "FAIL raw migration unexpectedly executed twice" >&2
    exit 1
  fi
  after_schema="$(run_sql "$db" "SELECT count(*) FROM sqlite_schema;")"
  test "$before_schema" = "$after_schema"
  test "$(run_sql "$db" "SELECT count(*) FROM recording_sessions WHERE id = 'repeat-session';")" = "1"
  test "$(run_sql "$db" "PRAGMA user_version;")" = "1"
  pass "raw migration repeat fails without changing schema or existing data"

  if test "$(run_sql "$db" "PRAGMA user_version;")" = "0"; then
    "$SQLITE3_BIN" -bail "$db" < "$MIGRATION"
  fi
  test "$(run_sql "$db" "SELECT count(*) FROM recording_sessions WHERE id = 'repeat-session';")" = "1"
  pass "version-gated runner strategy skips already-applied migration"
}

test_migration_failure_rolls_back() {
  local db broken
  db="$TMP_DIR/migration-rollback.db"
  broken="$TMP_DIR/0001-broken.sql"
  sed "s/PRAGMA user_version = 1;/THIS IS INTENTIONALLY INVALID;/" "$MIGRATION" > "$broken"
  if "$SQLITE3_BIN" -bail "$db" < "$broken" >"$TMP_DIR/rollback.log" 2>&1; then
    echo "FAIL intentionally broken migration unexpectedly succeeded" >&2
    exit 1
  fi
  test "$("$SQLITE3_BIN" "$db" "PRAGMA user_version;")" = "0"
  test "$("$SQLITE3_BIN" "$db" "
    SELECT count(*) FROM sqlite_schema
    WHERE type IN ('table', 'index', 'trigger')
      AND name NOT LIKE 'sqlite_%';
  ")" = "0"
  pass "migration failure rolls back all schema objects and version"
}

test_recovery_is_idempotent() {
  local db first_state second_state
  db="$(new_db recovery-idempotent)"
  insert_session "$db" "idempotent-session" "microphone_only"
  insert_writing_segment "$db" "idempotent-session" "idempotent-segment" 0
  insert_writing_file "$db" "idempotent-segment" "idempotent-file" "microphone"
  run_sql "$db" "
    UPDATE recording_sessions
    SET recording_status = 'failed', recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_recording'
    WHERE recording_status IN ('preparing', 'recording', 'paused', 'degraded', 'stopping');
    UPDATE audio_segments
    SET recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_segment_write'
    WHERE capture_status = 'writing';
    UPDATE audio_segment_files
    SET recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_file_write'
    WHERE file_status = 'writing';
  "
  first_state="$(run_sql "$db" "
    SELECT
      (SELECT count(*) FROM recording_sessions) || '/' ||
      (SELECT count(*) FROM audio_segments) || '/' ||
      (SELECT count(*) FROM audio_segment_files) || '/' ||
      (SELECT recovery_status FROM audio_segments WHERE id = 'idempotent-segment');
  ")"
  run_sql "$db" "
    UPDATE recording_sessions
    SET recording_status = 'failed', recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_recording'
    WHERE recording_status IN ('preparing', 'recording', 'paused', 'degraded', 'stopping');
    UPDATE audio_segments
    SET recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_segment_write'
    WHERE capture_status = 'writing';
    UPDATE audio_segment_files
    SET recovery_status = 'pending',
        recovery_reason_code = 'app_exit_during_file_write'
    WHERE file_status = 'writing';
  "
  second_state="$(run_sql "$db" "
    SELECT
      (SELECT count(*) FROM recording_sessions) || '/' ||
      (SELECT count(*) FROM audio_segments) || '/' ||
      (SELECT count(*) FROM audio_segment_files) || '/' ||
      (SELECT recovery_status FROM audio_segments WHERE id = 'idempotent-segment');
  ")"
  test "$first_state" = "$second_state"
  pass "repeated abnormal-exit marking is idempotent and creates no duplicate records"
}

test_recovery_marker_covers_legacy_active_states() {
  local status db started_at
  for status in preparing recording stopping; do
    db="$(new_db "recovery-$status")"
    if test "$status" = "preparing"; then
      started_at="NULL"
    else
      started_at="'2026-06-10T00:00:00Z'"
    fi
    run_sql "$db" "
      INSERT INTO recording_sessions (
        id, recording_status, source_mode, session_directory,
        segment_duration_ms, started_at, created_at, updated_at
      ) VALUES (
        '$status-session', '$status', 'microphone_only',
        '/app-data/$status-session', 600000, $started_at,
        '2026-06-10T00:00:00Z', '2026-06-10T00:00:00Z'
      );
    "
    run_recovery_marker "$db"
    test "$(run_sql "$db" "
      SELECT recording_status || '/' || recovery_status || '/' || recovery_reason_code
      FROM recording_sessions WHERE id = '$status-session';
    ")" = "failed/pending/app_exit_during_recording"
    case "$(list_recovery_candidates "$db")" in
      *"$status-session"*) ;;
      *) echo "FAIL recovery candidate query omitted legacy $status session" >&2; exit 1 ;;
    esac
  done
  pass "startup recovery marks and lists legacy preparing, recording, and stopping sessions"
}

test_recovery_marker_preserves_writing_part_and_is_idempotent() {
  local db first_snapshot second_snapshot candidates
  db="$(new_db recovery-marker-idempotent)"
  insert_session "$db" "marker-session" "microphone_only"
  insert_writing_segment "$db" "marker-session" "marker-segment" 0
  insert_writing_file "$db" "marker-segment" "marker-file" "microphone"

  run_recovery_marker "$db"
  first_snapshot="$(run_sql "$db" "
    SELECT
      (SELECT count(*) FROM recording_sessions) || '/' ||
      (SELECT count(*) FROM audio_segments) || '/' ||
      (SELECT count(*) FROM audio_segment_files) || '/' ||
      (SELECT recording_status || ':' || recovery_status FROM recording_sessions WHERE id = 'marker-session') || '/' ||
      (SELECT capture_status || ':' || recovery_status || ':' || updated_at FROM audio_segments WHERE id = 'marker-segment') || '/' ||
      (SELECT file_status || ':' || recovery_status || ':' || temporary_file_path || ':' || updated_at FROM audio_segment_files WHERE id = 'marker-file');
  ")"

  run_recovery_marker "$db"
  second_snapshot="$(run_sql "$db" "
    SELECT
      (SELECT count(*) FROM recording_sessions) || '/' ||
      (SELECT count(*) FROM audio_segments) || '/' ||
      (SELECT count(*) FROM audio_segment_files) || '/' ||
      (SELECT recording_status || ':' || recovery_status FROM recording_sessions WHERE id = 'marker-session') || '/' ||
      (SELECT capture_status || ':' || recovery_status || ':' || updated_at FROM audio_segments WHERE id = 'marker-segment') || '/' ||
      (SELECT file_status || ':' || recovery_status || ':' || temporary_file_path || ':' || updated_at FROM audio_segment_files WHERE id = 'marker-file');
  ")"

  test "$first_snapshot" = "$second_snapshot"
  test "$(run_sql "$db" "SELECT capture_status FROM audio_segments WHERE id = 'marker-segment';")" = "writing"
  test "$(run_sql "$db" "SELECT file_status FROM audio_segment_files WHERE id = 'marker-file';")" = "writing"
  test "$(run_sql "$db" "SELECT substr(temporary_file_path, -5) FROM audio_segment_files WHERE id = 'marker-file';")" = ".part"
  test "$(run_sql "$db" "
    SELECT count(*) FROM audio_segments WHERE capture_status IN ('ready', 'recovered');
  ")" = "0"
  test "$(run_sql "$db" "
    SELECT count(*) FROM audio_segment_files WHERE file_status IN ('complete', 'recovered');
  ")" = "0"
  candidates="$(list_recovery_candidates "$db")"
  case "$candidates" in
    *"marker-session"*"marker-segment"*"marker-file"*".part"*) ;;
    *) echo "FAIL recovery candidate query did not return writing .part candidate" >&2; exit 1 ;;
  esac
  pass "recovery marker is idempotent, preserves writing .part, and never guesses ready"
}

test_recovery_queries_never_delete() {
  local db before after
  db="$(new_db recovery-no-delete)"
  insert_session "$db" "no-delete-session" "microphone_only"
  insert_writing_segment "$db" "no-delete-session" "no-delete-segment" 0
  insert_writing_file "$db" "no-delete-segment" "no-delete-file" "microphone"
  before="$(run_sql "$db" "
    SELECT
      (SELECT count(*) FROM recording_sessions) || '/' ||
      (SELECT count(*) FROM audio_segments) || '/' ||
      (SELECT count(*) FROM audio_segment_files);
  ")"
  run_recovery_marker "$db"
  list_recovery_candidates "$db" > "$TMP_DIR/recovery-candidates.out"
  after="$(run_sql "$db" "
    SELECT
      (SELECT count(*) FROM recording_sessions) || '/' ||
      (SELECT count(*) FROM audio_segments) || '/' ||
      (SELECT count(*) FROM audio_segment_files);
  ")"
  test "$before" = "$after"
  pass "recovery marker and candidate query never delete records"
}

test_single_track_commit
test_dual_track_commit_with_preview
test_missing_track_rejection
test_ready_reverse_guard
test_abnormal_recovery
test_hash_and_path_constraints
test_cross_platform_path_gate
test_secret_json_guards
test_frozen_defaults
test_phase_one_delete_guards
test_schema_integrity
test_migration_repeat_strategy
test_migration_failure_rolls_back
test_recovery_is_idempotent
test_recovery_marker_covers_legacy_active_states
test_recovery_marker_preserves_writing_part_and_is_idempotent
test_recovery_queries_never_delete

printf '\nSQLite contract verification passed: %s checks\n' "$PASS_COUNT"
