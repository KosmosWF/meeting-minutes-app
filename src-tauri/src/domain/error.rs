use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppErrorDto {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub recovery_hint: Option<String>,
    pub context_id: Option<String>,
    pub preserved_data: Option<String>,
    pub affected_tracks: Vec<String>,
    pub recovery_actions: Vec<String>,
}

impl AppErrorDto {
    pub fn state_conflict(message: impl Into<String>) -> Self {
        Self {
            code: "recording_state_conflict".into(),
            message: message.into(),
            retryable: false,
            recovery_hint: Some("请以 Rust 返回的最新状态为准后重试。".into()),
            context_id: None,
            preserved_data: None,
            affected_tracks: vec![],
            recovery_actions: vec![],
        }
    }

    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_recording_request".into(),
            message: message.into(),
            retryable: false,
            recovery_hint: Some("请检查设备和分段时长。".into()),
            context_id: None,
            preserved_data: None,
            affected_tracks: vec![],
            recovery_actions: vec![],
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            code: "internal_state_error".into(),
            message: message.into(),
            retryable: true,
            recovery_hint: Some("请重新启动应用后重试。".into()),
            context_id: None,
            preserved_data: None,
            affected_tracks: vec![],
            recovery_actions: vec![],
        }
    }

    pub fn persistence(message: impl Into<String>) -> Self {
        Self {
            code: "persistence_error".into(),
            message: message.into(),
            retryable: false,
            recovery_hint: Some("请检查应用数据目录权限或数据库版本。".into()),
            context_id: None,
            preserved_data: None,
            affected_tracks: vec![],
            recovery_actions: vec![],
        }
    }

    pub fn with_recording_facts(
        mut self,
        preserved_data: impl Into<String>,
        affected_tracks: Vec<String>,
        recovery_actions: Vec<String>,
    ) -> Self {
        self.preserved_data = Some(preserved_data.into());
        self.affected_tracks = affected_tracks;
        self.recovery_actions = recovery_actions;
        self
    }
}
