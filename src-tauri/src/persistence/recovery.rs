use crate::domain::{
    error::AppErrorDto,
    ports::RecoveryFileInspector,
    recording::{RecoveryFileCandidate, RecoveryFileInspection},
};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Performs only path and file-presence checks. It never upgrades a file to
/// recovered; codec/header/checksum verification belongs to a later verifier.
pub struct ConservativeRecoveryFileInspector;

impl RecoveryFileInspector for ConservativeRecoveryFileInspector {
    fn inspect(
        &self,
        candidate: &RecoveryFileCandidate,
    ) -> Result<RecoveryFileInspection, AppErrorDto> {
        let session_directory = canonical_directory(Path::new(&candidate.session_directory))?;
        let mut any_present = false;
        for path in candidate_paths(candidate) {
            match inspect_declared_path(path, &session_directory)? {
                DeclaredPathInspection::Present => any_present = true,
                DeclaredPathInspection::Missing => {}
                DeclaredPathInspection::Unsafe => {
                    return Ok(RecoveryFileInspection::UnsafePath);
                }
            }
        }
        if any_present {
            Ok(RecoveryFileInspection::PresentUnverified)
        } else {
            Ok(RecoveryFileInspection::Missing)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclaredPathInspection {
    Present,
    Missing,
    Unsafe,
}

fn canonical_directory(path: &Path) -> Result<PathBuf, AppErrorDto> {
    let resolved = std::fs::canonicalize(path)
        .map_err(|_| AppErrorDto::persistence("无法确认恢复会话目录。"))?;
    if !resolved.is_dir() {
        return Err(AppErrorDto::persistence("恢复会话目录不可用。"));
    }
    Ok(resolved)
}

fn candidate_paths(candidate: &RecoveryFileCandidate) -> impl Iterator<Item = &Path> {
    std::iter::once(Path::new(&candidate.file_path)).chain(
        candidate
            .temporary_file_path
            .as_deref()
            .map(Path::new),
    )
}

fn inspect_declared_path(
    path: &Path,
    session_directory: &Path,
) -> Result<DeclaredPathInspection, AppErrorDto> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Ok(DeclaredPathInspection::Unsafe);
            }
            let resolved = std::fs::canonicalize(path)
                .map_err(|_| AppErrorDto::persistence("无法确认待恢复录音文件路径。"))?;
            if resolved.starts_with(session_directory) {
                Ok(DeclaredPathInspection::Present)
            } else {
                Ok(DeclaredPathInspection::Unsafe)
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let Some(parent) = path.parent() else {
                return Ok(DeclaredPathInspection::Unsafe);
            };
            let resolved_parent = match std::fs::canonicalize(parent) {
                Ok(parent) => parent,
                Err(_) => return Ok(DeclaredPathInspection::Unsafe),
            };
            if resolved_parent.starts_with(session_directory) {
                Ok(DeclaredPathInspection::Missing)
            } else {
                Ok(DeclaredPathInspection::Unsafe)
            }
        }
        Err(_) => Err(AppErrorDto::persistence("无法检查待恢复录音文件。")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    fn test_directory() -> PathBuf {
        let path = std::env::temp_dir().join(format!("meeting-minutes-recovery-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn candidate(directory: &Path, file_path: &Path) -> RecoveryFileCandidate {
        RecoveryFileCandidate {
            session_directory: directory.to_string_lossy().into_owned(),
            file_path: file_path.to_string_lossy().into_owned(),
            temporary_file_path: None,
        }
    }

    #[test]
    fn existing_file_remains_unverified_until_audio_validation() {
        let directory = test_directory();
        let file = directory.join("microphone.wav");
        fs::write(&file, b"not a verified wav").unwrap();
        let result = ConservativeRecoveryFileInspector
            .inspect(&candidate(&directory, &file))
            .unwrap();
        assert_eq!(result, RecoveryFileInspection::PresentUnverified);
    }

    #[test]
    fn outside_file_is_rejected_as_unsafe() {
        let directory = test_directory();
        let outside = std::env::temp_dir().join(format!("outside-{}.wav", Uuid::new_v4()));
        fs::write(&outside, b"outside").unwrap();
        let result = ConservativeRecoveryFileInspector
            .inspect(&candidate(&directory, &outside))
            .unwrap();
        assert_eq!(result, RecoveryFileInspection::UnsafePath);
    }

    #[test]
    fn missing_file_is_reported_without_guessing() {
        let directory = test_directory();
        let result = ConservativeRecoveryFileInspector
            .inspect(&candidate(&directory, &directory.join("missing.wav")))
            .unwrap();
        assert_eq!(result, RecoveryFileInspection::Missing);
    }

    #[cfg(unix)]
    #[test]
    fn unsafe_part_is_rejected_even_when_formal_file_is_safe() {
        use std::os::unix::fs::symlink;

        let directory = test_directory();
        let formal = directory.join("microphone.wav");
        fs::write(&formal, b"formal").unwrap();
        let outside = std::env::temp_dir().join(format!("outside-{}.part", Uuid::new_v4()));
        fs::write(&outside, b"outside").unwrap();
        let part = directory.join("microphone.wav.part");
        symlink(&outside, &part).unwrap();
        let mut candidate = candidate(&directory, &formal);
        candidate.temporary_file_path = Some(part.to_string_lossy().into_owned());

        let result = ConservativeRecoveryFileInspector.inspect(&candidate).unwrap();

        assert_eq!(result, RecoveryFileInspection::UnsafePath);
        assert!(formal.exists());
        assert!(part.exists());
    }

    #[test]
    fn outside_missing_formal_path_is_rejected_even_when_part_is_safe() {
        let directory = test_directory();
        let part = directory.join("microphone.wav.part");
        fs::write(&part, b"part").unwrap();
        let outside_formal =
            std::env::temp_dir().join(format!("outside-missing-{}.wav", Uuid::new_v4()));
        let mut candidate = candidate(&directory, &outside_formal);
        candidate.temporary_file_path = Some(part.to_string_lossy().into_owned());

        let result = ConservativeRecoveryFileInspector.inspect(&candidate).unwrap();

        assert_eq!(result, RecoveryFileInspection::UnsafePath);
        assert!(part.exists());
        assert!(!outside_formal.exists());
    }
}
