use crate::{
    commands::transcription::TranscriptionSnapshotDto,
    domain::{
        error::AppErrorDto,
        recording::{
            AudioCapabilitiesDto, AudioDeviceDto, RecordingSnapshotDto, RecoveryReportDto,
            MockFaultScenario, StartRecordingRequest,
        },
    },
    AppState,
};
use crate::providers::transcription::{transcribe_local_wav, LocalTranscriptionRequest};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const SIMULATED_TRANSITION_VISIBILITY: Duration = Duration::from_millis(250);

fn emit_snapshot(app: &AppHandle, snapshot: &RecordingSnapshotDto) {
    let _ = app.emit("recording://state-changed", snapshot);
}

fn emit_observable_snapshot(app: &AppHandle, snapshot: &RecordingSnapshotDto) {
    emit_snapshot(app, snapshot);
    if simulated_transition_visibility(snapshot) > Duration::ZERO {
        std::thread::sleep(simulated_transition_visibility(snapshot));
    }
}

fn simulated_transition_visibility(snapshot: &RecordingSnapshotDto) -> Duration {
    if snapshot.simulated
        && matches!(
            snapshot.status,
            crate::domain::recording::RecordingStatus::Preparing
                | crate::domain::recording::RecordingStatus::Stopping
        )
    {
        SIMULATED_TRANSITION_VISIBILITY
    } else {
        Duration::ZERO
    }
}

#[tauri::command]
pub fn recording_get_capabilities(state: State<'_, AppState>) -> Result<AudioCapabilitiesDto, AppErrorDto> {
    state
        .recording_service
        .lock()
        .map_err(|_| AppErrorDto::internal("无法读取录音核心状态。"))?
        .capabilities()
}

#[tauri::command]
pub fn recording_list_devices(state: State<'_, AppState>) -> Result<Vec<AudioDeviceDto>, AppErrorDto> {
    state
        .recording_service
        .lock()
        .map_err(|_| AppErrorDto::internal("无法读取录音核心状态。"))?
        .list_devices()
}

#[tauri::command]
pub async fn recording_start(
    app: AppHandle,
    request: StartRecordingRequest,
) -> Result<RecordingSnapshotDto, AppErrorDto> {
    let worker_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = worker_app.state::<AppState>();
        let result = state
            .recording_service
            .lock()
            .map_err(|_| AppErrorDto::internal("无法锁定录音核心状态。"))?
            .start_observable(request, |snapshot| {
                emit_observable_snapshot(&worker_app, snapshot)
            });
        result
    })
    .await
    .map_err(|_| AppErrorDto::internal("模拟开始命令后台任务异常结束。"))?
}

#[tauri::command(rename_all = "camelCase")]
pub fn recording_pause(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<RecordingSnapshotDto, AppErrorDto> {
    let snapshot = state
        .recording_service
        .lock()
        .map_err(|_| AppErrorDto::internal("无法锁定录音核心状态。"))?
        .pause(&session_id)?;
    emit_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command(rename_all = "camelCase")]
pub fn recording_resume(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<RecordingSnapshotDto, AppErrorDto> {
    let snapshot = state
        .recording_service
        .lock()
        .map_err(|_| AppErrorDto::internal("无法锁定录音核心状态。"))?
        .resume(&session_id)?;
    emit_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn recording_stop(
    app: AppHandle,
    session_id: String,
) -> Result<RecordingSnapshotDto, AppErrorDto> {
    let worker_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = worker_app.state::<AppState>();
        let snapshot = state
            .recording_service
            .lock()
            .map_err(|_| AppErrorDto::internal("无法锁定录音核心状态。"))?
            .stop_observable(&session_id, |snapshot| {
                emit_observable_snapshot(&worker_app, snapshot)
            })?;

        if let Some(file) = snapshot.recording_files.first() {
            let queued = TranscriptionSnapshotDto {
                session_id: Some(session_id.clone()),
                status: "running".into(),
                completed_segments: 0,
                total_segments: 1,
                text: String::new(),
                message: Some("正在本机自动转写录音。".into()),
                error: None,
            };
            if let Ok(mut state) = state.transcription.lock() {
                *state = queued.clone();
            }
            let _ = worker_app.emit("transcription://state-changed", &queued);

            let finished = match transcribe_local_wav(&LocalTranscriptionRequest {
                audio_path: PathBuf::from(&file.path),
                language: Some("zh-CN".into()),
            }) {
                Ok(result) => TranscriptionSnapshotDto {
                    session_id: Some(session_id.clone()),
                    status: "completed".into(),
                    completed_segments: 1,
                    total_segments: 1,
                    text: result.text,
                    message: Some("录音已在本机完成转写。".into()),
                    error: None,
                },
                Err(error) => TranscriptionSnapshotDto {
                    session_id: Some(session_id.clone()),
                    status: "failed".into(),
                    completed_segments: 0,
                    total_segments: 1,
                    text: String::new(),
                    message: Some(error.message.clone()),
                    error: Some(AppErrorDto {
                        code: error.code,
                        message: error.message,
                        retryable: error.retryable,
                        recovery_hint: Some(error.recovery_hint),
                        context_id: None,
                        preserved_data: Some(format!("录音文件已保留：{}", file.path)),
                        affected_tracks: vec![],
                        recovery_actions: vec!["检查语音识别权限后重新录音。".into()],
                    }),
                },
            };
            if let Ok(mut state) = state.transcription.lock() {
                *state = finished.clone();
            }
            let _ = worker_app.emit("transcription://state-changed", &finished);
        }
        Ok(snapshot)
    })
    .await
    .map_err(|_| AppErrorDto::internal("模拟停止命令后台任务异常结束。"))?
}

#[tauri::command(rename_all = "camelCase")]
pub fn recording_get_snapshot(
    state: State<'_, AppState>,
    session_id: Option<String>,
) -> Result<RecordingSnapshotDto, AppErrorDto> {
    state
        .recording_service
        .lock()
        .map_err(|_| AppErrorDto::internal("无法读取录音核心状态。"))?
        .snapshot_for(session_id.as_deref())
}

#[tauri::command]
pub fn recording_recover(state: State<'_, AppState>) -> Result<RecoveryReportDto, AppErrorDto> {
    state.recording_repository.pending_recovery_report()
}

#[tauri::command]
pub fn recording_simulate_fault(
    app: AppHandle,
    state: State<'_, AppState>,
    scenario: MockFaultScenario,
) -> Result<RecordingSnapshotDto, AppErrorDto> {
    let snapshot = state
        .recording_service
        .lock()
        .map_err(|_| AppErrorDto::internal("无法锁定录音核心状态。"))?
        .simulate_fault(scenario)?;
    emit_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::recording::{RecordingSourceMode, RecordingStatus};

    fn snapshot(status: RecordingStatus, simulated: bool) -> RecordingSnapshotDto {
        RecordingSnapshotDto {
            session_id: Some("session".into()),
            status,
            source_mode: Some(RecordingSourceMode::MicrophoneOnly),
            elapsed_ms: 0,
            segment_duration_minutes: 10,
            completed_segments: 0,
            current_segment_index: Some(0),
            active_tracks: vec!["microphone".into()],
            failed_tracks: vec![],
            last_saved_at: None,
            preserved_data: None,
            recovery_actions: vec![],
            persistent_error: None,
            recording_directory: None,
            recording_files: vec![],
            simulated,
            message: "test".into(),
        }
    }

    #[test]
    fn simulated_transition_states_have_repeatable_visibility_window() {
        assert_eq!(
            simulated_transition_visibility(&snapshot(RecordingStatus::Preparing, true)),
            SIMULATED_TRANSITION_VISIBILITY
        );
        assert_eq!(
            simulated_transition_visibility(&snapshot(RecordingStatus::Stopping, true)),
            SIMULATED_TRANSITION_VISIBILITY
        );
        assert_eq!(
            simulated_transition_visibility(&snapshot(RecordingStatus::Recording, true)),
            Duration::ZERO
        );
        assert_eq!(
            simulated_transition_visibility(&snapshot(RecordingStatus::Preparing, false)),
            Duration::ZERO
        );
    }
}
