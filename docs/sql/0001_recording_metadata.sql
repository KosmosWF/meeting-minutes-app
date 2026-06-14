-- Phase 1 recording metadata contract.
-- Contains no API/provider/credential fields and performs no external I/O.
--
-- Connection setup required on every SQLite connection:
--   PRAGMA foreign_keys = ON;
--   PRAGMA busy_timeout = 5000;
--
-- Recommended once, outside this transaction:
--   PRAGMA journal_mode = WAL;
--   PRAGMA synchronous = FULL;

BEGIN IMMEDIATE;

CREATE TABLE recording_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    recording_status TEXT NOT NULL CHECK (
        recording_status IN (
            'preparing',
            'recording',
            'paused',
            'degraded',
            'stopping',
            'stopped',
            'failed'
        )
    ),
    recovery_status TEXT NOT NULL DEFAULT 'not_required' CHECK (
        recovery_status IN (
            'not_required',
            'pending',
            'in_progress',
            'completed',
            'failed'
        )
    ),
    recovery_reason_code TEXT,
    source_mode TEXT NOT NULL CHECK (
        source_mode IN ('microphone_only', 'microphone_and_system')
    ),
    session_directory TEXT NOT NULL CHECK (
        length(trim(session_directory)) > 0
        AND instr(session_directory, char(0)) = 0
        AND (
            substr(session_directory, 1, 1) = '/'
            OR (
                length(session_directory) >= 3
                AND substr(session_directory, 2, 1) = ':'
                AND substr(session_directory, 3, 1) IN ('/', '\')
            )
            OR substr(session_directory, 1, 2) = '\\'
        )
        AND substr(session_directory, -1) NOT IN ('/', '\')
        AND session_directory NOT GLOB '*/../*'
        AND session_directory NOT GLOB '*\..\*'
        AND session_directory NOT GLOB '*/..'
        AND session_directory NOT GLOB '*\..'
    ),
    segment_duration_ms INTEGER NOT NULL CHECK (
        segment_duration_ms IN (300000, 600000, 900000, 1200000, 1800000)
    ),
    effective_duration_ms INTEGER NOT NULL DEFAULT 0 CHECK (
        effective_duration_ms >= 0
    ),
    retain_audio INTEGER NOT NULL DEFAULT 1 CHECK (retain_audio = 1),
    started_at TEXT,
    stopped_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (
        (recording_status = 'preparing' AND started_at IS NULL)
        OR (recording_status IN ('recording', 'paused', 'degraded', 'stopping', 'stopped') AND started_at IS NOT NULL)
        OR recording_status = 'failed'
    ),
    CHECK (
        (recording_status = 'stopped' AND stopped_at IS NOT NULL)
        OR (recording_status <> 'stopped')
    ),
    CHECK (
        (recovery_status = 'not_required' AND recovery_reason_code IS NULL)
        OR (recovery_status <> 'not_required' AND recovery_reason_code IS NOT NULL)
    )
);

-- The first-phase product contract allows only one active recording session.
CREATE UNIQUE INDEX ux_recording_sessions_single_active
ON recording_sessions ((1))
WHERE recording_status IN (
    'preparing',
    'recording',
    'paused',
    'degraded',
    'stopping'
);

CREATE INDEX ix_recording_sessions_recovery
ON recording_sessions (recovery_status, updated_at);

CREATE TABLE audio_segments (
    id TEXT PRIMARY KEY NOT NULL,
    session_id TEXT NOT NULL,
    segment_index INTEGER NOT NULL CHECK (segment_index >= 0),
    started_offset_ms INTEGER NOT NULL CHECK (started_offset_ms >= 0),
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    capture_status TEXT NOT NULL CHECK (
        capture_status IN (
            'writing',
            'ready',
            'recovered',
            'corrupt',
            'missing'
        )
    ),
    recovery_status TEXT NOT NULL DEFAULT 'not_required' CHECK (
        recovery_status IN (
            'not_required',
            'pending',
            'in_progress',
            'completed',
            'failed'
        )
    ),
    recovery_reason_code TEXT,
    pause_count INTEGER NOT NULL DEFAULT 0 CHECK (pause_count >= 0),
    dropped_frame_count INTEGER NOT NULL DEFAULT 0 CHECK (
        dropped_frame_count >= 0
    ),
    interruption_json TEXT NOT NULL DEFAULT '[]' CHECK (
        json_valid(interruption_json)
        AND json_type(interruption_json) = 'array'
    ),
    created_at TEXT NOT NULL,
    finalized_at TEXT,
    updated_at TEXT NOT NULL,
    FOREIGN KEY (session_id) REFERENCES recording_sessions (id)
        ON UPDATE RESTRICT
        ON DELETE RESTRICT,
    UNIQUE (session_id, segment_index),
    CHECK (
        (
            capture_status IN ('ready', 'recovered')
            AND duration_ms IS NOT NULL
            AND duration_ms > 0
            AND finalized_at IS NOT NULL
        )
        OR capture_status IN ('writing', 'corrupt', 'missing')
    ),
    CHECK (
        (capture_status = 'writing' AND finalized_at IS NULL)
        OR capture_status <> 'writing'
    ),
    CHECK (
        (recovery_status = 'not_required' AND recovery_reason_code IS NULL)
        OR (recovery_status <> 'not_required' AND recovery_reason_code IS NOT NULL)
    )
);

CREATE INDEX ix_audio_segments_session_status
ON audio_segments (session_id, capture_status, segment_index);

CREATE INDEX ix_audio_segments_recovery
ON audio_segments (recovery_status, updated_at);

CREATE TRIGGER trg_audio_segments_guard_secret_json_insert
BEFORE INSERT ON audio_segments
WHEN EXISTS (
    SELECT 1
    FROM json_tree(NEW.interruption_json)
    WHERE lower(COALESCE(key, '')) IN (
        'api_key', 'apikey', 'secret', 'token', 'access_token',
        'refresh_token', 'authorization', 'password', 'credential'
    )
)
BEGIN
    SELECT RAISE(ABORT, 'interruption metadata cannot contain secret fields');
END;

CREATE TRIGGER trg_audio_segments_guard_secret_json_update
BEFORE UPDATE OF interruption_json ON audio_segments
WHEN EXISTS (
    SELECT 1
    FROM json_tree(NEW.interruption_json)
    WHERE lower(COALESCE(key, '')) IN (
        'api_key', 'apikey', 'secret', 'token', 'access_token',
        'refresh_token', 'authorization', 'password', 'credential'
    )
)
BEGIN
    SELECT RAISE(ABORT, 'interruption metadata cannot contain secret fields');
END;

CREATE TABLE audio_segment_files (
    id TEXT PRIMARY KEY NOT NULL,
    segment_id TEXT NOT NULL,
    file_role TEXT NOT NULL CHECK (
        file_role IN ('microphone', 'system', 'mixed_preview')
    ),
    file_path TEXT NOT NULL UNIQUE CHECK (
        length(trim(file_path)) > 0
        AND instr(file_path, char(0)) = 0
        AND (
            substr(file_path, 1, 1) = '/'
            OR (
                length(file_path) >= 3
                AND substr(file_path, 2, 1) = ':'
                AND substr(file_path, 3, 1) IN ('/', '\')
            )
            OR substr(file_path, 1, 2) = '\\'
        )
        AND file_path NOT GLOB '*/../*'
        AND file_path NOT GLOB '*\..\*'
        AND file_path NOT GLOB '*/..'
        AND file_path NOT GLOB '*\..'
    ),
    temporary_file_path TEXT,
    mime_type TEXT,
    codec TEXT,
    sample_rate_hz INTEGER CHECK (
        sample_rate_hz IS NULL OR sample_rate_hz > 0
    ),
    channel_count INTEGER CHECK (
        channel_count IS NULL OR channel_count > 0
    ),
    frame_count INTEGER CHECK (frame_count IS NULL OR frame_count >= 0),
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    device_stable_id TEXT,
    device_display_name TEXT,
    file_size_bytes INTEGER CHECK (
        file_size_bytes IS NULL OR file_size_bytes >= 0
    ),
    sha256 TEXT CHECK (
        sha256 IS NULL
        OR (
            length(sha256) = 64
            AND lower(sha256) NOT GLOB '*[^0-9a-f]*'
        )
    ),
    file_status TEXT NOT NULL CHECK (
        file_status IN (
            'writing',
            'complete',
            'recovered',
            'corrupt',
            'missing'
        )
    ),
    recovery_status TEXT NOT NULL DEFAULT 'not_required' CHECK (
        recovery_status IN (
            'not_required',
            'pending',
            'in_progress',
            'completed',
            'failed'
        )
    ),
    recovery_reason_code TEXT,
    derivation_manifest_json TEXT,
    created_at TEXT NOT NULL,
    finalized_at TEXT,
    updated_at TEXT NOT NULL,
    FOREIGN KEY (segment_id) REFERENCES audio_segments (id)
        ON UPDATE RESTRICT
        ON DELETE RESTRICT,
    UNIQUE (segment_id, file_role),
    CHECK (
        temporary_file_path IS NULL
        OR (
            length(trim(temporary_file_path)) > 5
            AND temporary_file_path <> file_path
            AND substr(temporary_file_path, -5) = '.part'
            AND instr(temporary_file_path, char(0)) = 0
            AND temporary_file_path NOT GLOB '*/../*'
            AND temporary_file_path NOT GLOB '*\..\*'
            AND temporary_file_path NOT GLOB '*/..'
            AND temporary_file_path NOT GLOB '*\..'
        )
    ),
    CHECK (
        (file_status = 'writing' AND temporary_file_path IS NOT NULL AND finalized_at IS NULL)
        OR file_status <> 'writing'
    ),
    CHECK (
        file_status NOT IN ('complete', 'recovered')
        OR (
            temporary_file_path IS NULL
            AND mime_type IS NOT NULL
            AND codec IS NOT NULL
            AND sample_rate_hz IS NOT NULL
            AND channel_count IS NOT NULL
            AND frame_count IS NOT NULL
            AND frame_count > 0
            AND duration_ms IS NOT NULL
            AND duration_ms > 0
            AND file_size_bytes IS NOT NULL
            AND file_size_bytes > 0
            AND sha256 IS NOT NULL
            AND finalized_at IS NOT NULL
        )
    ),
    CHECK (
        (file_role = 'mixed_preview' AND derivation_manifest_json IS NOT NULL AND json_valid(derivation_manifest_json) AND json_type(derivation_manifest_json) = 'object')
        OR (file_role <> 'mixed_preview' AND derivation_manifest_json IS NULL)
    ),
    CHECK (
        (recovery_status = 'not_required' AND recovery_reason_code IS NULL)
        OR (recovery_status <> 'not_required' AND recovery_reason_code IS NOT NULL)
    )
);

CREATE INDEX ix_audio_segment_files_segment_status
ON audio_segment_files (segment_id, file_status, file_role);

CREATE INDEX ix_audio_segment_files_recovery
ON audio_segment_files (recovery_status, updated_at);

CREATE TRIGGER trg_audio_segment_files_guard_secret_json_insert
BEFORE INSERT ON audio_segment_files
WHEN NEW.derivation_manifest_json IS NOT NULL
 AND EXISTS (
    SELECT 1
    FROM json_tree(NEW.derivation_manifest_json)
    WHERE lower(COALESCE(key, '')) IN (
        'api_key', 'apikey', 'secret', 'token', 'access_token',
        'refresh_token', 'authorization', 'password', 'credential'
    )
 )
BEGIN
    SELECT RAISE(ABORT, 'derivation metadata cannot contain secret fields');
END;

CREATE TRIGGER trg_audio_segment_files_guard_secret_json_update
BEFORE UPDATE OF derivation_manifest_json ON audio_segment_files
WHEN NEW.derivation_manifest_json IS NOT NULL
 AND EXISTS (
    SELECT 1
    FROM json_tree(NEW.derivation_manifest_json)
    WHERE lower(COALESCE(key, '')) IN (
        'api_key', 'apikey', 'secret', 'token', 'access_token',
        'refresh_token', 'authorization', 'password', 'credential'
    )
 )
BEGIN
    SELECT RAISE(ABORT, 'derivation metadata cannot contain secret fields');
END;

-- SQLite performs a coarse containment gate. Rust must still canonicalize paths,
-- reject symlink escapes, and verify the selected directory before file I/O.
CREATE TRIGGER trg_audio_segment_files_guard_path_insert
BEFORE INSERT ON audio_segment_files
BEGIN
    SELECT CASE
        WHEN NOT EXISTS (
            SELECT 1
            FROM audio_segments AS seg
            JOIN recording_sessions AS sess ON sess.id = seg.session_id
            WHERE seg.id = NEW.segment_id
              AND (
                  substr(NEW.file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '/'
                  OR substr(NEW.file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '\'
              )
              AND (
                  NEW.temporary_file_path IS NULL
                  OR substr(NEW.temporary_file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '/'
                  OR substr(NEW.temporary_file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '\'
              )
        )
        THEN RAISE(ABORT, 'audio file paths must remain inside session directory')
    END;
END;

CREATE TRIGGER trg_audio_segment_files_guard_path_update
BEFORE UPDATE OF file_path, temporary_file_path ON audio_segment_files
BEGIN
    SELECT CASE
        WHEN NOT EXISTS (
            SELECT 1
            FROM audio_segments AS seg
            JOIN recording_sessions AS sess ON sess.id = seg.session_id
            WHERE seg.id = NEW.segment_id
              AND (
                  substr(NEW.file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '/'
                  OR substr(NEW.file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '\'
              )
              AND (
                  NEW.temporary_file_path IS NULL
                  OR substr(NEW.temporary_file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '/'
                  OR substr(NEW.temporary_file_path, 1, length(sess.session_directory) + 1)
                      = sess.session_directory || '\'
              )
        )
        THEN RAISE(ABORT, 'audio file paths must remain inside session directory')
    END;
END;

-- A logical segment may become ready only after all source-mode-required files
-- have committed complete/recovered metadata. Optional mixed files do not block it.
CREATE TRIGGER trg_audio_segments_guard_ready_insert
BEFORE INSERT ON audio_segments
WHEN NEW.capture_status = 'ready'
BEGIN
    SELECT RAISE(ABORT, 'segment cannot be inserted as ready; create it as writing first');
END;

CREATE TRIGGER trg_audio_segments_guard_ready_update
BEFORE UPDATE OF capture_status ON audio_segments
WHEN NEW.capture_status = 'ready'
BEGIN
    SELECT CASE
        WHEN OLD.capture_status NOT IN ('writing', 'recovered')
        THEN RAISE(ABORT, 'invalid segment transition to ready')
    END;

    SELECT CASE
        WHEN NOT EXISTS (
            SELECT 1
            FROM audio_segment_files AS f
            WHERE f.segment_id = NEW.id
              AND f.file_role = 'microphone'
              AND f.file_status IN ('complete', 'recovered')
        )
        THEN RAISE(ABORT, 'ready segment requires usable microphone file')
    END;

    SELECT CASE
        WHEN (
            SELECT s.source_mode
            FROM recording_sessions AS s
            WHERE s.id = NEW.session_id
        ) = 'microphone_and_system'
        AND NOT EXISTS (
            SELECT 1
            FROM audio_segment_files AS f
            WHERE f.segment_id = NEW.id
              AND f.file_role = 'system'
              AND f.file_status IN ('complete', 'recovered')
        )
        THEN RAISE(ABORT, 'dual-source ready segment requires usable system file')
    END;
END;

-- Stable identities make recovery reconciliation deterministic.
CREATE TRIGGER trg_audio_segments_guard_identity
BEFORE UPDATE OF session_id, segment_index ON audio_segments
BEGIN
    SELECT RAISE(ABORT, 'segment session_id and segment_index are immutable');
END;

CREATE TRIGGER trg_audio_segment_files_guard_identity
BEFORE UPDATE OF segment_id, file_role ON audio_segment_files
BEGIN
    SELECT RAISE(ABORT, 'file segment_id and file_role are immutable');
END;

CREATE TRIGGER trg_recording_sessions_guard_config
BEFORE UPDATE OF source_mode, session_directory, segment_duration_ms ON recording_sessions
BEGIN
    SELECT RAISE(ABORT, 'session source mode, directory, and segment duration are immutable');
END;

-- A required source file cannot be invalidated while its parent remains ready.
-- Recovery code must first move the parent segment to corrupt/missing.
CREATE TRIGGER trg_audio_segment_files_guard_required_downgrade
BEFORE UPDATE OF file_status ON audio_segment_files
WHEN NEW.file_status IN ('writing', 'corrupt', 'missing')
 AND EXISTS (
    SELECT 1
    FROM audio_segments AS seg
    JOIN recording_sessions AS sess ON sess.id = seg.session_id
    WHERE seg.id = NEW.segment_id
      AND seg.capture_status = 'ready'
      AND (
          NEW.file_role = 'microphone'
          OR (
              NEW.file_role = 'system'
              AND sess.source_mode = 'microphone_and_system'
          )
      )
 )
BEGIN
    SELECT RAISE(ABORT, 'invalidate parent ready segment before required file downgrade');
END;

-- Phase 1 has no deletion workflow. A later migration must deliberately replace
-- these guards when a user-confirmed deletion design is implemented.
CREATE TRIGGER trg_recording_sessions_no_delete
BEFORE DELETE ON recording_sessions
BEGIN
    SELECT RAISE(ABORT, 'phase 1 forbids recording session deletion');
END;

CREATE TRIGGER trg_audio_segments_no_delete
BEFORE DELETE ON audio_segments
BEGIN
    SELECT RAISE(ABORT, 'phase 1 forbids audio segment deletion');
END;

CREATE TRIGGER trg_audio_segment_files_no_delete
BEFORE DELETE ON audio_segment_files
BEGIN
    SELECT RAISE(ABORT, 'phase 1 forbids audio file metadata deletion');
END;

PRAGMA user_version = 1;

COMMIT;
