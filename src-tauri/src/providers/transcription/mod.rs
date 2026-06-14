//! Offline WAV transcription through an already-installed whisper.cpp CLI.
//!
//! This provider never downloads a model and never records audio. Callers should
//! invoke it only after the recording service has finalized the WAV file.

use serde::Serialize;
use std::{
    env,
    ffi::{OsStr, OsString},
    fmt,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "macos")]
mod macos_speech;

pub const LOCAL_WHISPER_CLI_ENV: &str = "MEETING_MINUTES_WHISPER_CLI";
pub const LOCAL_WHISPER_MODEL_ENV: &str = "MEETING_MINUTES_WHISPER_MODEL";
const LANGUAGE_AUTO: &str = "auto";
const MODEL_FILENAMES: &[&str] = &[
    "ggml-large-v3-turbo.bin",
    "ggml-large-v3.bin",
    "ggml-medium.bin",
    "ggml-small.bin",
    "ggml-base.bin",
    "ggml-tiny.bin",
];

#[derive(Debug, Clone)]
pub struct LocalTranscriptionRequest {
    pub audio_path: PathBuf,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTranscriptionResult {
    pub text: String,
    pub engine: String,
    pub detected_language: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalTranscriptionError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub recovery_hint: String,
}

impl LocalTranscriptionError {
    pub(crate) fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
        recovery_hint: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable,
            recovery_hint: recovery_hint.into(),
        }
    }

    fn engine_unavailable(message: impl Into<String>) -> Self {
        Self::new(
            "local_transcription_engine_unavailable",
            message,
            false,
            format!(
                "请安装 whisper.cpp 并准备本地 ggml 模型，然后设置 {LOCAL_WHISPER_CLI_ENV} 和 {LOCAL_WHISPER_MODEL_ENV} 后重试。"
            ),
        )
    }

    fn invalid_request(message: impl Into<String>) -> Self {
        Self::new(
            "local_transcription_invalid_request",
            message,
            false,
            "请检查待转写 WAV 路径和语言代码。",
        )
    }
}

pub fn transcribe_local_wav(
    request: &LocalTranscriptionRequest,
) -> Result<LocalTranscriptionResult, LocalTranscriptionError> {
    #[cfg(target_os = "macos")]
    {
        return macos_speech::transcribe(request);
    }
    #[cfg(not(target_os = "macos"))]
    {
        LocalWhisperProvider::discover()?.transcribe(request)
    }
}

impl fmt::Display for LocalTranscriptionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}：{}", self.message, self.recovery_hint)
    }
}

impl std::error::Error for LocalTranscriptionError {}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEngineInfo {
    pub kind: String,
    pub executable_name: String,
    pub model_name: String,
}

#[derive(Debug, Clone)]
pub struct LocalWhisperProvider {
    executable: PathBuf,
    model: PathBuf,
}

impl LocalWhisperProvider {
    /// Finds an existing whisper.cpp executable and model without accessing the network.
    pub fn discover() -> Result<Self, LocalTranscriptionError> {
        let explicit_cli = env::var_os(LOCAL_WHISPER_CLI_ENV).map(PathBuf::from);
        let explicit_model = env::var_os(LOCAL_WHISPER_MODEL_ENV).map(PathBuf::from);

        if explicit_cli.is_some() != explicit_model.is_some() {
            return Err(LocalTranscriptionError::engine_unavailable(format!(
                "{LOCAL_WHISPER_CLI_ENV} 与 {LOCAL_WHISPER_MODEL_ENV} 必须同时设置。"
            )));
        }

        if let (Some(executable), Some(model)) = (explicit_cli, explicit_model) {
            return Self::from_paths(executable, model);
        }

        let executable = find_executable_on_path(&["whisper-cli", "whisper-cpp"]).ok_or_else(|| {
            LocalTranscriptionError::engine_unavailable(
                "未发现可调用的本地 whisper.cpp 转写引擎，录音文件仍保留在本地。",
            )
        })?;
        let model = find_model_near_executable(&executable).ok_or_else(|| {
            LocalTranscriptionError::engine_unavailable(
                "已发现 whisper.cpp，但未发现本地 ggml 模型，未启动转写。",
            )
        })?;

        Self::from_paths(executable, model)
    }

    /// Creates a provider from explicitly selected local files.
    pub fn from_paths(
        executable: impl Into<PathBuf>,
        model: impl Into<PathBuf>,
    ) -> Result<Self, LocalTranscriptionError> {
        let provider = Self {
            executable: executable.into(),
            model: model.into(),
        };
        validate_engine_file(
            &provider.executable,
            "转写引擎",
            LOCAL_WHISPER_CLI_ENV,
        )?;
        validate_engine_file(&provider.model, "转写模型", LOCAL_WHISPER_MODEL_ENV)?;
        Ok(provider)
    }

    pub fn info(&self) -> LocalEngineInfo {
        LocalEngineInfo {
            kind: "whisper.cpp".into(),
            executable_name: file_name_or_unknown(&self.executable),
            model_name: file_name_or_unknown(&self.model),
        }
    }

    /// Transcribes a finalized WAV file. The command is local-only and receives no shell access.
    pub fn transcribe(
        &self,
        request: &LocalTranscriptionRequest,
    ) -> Result<LocalTranscriptionResult, LocalTranscriptionError> {
        validate_wav(&request.audio_path)?;
        let output = TemporaryOutput::create()?;
        let mut command = Command::new(&self.executable);
        command
            .arg("-m")
            .arg(&self.model)
            .arg("-f")
            .arg(&request.audio_path)
            .arg("-otxt")
            .arg("-of")
            .arg(&output.prefix)
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let language = normalized_language(request.language.as_deref())?;
        command.arg("-l").arg(language.as_deref().unwrap_or(LANGUAGE_AUTO));

        let status = command.status().map_err(|_| {
            LocalTranscriptionError::new(
                "local_transcription_start_failed",
                "无法启动本地转写引擎，录音文件仍保留在本地。",
                true,
                "请确认转写引擎仍可执行，并检查系统是否有足够内存。",
            )
        })?;
        if !status.success() {
            return Err(LocalTranscriptionError::new(
                "local_transcription_engine_failed",
                format!(
                    "本地转写引擎执行失败（退出状态 {}），录音文件仍保留在本地。",
                    status
                        .code()
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "被系统终止".into())
                ),
                true,
                "请检查 WAV 是否可播放、模型是否完整，以及系统是否有足够内存后重试。",
            ));
        }

        let text = fs::read_to_string(output.text_path()).map_err(|_| {
            LocalTranscriptionError::new(
                "local_transcription_output_missing",
                "本地转写引擎未生成可读取的文字结果，录音文件仍保留在本地。",
                true,
                "请确认使用的是支持 -otxt 与 -of 参数的 whisper.cpp CLI。",
            )
        })?;
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err(LocalTranscriptionError::new(
                "local_transcription_empty",
                "本地转写完成，但没有识别到文字。",
                true,
                "请确认录音中有人声、音量正常，并尝试指定正确语言后重试。",
            ));
        }

        Ok(LocalTranscriptionResult {
            text,
            engine: "whisper.cpp".into(),
            detected_language: request.language.clone(),
        })
    }
}

fn validate_engine_file(
    path: &Path,
    label: &str,
    environment_variable: &str,
) -> Result<(), LocalTranscriptionError> {
    if !path.is_file() {
        return Err(LocalTranscriptionError::engine_unavailable(format!(
            "{label}文件不存在或不是普通文件；请检查 {environment_variable}。"
        )));
    }
    Ok(())
}

fn validate_wav(path: &Path) -> Result<(), LocalTranscriptionError> {
    let mut file = File::open(path).map_err(|_| {
        LocalTranscriptionError::new(
            "local_transcription_audio_unavailable",
            "待转写 WAV 不存在或不可读取。",
            false,
            "请在录音停止并确认文件保存完成后，再发起转写。",
        )
    })?;
    let metadata = file.metadata().map_err(|_| {
        LocalTranscriptionError::new(
            "local_transcription_audio_unavailable",
            "无法检查待转写 WAV。",
            false,
            "请检查录音文件权限后重试。",
        )
    })?;
    let mut header = [0_u8; 12];
    if metadata.len() <= header.len() as u64
        || file.read_exact(&mut header).is_err()
        || &header[0..4] != b"RIFF"
        || &header[8..12] != b"WAVE"
    {
        return Err(LocalTranscriptionError::new(
            "local_transcription_invalid_wav",
            "待转写文件不是已完成的 RIFF/WAVE 文件。",
            false,
            "请使用录音停止后正式保存的 WAV 文件，不要使用 .part 临时文件。",
        ));
    }
    Ok(())
}

fn normalized_language(language: Option<&str>) -> Result<Option<String>, LocalTranscriptionError> {
    let Some(language) = language.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if language.len() > 16
        || !language
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return Err(LocalTranscriptionError::new(
            "local_transcription_invalid_language",
            "语言提示格式无效。",
            false,
            "请使用 zh、en 或 auto 这类简短语言代码。",
        ));
    }
    Ok(Some(language.to_owned()))
}

fn find_executable_on_path(names: &[&str]) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).find_map(|directory| {
        names.iter().find_map(|name| {
            let candidate = directory.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

fn find_model_near_executable(executable: &Path) -> Option<PathBuf> {
    let parent = executable.parent()?;
    let directories = [
        parent.join("models"),
        parent.join("../models"),
        parent.join("../share/whisper.cpp/models"),
        parent.join("../share/whisper-cpp/models"),
    ];
    directories.iter().find_map(|directory| {
        MODEL_FILENAMES.iter().find_map(|name| {
            let candidate = directory.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

fn file_name_or_unknown(path: &Path) -> String {
    path.file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("unknown")
        .to_owned()
}

struct TemporaryOutput {
    directory: PathBuf,
    prefix: PathBuf,
}

impl TemporaryOutput {
    fn create() -> Result<Self, LocalTranscriptionError> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let directory = env::temp_dir().join(format!(
            "meeting-minutes-transcription-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&directory).map_err(|_| {
            LocalTranscriptionError::new(
                "local_transcription_temp_unavailable",
                "无法创建本地转写临时目录。",
                true,
                "请检查系统临时目录是否可写并留有足够空间。",
            )
        })?;
        let prefix = directory.join("result");
        Ok(Self { directory, prefix })
    }

    fn text_path(&self) -> PathBuf {
        let mut text_path: OsString = self.prefix.as_os_str().to_owned();
        text_path.push(".txt");
        PathBuf::from(text_path)
    }
}

impl Drop for TemporaryOutput {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temporary_test_path(name: &str) -> PathBuf {
        env::temp_dir().join(format!(
            "meeting-minutes-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn rejects_incomplete_wav_before_starting_engine() {
        let executable = temporary_test_path("engine");
        let model = temporary_test_path("model");
        let audio = temporary_test_path("audio.wav");
        File::create(&executable).unwrap();
        File::create(&model).unwrap();
        fs::write(&audio, b"not a wav").unwrap();
        let provider = LocalWhisperProvider::from_paths(&executable, &model).unwrap();

        let error = provider
            .transcribe(&LocalTranscriptionRequest {
                audio_path: audio.clone(),
                language: None,
            })
            .unwrap_err();

        assert_eq!(error.code, "local_transcription_invalid_wav");
        let _ = fs::remove_file(executable);
        let _ = fs::remove_file(model);
        let _ = fs::remove_file(audio);
    }

    #[test]
    fn accepts_finalized_riff_wave_header() {
        let audio = temporary_test_path("valid.wav");
        let mut file = File::create(&audio).unwrap();
        file.write_all(b"RIFF\x24\x00\x00\x00WAVEfmt ").unwrap();
        file.flush().unwrap();

        assert!(validate_wav(&audio).is_ok());
        let _ = fs::remove_file(audio);
    }

    #[test]
    fn validates_language_without_passing_shell_metacharacters() {
        assert_eq!(normalized_language(Some(" zh-CN ")).unwrap(), Some("zh-CN".into()));
        assert!(normalized_language(Some("zh; echo unsafe")).is_err());
    }

    #[test]
    fn explicit_engine_paths_must_exist() {
        let error = LocalWhisperProvider::from_paths(
            temporary_test_path("missing-engine"),
            temporary_test_path("missing-model"),
        )
        .unwrap_err();

        assert_eq!(error.code, "local_transcription_engine_unavailable");
        assert!(error.recovery_hint.contains(LOCAL_WHISPER_CLI_ENV));
        assert!(error.recovery_hint.contains(LOCAL_WHISPER_MODEL_ENV));
    }

    #[cfg(unix)]
    #[test]
    fn returns_text_from_local_engine_without_network_or_recording() {
        use std::os::unix::fs::PermissionsExt;

        let executable = temporary_test_path("fake-whisper-cli");
        let model = temporary_test_path("model");
        let audio = temporary_test_path("audio.wav");
        let mut script = File::create(&executable).unwrap();
        script
            .write_all(
                br#"#!/bin/sh
while [ "$#" -gt 0 ]; do
  if [ "$1" = "-of" ]; then
    shift
    printf 'local transcription result\n' > "$1.txt"
    exit 0
  fi
  shift
done
exit 2
"#,
            )
            .unwrap();
        let mut permissions = script.metadata().unwrap().permissions();
        permissions.set_mode(0o700);
        fs::set_permissions(&executable, permissions).unwrap();
        File::create(&model).unwrap();
        let mut wav = File::create(&audio).unwrap();
        wav.write_all(b"RIFF\x24\x00\x00\x00WAVEfmt ").unwrap();
        wav.flush().unwrap();
        let provider = LocalWhisperProvider::from_paths(&executable, &model).unwrap();

        let result = provider
            .transcribe(&LocalTranscriptionRequest {
                audio_path: audio.clone(),
                language: Some("zh".into()),
            })
            .unwrap();

        assert_eq!(result.text, "local transcription result");
        assert_eq!(result.engine, "whisper.cpp");
        assert_eq!(result.detected_language.as_deref(), Some("zh"));
        let _ = fs::remove_file(executable);
        let _ = fs::remove_file(model);
        let _ = fs::remove_file(audio);
    }
}
