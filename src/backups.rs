use crate::{favorites, storage};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const BACKUP_INTERVAL_SECS: u64 = 24 * 60 * 60;
const RETAIN_BACKUPS: usize = 7;
const MAX_CONFIG_BYTES: u64 = 64 * 1024;

static BACKUP_LOCK: Mutex<()> = Mutex::new(());
static CONFIG_LOCK: Mutex<()> = Mutex::new(());
static BACKUP_CONFIG_NOTICE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn with_backup_lock<T>(operation: impl FnOnce() -> T) -> T {
    let _guard = BACKUP_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    operation()
}

fn with_config_lock<T>(operation: impl FnOnce() -> T) -> T {
    let _guard = CONFIG_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    operation()
}

fn set_backup_config_notice(notice: Option<String>) {
    if let Ok(mut current) = BACKUP_CONFIG_NOTICE.get_or_init(|| Mutex::new(None)).lock() {
        *current = notice;
    }
}

fn backup_config_notice() -> Option<String> {
    BACKUP_CONFIG_NOTICE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|notice| notice.clone())
}

fn default_notification_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupScheduleConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub last_backup_unix: u64,
    /// Whether scheduled-backup success/failure sends a desktop notification.
    #[serde(default = "default_notification_enabled")]
    pub notify_backup_results: bool,
}

impl Default for BackupScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            last_backup_unix: 0,
            notify_backup_results: true,
        }
    }
}

fn config_path() -> PathBuf {
    gtk::glib::user_config_dir()
        .join("copr-hub")
        .join("backup-schedule.json")
}

fn preserved_config_backup(path: &std::path::Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let file_name = path.file_name()?.to_string_lossy();
    let prefix = format!("{file_name}.corrupt-");
    let mut backups: Vec<PathBuf> = fs::read_dir(parent)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|candidate| {
            candidate
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix))
        })
        .collect();
    backups.sort();
    backups.pop()
}

fn backup_dir() -> PathBuf {
    gtk::glib::user_data_dir().join("copr-hub").join("backups")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn preserve_corrupt_config(reason: &str) -> Option<String> {
    let path = config_path();
    match storage::preserve_corrupt_file(&path) {
        Ok(backup) => Some(format!(
            "{reason} The original backup settings were preserved at {}.",
            backup.display()
        )),
        Err(error) => {
            eprintln!("Could not preserve {}: {error}", path.display());
            Some(format!(
                "{reason} The original settings could not be preserved."
            ))
        }
    }
}
fn load_config_unlocked() -> (BackupScheduleConfig, Option<String>) {
    let path = config_path();
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let notice = preserved_config_backup(&path).map(|backup| {
                format!(
                    "A previous damaged backup settings file was preserved at {}. Copr Hub is using default backup settings until you save new ones.",
                    backup.display()
                )
            });
            return (BackupScheduleConfig::default(), notice);
        }
        Err(error) => {
            let reason = format!("Could not inspect backup settings: {error}");
            return (
                BackupScheduleConfig::default(),
                preserve_corrupt_config(&reason),
            );
        }
    };
    if metadata.len() > MAX_CONFIG_BYTES {
        return (
            BackupScheduleConfig::default(),
            preserve_corrupt_config("Backup settings exceed the safety limit."),
        );
    }
    let contents = match fs::read(&path) {
        Ok(contents) => contents,
        Err(error) => {
            let reason = format!("Could not read backup settings: {error}");
            return (
                BackupScheduleConfig::default(),
                preserve_corrupt_config(&reason),
            );
        }
    };
    match serde_json::from_slice(&contents) {
        Ok(config) => (config, None),
        Err(error) => {
            eprintln!("Could not parse {}: {error}", path.display());
            (
                BackupScheduleConfig::default(),
                preserve_corrupt_config("Backup settings are damaged or invalid."),
            )
        }
    }
}
pub fn load_config_with_notice() -> (BackupScheduleConfig, Option<String>) {
    with_config_lock(|| {
        let (config, notice) = load_config_unlocked();
        if notice.is_some() {
            set_backup_config_notice(notice.clone());
        }
        (config, notice.or_else(backup_config_notice))
    })
}
pub fn load_config() -> BackupScheduleConfig {
    load_config_with_notice().0
}
fn save_config_unlocked(config: &BackupScheduleConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|e| format!("Could not encode backup schedule: {e}"))?;
    let path = config_path();
    let parent = path
        .parent()
        .ok_or("Could not determine backup configuration directory.")?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not create backup configuration directory: {e}"))?;
    storage::atomic_write(&path, &bytes).map_err(|e| format!("Could not save backup schedule: {e}"))
}
pub fn set_enabled_with_notice(enabled: bool) -> Result<Option<String>, String> {
    with_config_lock(|| {
        let (mut config, notice) = load_config_unlocked();
        let notice = notice.or_else(backup_config_notice);
        if notice.is_some() {
            set_backup_config_notice(notice.clone());
        }
        config.enabled = enabled;
        save_config_unlocked(&config)?;
        set_backup_config_notice(None);
        Ok(notice)
    })
}
pub fn set_notify_backup_results(enabled: bool) -> Result<(), String> {
    with_config_lock(|| {
        let (mut config, notice) = load_config_unlocked();
        if notice.is_some() {
            set_backup_config_notice(notice);
        }
        config.notify_backup_results = enabled;
        save_config_unlocked(&config)?;
        set_backup_config_notice(None);
        Ok(())
    })
}

fn backup_timestamp(file_name: &std::ffi::OsStr) -> Option<u64> {
    file_name
        .to_str()?
        .strip_prefix("saved-projects-")?
        .strip_suffix(".json")?
        .parse::<u64>()
        .ok()
}

/// Create a private local JSON backup when the opt-in schedule is due.
/// Runs only while the app is open; it does not install a system service or timer.
pub fn run_if_due() -> Result<Option<PathBuf>, String> {
    with_backup_lock(run_if_due_unlocked)
}

fn run_if_due_unlocked() -> Result<Option<PathBuf>, String> {
    let (config, notice) = with_config_lock(load_config_unlocked);
    if notice.is_some() {
        set_backup_config_notice(notice);
    }
    if !config.enabled {
        return Ok(None);
    }
    let now = now_unix();
    if config.last_backup_unix != 0
        && now.saturating_sub(config.last_backup_unix) < BACKUP_INTERVAL_SECS
    {
        return Ok(None);
    }
    let directory = backup_dir();
    fs::create_dir_all(&directory)
        .map_err(|e| format!("Could not create scheduled backup directory: {e}"))?;
    let timestamp = now;
    let path = directory.join(format!("saved-projects-{timestamp}.json"));
    favorites::export_to(&path, true)?;
    with_config_lock(|| {
        let (mut current_config, notice) = load_config_unlocked();
        if notice.is_some() {
            set_backup_config_notice(notice);
        }
        current_config.last_backup_unix = now;
        save_config_unlocked(&current_config)?;
        set_backup_config_notice(None);
        Ok::<(), String>(())
    })?;
    let mut backups: Vec<_> = fs::read_dir(&directory)
        .map_err(|e| format!("Could not list scheduled backups: {e}"))?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| backup_timestamp(&entry.file_name()).is_some())
        .collect();
    backups.sort_by_key(|entry| {
        (
            backup_timestamp(&entry.file_name()).unwrap_or(u64::MAX),
            entry.file_name(),
        )
    });
    while backups.len() > RETAIN_BACKUPS {
        let oldest = backups.remove(0);
        fs::remove_file(oldest.path())
            .map_err(|e| format!("Could not rotate old scheduled backup: {e}"))?;
    }
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_backup_checks_are_serialized() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Barrier,
        };
        use std::time::Duration;

        let active = Arc::new(AtomicUsize::new(0));
        let maximum = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(4));
        let workers: Vec<_> = (0..4)
            .map(|_| {
                let active = active.clone();
                let maximum = maximum.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    with_backup_lock(|| {
                        let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                        maximum.fetch_max(current, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(5));
                        active.fetch_sub(1, Ordering::SeqCst);
                    });
                })
            })
            .collect();

        for worker in workers {
            worker.join().unwrap();
        }
        assert_eq!(maximum.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn backup_rotation_uses_numeric_timestamps_and_ignores_unrelated_files() {
        assert_eq!(
            backup_timestamp(std::ffi::OsStr::new("saved-projects-1700000000.json")),
            Some(1_700_000_000)
        );
        assert_eq!(
            backup_timestamp(std::ffi::OsStr::new("saved-projects-10000000000.json")),
            Some(10_000_000_000)
        );
        assert_eq!(
            backup_timestamp(std::ffi::OsStr::new("saved-projects-not-a-timestamp.json")),
            None
        );
        assert_eq!(
            backup_timestamp(std::ffi::OsStr::new("saved-projects-1700000000.txt")),
            None
        );
    }

    #[test]
    fn scheduling_is_opt_in_and_interval_is_one_day() {
        assert!(!BackupScheduleConfig::default().enabled);
        assert!(BackupScheduleConfig::default().notify_backup_results);
        let parsed: BackupScheduleConfig =
            serde_json::from_str(r#"{"enabled":true,"last_backup_unix":5}"#).unwrap();
        assert!(parsed.notify_backup_results);
        assert_eq!(BACKUP_INTERVAL_SECS, 86_400);
        assert_eq!(RETAIN_BACKUPS, 7);
    }
}


#[cfg(test)]
mod backup_config_notice_tests {
    use super::*;

    #[test]
    fn preserved_corrupt_config_remains_discoverable_after_restart() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "copr-hub-backup-config-{nonce}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let config = directory.join("backup-schedule.json");
        let preserved = directory.join("backup-schedule.json.corrupt-test");
        fs::write(&preserved, "{ broken").unwrap();

        assert_eq!(preserved_config_backup(&config), Some(preserved.clone()));

        let _ = fs::remove_dir_all(directory);
    }
}
