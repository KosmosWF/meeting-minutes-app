use super::{
    error::AppErrorDto,
    recording::{
        AudioCapabilitiesDto, AudioDeviceDto, AudioSegmentFileRecord, AudioSegmentRecord,
        RecordingSessionRecord, RecoveryFileCandidate, RecoveryFileInspection,
        StartRecordingRequest, WritingSegmentBundle,
    },
};

pub trait AudioCaptureBackend: Send {
    fn capabilities(&self) -> Result<AudioCapabilitiesDto, AppErrorDto>;
    fn list_devices(&self) -> Result<Vec<AudioDeviceDto>, AppErrorDto>;
    fn start(&mut self, request: &StartRecordingRequest) -> Result<(), AppErrorDto>;
    fn pause(&mut self) -> Result<(), AppErrorDto>;
    fn resume(&mut self) -> Result<(), AppErrorDto>;
    fn stop(&mut self) -> Result<(), AppErrorDto>;
}

pub trait TranscriptionProvider: Send + Sync {
    fn provider_kind(&self) -> &'static str;
}

pub trait SummaryProvider: Send + Sync {
    fn provider_kind(&self) -> &'static str;
}

pub trait CredentialStore: Send + Sync {
    fn is_available(&self) -> bool;
}

pub trait ArchiveValidationRunner: Send + Sync {
    fn validation_only(&self) -> bool {
        true
    }
}

pub trait RecordingSessionRepository: Send + Sync {
    fn create_preparing(&self, session: &RecordingSessionRecord) -> Result<(), AppErrorDto>;
    fn update_status(
        &self,
        session_id: &str,
        expected_status: &str,
        next_status: &str,
        updated_at: &str,
    ) -> Result<(), AppErrorDto>;
}

pub trait AudioSegmentRepository: Send + Sync {
    fn create_writing(&self, segment: &AudioSegmentRecord) -> Result<(), AppErrorDto>;
    fn create_writing_bundle(&self, bundle: &WritingSegmentBundle) -> Result<(), AppErrorDto>;
    fn mark_ready(
        &self,
        segment_id: &str,
        duration_ms: u64,
        finalized_at: &str,
    ) -> Result<(), AppErrorDto>;
}

pub trait RecordingPersistence:
    RecordingSessionRepository + AudioSegmentRepository + AudioTrackFileRepository
{
}

impl<T> RecordingPersistence for T where
    T: RecordingSessionRepository + AudioSegmentRepository + AudioTrackFileRepository
{
}

pub trait AudioTrackFileRepository: Send + Sync {
    fn create_writing(&self, file: &AudioSegmentFileRecord) -> Result<(), AppErrorDto>;
    fn mark_complete(&self, file: &AudioSegmentFileRecord) -> Result<(), AppErrorDto>;
    fn list_by_segment(&self, segment_id: &str) -> Result<Vec<AudioSegmentFileRecord>, AppErrorDto>;
}

pub trait RecoveryFileInspector: Send + Sync {
    fn inspect(&self, candidate: &RecoveryFileCandidate)
        -> Result<RecoveryFileInspection, AppErrorDto>;
}
