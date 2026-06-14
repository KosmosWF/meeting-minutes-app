use crate::domain::{
    error::AppErrorDto,
    ports::AudioCaptureBackend,
    recording::{
        AudioCapabilitiesDto, AudioDeviceDto, PermissionState, RecordingSourceMode,
        StartRecordingRequest,
    },
};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, SampleFormat, Stream, SupportedStreamConfig,
};
use hound::{SampleFormat as WavSampleFormat, WavSpec, WavWriter};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio,
};
use std::{
    fs::{self, File},
    io::BufWriter,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const DEFAULT_DEVICE_ID: &str = "macos-default-input";
const OUTPUT_FILE_NAME: &str = "microphone.wav";

type SharedWriter = Arc<Mutex<Option<WavWriter<BufWriter<File>>>>>;
type SharedStreamError = Arc<Mutex<Option<String>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureState {
    Idle,
    Recording,
    Paused,
}

pub struct MacOsMicrophoneBackend {
    state: CaptureState,
    stream: Option<Stream>,
    writer: Option<SharedWriter>,
    stream_error: SharedStreamError,
    temporary_path: Option<PathBuf>,
    final_path: Option<PathBuf>,
}

impl MacOsMicrophoneBackend {
    pub fn new() -> Self {
        Self {
            state: CaptureState::Idle,
            stream: None,
            writer: None,
            stream_error: Arc::new(Mutex::new(None)),
            temporary_path: None,
            final_path: None,
        }
    }

    fn require_state(&self, expected: CaptureState, message: &str) -> Result<(), AppErrorDto> {
        if self.state != expected {
            return Err(AppErrorDto::state_conflict(message));
        }
        self.check_stream_error()
    }

    fn check_stream_error(&self) -> Result<(), AppErrorDto> {
        let message = self
            .stream_error
            .lock()
            .map_err(|_| AppErrorDto::internal("无法读取麦克风录音错误状态。"))?
            .clone();
        match message {
            Some(message) => Err(audio_error(format!("麦克风录音流异常：{message}"))),
            None => Ok(()),
        }
    }

    fn reset(&mut self) {
        self.state = CaptureState::Idle;
        self.stream = None;
        self.writer = None;
        self.temporary_path = None;
        self.final_path = None;
        if let Ok(mut error) = self.stream_error.lock() {
            *error = None;
        }
    }
}

impl Default for MacOsMicrophoneBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioCaptureBackend for MacOsMicrophoneBackend {
    fn capabilities(&self) -> Result<AudioCapabilitiesDto, AppErrorDto> {
        Ok(AudioCapabilitiesDto {
            platform: "macos".into(),
            microphone: cpal::default_host().default_input_device().is_some(),
            system_audio: false,
            microphone_permission: microphone_permission_state(),
            system_audio_permission: PermissionState::Unavailable,
            simulated: false,
            note: "真实 macOS 麦克风后端；不会主动请求权限，仅使用已授权的输入设备。".into(),
        })
    }

    fn list_devices(&self) -> Result<Vec<AudioDeviceDto>, AppErrorDto> {
        let host = cpal::default_host();
        let default_id = host
            .default_input_device()
            .and_then(|device| device.id().ok())
            .map(|id| id.to_string());
        let devices = host
            .input_devices()
            .map_err(|error| audio_error(format!("无法枚举麦克风设备：{error}")))?;

        devices
            .map(|device| {
                let id = device
                    .id()
                    .map_err(|error| audio_error(format!("无法读取麦克风设备 ID：{error}")))?
                    .to_string();
                Ok(AudioDeviceDto {
                    display_name: device.to_string(),
                    is_default: default_id.as_deref() == Some(id.as_str()),
                    id,
                    available: true,
                })
            })
            .collect()
    }

    fn start(&mut self, request: &StartRecordingRequest) -> Result<(), AppErrorDto> {
        self.require_state(CaptureState::Idle, "已有活动麦克风录音。")?;
        if request.source_mode != RecordingSourceMode::MicrophoneOnly {
            return Err(AppErrorDto::invalid_request(
                "macOS 麦克风后端不支持电脑声音录制。",
            ));
        }
        if matches!(
            microphone_permission_state(),
            PermissionState::Denied | PermissionState::Unavailable
        ) {
            return Err(AppErrorDto::invalid_request(
                "麦克风权限未授予，不能开始录音。",
            ));
        }

        let output_directory = request
            .output_directory
            .as_deref()
            .ok_or_else(|| AppErrorDto::invalid_request("真实录音必须提供输出目录。"))?;
        let (temporary_path, final_path) = output_paths(Path::new(output_directory))?;
        let device = selected_device(&request.microphone_device_id)?;
        let config = device
            .default_input_config()
            .map_err(|error| audio_error(format!("无法读取麦克风默认格式：{error}")))?;
        let writer = create_writer(&temporary_path, &config)?;
        let writer = Arc::new(Mutex::new(Some(writer)));
        let stream_error = Arc::clone(&self.stream_error);
        let stream = build_stream(&device, &config, Arc::clone(&writer), stream_error)?;
        stream
            .play()
            .map_err(|error| audio_error(format!("无法启动麦克风录音：{error}")))?;

        self.state = CaptureState::Recording;
        self.stream = Some(stream);
        self.writer = Some(writer);
        self.temporary_path = Some(temporary_path);
        self.final_path = Some(final_path);
        Ok(())
    }

    fn pause(&mut self) -> Result<(), AppErrorDto> {
        self.require_state(CaptureState::Recording, "当前没有可暂停的麦克风录音。")?;
        self.stream
            .as_ref()
            .ok_or_else(|| AppErrorDto::internal("麦克风录音流不存在。"))?
            .pause()
            .map_err(|error| audio_error(format!("无法暂停麦克风录音：{error}")))?;
        self.state = CaptureState::Paused;
        Ok(())
    }

    fn resume(&mut self) -> Result<(), AppErrorDto> {
        self.require_state(CaptureState::Paused, "当前没有可继续的麦克风录音。")?;
        self.stream
            .as_ref()
            .ok_or_else(|| AppErrorDto::internal("麦克风录音流不存在。"))?
            .play()
            .map_err(|error| audio_error(format!("无法继续麦克风录音：{error}")))?;
        self.state = CaptureState::Recording;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), AppErrorDto> {
        if !matches!(self.state, CaptureState::Recording | CaptureState::Paused) {
            return Err(AppErrorDto::state_conflict("当前没有可停止的麦克风录音。"));
        }

        let pause_result = if let Some(stream) = self.stream.take() {
            let result = stream
                .pause()
                .map_err(|error| audio_error(format!("无法停止麦克风录音：{error}")));
            drop(stream);
            result
        } else {
            Err(AppErrorDto::internal("麦克风录音流不存在。"))
        };
        let stream_result = self.check_stream_error();
        let writer_result = finalize_writer(
            self.writer
                .take()
                .ok_or_else(|| AppErrorDto::internal("麦克风 WAV 写入器不存在。"))?,
            self.temporary_path
                .as_deref()
                .ok_or_else(|| AppErrorDto::internal("麦克风临时文件路径不存在。"))?,
            self.final_path
                .as_deref()
                .ok_or_else(|| AppErrorDto::internal("麦克风最终文件路径不存在。"))?,
        );
        self.reset();
        writer_result?;
        stream_result?;
        pause_result
    }
}

fn microphone_permission_state() -> PermissionState {
    let Some(media_type) = (unsafe { AVMediaTypeAudio }) else {
        return PermissionState::Unavailable;
    };
    // This only reads TCC status. It deliberately does not call requestAccessForMediaType.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(media_type) } {
        AVAuthorizationStatus::Authorized => PermissionState::Granted,
        AVAuthorizationStatus::Denied | AVAuthorizationStatus::Restricted => PermissionState::Denied,
        AVAuthorizationStatus::NotDetermined => PermissionState::NotDetermined,
        _ => PermissionState::Unavailable,
    }
}

fn selected_device(device_id: &str) -> Result<Device, AppErrorDto> {
    let host = cpal::default_host();
    if device_id == DEFAULT_DEVICE_ID {
        return host
            .default_input_device()
            .ok_or_else(|| AppErrorDto::invalid_request("没有可用的默认麦克风。"));
    }
    let id = device_id
        .parse()
        .map_err(|_| AppErrorDto::invalid_request("麦克风设备 ID 无效。"))?;
    host.device_by_id(&id)
        .ok_or_else(|| AppErrorDto::invalid_request("所选麦克风不可用。"))
}

fn output_paths(directory: &Path) -> Result<(PathBuf, PathBuf), AppErrorDto> {
    let segment_directory = directory.join("segment-0001");
    fs::create_dir_all(&segment_directory)
        .map_err(|_| AppErrorDto::invalid_request("录音输出目录不可创建或不可写。"))?;
    if !segment_directory.is_dir() {
        return Err(AppErrorDto::invalid_request("录音输出路径不是目录。"));
    }
    let final_path = segment_directory.join(OUTPUT_FILE_NAME);
    let temporary_path = segment_directory.join(format!("{OUTPUT_FILE_NAME}.part"));
    if final_path.exists() || temporary_path.exists() {
        return Err(AppErrorDto::state_conflict(
            "录音输出文件已存在，不能覆盖。",
        ));
    }
    Ok((temporary_path, final_path))
}

fn create_writer(
    path: &Path,
    config: &SupportedStreamConfig,
) -> Result<WavWriter<BufWriter<File>>, AppErrorDto> {
    let (sample_format, bits_per_sample) = wav_format(config.sample_format())?;
    WavWriter::create(
        path,
        WavSpec {
            channels: config.channels(),
            sample_rate: config.sample_rate(),
            bits_per_sample,
            sample_format,
        },
    )
    .map_err(|error| audio_error(format!("无法创建麦克风 WAV 文件：{error}")))
}

fn wav_format(sample_format: SampleFormat) -> Result<(WavSampleFormat, u16), AppErrorDto> {
    match sample_format {
        SampleFormat::I8 => Ok((WavSampleFormat::Int, 8)),
        SampleFormat::I16 => Ok((WavSampleFormat::Int, 16)),
        SampleFormat::I32 => Ok((WavSampleFormat::Int, 32)),
        SampleFormat::F32 => Ok((WavSampleFormat::Float, 32)),
        _ => Err(AppErrorDto::invalid_request(format!(
            "麦克风采样格式 {sample_format} 暂不支持写入 WAV。"
        ))),
    }
}

fn build_stream(
    device: &Device,
    config: &SupportedStreamConfig,
    writer: SharedWriter,
    stream_error: SharedStreamError,
) -> Result<Stream, AppErrorDto> {
    let error_callback = move |error: cpal::Error| {
        if let Ok(mut slot) = stream_error.lock() {
            *slot = Some(error.to_string());
        }
    };
    let stream_config = config.clone().into();
    let result = match config.sample_format() {
        SampleFormat::I8 => device.build_input_stream(
            stream_config,
            move |data: &[i8], _| write_samples(data, &writer),
            error_callback,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            stream_config,
            move |data: &[i16], _| write_samples(data, &writer),
            error_callback,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            stream_config,
            move |data: &[i32], _| write_samples(data, &writer),
            error_callback,
            None,
        ),
        SampleFormat::F32 => device.build_input_stream(
            stream_config,
            move |data: &[f32], _| write_samples(data, &writer),
            error_callback,
            None,
        ),
        sample_format => {
            return Err(AppErrorDto::invalid_request(format!(
                "麦克风采样格式 {sample_format} 暂不支持写入 WAV。"
            )))
        }
    };
    result.map_err(|error| audio_error(format!("无法创建麦克风录音流：{error}")))
}

fn write_samples<T: hound::Sample + Copy>(samples: &[T], writer: &SharedWriter) {
    let Ok(mut guard) = writer.lock() else {
        return;
    };
    let Some(writer) = guard.as_mut() else {
        return;
    };
    for &sample in samples {
        if writer.write_sample(sample).is_err() {
            break;
        }
    }
}

fn finalize_writer(
    writer: SharedWriter,
    temporary_path: &Path,
    final_path: &Path,
) -> Result<(), AppErrorDto> {
    let writer = writer
        .lock()
        .map_err(|_| AppErrorDto::internal("无法锁定麦克风 WAV 写入器。"))?
        .take()
        .ok_or_else(|| AppErrorDto::internal("麦克风 WAV 写入器已关闭。"))?;
    writer
        .finalize()
        .map_err(|error| audio_error(format!("无法完成麦克风 WAV 文件：{error}")))?;
    fs::rename(temporary_path, final_path)
        .map_err(|error| audio_error(format!("无法保存麦克风 WAV 文件：{error}")))
}

fn audio_error(message: impl Into<String>) -> AppErrorDto {
    AppErrorDto::internal(message).with_recording_facts(
        "已完成的 WAV 文件不受影响；未完成数据保留在 .part 文件中。",
        vec!["microphone".into()],
        vec!["停止录音并检查输出目录".into()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_directory(test_name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "meeting-minutes-macos-audio-{test_name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn output_paths_use_part_file_and_refuse_overwrite() {
        let directory = temporary_directory("paths");
        let (part, final_path) = output_paths(&directory).unwrap();
        assert_eq!(part, directory.join("segment-0001/microphone.wav.part"));
        assert_eq!(final_path, directory.join("segment-0001/microphone.wav"));

        fs::write(&final_path, b"existing").unwrap();
        let error = output_paths(&directory).unwrap_err();
        assert_eq!(error.code, "recording_state_conflict");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn finalizes_valid_wav_without_accessing_microphone() {
        let directory = temporary_directory("wav");
        let part = directory.join("microphone.wav.part");
        let final_path = directory.join("microphone.wav");
        let writer = WavWriter::create(
            &part,
            WavSpec {
                channels: 1,
                sample_rate: 16_000,
                bits_per_sample: 16,
                sample_format: WavSampleFormat::Int,
            },
        )
        .unwrap();
        let writer = Arc::new(Mutex::new(Some(writer)));
        write_samples(&[0_i16, 100, -100], &writer);

        finalize_writer(writer, &part, &final_path).unwrap();

        assert!(!part.exists());
        let mut reader = hound::WavReader::open(&final_path).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);
        assert_eq!(
            reader.samples::<i16>().collect::<Result<Vec<_>, _>>().unwrap(),
            vec![0, 100, -100]
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn state_errors_keep_existing_error_dto_contract() {
        let mut backend = MacOsMicrophoneBackend::new();
        let pause_error = backend.pause().unwrap_err();
        let stop_error = backend.stop().unwrap_err();
        assert_eq!(pause_error.code, "recording_state_conflict");
        assert_eq!(stop_error.code, "recording_state_conflict");
        assert!(!pause_error.retryable);
    }
}
