use super::{
    recovery::ConservativeRecoveryFileInspector,
    sqlite::{map_sqlite_error, Database},
};
use crate::domain::{
    error::AppErrorDto,
    ports::{
        AudioSegmentRepository, AudioTrackFileRepository, RecordingSessionRepository,
        RecoveryFileInspector,
    },
    recording::{
        AudioSegmentFileRecord, AudioSegmentRecord, RecordingSessionRecord, RecordingSourceMode,
        RecoveryFileCandidate, RecoveryFileInspection, RecoveryReportDto, WritingSegmentBundle,
    },
};
use rusqlite::{params, OptionalExtension};
use std::collections::HashSet;
use std::sync::Arc;

const LIST_PENDING_CANDIDATES: &str =
    include_str!("../../../docs/sql/recovery/list_pending_candidates.sql");

#[derive(Clone)]
pub struct SqliteRecordingRepository {
    database: Arc<Database>,
    recovery_file_inspector: Arc<dyn RecoveryFileInspector>,
}

impl SqliteRecordingRepository {
    pub fn new(database: Arc<Database>) -> Self {
        Self {
            database,
            recovery_file_inspector: Arc::new(ConservativeRecoveryFileInspector),
        }
    }

    pub fn pending_recovery_report(&self) -> Result<RecoveryReportDto, AppErrorDto> {
        let connection = self.database.connection()?;
        let (pending_sessions, pending_segments, pending_files) = connection
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM recording_sessions WHERE recovery_status = 'pending'),
                    (SELECT COUNT(*) FROM audio_segments WHERE recovery_status = 'pending'),
                    (SELECT COUNT(*) FROM audio_segment_files WHERE recovery_status = 'pending')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(map_sqlite_error)?;
        let mut statement = connection
            .prepare(LIST_PENDING_CANDIDATES)
            .map_err(map_sqlite_error)?;
        let candidates = statement
            .query_map([], |row| {
                let file_id: Option<String> = row.get(8)?;
                let Some(_) = file_id else {
                    return Ok(None);
                };
                Ok(Some(RecoveryFileCandidate {
                    session_directory: row.get(3)?,
                    file_path: row.get(12)?,
                    temporary_file_path: row.get(13)?,
                }))
            })
            .map_err(map_sqlite_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_sqlite_error)?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        drop(statement);
        drop(connection);

        let mut present_unverified_files = 0;
        let mut missing_files = 0;
        let mut unsafe_files = 0;
        let mut inspection_failed_files = 0;
        for candidate in &candidates {
            match self.recovery_file_inspector.inspect(candidate) {
                Ok(RecoveryFileInspection::PresentUnverified) => present_unverified_files += 1,
                Ok(RecoveryFileInspection::Missing) => missing_files += 1,
                Ok(RecoveryFileInspection::UnsafePath) => unsafe_files += 1,
                Err(_) => inspection_failed_files += 1,
            }
        }

        Ok(RecoveryReportDto {
            pending_sessions,
            pending_segments,
            pending_files,
            present_unverified_files,
            missing_files,
            unsafe_files,
            inspection_failed_files,
            file_inspection_performed: !candidates.is_empty(),
            file_verification_performed: false,
            message: "已只读检查待恢复候选；文件完整性核验尚未执行，未将任何片段判定为可用。"
                .into(),
        })
    }

    pub fn create_writing_segment_bundle(
        &self,
        segment: &AudioSegmentRecord,
        files: &[AudioSegmentFileRecord],
    ) -> Result<(), AppErrorDto> {
        if files.iter().any(|file| file.segment_id != segment.id) {
            return Err(AppErrorDto::invalid_request(
                "片段文件必须属于同一个逻辑片段。",
            ));
        }
        let roles = files
            .iter()
            .map(|file| file.file_role.as_str())
            .collect::<HashSet<_>>();
        if roles.len() != files.len() || roles.contains("mixed_preview") {
            return Err(AppErrorDto::invalid_request(
                "初始片段只能包含不重复的必需原始轨。",
            ));
        }

        let mut connection = self.database.connection()?;
        let transaction = connection.transaction().map_err(map_sqlite_error)?;
        let source_mode: String = transaction
            .query_row(
                "SELECT source_mode FROM recording_sessions WHERE id = ?1",
                [&segment.session_id],
                |row| row.get(0),
            )
            .map_err(map_sqlite_error)?;
        let required_roles = match source_mode.as_str() {
            "microphone_only" => ["microphone"].as_slice(),
            "microphone_and_system" => ["microphone", "system"].as_slice(),
            _ => {
                return Err(AppErrorDto::state_conflict(
                    "录音会话来源模式不可识别。",
                ))
            }
        };
        if files.len() != required_roles.len()
            || required_roles.iter().any(|role| !roles.contains(role))
        {
            return Err(AppErrorDto::invalid_request(
                "片段未包含当前来源模式所需的全部原始轨。",
            ));
        }

        transaction
            .execute(
                "INSERT INTO audio_segments (
                    id, session_id, segment_index, started_offset_ms,
                    capture_status, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, 'writing', ?5, ?5)",
                params![
                    segment.id,
                    segment.session_id,
                    segment.segment_index,
                    segment.started_offset_ms,
                    segment.created_at
                ],
            )
            .map_err(map_sqlite_error)?;
        for file in files {
            transaction
                .execute(
                    "INSERT INTO audio_segment_files (
                        id, segment_id, file_role, file_path, temporary_file_path,
                        file_status, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, 'writing', ?6, ?6)",
                    params![
                        file.id,
                        file.segment_id,
                        file.file_role,
                        file.file_path,
                        file.temporary_file_path,
                        file.created_at
                    ],
                )
                .map_err(map_sqlite_error)?;
        }
        transaction.commit().map_err(map_sqlite_error)
    }
}

impl RecordingSessionRepository for SqliteRecordingRepository {
    fn create_preparing(&self, session: &RecordingSessionRecord) -> Result<(), AppErrorDto> {
        let source_mode = match session.source_mode {
            RecordingSourceMode::MicrophoneOnly => "microphone_only",
            RecordingSourceMode::MicrophoneAndSystem => "microphone_and_system",
        };
        let connection = self.database.connection()?;
        connection
            .execute(
                "INSERT INTO recording_sessions (
                    id, recording_status, source_mode, session_directory,
                    segment_duration_ms, created_at, updated_at
                 ) VALUES (?1, 'preparing', ?2, ?3, ?4, ?5, ?5)",
                params![
                    session.id,
                    source_mode,
                    session.session_directory,
                    session.segment_duration_ms,
                    session.created_at
                ],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    fn update_status(
        &self,
        session_id: &str,
        expected_status: &str,
        next_status: &str,
        updated_at: &str,
    ) -> Result<(), AppErrorDto> {
        let connection = self.database.connection()?;
        let changed = connection
            .execute(
                "UPDATE recording_sessions
                 SET recording_status = ?1,
                     started_at = CASE WHEN ?1 = 'recording' AND started_at IS NULL THEN ?3 ELSE started_at END,
                     stopped_at = CASE WHEN ?1 = 'stopped' THEN ?3 ELSE stopped_at END,
                     updated_at = ?3
                 WHERE id = ?2 AND recording_status = ?4",
                params![next_status, session_id, updated_at, expected_status],
            )
            .map_err(map_sqlite_error)?;
        require_one(changed, "录音会话状态已变化")
    }
}

impl AudioSegmentRepository for SqliteRecordingRepository {
    fn create_writing(&self, segment: &AudioSegmentRecord) -> Result<(), AppErrorDto> {
        let connection = self.database.connection()?;
        connection
            .execute(
                "INSERT INTO audio_segments (
                    id, session_id, segment_index, started_offset_ms,
                    capture_status, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, 'writing', ?5, ?5)",
                params![
                    segment.id,
                    segment.session_id,
                    segment.segment_index,
                    segment.started_offset_ms,
                    segment.created_at
                ],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    fn create_writing_bundle(&self, bundle: &WritingSegmentBundle) -> Result<(), AppErrorDto> {
        let mut connection = self.database.connection()?;
        let transaction = connection.transaction().map_err(map_sqlite_error)?;
        transaction
            .execute(
                "INSERT INTO audio_segments (
                    id, session_id, segment_index, started_offset_ms,
                    capture_status, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, 'writing', ?5, ?5)",
                params![
                    bundle.segment.id,
                    bundle.segment.session_id,
                    bundle.segment.segment_index,
                    bundle.segment.started_offset_ms,
                    bundle.segment.created_at
                ],
            )
            .map_err(map_sqlite_error)?;
        for file in &bundle.files {
            transaction
                .execute(
                    "INSERT INTO audio_segment_files (
                        id, segment_id, file_role, file_path, temporary_file_path,
                        file_status, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, 'writing', ?6, ?6)",
                    params![
                        file.id,
                        file.segment_id,
                        file.file_role,
                        file.file_path,
                        file.temporary_file_path,
                        file.created_at
                    ],
                )
                .map_err(map_sqlite_error)?;
        }
        transaction.commit().map_err(map_sqlite_error)
    }

    fn mark_ready(
        &self,
        segment_id: &str,
        duration_ms: u64,
        finalized_at: &str,
    ) -> Result<(), AppErrorDto> {
        let mut connection = self.database.connection()?;
        let transaction = connection.transaction().map_err(map_sqlite_error)?;
        let session_id: String = transaction
            .query_row(
                "SELECT session_id FROM audio_segments WHERE id = ?1 AND capture_status IN ('writing', 'recovered')",
                [segment_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?
            .ok_or_else(|| AppErrorDto::state_conflict("片段不存在或状态已变化。"))?;
        let changed = transaction
            .execute(
                "UPDATE audio_segments
                 SET capture_status = 'ready', duration_ms = ?2, finalized_at = ?3, updated_at = ?3
                 WHERE id = ?1 AND capture_status IN ('writing', 'recovered')",
                params![segment_id, duration_ms, finalized_at],
            )
            .map_err(map_sqlite_error)?;
        require_one(changed, "片段状态已变化")?;
        transaction
            .execute(
                "UPDATE recording_sessions
                 SET effective_duration_ms = effective_duration_ms + ?2, updated_at = ?3
                 WHERE id = ?1",
                params![session_id, duration_ms, finalized_at],
            )
            .map_err(map_sqlite_error)?;
        transaction.commit().map_err(map_sqlite_error)?;
        Ok(())
    }
}

impl AudioTrackFileRepository for SqliteRecordingRepository {
    fn create_writing(&self, file: &AudioSegmentFileRecord) -> Result<(), AppErrorDto> {
        let connection = self.database.connection()?;
        connection
            .execute(
                "INSERT INTO audio_segment_files (
                    id, segment_id, file_role, file_path, temporary_file_path,
                    file_status, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 'writing', ?6, ?6)",
                params![
                    file.id,
                    file.segment_id,
                    file.file_role,
                    file.file_path,
                    file.temporary_file_path,
                    file.created_at
                ],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    fn mark_complete(&self, file: &AudioSegmentFileRecord) -> Result<(), AppErrorDto> {
        let connection = self.database.connection()?;
        let changed = connection
            .execute(
                "UPDATE audio_segment_files
                 SET temporary_file_path = NULL, mime_type = ?2, codec = ?3,
                     sample_rate_hz = ?4, channel_count = ?5, frame_count = ?6,
                     duration_ms = ?7, file_size_bytes = ?8, sha256 = ?9,
                     file_status = 'complete', finalized_at = ?10, updated_at = ?10
                 WHERE id = ?1 AND file_status = 'writing'",
                params![
                    file.id,
                    file.mime_type,
                    file.codec,
                    file.sample_rate_hz,
                    file.channel_count,
                    file.frame_count,
                    file.duration_ms,
                    file.file_size_bytes,
                    file.sha256,
                    file.finalized_at
                ],
            )
            .map_err(map_sqlite_error)?;
        require_one(changed, "轨道文件状态已变化")
    }

    fn list_by_segment(&self, segment_id: &str) -> Result<Vec<AudioSegmentFileRecord>, AppErrorDto> {
        let connection = self.database.connection()?;
        let mut statement = connection
            .prepare(
                "SELECT id, segment_id, file_role, file_path, temporary_file_path,
                        mime_type, codec, sample_rate_hz, channel_count, frame_count,
                        duration_ms, file_size_bytes, sha256, file_status, created_at, finalized_at
                 FROM audio_segment_files WHERE segment_id = ?1 ORDER BY file_role",
            )
            .map_err(map_sqlite_error)?;
        let files = statement
            .query_map([segment_id], |row| {
                Ok(AudioSegmentFileRecord {
                    id: row.get(0)?,
                    segment_id: row.get(1)?,
                    file_role: row.get(2)?,
                    file_path: row.get(3)?,
                    temporary_file_path: row.get(4)?,
                    mime_type: row.get(5)?,
                    codec: row.get(6)?,
                    sample_rate_hz: row.get(7)?,
                    channel_count: row.get(8)?,
                    frame_count: row.get(9)?,
                    duration_ms: row.get(10)?,
                    file_size_bytes: row.get(11)?,
                    sha256: row.get(12)?,
                    file_status: row.get(13)?,
                    created_at: row.get(14)?,
                    finalized_at: row.get(15)?,
                })
            })
            .map_err(map_sqlite_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_sqlite_error)?;
        Ok(files)
    }
}

fn require_one(changed: usize, message: &str) -> Result<(), AppErrorDto> {
    if changed == 1 {
        Ok(())
    } else {
        Err(AppErrorDto::state_conflict(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    const NOW: &str = "2026-06-11T00:00:00Z";

    struct FailingRecoveryFileInspector;

    impl RecoveryFileInspector for FailingRecoveryFileInspector {
        fn inspect(
            &self,
            candidate: &RecoveryFileCandidate,
        ) -> Result<RecoveryFileInspection, AppErrorDto> {
            Err(AppErrorDto::persistence(format!(
                "injected failure for {}",
                candidate.file_path
            )))
        }
    }

    fn repository() -> SqliteRecordingRepository {
        SqliteRecordingRepository::new(Arc::new(Database::open_in_memory().unwrap()))
    }

    fn session(id: &str, mode: RecordingSourceMode) -> RecordingSessionRecord {
        session_at(id, mode, &format!("/tmp/{id}"))
    }

    fn session_at(
        id: &str,
        mode: RecordingSourceMode,
        session_directory: &str,
    ) -> RecordingSessionRecord {
        RecordingSessionRecord {
            id: id.into(),
            source_mode: mode,
            session_directory: session_directory.into(),
            segment_duration_ms: 600_000,
            created_at: NOW.into(),
        }
    }

    fn segment(session_id: &str) -> AudioSegmentRecord {
        AudioSegmentRecord {
            id: "segment-1".into(),
            session_id: session_id.into(),
            segment_index: 0,
            started_offset_ms: 0,
            created_at: NOW.into(),
        }
    }

    fn writing_file(role: &str) -> AudioSegmentFileRecord {
        AudioSegmentFileRecord {
            id: format!("{role}-1"),
            segment_id: "segment-1".into(),
            file_role: role.into(),
            file_path: format!("/tmp/session-1/{role}.wav"),
            temporary_file_path: Some(format!("/tmp/session-1/{role}.wav.part")),
            mime_type: None,
            codec: None,
            sample_rate_hz: None,
            channel_count: None,
            frame_count: None,
            duration_ms: None,
            file_size_bytes: None,
            sha256: None,
            file_status: "writing".into(),
            created_at: NOW.into(),
            finalized_at: None,
        }
    }

    fn complete(mut file: AudioSegmentFileRecord) -> AudioSegmentFileRecord {
        file.mime_type = Some("audio/wav".into());
        file.codec = Some("pcm_s16le".into());
        file.sample_rate_hz = Some(48_000);
        file.channel_count = Some(1);
        file.frame_count = Some(48_000);
        file.duration_ms = Some(1_000);
        file.file_size_bytes = Some(96_044);
        file.sha256 = Some("a".repeat(64));
        file.finalized_at = Some(NOW.into());
        file
    }

    #[test]
    fn dual_source_ready_requires_both_source_files() {
        let repo = repository();
        repo.create_preparing(&session("session-1", RecordingSourceMode::MicrophoneAndSystem))
            .unwrap();
        AudioSegmentRepository::create_writing(&repo, &segment("session-1")).unwrap();
        let microphone = writing_file("microphone");
        AudioTrackFileRepository::create_writing(&repo, &microphone).unwrap();
        repo.mark_complete(&complete(microphone)).unwrap();
        assert!(repo.mark_ready("segment-1", 1_000, NOW).is_err());

        let system = writing_file("system");
        AudioTrackFileRepository::create_writing(&repo, &system).unwrap();
        repo.mark_complete(&complete(system)).unwrap();
        repo.mark_ready("segment-1", 1_000, NOW).unwrap();
    }

    #[test]
    fn phase_one_database_forbids_delete() {
        let repo = repository();
        repo.create_preparing(&session("session-1", RecordingSourceMode::MicrophoneOnly))
            .unwrap();
        let connection = repo.database.connection().unwrap();
        assert!(connection
            .execute("DELETE FROM recording_sessions WHERE id = 'session-1'", [])
            .is_err());
    }

    #[test]
    fn writing_bundle_is_atomic_when_a_track_is_invalid() {
        let repo = repository();
        repo.create_preparing(&session("session-1", RecordingSourceMode::MicrophoneAndSystem))
            .unwrap();
        let mut invalid_system = writing_file("system");
        invalid_system.temporary_file_path = Some("/outside/session/system.wav.part".into());
        let bundle = WritingSegmentBundle {
            segment: segment("session-1"),
            files: vec![writing_file("microphone"), invalid_system],
        };
        assert!(repo.create_writing_bundle(&bundle).is_err());
        let connection = repo.database.connection().unwrap();
        let segment_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM audio_segments", [], |row| row.get(0))
            .unwrap();
        let file_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM audio_segment_files", [], |row| row.get(0))
            .unwrap();
        assert_eq!((segment_count, file_count), (0, 0));
    }

    #[test]
    fn recovery_report_is_read_only_and_does_not_mark_new_candidates() {
        let repo = repository();
        repo.create_preparing(&session("session-1", RecordingSourceMode::MicrophoneOnly))
            .unwrap();

        let first = repo.pending_recovery_report().unwrap();
        let second = repo.pending_recovery_report().unwrap();

        assert_eq!(first.pending_sessions, 0);
        assert_eq!(first.pending_segments, 0);
        assert_eq!(first.pending_files, 0);
        assert!(!first.file_inspection_performed);
        assert!(!first.file_verification_performed);
        assert_eq!(second.pending_sessions, first.pending_sessions);
        assert_eq!(second.pending_segments, first.pending_segments);
        assert_eq!(second.pending_files, first.pending_files);

        let connection = repo.database.connection().unwrap();
        let state: (String, String) = connection
            .query_row(
                "SELECT recording_status, recovery_status
                 FROM recording_sessions WHERE id = 'session-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(state, ("preparing".into(), "not_required".into()));
    }

    #[test]
    fn recovery_report_scans_pending_files_without_mutating_database_or_files() {
        let repo = repository();
        let directory = std::env::temp_dir().join(format!(
            "meeting-minutes-readonly-recovery-{}",
            Uuid::new_v4()
        ));
        fs::create_dir_all(&directory).unwrap();
        let directory_text = directory.to_string_lossy().into_owned();
        repo.create_preparing(&session_at(
            "session-readonly",
            RecordingSourceMode::MicrophoneOnly,
            &directory_text,
        ))
        .unwrap();
        let mut file = writing_file("microphone");
        file.segment_id = "segment-1".into();
        file.file_path = directory.join("microphone.wav").to_string_lossy().into_owned();
        file.temporary_file_path =
            Some(directory.join("microphone.wav.part").to_string_lossy().into_owned());
        fs::write(file.temporary_file_path.as_ref().unwrap(), b"unfinished audio").unwrap();
        repo.create_writing_segment_bundle(&segment("session-readonly"), &[file])
            .unwrap();
        repo.database.mark_abandoned_pending().unwrap();

        let before_database: (String, String, String, String) = {
            let connection = repo.database.connection().unwrap();
            connection
                .query_row(
                    "SELECT sess.recording_status, sess.recovery_status,
                            seg.capture_status, file.file_status
                     FROM recording_sessions AS sess
                     JOIN audio_segments AS seg ON seg.session_id = sess.id
                     JOIN audio_segment_files AS file ON file.segment_id = seg.id
                     WHERE sess.id = 'session-readonly'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap()
        };
        let before_file = fs::read(directory.join("microphone.wav.part")).unwrap();

        let first = repo.pending_recovery_report().unwrap();
        let second = repo.pending_recovery_report().unwrap();

        assert_eq!(first.pending_sessions, 1);
        assert_eq!(first.pending_segments, 1);
        assert_eq!(first.pending_files, 1);
        assert_eq!(first.present_unverified_files, 1);
        assert_eq!(first.missing_files, 0);
        assert_eq!(first.unsafe_files, 0);
        assert_eq!(first.inspection_failed_files, 0);
        assert!(first.file_inspection_performed);
        assert!(!first.file_verification_performed);
        assert_eq!(second.present_unverified_files, first.present_unverified_files);
        assert_eq!(second.missing_files, first.missing_files);
        assert_eq!(second.unsafe_files, first.unsafe_files);
        assert_eq!(
            second.inspection_failed_files,
            first.inspection_failed_files
        );
        assert!(!first.message.contains(&directory_text));

        let after_database: (String, String, String, String) = {
            let connection = repo.database.connection().unwrap();
            connection
                .query_row(
                    "SELECT sess.recording_status, sess.recovery_status,
                            seg.capture_status, file.file_status
                     FROM recording_sessions AS sess
                     JOIN audio_segments AS seg ON seg.session_id = sess.id
                     JOIN audio_segment_files AS file ON file.segment_id = seg.id
                     WHERE sess.id = 'session-readonly'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap()
        };
        assert_eq!(after_database, before_database);
        assert_eq!(
            fs::read(directory.join("microphone.wav.part")).unwrap(),
            before_file
        );
        assert!(!directory.join("microphone.wav").exists());
    }

    #[cfg(unix)]
    #[test]
    fn recovery_report_aggregates_missing_and_unsafe_without_leaking_paths() {
        use std::os::unix::fs::symlink;

        let repo = repository();
        let directory = std::env::temp_dir().join(format!(
            "meeting-minutes-redacted-recovery-{}",
            Uuid::new_v4()
        ));
        fs::create_dir_all(&directory).unwrap();
        let directory_text = directory.to_string_lossy().into_owned();
        repo.create_preparing(&session_at(
            "session-redacted",
            RecordingSourceMode::MicrophoneAndSystem,
            &directory_text,
        ))
        .unwrap();

        let mut microphone = writing_file("microphone");
        microphone.file_path = directory.join("microphone.wav").to_string_lossy().into_owned();
        microphone.temporary_file_path =
            Some(directory.join("microphone.wav.part").to_string_lossy().into_owned());
        let mut system = writing_file("system");
        system.file_path = directory.join("system.wav").to_string_lossy().into_owned();
        system.temporary_file_path =
            Some(directory.join("system.wav.part").to_string_lossy().into_owned());
        let outside = std::env::temp_dir().join(format!("outside-{}.wav", Uuid::new_v4()));
        fs::write(&outside, b"outside").unwrap();
        symlink(&outside, &system.file_path).unwrap();

        repo.create_writing_segment_bundle(
            &segment("session-redacted"),
            &[microphone, system.clone()],
        )
        .unwrap();
        repo.database.mark_abandoned_pending().unwrap();
        let before_link = fs::read_link(&system.file_path).unwrap();

        let report = repo.pending_recovery_report().unwrap();

        assert_eq!(report.pending_files, 2);
        assert_eq!(report.present_unverified_files, 0);
        assert_eq!(report.missing_files, 1);
        assert_eq!(report.unsafe_files, 1);
        assert_eq!(report.inspection_failed_files, 0);
        assert!(report.file_inspection_performed);
        assert!(!report.file_verification_performed);
        assert!(!report.message.contains(&directory_text));
        assert!(!report.message.contains(&outside.to_string_lossy().into_owned()));
        assert_eq!(fs::read_link(&system.file_path).unwrap(), before_link);
        assert!(!directory.join("microphone.wav").exists());
        assert!(!directory.join("microphone.wav.part").exists());
    }

    #[test]
    fn recovery_report_redacts_inspector_failures_and_keeps_pending_facts_unchanged() {
        let database = Arc::new(Database::open_in_memory().unwrap());
        let repo = SqliteRecordingRepository {
            database,
            recovery_file_inspector: Arc::new(FailingRecoveryFileInspector),
        };
        let directory = std::env::temp_dir().join(format!(
            "meeting-minutes-failing-recovery-{}",
            Uuid::new_v4()
        ));
        fs::create_dir_all(&directory).unwrap();
        let directory_text = directory.to_string_lossy().into_owned();
        repo.create_preparing(&session_at(
            "session-failing-inspector",
            RecordingSourceMode::MicrophoneOnly,
            &directory_text,
        ))
        .unwrap();
        let mut file = writing_file("microphone");
        file.file_path = directory.join("microphone.wav").to_string_lossy().into_owned();
        file.temporary_file_path =
            Some(directory.join("microphone.wav.part").to_string_lossy().into_owned());
        fs::write(file.temporary_file_path.as_ref().unwrap(), b"preserve me").unwrap();
        repo.create_writing_segment_bundle(&segment("session-failing-inspector"), &[file])
            .unwrap();
        repo.database.mark_abandoned_pending().unwrap();
        let before_file = fs::read(directory.join("microphone.wav.part")).unwrap();

        let report = repo.pending_recovery_report().unwrap();

        assert_eq!(report.pending_files, 1);
        assert_eq!(report.present_unverified_files, 0);
        assert_eq!(report.missing_files, 0);
        assert_eq!(report.unsafe_files, 0);
        assert_eq!(report.inspection_failed_files, 1);
        assert!(report.file_inspection_performed);
        assert!(!report.file_verification_performed);
        assert!(!report.message.contains(&directory_text));
        assert!(!report.message.contains("injected failure"));
        assert_eq!(
            fs::read(directory.join("microphone.wav.part")).unwrap(),
            before_file
        );

        let connection = repo.database.connection().unwrap();
        let state: (String, String, String, String) = connection
            .query_row(
                "SELECT sess.recording_status, sess.recovery_status,
                        seg.capture_status, file.file_status
                 FROM recording_sessions AS sess
                 JOIN audio_segments AS seg ON seg.session_id = sess.id
                 JOIN audio_segment_files AS file ON file.segment_id = seg.id
                 WHERE sess.id = 'session-failing-inspector'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            state,
            (
                "failed".into(),
                "pending".into(),
                "writing".into(),
                "writing".into()
            )
        );
    }

    #[test]
    fn segment_bundle_atomically_creates_all_required_tracks() {
        let repo = repository();
        repo.create_preparing(&session("session-1", RecordingSourceMode::MicrophoneAndSystem))
            .unwrap();
        repo.create_writing_segment_bundle(
            &segment("session-1"),
            &[writing_file("microphone"), writing_file("system")],
        )
        .unwrap();

        let connection = repo.database.connection().unwrap();
        let segment_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM audio_segments", [], |row| row.get(0))
            .unwrap();
        let file_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM audio_segment_files", [], |row| row.get(0))
            .unwrap();
        assert_eq!(segment_count, 1);
        assert_eq!(file_count, 2);
    }

    #[test]
    fn segment_bundle_rolls_back_when_any_required_track_is_invalid() {
        let repo = repository();
        repo.create_preparing(&session("session-1", RecordingSourceMode::MicrophoneAndSystem))
            .unwrap();
        let mut invalid_system = writing_file("system");
        invalid_system.file_path = "/tmp/outside-system.wav".into();
        invalid_system.temporary_file_path = Some("/tmp/outside-system.wav.part".into());

        assert!(repo
            .create_writing_segment_bundle(
                &segment("session-1"),
                &[writing_file("microphone"), invalid_system],
            )
            .is_err());

        let connection = repo.database.connection().unwrap();
        let segment_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM audio_segments", [], |row| row.get(0))
            .unwrap();
        let file_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM audio_segment_files", [], |row| row.get(0))
            .unwrap();
        assert_eq!(segment_count, 0);
        assert_eq!(file_count, 0);
    }
}
