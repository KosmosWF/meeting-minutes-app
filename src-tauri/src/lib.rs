mod application;
mod archive;
mod audio;
mod commands;
mod credentials;
mod domain;
mod export;
mod observability;
mod persistence;
mod platform;
mod providers;

use application::recording_service::RecordingService;
use commands::recording::{
    recording_get_capabilities, recording_get_snapshot, recording_list_devices, recording_pause,
    recording_recover, recording_resume, recording_simulate_fault, recording_start, recording_stop,
};
use commands::transcription::{
    processing_transcribe_local_wav, transcription_get_snapshot, TranscriptionSnapshotDto,
};
use persistence::{Database, SqliteRecordingRepository};
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub struct AppState {
    pub recording_service: Mutex<RecordingService>,
    pub recording_repository: SqliteRecordingRepository,
    pub transcription: Mutex<TranscriptionSnapshotDto>,
}

fn build_app_state(database: Arc<Database>, recordings_directory: &std::path::Path) -> AppState {
    AppState {
        #[cfg(target_os = "macos")]
        recording_service: Mutex::new(RecordingService::new_macos(
            recordings_directory.to_path_buf(),
        )),
        #[cfg(not(target_os = "macos"))]
        recording_service: Mutex::new(RecordingService::new()),
        recording_repository: SqliteRecordingRepository::new(database),
        transcription: Mutex::new(TranscriptionSnapshotDto::idle()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_data_directory = app
                .path()
                .app_data_dir()
                .map_err(|error| format!("failed to resolve app data directory: {error}"))?;
            std::fs::create_dir_all(&app_data_directory)?;
            let recordings_directory = app
                .path()
                .document_dir()
                .map_err(|error| format!("failed to resolve documents directory: {error}"))?
                .join("会议录音");
            std::fs::create_dir_all(&recordings_directory)?;
            let database = Arc::new(
                Database::open(&app_data_directory.join("recording-metadata.sqlite"))
                    .map_err(|error| error.message)?,
            );
            app.manage(build_app_state(database, &recordings_directory));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            recording_get_capabilities,
            recording_list_devices,
            recording_start,
            recording_pause,
            recording_resume,
            recording_stop,
            recording_get_snapshot,
            recording_recover,
            recording_simulate_fault,
            processing_transcribe_local_wav,
            transcription_get_snapshot
        ])
        .run(tauri::generate_context!())
        .expect("failed to run meeting minutes app");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::recording::{RecordingSourceMode, StartRecordingRequest};

    #[test]
    fn main_app_simulation_does_not_create_formal_recovery_facts() {
        let state = AppState {
            recording_service: Mutex::new(RecordingService::new()),
            recording_repository: SqliteRecordingRepository::new(Arc::new(
                Database::open_in_memory().unwrap(),
            )),
            transcription: Mutex::new(TranscriptionSnapshotDto::idle()),
        };
        let mut service = state.recording_service.lock().unwrap();
        let started = service
            .start(StartRecordingRequest {
                microphone_device_id: "mock-default-microphone".into(),
                source_mode: RecordingSourceMode::MicrophoneOnly,
                segment_duration_minutes: Some(10),
                output_directory: None,
            })
            .unwrap();
        service.stop(started.session_id.as_deref().unwrap()).unwrap();
        drop(service);

        let report = state.recording_repository.pending_recovery_report().unwrap();
        assert_eq!(
            (
                report.pending_sessions,
                report.pending_segments,
                report.pending_files,
            ),
            (0, 0, 0)
        );
        assert!(!report.file_inspection_performed);
    }
}
