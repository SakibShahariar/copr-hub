use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Move damaged user data aside without deleting or overwriting the original bytes.
/// The returned path is a timestamped sibling that users can inspect or restore.
pub fn preserve_corrupt_file(path: &Path) -> io::Result<std::path::PathBuf> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "damaged file has no parent directory",
        )
    })?;
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "damaged file has no file name")
    })?;
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    loop {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let backup = parent.join(format!(
            "{}.corrupt-{timestamp}-{}-{sequence}",
            file_name.to_string_lossy(),
            std::process::id()
        ));
        if backup.exists() {
            continue;
        }
        match fs::rename(path, &backup) {
            Ok(()) => return Ok(backup),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Describe the likely cause of a failed write in actionable terms so a
/// save failure can be told apart as a permissions problem, a full disk, a
/// read-only filesystem, or a missing folder instead of one generic error.
fn write_error_guidance(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied => {
            "permission was denied; check that the destination folder is writable by your user account".to_string()
        }
        io::ErrorKind::StorageFull => {
            "the disk is full; free some space and try again".to_string()
        }
        io::ErrorKind::QuotaExceeded => {
            "your storage quota is exceeded; free some space and try again".to_string()
        }
        io::ErrorKind::ReadOnlyFilesystem => "the filesystem is read-only".to_string(),
        io::ErrorKind::NotFound => "the destination folder does not exist".to_string(),
        _ => error.to_string(),
    }
}

/// Attach the failing stage and the likely cause to an atomic-write error,
/// preserving the original error kind for callers that match on it.
fn contextual_write_error(stage: &str, error: io::Error) -> io::Error {
    let guidance = write_error_guidance(&error);
    io::Error::new(
        error.kind(),
        format!("atomic save failed while {stage}: {guidance}"),
    )
}

/// Replace a file atomically using a private temporary file.
///
/// User data files are created with owner-only permissions so that activity
/// history and saved projects are not readable by other local accounts.
pub fn atomic_write(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "target path has no parent directory",
        )
    })?;
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "target path has no file name")
    })?;

    let temporary_path;
    let mut temporary_file = loop {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(
            ".{}.{}.{}.tmp",
            file_name.to_string_lossy(),
            std::process::id(),
            sequence
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&candidate)
        {
            Ok(file) => {
                temporary_path = candidate;
                break file;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(contextual_write_error(
                    "creating a temporary file in the destination folder",
                    error,
                ))
            }
        }
    };

    let write_result = temporary_file
        .write_all(contents)
        .and_then(|()| temporary_file.sync_all());
    drop(temporary_file);

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary_path);
        return Err(contextual_write_error("writing the new contents", error));
    }

    if let Err(error) = fs::rename(&temporary_path, path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(contextual_write_error(
            "replacing the destination file",
            error,
        ));
    }

    // Persist the directory entry update as well as the file contents so a
    // successful return is less likely to be lost after an abrupt power loss.
    fs::File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| contextual_write_error("syncing the destination folder", error))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_directory(label: &str) -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "copr-hub-storage-{label}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn preserves_corrupt_file_bytes_under_a_unique_backup_name() {
        let directory = test_directory("preserve-corrupt");
        let path = directory.join("favorites.json");
        fs::write(&path, b"not valid json").unwrap();

        let backup = preserve_corrupt_file(&path).unwrap();

        assert!(!path.exists());
        assert_eq!(fs::read(&backup).unwrap(), b"not valid json");
        assert!(backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains(".corrupt-"));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn atomically_replaces_existing_file_contents() {
        let directory = test_directory("replace");
        let path = directory.join("data.json");

        fs::write(&path, b"old").unwrap();
        atomic_write(&path, b"new contents").unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new contents");
        assert_eq!(
            fs::read_dir(&directory).unwrap().count(),
            1,
            "temporary files should be removed after a successful write"
        );

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn user_data_files_have_owner_only_permissions() {
        let directory = test_directory("permissions");
        let path = directory.join("private.json");

        atomic_write(&path, b"private data").unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn replacement_restores_private_permissions() {
        let directory = test_directory("replacement-permissions");
        let path = directory.join("data.json");

        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        atomic_write(&path, b"new").unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn concurrent_writes_use_independent_temporary_files() {
        let directory = test_directory("concurrent");
        let path = directory.join("data.json");

        let writers: Vec<_> = (0..8)
            .map(|index| {
                let path = path.clone();
                std::thread::spawn(move || {
                    atomic_write(&path, format!("writer-{index}").as_bytes()).unwrap();
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }

        let final_contents = fs::read_to_string(&path).unwrap();
        assert!(final_contents.starts_with("writer-"));
        assert_eq!(
            fs::read_dir(&directory).unwrap().count(),
            1,
            "concurrent writes should not leave temporary files behind"
        );

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_paths_without_a_file_name() {
        assert_eq!(
            atomic_write(Path::new(""), b"data").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn write_error_guidance_distinguishes_common_causes() {
        let permission = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(write_error_guidance(&permission).contains("permission was denied"));
        let full = io::Error::from(io::ErrorKind::StorageFull);
        assert!(write_error_guidance(&full).contains("disk is full"));
        let quota = io::Error::from(io::ErrorKind::QuotaExceeded);
        assert!(write_error_guidance(&quota).contains("quota"));
        let read_only = io::Error::from(io::ErrorKind::ReadOnlyFilesystem);
        assert!(write_error_guidance(&read_only).contains("read-only"));
        let missing = io::Error::from(io::ErrorKind::NotFound);
        assert!(write_error_guidance(&missing).contains("does not exist"));
        let other = io::Error::other("unusual failure");
        assert!(write_error_guidance(&other).contains("unusual failure"));
    }

    #[test]
    fn write_failures_name_the_stage_and_likely_cause() {
        let directory = test_directory("missing-parent").join("not-created");
        let path = directory.join("data.json");

        let error = atomic_write(&path, b"data").unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        let message = error.to_string();
        assert!(message.contains("creating a temporary file"), "{message}");
        assert!(message.contains("does not exist"), "{message}");
    }
}
