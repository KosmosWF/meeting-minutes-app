use super::{
    normalized_language, validate_wav, LocalTranscriptionError, LocalTranscriptionRequest,
    LocalTranscriptionResult,
};
use std::{
    ffi::{CStr, CString},
    os::raw::c_char,
};

unsafe extern "C" {
    fn meeting_minutes_macos_transcribe_wav(
        path: *const c_char,
        locale_identifier: *const c_char,
        error_message: *mut *mut c_char,
    ) -> *mut c_char;
    fn meeting_minutes_free_string(value: *mut c_char);
}

pub fn transcribe(
    request: &LocalTranscriptionRequest,
) -> Result<LocalTranscriptionResult, LocalTranscriptionError> {
    validate_wav(&request.audio_path)?;
    let path = CString::new(request.audio_path.to_string_lossy().as_bytes()).map_err(|_| {
        LocalTranscriptionError::invalid_request("WAV 文件路径包含不支持的空字符。")
    })?;
    let language = normalized_language(request.language.as_deref())?
        .unwrap_or_else(|| "zh-CN".into());
    let language = CString::new(language.as_bytes())
        .map_err(|_| LocalTranscriptionError::invalid_request("语言代码格式无效。"))?;
    let mut error_message = std::ptr::null_mut();

    // The native bridge owns both returned strings. They are copied before being freed.
    let transcript = unsafe {
        meeting_minutes_macos_transcribe_wav(path.as_ptr(), language.as_ptr(), &mut error_message)
    };
    if transcript.is_null() {
        let message = take_native_string(error_message)
            .unwrap_or_else(|| "macOS Speech 本地转写失败，录音文件仍保留在本地。".into());
        return Err(LocalTranscriptionError::new(
            "macos_speech_transcription_failed",
            message,
            true,
            "请检查语音识别权限、WAV 是否可播放，以及所选语言是否支持设备端识别。",
        ));
    }

    let text = take_native_string(transcript).unwrap_or_default();
    Ok(LocalTranscriptionResult {
        text,
        engine: "macos-speech-on-device".into(),
        detected_language: Some(language.to_string_lossy().into_owned()),
    })
}

fn take_native_string(value: *mut c_char) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned();
    unsafe { meeting_minutes_free_string(value) };
    Some(text)
}
