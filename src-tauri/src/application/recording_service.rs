use crate::{
    audio::mock_backend::MockAudioCaptureBackend,
    domain::{
        error::AppErrorDto,
        ports::{AudioCaptureBackend, RecordingPersistence},
        recording::{
            AudioCapabilitiesDto, AudioDeviceDto, AudioSegmentFileRecord, AudioSegmentRecord,
            CurrentSegmentDto, MockFaultScenario, PermissionState, RecordingFileDto,
            RecordingSessionRecord, RecordingSnapshotDto, RecordingSourceMode, RecordingStatus, StartRecordingRequest,
            WritingSegmentBundle,
        },
    },
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

pub struct RecordingService {
    backend: Box<dyn AudioCaptureBackend>,
    persistence: Option<Arc<dyn RecordingPersistence>>,
    recordings_directory: PathBuf,
    session_id: Option<String>,
    status: RecordingStatus,
    source_mode: Option<RecordingSourceMode>,
    segment_duration_minutes: u16,
    completed_segments: u32,
    accumulated: Duration,
    active_since: Option<Instant>,
    current_segment: Option<CurrentSegmentDto>,
    session_directory: Option<PathBuf>,
    last_fault: Option<AppErrorDto>,
}

impl RecordingService {
    pub fn new() -> Self {
        Self::with_backend(Box::new(MockAudioCaptureBackend::new()))
    }

    #[cfg(target_os = "macos")]
    pub fn new_macos(recordings_directory: PathBuf) -> Self {
        Self::with_dependencies(
            Box::new(crate::audio::macos_microphone::MacOsMicrophoneBackend::new()),
            None,
            recordings_directory,
        )
    }

    fn with_backend(backend: Box<dyn AudioCaptureBackend>) -> Self {
        Self::with_dependencies(backend, None, std::env::temp_dir().join("meeting-minutes-simulated"))
    }

    pub fn with_persistence(
        persistence: Arc<dyn RecordingPersistence>,
        recordings_directory: PathBuf,
    ) -> Self {
        Self::with_dependencies(
            Box::new(MockAudioCaptureBackend::new()),
            Some(persistence),
            recordings_directory,
        )
    }

    fn with_dependencies(
        backend: Box<dyn AudioCaptureBackend>,
        persistence: Option<Arc<dyn RecordingPersistence>>,
        recordings_directory: PathBuf,
    ) -> Self {
        Self {
            backend,
            persistence,
            recordings_directory,
            session_id: None,
            status: RecordingStatus::Idle,
            source_mode: None,
            segment_duration_minutes: 10,
            completed_segments: 0,
            accumulated: Duration::ZERO,
            active_since: None,
            current_segment: None,
            session_directory: None,
            last_fault: None,
        }
    }

    pub fn capabilities(&self) -> Result<AudioCapabilitiesDto, AppErrorDto> {
        self.backend.capabilities()
    }

    pub fn list_devices(&self) -> Result<Vec<AudioDeviceDto>, AppErrorDto> {
        self.backend.list_devices()
    }

    pub fn start(
        &mut self,
        request: StartRecordingRequest,
    ) -> Result<RecordingSnapshotDto, AppErrorDto> {
        self.start_observable(request, |_| {})
    }

    pub fn start_observable<F>(
        &mut self,
        request: StartRecordingRequest,
        mut observe: F,
    ) -> Result<RecordingSnapshotDto, AppErrorDto>
    where
        F: FnMut(&RecordingSnapshotDto),
    {
        if matches!(
            self.status,
            RecordingStatus::Preparing
                | RecordingStatus::Recording
                | RecordingStatus::Paused
                | RecordingStatus::Degraded
                | RecordingStatus::Stopping
        ) {
            return Err(AppErrorDto::state_conflict("已有活动录音会话。"));
        }
        if request.microphone_device_id.trim().is_empty() {
            return Err(AppErrorDto::invalid_request("必须选择麦克风设备。"));
        }
        let segment_minutes = request.segment_duration_minutes.unwrap_or(10);
        if !matches!(segment_minutes, 5 | 10 | 15 | 20 | 30) {
            return Err(AppErrorDto::invalid_request(
                "分段时长只允许 5、10、15、20 或 30 分钟。",
            ));
        }
        let capabilities = self.backend.capabilities()?;
        if !capabilities.microphone {
            return Err(AppErrorDto::invalid_request("当前后端不支持麦克风录音。"));
        }
        if matches!(
            capabilities.microphone_permission,
            PermissionState::Denied | PermissionState::Unavailable
        ) {
            return Err(AppErrorDto::invalid_request("麦克风权限未授予，不能开始录音。"));
        }
        if request.source_mode == RecordingSourceMode::MicrophoneAndSystem
            && !capabilities.system_audio
        {
            return Err(AppErrorDto::invalid_request("当前后端不支持电脑声音录制。"));
        }
        if request.source_mode == RecordingSourceMode::MicrophoneAndSystem
            && !matches!(capabilities.system_audio_permission, PermissionState::Granted)
        {
            return Err(AppErrorDto::invalid_request(
                "系统音频权限未授予，不能开始双源录音。",
            ));
        }
        if request.source_mode == RecordingSourceMode::MicrophoneAndSystem {
            if let Some(error) = self
                .last_fault
                .as_ref()
                .filter(|error| error.code == "mock_dual_source_unavailable")
            {
                return Err(error.clone());
            }
        }

        let session_id = Uuid::new_v4().to_string();
        let session_directory = resolve_session_directory(
            &self.recordings_directory,
            request.output_directory.as_deref(),
            &session_id,
        )?;
        let created_at = utc_now()?;

        self.session_id = Some(session_id.clone());
        self.source_mode = Some(request.source_mode);
        self.segment_duration_minutes = segment_minutes;
        self.completed_segments = 0;
        self.accumulated = Duration::ZERO;
        self.active_since = None;
        self.current_segment = None;
        self.session_directory = Some(session_directory.clone());
        self.status = RecordingStatus::Preparing;
        self.last_fault = None;
        observe(&self.snapshot());

        if let Some(persistence) = &self.persistence {
            if let Err(error) = persistence.create_preparing(&RecordingSessionRecord {
                id: session_id.clone(),
                source_mode: request.source_mode,
                session_directory: session_directory.to_string_lossy().into_owned(),
                segment_duration_ms: u64::from(segment_minutes) * 60_000,
                created_at: created_at.clone(),
            }) {
                self.status = RecordingStatus::Failed;
                self.last_fault = Some(fault_from_error(&error));
                observe(&self.snapshot());
                return Err(error);
            }
            let bundle = initial_writing_bundle(
                &session_id,
                request.source_mode,
                &session_directory,
                &created_at,
            );
            if let Err(error) = persistence.create_writing_bundle(&bundle) {
                let _ = persistence.update_status(
                    &session_id,
                    "preparing",
                    "failed",
                    &utc_now().unwrap_or(created_at),
                );
                self.status = RecordingStatus::Failed;
                self.last_fault = Some(fault_from_error(&error));
                observe(&self.snapshot());
                return Err(error);
            }
            self.current_segment = Some(CurrentSegmentDto {
                id: bundle.segment.id,
                segment_index: 0,
                status: "writing".into(),
            });
        } else {
            self.current_segment = Some(CurrentSegmentDto {
                id: "simulated-segment".into(),
                segment_index: 0,
                status: "simulated".into(),
            });
        }

        let mut backend_request = request.clone();
        backend_request.output_directory =
            Some(session_directory.to_string_lossy().into_owned());
        if let Err(error) = self.backend.start(&backend_request) {
            self.status = RecordingStatus::Failed;
            self.last_fault = Some(fault_from_error(&error));
            if let Some(persistence) = &self.persistence {
                let _ = persistence.update_status(
                    &session_id,
                    "preparing",
                    "failed",
                    &utc_now().unwrap_or(created_at),
                );
            }
            observe(&self.snapshot());
            return Err(error);
        }

        if let Some(persistence) = &self.persistence {
            if let Err(error) =
                persistence.update_status(&session_id, "preparing", "recording", &utc_now()?)
            {
                let _ = self.backend.stop();
                let _ = persistence.update_status(
                    &session_id,
                    "preparing",
                    "failed",
                    &utc_now().unwrap_or(created_at),
                );
                self.status = RecordingStatus::Failed;
                self.last_fault = Some(fault_from_error(&error));
                observe(&self.snapshot());
                return Err(error);
            }
        }
        self.active_since = Some(Instant::now());
        self.status = RecordingStatus::Recording;
        let snapshot = self.snapshot();
        observe(&snapshot);
        Ok(snapshot)
    }

    pub fn pause(&mut self, session_id: &str) -> Result<RecordingSnapshotDto, AppErrorDto> {
        self.require_session(session_id)?;
        if !matches!(self.status, RecordingStatus::Recording | RecordingStatus::Degraded) {
            return Err(AppErrorDto::state_conflict("当前状态不能暂停。"));
        }
        self.backend.pause()?;
        self.capture_active_duration();
        if let Some(persistence) = &self.persistence {
            persistence.update_status(session_id, "recording", "paused", &utc_now()?)?;
        }
        self.status = RecordingStatus::Paused;
        Ok(self.snapshot())
    }

    pub fn resume(&mut self, session_id: &str) -> Result<RecordingSnapshotDto, AppErrorDto> {
        self.require_session(session_id)?;
        if self.status != RecordingStatus::Paused {
            return Err(AppErrorDto::state_conflict("当前状态不能继续。"));
        }
        self.backend.resume()?;
        if let Some(persistence) = &self.persistence {
            persistence.update_status(session_id, "paused", "recording", &utc_now()?)?;
        }
        self.active_since = Some(Instant::now());
        self.status = RecordingStatus::Recording;
        Ok(self.snapshot())
    }

    pub fn stop(&mut self, session_id: &str) -> Result<RecordingSnapshotDto, AppErrorDto> {
        self.stop_observable(session_id, |_| {})
    }

    pub fn stop_observable<F>(
        &mut self,
        session_id: &str,
        mut observe: F,
    ) -> Result<RecordingSnapshotDto, AppErrorDto>
    where
        F: FnMut(&RecordingSnapshotDto),
    {
        self.require_session(session_id)?;
        if !matches!(
            self.status,
            RecordingStatus::Recording
                | RecordingStatus::Paused
                | RecordingStatus::Degraded
                | RecordingStatus::Stopping
        ) {
            return Err(AppErrorDto::state_conflict("当前状态不能停止。"));
        }
        if self.status == RecordingStatus::Stopping {
            return Ok(self.snapshot());
        }
        let persisted_status = match self.status {
            RecordingStatus::Recording | RecordingStatus::Degraded => "recording",
            RecordingStatus::Paused => "paused",
            RecordingStatus::Stopping => "stopping",
            _ => unreachable!("stop state was validated above"),
        };
        self.capture_active_duration();
        self.status = RecordingStatus::Stopping;
        observe(&self.snapshot());
        if let Some(persistence) = &self.persistence {
            if persisted_status != "stopping" {
                if let Err(error) =
                    persistence.update_status(session_id, persisted_status, "stopping", &utc_now()?)
                {
                    let _ = self.backend.stop();
                    let _ =
                        persistence.update_status(session_id, persisted_status, "failed", &utc_now()?);
                    self.status = RecordingStatus::Failed;
                    let fault = fault_from_error(&error);
                    self.last_fault = Some(fault.clone());
                    observe(&self.snapshot());
                    return Err(fault);
                }
            }
        }
        match self.backend.stop() {
            Ok(()) => {
                if let Some(persistence) = &self.persistence {
                    if let Err(error) =
                        persistence.update_status(session_id, "stopping", "stopped", &utc_now()?)
                    {
                        let _ =
                            persistence.update_status(session_id, "stopping", "failed", &utc_now()?);
                        self.status = RecordingStatus::Failed;
                        let fault = fault_from_error(&error);
                        self.last_fault = Some(fault.clone());
                        observe(&self.snapshot());
                        return Err(fault);
                    }
                }
                self.status = RecordingStatus::Stopped;
                let snapshot = self.snapshot();
                observe(&snapshot);
                Ok(snapshot)
            }
            Err(error) => {
                self.status = RecordingStatus::Failed;
                let fault = fault_from_error(&error);
                self.last_fault = Some(fault.clone());
                if let Some(persistence) = &self.persistence {
                    let _ = persistence.update_status(session_id, "stopping", "failed", &utc_now()?);
                }
                observe(&self.snapshot());
                Err(fault)
            }
        }
    }

    pub fn snapshot_for(&self, session_id: Option<&str>) -> Result<RecordingSnapshotDto, AppErrorDto> {
        if let Some(session_id) = session_id {
            self.require_session(session_id)?;
        }
        Ok(self.snapshot())
    }

    pub fn simulate_fault(
        &mut self,
        scenario: MockFaultScenario,
    ) -> Result<RecordingSnapshotDto, AppErrorDto> {
        if !matches!(
            scenario,
            MockFaultScenario::Clear | MockFaultScenario::DualSourceUnavailable
        )
            && !matches!(
                self.status,
                RecordingStatus::Recording | RecordingStatus::Paused | RecordingStatus::Degraded
            )
        {
            return Err(AppErrorDto::state_conflict(
                "只有活动模拟会话可以注入故障。",
            ));
        }
        match scenario {
            MockFaultScenario::DualSourceUnavailable => {
                if matches!(
                    self.status,
                    RecordingStatus::Preparing
                        | RecordingStatus::Recording
                        | RecordingStatus::Paused
                        | RecordingStatus::Degraded
                        | RecordingStatus::Stopping
                ) {
                    return Err(AppErrorDto::state_conflict(
                        "活动模拟会话中不能修改双源开始条件。",
                    ));
                }
                let mut error =
                    AppErrorDto::invalid_request("模拟电脑声音源不可用，不能开始双源录音。")
                        .with_recording_facts(
                            "模拟模式未创建真实音频文件。",
                            vec!["system".into()],
                            vec![
                                "改为“仅麦克风”后开始模拟会话。".into(),
                                "清除模拟故障后重新检查双源条件。".into(),
                            ],
                        );
                error.code = "mock_dual_source_unavailable".into();
                self.last_fault = Some(error);
            }
            MockFaultScenario::Degraded => {
                if !matches!(self.status, RecordingStatus::Recording | RecordingStatus::Degraded) {
                    return Err(AppErrorDto::state_conflict(
                        "只有活动模拟录音可以注入 degraded。",
                    ));
                }
                self.status = RecordingStatus::Degraded;
                self.last_fault = Some(
                    AppErrorDto::internal("模拟电脑声音轨失效。").with_recording_facts(
                        "模拟模式未创建真实音频文件；内存中的麦克风轨状态仍可检查。",
                        vec!["system".into()],
                        vec!["继续检查可用麦克风轨。".into(), "停止并保留模拟状态。".into()],
                    ),
                );
                if let Some(fault) = &mut self.last_fault {
                    fault.code = "mock_system_source_unavailable".into();
                }
            }
            MockFaultScenario::PermissionDenied => {
                self.status = RecordingStatus::Failed;
                self.capture_active_duration();
                let mut error = AppErrorDto::invalid_request("模拟麦克风权限被拒绝。")
                    .with_recording_facts(
                        "模拟模式未创建真实音频文件。",
                        vec!["microphone".into()],
                        vec!["修复权限后开始新会话。".into()],
                    );
                error.code = "mock_permission_denied".into();
                self.last_fault = Some(error);
            }
            MockFaultScenario::SaveFailure => {
                self.status = RecordingStatus::Failed;
                self.capture_active_duration();
                let mut error = AppErrorDto::internal("模拟保存失败。").with_recording_facts(
                    "模拟模式未创建真实音频文件。",
                    vec![],
                    vec!["检查保存目录后开始新会话。".into()],
                );
                error.code = "mock_save_failure".into();
                self.last_fault = Some(error);
            }
            MockFaultScenario::SleepInterrupted => {
                self.status = RecordingStatus::Failed;
                self.capture_active_duration();
                let mut error = AppErrorDto::state_conflict("模拟会话被睡眠中断。")
                    .with_recording_facts(
                        "模拟模式未创建真实音频文件。",
                        vec![],
                        vec!["睡眠后不静默续录，请开始新会话。".into()],
                    );
                error.code = "mock_sleep_interrupted".into();
                self.last_fault = Some(error);
            }
            MockFaultScenario::Clear => {
                self.last_fault = None;
                if self.status == RecordingStatus::Degraded {
                    self.status = RecordingStatus::Recording;
                }
            }
        }
        Ok(self.snapshot())
    }

    fn require_session(&self, session_id: &str) -> Result<(), AppErrorDto> {
        if self.session_id.as_deref() != Some(session_id) {
            return Err(AppErrorDto::state_conflict("录音会话不存在或不是当前会话。"));
        }
        Ok(())
    }

    fn capture_active_duration(&mut self) {
        if let Some(started) = self.active_since.take() {
            self.accumulated += started.elapsed();
        }
    }

    fn elapsed(&self) -> Duration {
        self.active_since
            .map(|started| self.accumulated + started.elapsed())
            .unwrap_or(self.accumulated)
    }

    fn snapshot(&self) -> RecordingSnapshotDto {
        let simulated = self
            .backend
            .capabilities()
            .map(|capabilities| capabilities.simulated)
            .unwrap_or(true);
        let failed_tracks = self
            .last_fault
            .as_ref()
            .map(|fault| fault.affected_tracks.clone())
            .unwrap_or_default();
        let active_tracks = if matches!(
            self.status,
            RecordingStatus::Idle | RecordingStatus::Stopped | RecordingStatus::Failed
        ) {
            vec![]
        } else {
            match self.source_mode {
                Some(RecordingSourceMode::MicrophoneOnly) => vec!["microphone".into()],
                Some(RecordingSourceMode::MicrophoneAndSystem) => {
                    vec!["microphone".into(), "system".into()]
                }
                None => vec![],
            }
            .into_iter()
            .filter(|track| !failed_tracks.contains(track))
            .collect()
        };
        RecordingSnapshotDto {
            session_id: self.session_id.clone(),
            status: self.status,
            source_mode: self.source_mode,
            elapsed_ms: self.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            segment_duration_minutes: self.segment_duration_minutes,
            completed_segments: self.completed_segments,
            current_segment_index: self.current_segment.as_ref().map(|segment| segment.segment_index),
            active_tracks,
            failed_tracks,
            last_saved_at: None,
            preserved_data: if self.session_id.is_some() && simulated {
                Some("模拟模式未创建真实音频文件；仅保留内存中的模拟会话状态。".into())
            } else if self.session_id.is_some() {
                self.session_directory
                    .as_ref()
                    .map(|directory| format!("录音保存在本机：{}", directory.display()))
            } else {
                None
            },
            recovery_actions: self
                .last_fault
                .as_ref()
                .map(|fault| fault.recovery_actions.clone())
                .unwrap_or_default(),
            persistent_error: self.last_fault.clone(),
            recording_directory: self
                .session_directory
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            recording_files: self
                .session_directory
                .as_ref()
                .filter(|_| self.status == RecordingStatus::Stopped)
                .map(|directory| {
                    vec![RecordingFileDto {
                        path: directory
                            .join("segment-0001")
                            .join("microphone.wav")
                            .to_string_lossy()
                            .into_owned(),
                        role: "microphone".into(),
                        segment_index: 0,
                    }]
                })
                .unwrap_or_default(),
            simulated,
            message: if simulated { match self.status {
                RecordingStatus::Idle => "模拟后端已就绪；不会写入真实音频。".into(),
                RecordingStatus::Preparing => "正在验证模拟设备和请求参数。".into(),
                RecordingStatus::Recording => "状态机正在计时；真实音频采集已禁用。".into(),
                RecordingStatus::Paused => "有效时长已暂停；没有音频被采集。".into(),
                RecordingStatus::Degraded => "模拟部分音频源失效。".into(),
                RecordingStatus::Stopping => "正在停止模拟会话。".into(),
                RecordingStatus::Stopped => "模拟会话已安全停止；未创建录音文件。".into(),
                RecordingStatus::Failed => "模拟会话失败；未创建录音文件。".into(),
            }} else { match self.status {
                RecordingStatus::Idle => "真实麦克风录音已就绪。".into(),
                RecordingStatus::Preparing => "正在检查麦克风与保存目录。".into(),
                RecordingStatus::Recording => "正在录制麦克风并写入本机 WAV 文件。".into(),
                RecordingStatus::Paused => "录音已暂停，已写入内容仍保留。".into(),
                RecordingStatus::Degraded => "录音来源部分失效。".into(),
                RecordingStatus::Stopping => "正在完成并保存 WAV 文件。".into(),
                RecordingStatus::Stopped => "录音文件已保存，正在进行本机转写。".into(),
                RecordingStatus::Failed => "真实录音失败，请检查权限与保存目录。".into(),
            }},
        }
    }
}

fn utc_now() -> Result<String, AppErrorDto> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| AppErrorDto::internal("无法生成 UTC 时间。"))
}

fn ensure_writable_directory(directory: &Path) -> Result<(), AppErrorDto> {
    std::fs::create_dir_all(directory)
        .map_err(|_| AppErrorDto::invalid_request("录音保存目录不可创建或不可写。"))?;
    let metadata = std::fs::metadata(directory)
        .map_err(|_| AppErrorDto::invalid_request("无法检查录音保存目录。"))?;
    if !metadata.is_dir() || metadata.permissions().readonly() {
        return Err(AppErrorDto::invalid_request("录音保存目录不可写。"));
    }
    Ok(())
}

fn resolve_session_directory(
    recordings_directory: &Path,
    requested_directory: Option<&str>,
    session_id: &str,
) -> Result<PathBuf, AppErrorDto> {
    ensure_writable_directory(recordings_directory)?;
    let authorized_root = std::fs::canonicalize(recordings_directory)
        .map_err(|_| AppErrorDto::invalid_request("无法确认授权录音目录。"))?;
    let candidate = match requested_directory {
        Some(raw) => {
            let requested = PathBuf::from(raw);
            if !requested.is_absolute() {
                return Err(AppErrorDto::invalid_request(
                    "自定义录音目录必须位于授权录音根目录内。",
                ));
            }
            let parent = requested
                .parent()
                .ok_or_else(|| AppErrorDto::invalid_request("自定义录音目录无效。"))?;
            let parent = std::fs::canonicalize(parent).map_err(|_| {
                AppErrorDto::invalid_request("自定义录音目录的父目录不可用。")
            })?;
            if parent != authorized_root {
                return Err(AppErrorDto::invalid_request(
                    "自定义录音目录必须是授权录音根目录的直属子目录。",
                ));
            }
            requested
        }
        None => authorized_root.join(format!("session-{session_id}")),
    };
    ensure_writable_directory(&candidate)?;
    let resolved = std::fs::canonicalize(&candidate)
        .map_err(|_| AppErrorDto::invalid_request("无法确认录音保存目录。"))?;
    if resolved.parent() != Some(authorized_root.as_path()) {
        return Err(AppErrorDto::invalid_request(
            "录音保存目录超出授权录音根目录。",
        ));
    }
    Ok(resolved)
}

fn initial_writing_bundle(
    session_id: &str,
    source_mode: RecordingSourceMode,
    session_directory: &Path,
    created_at: &str,
) -> WritingSegmentBundle {
    let segment_id = Uuid::new_v4().to_string();
    let roles = match source_mode {
        RecordingSourceMode::MicrophoneOnly => vec!["microphone"],
        RecordingSourceMode::MicrophoneAndSystem => vec!["microphone", "system"],
    };
    let files = roles
        .into_iter()
        .map(|role| {
            let path = session_directory.join("segment-0001").join(format!("{role}.wav"));
            AudioSegmentFileRecord {
                id: Uuid::new_v4().to_string(),
                segment_id: segment_id.clone(),
                file_role: role.into(),
                file_path: path.to_string_lossy().into_owned(),
                temporary_file_path: Some(format!("{}.part", path.to_string_lossy())),
                mime_type: None,
                codec: None,
                sample_rate_hz: None,
                channel_count: None,
                frame_count: None,
                duration_ms: None,
                file_size_bytes: None,
                sha256: None,
                file_status: "writing".into(),
                created_at: created_at.into(),
                finalized_at: None,
            }
        })
        .collect();
    WritingSegmentBundle {
        segment: AudioSegmentRecord {
            id: segment_id,
            session_id: session_id.into(),
            segment_index: 0,
            started_offset_ms: 0,
            created_at: created_at.into(),
        },
        files,
    }
}

fn fault_from_error(error: &AppErrorDto) -> AppErrorDto {
    error.clone().with_recording_facts(
        "模拟模式未创建真实音频文件。",
        error.affected_tracks.clone(),
        error
            .recovery_hint
            .clone()
            .into_iter()
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        ports::{AudioSegmentRepository, AudioTrackFileRepository, RecordingSessionRepository},
        recording::PermissionState,
    };

    #[derive(Clone, Copy)]
    enum FailurePoint {
        Start,
        Pause,
        Stop,
    }

    struct FailingBackend {
        failure_point: FailurePoint,
    }

    #[derive(Clone, Copy)]
    enum PersistenceFailurePoint {
        CreatePreparing,
        CreateBundle,
        StartTransition,
        StopTransition,
        FinishStopTransition,
    }

    struct FailingPersistence {
        failure_point: PersistenceFailurePoint,
    }

    impl RecordingSessionRepository for FailingPersistence {
        fn create_preparing(&self, _session: &RecordingSessionRecord) -> Result<(), AppErrorDto> {
            if matches!(self.failure_point, PersistenceFailurePoint::CreatePreparing) {
                Err(AppErrorDto::persistence("injected create preparing failure"))
            } else {
                Ok(())
            }
        }

        fn update_status(
            &self,
            _session_id: &str,
            _expected_status: &str,
            next_status: &str,
            _updated_at: &str,
        ) -> Result<(), AppErrorDto> {
            let fail = match self.failure_point {
                PersistenceFailurePoint::StartTransition => next_status == "recording",
                PersistenceFailurePoint::StopTransition => next_status == "stopping",
                PersistenceFailurePoint::FinishStopTransition => next_status == "stopped",
                _ => false,
            };
            if fail {
                Err(AppErrorDto::persistence("injected status transition failure"))
            } else {
                Ok(())
            }
        }
    }

    impl AudioSegmentRepository for FailingPersistence {
        fn create_writing(&self, _segment: &AudioSegmentRecord) -> Result<(), AppErrorDto> {
            Ok(())
        }

        fn create_writing_bundle(&self, _bundle: &WritingSegmentBundle) -> Result<(), AppErrorDto> {
            if matches!(self.failure_point, PersistenceFailurePoint::CreateBundle) {
                Err(AppErrorDto::persistence("injected bundle failure"))
            } else {
                Ok(())
            }
        }

        fn mark_ready(
            &self,
            _segment_id: &str,
            _duration_ms: u64,
            _finalized_at: &str,
        ) -> Result<(), AppErrorDto> {
            Ok(())
        }
    }

    impl AudioTrackFileRepository for FailingPersistence {
        fn create_writing(&self, _file: &AudioSegmentFileRecord) -> Result<(), AppErrorDto> {
            Ok(())
        }

        fn mark_complete(&self, _file: &AudioSegmentFileRecord) -> Result<(), AppErrorDto> {
            Ok(())
        }

        fn list_by_segment(
            &self,
            _segment_id: &str,
        ) -> Result<Vec<AudioSegmentFileRecord>, AppErrorDto> {
            Ok(vec![])
        }
    }

    impl AudioCaptureBackend for FailingBackend {
        fn capabilities(&self) -> Result<AudioCapabilitiesDto, AppErrorDto> {
            Ok(AudioCapabilitiesDto {
                platform: "test".into(),
                microphone: true,
                system_audio: true,
                microphone_permission: PermissionState::Granted,
                system_audio_permission: PermissionState::Granted,
                simulated: true,
                note: "failure-injection backend".into(),
            })
        }

        fn list_devices(&self) -> Result<Vec<AudioDeviceDto>, AppErrorDto> {
            Ok(vec![])
        }

        fn start(&mut self, _request: &StartRecordingRequest) -> Result<(), AppErrorDto> {
            if matches!(self.failure_point, FailurePoint::Start) {
                Err(AppErrorDto::internal("injected start failure"))
            } else {
                Ok(())
            }
        }

        fn pause(&mut self) -> Result<(), AppErrorDto> {
            if matches!(self.failure_point, FailurePoint::Pause) {
                Err(AppErrorDto::internal("injected pause failure"))
            } else {
                Ok(())
            }
        }

        fn resume(&mut self) -> Result<(), AppErrorDto> {
            Ok(())
        }

        fn stop(&mut self) -> Result<(), AppErrorDto> {
            if matches!(self.failure_point, FailurePoint::Stop) {
                Err(AppErrorDto::internal("injected stop failure"))
            } else {
                Ok(())
            }
        }
    }

    fn failing_service(failure_point: FailurePoint) -> RecordingService {
        RecordingService::with_backend(Box::new(FailingBackend { failure_point }))
    }

    fn persistence_failing_service(failure_point: PersistenceFailurePoint) -> RecordingService {
        RecordingService::with_dependencies(
            Box::new(MockAudioCaptureBackend::new()),
            Some(Arc::new(FailingPersistence { failure_point })),
            std::env::temp_dir().join(format!("meeting-minutes-persistence-{}", Uuid::new_v4())),
        )
    }

    fn request() -> StartRecordingRequest {
        StartRecordingRequest {
            microphone_device_id: "mock-default-microphone".into(),
            source_mode: RecordingSourceMode::MicrophoneOnly,
            segment_duration_minutes: None,
            output_directory: None,
        }
    }

    #[test]
    fn state_machine_runs_start_pause_resume_stop() {
        let mut service = RecordingService::new();
        let started = service.start(request()).expect("start should succeed");
        let session_id = started.session_id.expect("session id");
        assert_eq!(started.status, RecordingStatus::Recording);
        assert_eq!(service.pause(&session_id).unwrap().status, RecordingStatus::Paused);
        assert_eq!(service.resume(&session_id).unwrap().status, RecordingStatus::Recording);
        assert_eq!(service.stop(&session_id).unwrap().status, RecordingStatus::Stopped);
    }

    #[test]
    fn rejects_second_active_session() {
        let mut service = RecordingService::new();
        service.start(request()).unwrap();
        assert!(service.start(request()).is_err());
    }

    #[test]
    fn accepts_only_frozen_segment_durations() {
        for minutes in [5, 10, 15, 20, 30] {
            let mut service = RecordingService::new();
            let mut request = request();
            request.segment_duration_minutes = Some(minutes);
            assert!(service.start(request).is_ok());
        }

        for minutes in [1, 9, 11, 60, 120] {
            let mut service = RecordingService::new();
            let mut request = request();
            request.segment_duration_minutes = Some(minutes);
            assert!(service.start(request).is_err());
        }
    }

    #[test]
    fn start_failure_becomes_failed_instead_of_staying_preparing() {
        let mut service = failing_service(FailurePoint::Start);
        assert!(service.start(request()).is_err());
        assert_eq!(service.snapshot_for(None).unwrap().status, RecordingStatus::Failed);
    }

    #[test]
    fn pause_failure_keeps_recording_and_elapsed_clock_active() {
        let mut service = failing_service(FailurePoint::Pause);
        let started = service.start(request()).unwrap();
        let session_id = started.session_id.unwrap();
        assert!(service.pause(&session_id).is_err());
        let snapshot = service.snapshot_for(Some(&session_id)).unwrap();
        assert_eq!(snapshot.status, RecordingStatus::Recording);
        assert!(service.active_since.is_some());
    }

    #[test]
    fn stop_failure_becomes_failed_instead_of_staying_stopping() {
        let mut service = failing_service(FailurePoint::Stop);
        let started = service.start(request()).unwrap();
        let session_id = started.session_id.unwrap();
        assert!(service.stop(&session_id).is_err());
        let snapshot = service.snapshot_for(Some(&session_id)).unwrap();
        assert_eq!(snapshot.status, RecordingStatus::Failed);
        assert!(service.active_since.is_none());
    }

    #[test]
    fn simulated_degraded_fault_is_structured_and_keeps_session_active() {
        let mut service = RecordingService::new();
        service.start(request()).unwrap();
        let snapshot = service.simulate_fault(MockFaultScenario::Degraded).unwrap();
        assert_eq!(snapshot.status, RecordingStatus::Degraded);
        assert_eq!(snapshot.failed_tracks, vec!["system"]);
        assert_eq!(snapshot.active_tracks, vec!["microphone"]);
        assert_eq!(
            snapshot.persistent_error.unwrap().code,
            "mock_system_source_unavailable"
        );
        assert!(service.active_since.is_some());
    }

    #[test]
    fn rejects_output_directory_outside_authorized_root() {
        let root = std::env::temp_dir().join(format!("meeting-minutes-root-{}", Uuid::new_v4()));
        let outside = std::env::temp_dir().join(format!("meeting-minutes-outside-{}", Uuid::new_v4()));
        let mut service = RecordingService::with_dependencies(
            Box::new(MockAudioCaptureBackend::new()),
            None,
            root.clone(),
        );
        let mut request = request();
        request.output_directory = Some(outside.to_string_lossy().into_owned());
        assert!(service.start(request).is_err());
        assert!(!outside.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn simulated_snapshot_matches_frontend_contract() {
        let mut service = RecordingService::new();
        let snapshot = service.start(request()).unwrap();
        assert_eq!(snapshot.current_segment_index, Some(0));
        assert_eq!(snapshot.active_tracks, vec!["microphone"]);
        assert!(snapshot.failed_tracks.is_empty());
        assert!(snapshot.preserved_data.is_some());
        assert!(snapshot.persistent_error.is_none());
    }

    #[test]
    fn start_observer_sees_preparing_before_recording() {
        let mut service = RecordingService::new();
        let mut observed = vec![];
        service
            .start_observable(request(), |snapshot| observed.push(snapshot.status))
            .unwrap();
        assert_eq!(
            observed,
            vec![RecordingStatus::Preparing, RecordingStatus::Recording]
        );
    }

    #[test]
    fn stop_observer_sees_stopping_before_stopped() {
        let mut service = RecordingService::new();
        let started = service.start(request()).unwrap();
        let mut observed = vec![];
        service
            .stop_observable(started.session_id.as_deref().unwrap(), |snapshot| {
                observed.push(snapshot.clone())
            })
            .unwrap();
        assert_eq!(
            observed.iter().map(|snapshot| snapshot.status).collect::<Vec<_>>(),
            vec![RecordingStatus::Stopping, RecordingStatus::Stopped]
        );
        let stopping = &observed[0];
        assert_eq!(stopping.active_tracks, vec!["microphone"]);
        assert!(stopping.persistent_error.is_none());
        assert!(stopping.message.contains("正在停止"));
        let stopped = &observed[1];
        assert!(stopped.active_tracks.is_empty());
        assert!(stopped.persistent_error.is_none());
        assert!(stopped.preserved_data.is_some());
        assert!(stopped.message.contains("安全停止"));
    }

    #[test]
    fn observable_failures_emit_failed_after_transition_state() {
        let mut start_service = failing_service(FailurePoint::Start);
        let mut start_states = vec![];
        assert!(start_service
            .start_observable(request(), |snapshot| start_states.push(snapshot.status))
            .is_err());
        assert_eq!(
            start_states,
            vec![RecordingStatus::Preparing, RecordingStatus::Failed]
        );

        let mut stop_service = failing_service(FailurePoint::Stop);
        let started = stop_service.start(request()).unwrap();
        let mut stop_snapshots = vec![];
        let returned_fault = stop_service
            .stop_observable(started.session_id.as_deref().unwrap(), |snapshot| {
                stop_snapshots.push(snapshot.clone())
            })
            .unwrap_err();
        assert_eq!(
            stop_snapshots
                .iter()
                .map(|snapshot| snapshot.status)
                .collect::<Vec<_>>(),
            vec![RecordingStatus::Stopping, RecordingStatus::Failed]
        );
        let failed = &stop_snapshots[1];
        let event_fault = failed.persistent_error.as_ref().unwrap();
        assert_eq!(returned_fault.code, event_fault.code);
        assert_eq!(returned_fault.preserved_data, event_fault.preserved_data);
        assert_eq!(returned_fault.recovery_actions, event_fault.recovery_actions);
        assert!(failed.active_tracks.is_empty());
        assert!(failed.preserved_data.is_some());
        assert!(!failed.recovery_actions.is_empty());
    }

    #[test]
    fn simulated_service_has_no_formal_recovery_persistence() {
        let mut service = RecordingService::new();
        assert!(service.persistence.is_none());
        let snapshot = service.start(request()).unwrap();
        assert!(snapshot.simulated);
        assert_eq!(
            snapshot.preserved_data.as_deref(),
            Some("模拟模式未创建真实音频文件；仅保留内存中的模拟会话状态。")
        );
    }

    #[test]
    fn simulated_fault_contract_covers_all_supported_scenarios() {
        for (scenario, expected_status, expected_code) in [
            (
                MockFaultScenario::Degraded,
                RecordingStatus::Degraded,
                "mock_system_source_unavailable",
            ),
            (
                MockFaultScenario::PermissionDenied,
                RecordingStatus::Failed,
                "mock_permission_denied",
            ),
            (
                MockFaultScenario::SaveFailure,
                RecordingStatus::Failed,
                "mock_save_failure",
            ),
            (
                MockFaultScenario::SleepInterrupted,
                RecordingStatus::Failed,
                "mock_sleep_interrupted",
            ),
        ] {
            let mut service = RecordingService::new();
            service.start(request()).unwrap();
            let snapshot = service.simulate_fault(scenario).unwrap();
            assert_eq!(snapshot.status, expected_status);
            assert_eq!(snapshot.persistent_error.as_ref().unwrap().code, expected_code);
            assert!(!snapshot.recovery_actions.is_empty());
            assert!(snapshot
                .preserved_data
                .as_deref()
                .unwrap()
                .contains("未创建真实音频文件"));
        }
    }

    #[test]
    fn dual_source_unavailable_blocks_before_preparing_without_real_permission_request() {
        let mut service = RecordingService::new();
        let injected = service
            .simulate_fault(MockFaultScenario::DualSourceUnavailable)
            .unwrap();
        assert_eq!(injected.status, RecordingStatus::Idle);
        assert_eq!(injected.failed_tracks, vec!["system"]);
        assert_eq!(
            injected.persistent_error.as_ref().unwrap().code,
            "mock_dual_source_unavailable"
        );

        let mut dual_source_request = request();
        dual_source_request.source_mode = RecordingSourceMode::MicrophoneAndSystem;
        let mut observed = vec![];
        let error = service
            .start_observable(dual_source_request, |snapshot| observed.push(snapshot.status))
            .unwrap_err();
        assert_eq!(error.code, "mock_dual_source_unavailable");
        assert!(observed.is_empty());
        assert_eq!(service.snapshot_for(None).unwrap().status, RecordingStatus::Idle);
        assert!(service.persistence.is_none());

        let microphone_only = service.start(request()).unwrap();
        assert_eq!(microphone_only.status, RecordingStatus::Recording);
    }

    #[test]
    fn persistence_start_failures_emit_preparing_then_failed() {
        for failure_point in [
            PersistenceFailurePoint::CreatePreparing,
            PersistenceFailurePoint::CreateBundle,
            PersistenceFailurePoint::StartTransition,
        ] {
            let mut service = persistence_failing_service(failure_point);
            let mut observed = vec![];
            assert!(service
                .start_observable(request(), |snapshot| observed.push(snapshot.status))
                .is_err());
            assert_eq!(
                observed,
                vec![RecordingStatus::Preparing, RecordingStatus::Failed]
            );
            assert_eq!(
                service.snapshot_for(None).unwrap().status,
                RecordingStatus::Failed
            );
            assert!(service.snapshot_for(None).unwrap().persistent_error.is_some());
        }
    }

    #[test]
    fn persistence_stop_failures_emit_stopping_then_failed() {
        for failure_point in [
            PersistenceFailurePoint::StopTransition,
            PersistenceFailurePoint::FinishStopTransition,
        ] {
            let mut service = persistence_failing_service(failure_point);
            let started = service.start(request()).unwrap();
            let mut observed = vec![];
            let returned_fault = service
                .stop_observable(started.session_id.as_deref().unwrap(), |snapshot| {
                    observed.push(snapshot.clone())
                })
                .unwrap_err();
            assert_eq!(
                observed.iter().map(|snapshot| snapshot.status).collect::<Vec<_>>(),
                vec![RecordingStatus::Stopping, RecordingStatus::Failed]
            );
            let failed = service.snapshot_for(None).unwrap();
            let event_fault = observed[1].persistent_error.as_ref().unwrap();
            assert_eq!(failed.status, RecordingStatus::Failed);
            assert_eq!(returned_fault.code, "persistence_error");
            assert_eq!(returned_fault.code, event_fault.code);
            assert_eq!(returned_fault.preserved_data, event_fault.preserved_data);
            assert_eq!(returned_fault.recovery_actions, event_fault.recovery_actions);
            assert!(!returned_fault.recovery_actions.is_empty());
        }
    }
}
