use crate::providers::transcription::{
    transcribe_local_wav, LocalTranscriptionError, LocalTranscriptionRequest,
    LocalTranscriptionResult,
};
use crate::{domain::error::AppErrorDto, AppState};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionSnapshotDto {
    pub session_id: Option<String>,
    pub status: String,
    pub completed_segments: u32,
    pub total_segments: u32,
    pub text: String,
    pub message: Option<String>,
    pub error: Option<AppErrorDto>,
}

impl TranscriptionSnapshotDto {
    pub fn idle() -> Self {
        Self {
            session_id: None,
            status: "idle".into(),
            completed_segments: 0,
            total_segments: 0,
            text: String::new(),
            message: Some("完成录音后将自动在本机转写。".into()),
            error: None,
        }
    }
}

#[tauri::command(rename_all = "camelCase")]
pub fn transcription_get_snapshot(
    state: State<'_, AppState>,
    session_id: Option<String>,
) -> Result<TranscriptionSnapshotDto, AppErrorDto> {
    let snapshot = state
        .transcription
        .lock()
        .map_err(|_| AppErrorDto::internal("无法读取转写状态。"))?
        .clone();
    if session_id.is_some() && snapshot.session_id != session_id {
        return Ok(TranscriptionSnapshotDto::idle());
    }
    Ok(snapshot)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn processing_transcribe_local_wav(
    audio_path: String,
    language: Option<String>,
) -> Result<LocalTranscriptionResult, LocalTranscriptionError> {
    tauri::async_runtime::spawn_blocking(move || {
        transcribe_local_wav(&LocalTranscriptionRequest {
            audio_path: PathBuf::from(audio_path),
            language,
        })
    })
    .await
    .map_err(|_| {
        LocalTranscriptionError::new(
            "local_transcription_worker_failed",
            "本地转写后台任务异常结束，录音文件仍保留在本地。",
            true,
            "请重新启动应用后重试。",
        )
    })?
}
