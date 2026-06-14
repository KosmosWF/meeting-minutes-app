-- Read-only Phase 1 recovery candidate query.
--
-- Paths returned here are local sensitive data. They must stay in the Rust
-- recovery scanner and must not be emitted directly to frontend events/logs.

SELECT
    sess.id AS session_id,
    sess.recording_status,
    sess.recovery_reason_code AS session_recovery_reason_code,
    sess.session_directory,
    seg.id AS segment_id,
    seg.segment_index,
    seg.capture_status,
    seg.recovery_reason_code AS segment_recovery_reason_code,
    file.id AS file_id,
    file.file_role,
    file.file_status,
    file.recovery_reason_code AS file_recovery_reason_code,
    file.file_path,
    file.temporary_file_path
FROM recording_sessions AS sess
LEFT JOIN audio_segments AS seg ON seg.session_id = sess.id
LEFT JOIN audio_segment_files AS file ON file.segment_id = seg.id
WHERE sess.recovery_status = 'pending'
   OR seg.recovery_status = 'pending'
   OR file.recovery_status = 'pending'
ORDER BY sess.created_at, seg.segment_index, file.file_role;
