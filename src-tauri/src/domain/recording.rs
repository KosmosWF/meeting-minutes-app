use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingStatus {
    Idle,
    Preparing,
    Recording,
    Paused,
    Degraded,
    Stopping,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingSourceMode {
    MicrophoneOnly,
    MicrophoneAndSystem,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Granted,
    Denied,
    NotDetermined,
    Unavailable,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MockFaultScenario {
    Degraded,
    DualSourceUnavailable,
    PermissionDenied,
    SaveFailure,
    SleepInterrupted,
    Clear,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCapabilitiesDto {
    pub platform: String,
    pub microphone: bool,
    pub system_audio: bool,
    pub microphone_permission: PermissionState,
    pub system_audio_permission: PermissionState,
    pub simulated: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceDto {
    pub id: String,
    pub display_name: String,
    pub is_default: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRecordingRequest {
    pub microphone_device_id: String,
    pub source_mode: RecordingSourceMode,
    pub segment_duration_minutes: Option<u16>,
    pub output_directory: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSnapshotDto {
    pub session_id: Option<String>,
    pub status: RecordingStatus,
    pub source_mode: Option<RecordingSourceMode>,
    pub elapsed_ms: u64,
    pub segment_duration_minutes: u16,
    pub completed_segments: u32,
    pub current_segment_index: Option<u32>,
    pub active_tracks: Vec<String>,
    pub failed_tracks: Vec<String>,
    pub last_saved_at: Option<String>,
    pub preserved_data: Option<String>,
    pub recovery_actions: Vec<String>,
    pub persistent_error: Option<crate::domain::error::AppErrorDto>,
    pub recording_directory: Option<String>,
    pub recording_files: Vec<RecordingFileDto>,
    pub simulated: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingFileDto {
    pub path: String,
    pub role: String,
    pub segment_index: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentSegmentDto {
    pub id: String,
    pub segment_index: u32,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReportDto {
    pub pending_sessions: u64,
    pub pending_segments: u64,
    pub pending_files: u64,
    pub present_unverified_files: u64,
    pub missing_files: u64,
    pub unsafe_files: u64,
    pub inspection_failed_files: u64,
    pub file_inspection_performed: bool,
    pub file_verification_performed: bool,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct RecordingSessionRecord {
    pub id: String,
    pub source_mode: RecordingSourceMode,
    pub session_directory: String,
    pub segment_duration_ms: u64,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct AudioSegmentRecord {
    pub id: String,
    pub session_id: String,
    pub segment_index: u32,
    pub started_offset_ms: u64,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct AudioSegmentFileRecord {
    pub id: String,
    pub segment_id: String,
    pub file_role: String,
    pub file_path: String,
    pub temporary_file_path: Option<String>,
    pub mime_type: Option<String>,
    pub codec: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub channel_count: Option<u16>,
    pub frame_count: Option<u64>,
    pub duration_ms: Option<u64>,
    pub file_size_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub file_status: String,
    pub created_at: String,
    pub finalized_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WritingSegmentBundle {
    pub segment: AudioSegmentRecord,
    pub files: Vec<AudioSegmentFileRecord>,
}

#[derive(Debug, Clone)]
pub struct RecoveryFileCandidate {
    pub session_directory: String,
    pub file_path: String,
    pub temporary_file_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryFileInspection {
    Missing,
    UnsafePath,
    PresentUnverified,
}

#[cfg(test)]
mod tests {
    use super::{
        RecordingSnapshotDto, RecordingSourceMode, RecordingStatus, RecoveryReportDto,
    };
    use crate::domain::error::AppErrorDto;

    #[test]
    fn recording_state_event_payload_matches_frontend_contract() {
        let snapshot = RecordingSnapshotDto {
            session_id: Some("session-redacted".into()),
            status: RecordingStatus::Degraded,
            source_mode: Some(RecordingSourceMode::MicrophoneAndSystem),
            elapsed_ms: 12_345,
            segment_duration_minutes: 10,
            completed_segments: 1,
            current_segment_index: Some(2),
            active_tracks: vec!["microphone".into()],
            failed_tracks: vec!["system".into()],
            last_saved_at: Some("2026-06-12T00:00:00Z".into()),
            preserved_data: Some("已保留已完成片段。".into()),
            recovery_actions: vec!["停止并保留".into()],
            persistent_error: Some(AppErrorDto::internal("模拟故障").with_recording_facts(
                "已保留已完成片段。",
                vec!["system".into()],
                vec!["停止并保留".into()],
            )),
            recording_directory: None,
            recording_files: vec![],
            simulated: true,
            message: "结构化事件载荷".into(),
        };

        let value = serde_json::to_value(snapshot).unwrap();
        let object = value.as_object().unwrap();
        let mut keys = object.keys().map(String::as_str).collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "activeTracks",
                "completedSegments",
                "currentSegmentIndex",
                "elapsedMs",
                "failedTracks",
                "lastSavedAt",
                "message",
                "persistentError",
                "preservedData",
                "recordingDirectory",
                "recordingFiles",
                "recoveryActions",
                "segmentDurationMinutes",
                "sessionId",
                "simulated",
                "sourceMode",
                "status",
            ]
        );
        assert_eq!(value["status"], "degraded");
        assert_eq!(value["sourceMode"], "microphone_and_system");
        assert_eq!(value["persistentError"]["code"], "internal_state_error");
        assert_eq!(value["persistentError"]["affectedTracks"][0], "system");
        assert_eq!(value["persistentError"]["recoveryActions"][0], "停止并保留");
    }

    #[test]
    fn recovery_report_serializes_only_redacted_aggregate_fields() {
        let report = RecoveryReportDto {
            pending_sessions: 1,
            pending_segments: 2,
            pending_files: 3,
            present_unverified_files: 1,
            missing_files: 1,
            unsafe_files: 1,
            inspection_failed_files: 0,
            file_inspection_performed: true,
            file_verification_performed: false,
            message: "stable redacted message".into(),
        };

        let value = serde_json::to_value(report).unwrap();
        let object = value.as_object().unwrap();
        let mut keys = object.keys().map(String::as_str).collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "fileInspectionPerformed",
                "fileVerificationPerformed",
                "inspectionFailedFiles",
                "message",
                "missingFiles",
                "pendingFiles",
                "pendingSegments",
                "pendingSessions",
                "presentUnverifiedFiles",
                "unsafeFiles",
            ]
        );
        let serialized = serde_json::to_string(&value).unwrap();
        for forbidden in [
            "sessionDirectory",
            "filePath",
            "temporaryFilePath",
            "sha256",
            "apiKey",
            "authorization",
        ] {
            assert!(!serialized.contains(forbidden));
        }
    }
}
