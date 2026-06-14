//! Validation-only archive boundary. Real compression and deletion are not implemented.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct ArchiveValidationRequest {
    pub session_directory: PathBuf,
    pub source_files: Vec<PathBuf>,
    pub candidate_archive: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveValidationReport {
    pub source_files_checked: usize,
    pub candidate_present: bool,
    pub safe_paths: bool,
    pub integrity_verified: bool,
    pub deletion_allowed: bool,
}

/// Checks only path containment and ordinary-file presence. It never writes,
/// renames, deletes, decodes, hashes, or claims an archive is verified.
pub fn inspect_archive_candidate(request: &ArchiveValidationRequest) -> ArchiveValidationReport {
    let Some(session_directory) = canonical_directory(&request.session_directory) else {
        return rejected_report(0);
    };
    if request.source_files.is_empty() {
        return rejected_report(0);
    }

    let mut checked = 0;
    for source in &request.source_files {
        if inspect_existing_file(source, &session_directory) != FileInspection::Present {
            return rejected_report(checked);
        }
        checked += 1;
    }
    if request
        .source_files
        .iter()
        .any(|source| source == &request.candidate_archive)
    {
        return rejected_report(checked);
    }

    match inspect_existing_file(&request.candidate_archive, &session_directory) {
        FileInspection::Present => ArchiveValidationReport {
            source_files_checked: checked,
            candidate_present: true,
            safe_paths: true,
            integrity_verified: false,
            deletion_allowed: false,
        },
        FileInspection::Missing => ArchiveValidationReport {
            source_files_checked: checked,
            candidate_present: false,
            safe_paths: true,
            integrity_verified: false,
            deletion_allowed: false,
        },
        FileInspection::Unsafe => rejected_report(checked),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileInspection {
    Present,
    Missing,
    Unsafe,
}

fn rejected_report(source_files_checked: usize) -> ArchiveValidationReport {
    ArchiveValidationReport {
        source_files_checked,
        candidate_present: false,
        safe_paths: false,
        integrity_verified: false,
        deletion_allowed: false,
    }
}

fn canonical_directory(path: &Path) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(path).ok()?;
    resolved.is_dir().then_some(resolved)
}

fn inspect_existing_file(path: &Path, session_directory: &Path) -> FileInspection {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return FileInspection::Unsafe;
            }
            match std::fs::canonicalize(path) {
                Ok(resolved) if resolved.starts_with(session_directory) => FileInspection::Present,
                _ => FileInspection::Unsafe,
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let Some(parent) = path.parent() else {
                return FileInspection::Unsafe;
            };
            match std::fs::canonicalize(parent) {
                Ok(resolved) if resolved.starts_with(session_directory) => FileInspection::Missing,
                _ => FileInspection::Unsafe,
            }
        }
        Err(_) => FileInspection::Unsafe,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    fn test_directory() -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("meeting-minutes-archive-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn request(directory: &Path, candidate: PathBuf) -> ArchiveValidationRequest {
        let source = directory.join("microphone.wav");
        fs::write(&source, b"original audio must remain").unwrap();
        ArchiveValidationRequest {
            session_directory: directory.into(),
            source_files: vec![source],
            candidate_archive: candidate,
        }
    }

    #[test]
    fn present_candidate_remains_unverified_and_cannot_allow_deletion() {
        let directory = test_directory();
        let candidate = directory.join("candidate.opus");
        fs::write(&candidate, b"unverified candidate").unwrap();
        let request = request(&directory, candidate.clone());
        let source_before = fs::read(&request.source_files[0]).unwrap();
        let candidate_before = fs::read(&candidate).unwrap();

        let report = inspect_archive_candidate(&request);

        assert!(report.safe_paths);
        assert!(report.candidate_present);
        assert!(!report.integrity_verified);
        assert!(!report.deletion_allowed);
        assert_eq!(fs::read(&request.source_files[0]).unwrap(), source_before);
        assert_eq!(fs::read(candidate).unwrap(), candidate_before);
    }

    #[test]
    fn missing_candidate_preserves_original_and_cannot_allow_deletion() {
        let directory = test_directory();
        let request = request(&directory, directory.join("missing.flac"));
        let source_before = fs::read(&request.source_files[0]).unwrap();

        let report = inspect_archive_candidate(&request);

        assert!(report.safe_paths);
        assert!(!report.candidate_present);
        assert!(!report.integrity_verified);
        assert!(!report.deletion_allowed);
        assert_eq!(fs::read(&request.source_files[0]).unwrap(), source_before);
    }

    #[test]
    fn candidate_cannot_be_the_source_file() {
        let directory = test_directory();
        let source = directory.join("microphone.wav");
        fs::write(&source, b"original audio must remain").unwrap();
        let request = ArchiveValidationRequest {
            session_directory: directory,
            source_files: vec![source.clone()],
            candidate_archive: source.clone(),
        };
        let before = fs::read(&source).unwrap();

        let report = inspect_archive_candidate(&request);

        assert!(!report.safe_paths);
        assert!(!report.deletion_allowed);
        assert_eq!(fs::read(source).unwrap(), before);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_candidate_is_rejected_without_touching_original() {
        use std::os::unix::fs::symlink;

        let directory = test_directory();
        let outside = std::env::temp_dir().join(format!("archive-outside-{}", Uuid::new_v4()));
        fs::write(&outside, b"outside").unwrap();
        let candidate = directory.join("candidate.opus");
        symlink(&outside, &candidate).unwrap();
        let request = request(&directory, candidate.clone());
        let source_before = fs::read(&request.source_files[0]).unwrap();

        let report = inspect_archive_candidate(&request);

        assert!(!report.safe_paths);
        assert!(!report.deletion_allowed);
        assert_eq!(fs::read(&request.source_files[0]).unwrap(), source_before);
        assert!(candidate.exists());
    }
}
