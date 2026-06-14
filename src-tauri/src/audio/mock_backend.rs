use crate::domain::{
    error::AppErrorDto,
    ports::AudioCaptureBackend,
    recording::{
        AudioCapabilitiesDto, AudioDeviceDto, PermissionState, StartRecordingRequest,
    },
};

pub struct MockAudioCaptureBackend;

impl MockAudioCaptureBackend {
    pub fn new() -> Self {
        Self
    }
}

impl AudioCaptureBackend for MockAudioCaptureBackend {
    fn capabilities(&self) -> Result<AudioCapabilitiesDto, AppErrorDto> {
        Ok(AudioCapabilitiesDto {
            platform: std::env::consts::OS.into(),
            microphone: true,
            system_audio: cfg!(any(target_os = "windows", target_os = "macos")),
            microphone_permission: PermissionState::Granted,
            system_audio_permission: PermissionState::Granted,
            simulated: true,
            note: "模拟后端：用于验证命令、事件和状态机；未访问系统录音权限。".into(),
        })
    }

    fn list_devices(&self) -> Result<Vec<AudioDeviceDto>, AppErrorDto> {
        Ok(vec![AudioDeviceDto {
            id: "mock-default-microphone".into(),
            display_name: "模拟默认麦克风（不采集音频）".into(),
            is_default: true,
            available: true,
        }])
    }

    fn start(&mut self, request: &StartRecordingRequest) -> Result<(), AppErrorDto> {
        let _ = &request.output_directory;
        Ok(())
    }

    fn pause(&mut self) -> Result<(), AppErrorDto> {
        Ok(())
    }

    fn resume(&mut self) -> Result<(), AppErrorDto> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), AppErrorDto> {
        Ok(())
    }
}
