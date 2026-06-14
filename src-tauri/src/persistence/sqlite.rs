use crate::domain::error::AppErrorDto;
use rusqlite::Connection;
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

const CURRENT_SCHEMA_VERSION: i64 = 1;
const MIGRATION_0001: &str = include_str!("../../../docs/sql/0001_recording_metadata.sql");
const MARK_ABANDONED_PENDING: &str =
    include_str!("../../../docs/sql/recovery/mark_abandoned_pending.sql");

pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, AppErrorDto> {
        let connection = Connection::open(path).map_err(map_sqlite_error)?;
        Self::initialize_connection(&connection)?;
        let database = Self {
            connection: Mutex::new(connection),
        };
        database.mark_abandoned_pending()?;
        Ok(database)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, AppErrorDto> {
        let connection = Connection::open_in_memory().map_err(map_sqlite_error)?;
        Self::initialize_connection(&connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn connection(&self) -> Result<MutexGuard<'_, Connection>, AppErrorDto> {
        self.connection
            .lock()
            .map_err(|_| AppErrorDto::persistence("无法锁定本地录音元数据库。"))
    }

    pub fn mark_abandoned_pending(&self) -> Result<(), AppErrorDto> {
        self.connection()?
            .execute_batch(MARK_ABANDONED_PENDING)
            .map_err(map_sqlite_error)
    }

    fn initialize_connection(connection: &Connection) -> Result<(), AppErrorDto> {
        connection
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;
                 PRAGMA synchronous = FULL;",
            )
            .map_err(map_sqlite_error)?;

        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(map_sqlite_error)?;

        if version > CURRENT_SCHEMA_VERSION {
            return Err(AppErrorDto::persistence(format!(
                "数据库版本 {version} 高于当前支持版本 {CURRENT_SCHEMA_VERSION}。"
            )));
        }
        if version == 0 {
            connection.execute_batch(MIGRATION_0001).map_err(map_sqlite_error)?;
        }

        let migrated_version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(map_sqlite_error)?;
        if migrated_version != CURRENT_SCHEMA_VERSION {
            return Err(AppErrorDto::persistence("录音元数据库 migration 未完成。"));
        }
        Ok(())
    }
}

pub fn map_sqlite_error(error: rusqlite::Error) -> AppErrorDto {
    let _ = error;
    AppErrorDto::persistence("本地录音元数据操作失败。")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_registered_migration_and_contains_no_secret_columns() {
        let database = Database::open_in_memory().unwrap();
        let connection = database.connection().unwrap();
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_SCHEMA_VERSION);

        let mut statement = connection
            .prepare(
                "SELECT sql FROM sqlite_master
                 WHERE type = 'table'
                   AND name IN ('recording_sessions', 'audio_segments', 'audio_segment_files')",
            )
            .unwrap();
        let schema = statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .join(" ")
            .to_lowercase();
        for forbidden in ["api_key", "secret", "authorization", "token"] {
            assert!(!schema.contains(forbidden));
        }
    }

    #[test]
    fn startup_marks_abandoned_preparing_session_pending_without_deleting_it() {
        let database = Database::open_in_memory().unwrap();
        {
            let connection = database.connection().unwrap();
            connection
                .execute(
                    "INSERT INTO recording_sessions (
                        id, recording_status, source_mode, session_directory,
                        segment_duration_ms, created_at, updated_at
                     ) VALUES (
                        'session-abandoned', 'preparing', 'microphone_only',
                        '/tmp/session-abandoned', 600000,
                        '2026-06-11T00:00:00Z', '2026-06-11T00:00:00Z'
                     )",
                    [],
                )
                .unwrap();
        }

        database.mark_abandoned_pending().unwrap();

        let connection = database.connection().unwrap();
        let state: (String, String, String) = connection
            .query_row(
                "SELECT recording_status, recovery_status, recovery_reason_code
                 FROM recording_sessions WHERE id = 'session-abandoned'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            state,
            (
                "failed".into(),
                "pending".into(),
                "app_exit_during_recording".into()
            )
        );
    }
}
