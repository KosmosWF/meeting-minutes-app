-- Phase 1 startup recovery marker.
--
-- This operation is intentionally conservative:
-- - It does not inspect the filesystem.
-- - It does not mark any segment or file ready/recovered.
-- - It does not delete or rename anything.
-- - Repeating it does not create records or change an already-pending marker.

BEGIN IMMEDIATE;

UPDATE recording_sessions
SET recording_status = 'failed',
    recovery_status = 'pending',
    recovery_reason_code = 'app_exit_during_recording',
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE recording_status IN (
    'preparing',
    'recording',
    'paused',
    'degraded',
    'stopping'
);

UPDATE audio_segments
SET recovery_status = 'pending',
    recovery_reason_code = 'app_exit_during_segment_write',
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE capture_status = 'writing'
  AND (
      recovery_status <> 'pending'
      OR recovery_reason_code <> 'app_exit_during_segment_write'
      OR recovery_reason_code IS NULL
  );

UPDATE audio_segment_files
SET recovery_status = 'pending',
    recovery_reason_code = 'app_exit_during_file_write',
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE file_status = 'writing'
  AND (
      recovery_status <> 'pending'
      OR recovery_reason_code <> 'app_exit_during_file_write'
      OR recovery_reason_code IS NULL
  );

COMMIT;
