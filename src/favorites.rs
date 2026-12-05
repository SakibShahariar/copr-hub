use crate::copr::CoprProject;
use crate::storage;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const MAX_SAVED_PROJECTS: usize = 10_000;
const MAX_SAVED_FILE_BYTES: u64 = 10 * 1024 * 1024;
// Import limits are the saved-list limits: a backup the app itself could
// have written must never be rejected as too large on import.
const MAX_IMPORTED_PROJECTS: usize = MAX_SAVED_PROJECTS;
const MAX_BACKUP_BYTES: usize = MAX_SAVED_FILE_BYTES as usize;

type SavedKeys = HashSet<(String, String)>;

static FAVORITES_LOCK: Mutex<()> = Mutex::new(());
static SAVED_KEYS: OnceLock<Mutex<Option<SavedKeys>>> = OnceLock::new();

fn saved_keys_cache() -> &'static Mutex<Option<SavedKeys>> {
    SAVED_KEYS.get_or_init(|| Mutex::new(None))
}

fn project_key(project: &CoprProject) -> (String, String) {
    (project.owner.clone(), project.name.clone())
}

fn clear_saved_keys() {
    let mut cache = saved_keys_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *cache = None;
}

fn is_saved_uncached(project: &CoprProject) -> Result<bool, String> {
    let key = project_key(project);
    if let Some(keys) = saved_keys_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        return Ok(keys.contains(&key));
    }
    let projects = load()?;
    let keys: SavedKeys = projects.iter().map(project_key).collect();
    let saved = keys.contains(&key);
    let mut cache = saved_keys_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if cache.is_none() {
        *cache = Some(keys);
    }
    Ok(saved)
}

fn with_favorites_lock<T>(operation: impl FnOnce() -> T) -> T {
    let _guard = FAVORITES_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    operation()
}

fn concise_error(message: &str, error: impl std::fmt::Display) -> String {
    eprintln!("{message}: {error}");
    message.to_string()
}

fn homepage_is_valid(value: &str) -> bool {
    value.len() <= 4096
        && reqwest::Url::parse(value)
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
}

fn sanitize_project_metadata(project: &mut CoprProject) {
    if let Some(description) = project.description.as_mut() {
        *description = crate::copr::sanitize_project_description(description);
    }
}

fn project_has_valid_fields(project: &CoprProject) -> bool {
    crate::copr::valid_project_identity(&project.owner, &project.name)
        && project.description.as_ref().is_none_or(|value| {
            value.len() <= 16_384
                && crate::copr::sanitize_project_description(value) == value.as_str()
        })
        && project.homepage.as_deref().is_none_or(homepage_is_valid)
}

fn validate_project_entries(projects: &[CoprProject]) -> Result<(), String> {
    if projects
        .iter()
        .any(|project| !project_has_valid_fields(project))
    {
        return Err(
            "The saved-project list contains an invalid or oversized project entry.".to_string(),
        );
    }
    Ok(())
}

fn ensure_saved_project_limit(count: usize) -> Result<(), String> {
    if count > MAX_SAVED_PROJECTS {
        return Err(format!(
            "The saved-project list exceeds the {MAX_SAVED_PROJECTS}-project limit."
        ));
    }
    Ok(())
}

fn ensure_saved_file_size(size: usize) -> Result<(), String> {
    if size > MAX_SAVED_FILE_BYTES as usize {
        return Err("The saved-project list would exceed the 10 MiB safety limit.".to_string());
    }
    Ok(())
}

fn favorites_path() -> PathBuf {
    gtk::glib::user_data_dir()
        .join("copr-hub")
        .join("favorites.json")
}

pub fn load() -> Result<Vec<CoprProject>, String> {
    let result = with_favorites_lock(load_unlocked);
    match &result {
        Ok(projects) => {
            let keys: SavedKeys = projects.iter().map(project_key).collect();
            let mut cache = saved_keys_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *cache = Some(keys);
        }
        Err(_) => clear_saved_keys(),
    }
    result
}

fn load_unlocked() -> Result<Vec<CoprProject>, String> {
    let path = favorites_path();
    match fs::metadata(&path) {
        Ok(metadata) if metadata.len() > MAX_SAVED_FILE_BYTES => {
            return Err("Saved-project data is damaged or exceeds the safety limit. The original file is untouched; use Recover to preserve it and start a fresh list.".to_string());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(concise_error("Could not inspect saved projects", error)),
    }
    match fs::read_to_string(&path) {
        Ok(contents) => {
            let mut projects: Vec<CoprProject> = serde_json::from_str(&contents)
                .map_err(|_| "Saved-project data is damaged or invalid. The original file is untouched; use Recover to preserve it and start a fresh list.".to_string())?;
            for project in &mut projects {
                sanitize_project_metadata(project);
            }
            if ensure_saved_project_limit(projects.len()).is_err()
                || validate_project_entries(&projects).is_err()
            {
                return Err("Saved-project data is damaged or invalid. The original file is untouched; use Recover to preserve it and start a fresh list.".to_string());
            }
            Ok(projects)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(concise_error("Could not open saved projects", error)),
    }
}

fn saved_file_is_valid(path: &std::path::Path) -> Result<bool, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| concise_error("Could not inspect saved-project data", error))?;
    if metadata.len() > MAX_SAVED_FILE_BYTES {
        return Ok(false);
    }
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => return Ok(false),
        Err(error) => return Err(concise_error("Could not read saved-project data", error)),
    };
    let Ok(mut projects) = serde_json::from_str::<Vec<CoprProject>>(&contents) else {
        return Ok(false);
    };
    for project in &mut projects {
        sanitize_project_metadata(project);
    }
    Ok(ensure_saved_project_limit(projects.len()).is_ok()
        && validate_project_entries(&projects).is_ok())
}

fn preserve_invalid_saved_file(path: &std::path::Path) -> Result<PathBuf, String> {
    if saved_file_is_valid(path)? {
        return Err("The saved-project file is valid; no recovery is needed.".to_string());
    }
    storage::preserve_corrupt_file(path)
        .map_err(|error| concise_error("Could not preserve the damaged saved-project file", error))
}

/// Preserve invalid saved-project data under a timestamped name before starting fresh.
pub fn recover_corrupt() -> Result<PathBuf, String> {
    let result = with_favorites_lock(|| preserve_invalid_saved_file(&favorites_path()));
    if result.is_ok() {
        clear_saved_keys();
    }
    result
}

pub fn is_saved(project: &CoprProject) -> Result<bool, String> {
    is_saved_uncached(project)
}

fn parse_backup(contents: &str) -> Result<Vec<CoprProject>, String> {
    if contents.len() > MAX_BACKUP_BYTES {
        return Err(format!(
            "The saved-project backup is larger than the {} MiB import limit.",
            MAX_BACKUP_BYTES / (1024 * 1024)
        ));
    }
    let mut imported: Vec<CoprProject> = serde_json::from_str(contents).map_err(|error| {
        concise_error("This is not a valid Copr Hub saved-project backup.", error)
    })?;
    for project in &mut imported {
        sanitize_project_metadata(project);
    }
    if imported.len() > MAX_IMPORTED_PROJECTS {
        return Err(format!(
            "The backup contains more than {MAX_IMPORTED_PROJECTS} saved projects."
        ));
    }
    if imported
        .iter()
        .any(|project| !project_has_valid_fields(project))
    {
        return Err("The backup contains an invalid or oversized project entry.".to_string());
    }
    Ok(imported)
}

fn merge_projects(
    projects: &mut Vec<CoprProject>,
    imported: impl IntoIterator<Item = CoprProject>,
) -> usize {
    let mut identities: HashSet<(String, String)> = projects
        .iter()
        .map(|project| (project.owner.clone(), project.name.clone()))
        .collect();
    let mut added = 0;
    for project in imported {
        let identity = (project.owner.clone(), project.name.clone());
        if identities.insert(identity) {
            projects.push(project);
            added += 1;
        } else if let Some(existing) = projects
            .iter_mut()
            .find(|saved| saved.owner == project.owner && saved.name == project.name)
        {
            if let Some(description) = project.description {
                existing.description = Some(description);
            }
            if let Some(homepage) = project.homepage {
                existing.homepage = Some(homepage);
            }
        }
    }
    added
}

fn toggle_in_list(projects: &mut Vec<CoprProject>, project: &CoprProject) -> bool {
    if let Some(position) = projects
        .iter()
        .position(|saved| saved.owner == project.owner && saved.name == project.name)
    {
        // Remove only the targeted entry; any duplicate entries stored in the
        // list are separate records and must not disappear with it.
        projects.remove(position);
        false
    } else {
        projects.push(project.clone());
        true
    }
}

pub fn toggle(project: &CoprProject) -> Result<bool, String> {
    let mut project = project.clone();
    sanitize_project_metadata(&mut project);
    with_favorites_lock(|| {
        let path = favorites_path();
        let parent = path
            .parent()
            .ok_or_else(|| "Could not determine the saved-projects directory.".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| concise_error("Could not create saved-projects directory", error))?;

        let mut projects = load_unlocked()?;
        let already_saved = projects
            .iter()
            .any(|saved| saved.owner == project.owner && saved.name == project.name);
        if !already_saved && !project_has_valid_fields(&project) {
            return Err(
                "The project contains invalid or oversized metadata and cannot be saved."
                    .to_string(),
            );
        }
        let saved = toggle_in_list(&mut projects, &project);
        ensure_saved_project_limit(projects.len())?;
        let contents = serde_json::to_vec_pretty(&projects)
            .map_err(|error| concise_error("Could not encode saved projects", error))?;
        ensure_saved_file_size(contents.len())?;
        storage::atomic_write(&path, &contents)
            .map_err(|error| concise_error("Could not save project list", error))?;
        clear_saved_keys();
        Ok(saved)
    })
}

/// Result of an export attempt: either the written count or a request for
/// explicit overwrite confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportOutcome {
    Written(usize),
    AlreadyExists,
}

/// Export the locally saved projects as a portable JSON backup. An existing
/// file is only replaced when the caller confirms the overwrite.
pub fn export_to(path: &std::path::Path, overwrite: bool) -> Result<ExportOutcome, String> {
    with_favorites_lock(|| {
        if path.exists() && !overwrite {
            return Ok(ExportOutcome::AlreadyExists);
        }
        let projects = load_unlocked()?;
        let contents = serde_json::to_vec_pretty(&projects)
            .map_err(|error| concise_error("Could not encode saved projects", error))?;
        storage::atomic_write(path, &contents)
            .map_err(|error| concise_error("Could not export saved projects", error))?;
        Ok(ExportOutcome::Written(projects.len()))
    })
}

/// A non-mutating preview of a saved-project backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPreview {
    pub incoming: usize,
    pub already_saved: usize,
    pub updated: usize,
    pub duplicate_in_backup: usize,
    pub new_projects: usize,
}

/// A validated backup snapshot that can be imported without rereading the file.
#[derive(Clone)]
pub struct ValidatedImport {
    pub preview: ImportPreview,
    pub(crate) projects: Vec<CoprProject>,
}

/// Validate an import file and report the merge impact without changing saved data.
pub fn preview_import(path: &std::path::Path) -> Result<ValidatedImport, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| concise_error("Could not inspect the selected backup", error))?;
    if metadata.len() > MAX_BACKUP_BYTES as u64 {
        return Err(format!(
            "The saved-project backup is larger than the {} MiB import limit.",
            MAX_BACKUP_BYTES / (1024 * 1024)
        ));
    }
    let contents = fs::read_to_string(path)
        .map_err(|error| concise_error("Could not read the selected backup", error))?;
    let projects = parse_backup(&contents)?;
    let existing = load()?;
    let preview = preview_counts(&projects, &existing);
    Ok(ValidatedImport { preview, projects })
}

fn preview_counts(imported: &[CoprProject], existing: &[CoprProject]) -> ImportPreview {
    let existing_keys: HashSet<(String, String)> = existing
        .iter()
        .map(|project| (project.owner.clone(), project.name.clone()))
        .collect();
    let mut seen = HashSet::new();
    let mut already_saved = 0;
    let mut updated = 0;
    let mut duplicate_in_backup = 0;
    let mut new_projects = 0;
    for project in imported {
        let key = (project.owner.clone(), project.name.clone());
        if !seen.insert(key.clone()) {
            duplicate_in_backup += 1;
        } else if existing_keys.contains(&key) {
            already_saved += 1;
            if project.description.is_some() || project.homepage.is_some() {
                updated += 1;
            }
        } else {
            new_projects += 1;
        }
    }
    ImportPreview {
        incoming: imported.len(),
        already_saved,
        updated,
        duplicate_in_backup,
        new_projects,
    }
}

/// Import a previously validated backup snapshot, so the applied result cannot
/// drift from the preview that the user confirmed.
pub fn import_validated(validated: ValidatedImport) -> Result<usize, String> {
    with_favorites_lock(|| {
        let path = favorites_path();
        let parent = path
            .parent()
            .ok_or_else(|| "Could not determine the saved-projects directory.".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| concise_error("Could not create saved-projects directory", error))?;

        let mut projects = load_unlocked()?;
        let added = merge_projects(&mut projects, validated.projects);
        ensure_saved_project_limit(projects.len()).map_err(|_| {
            format!(
                "Import would exceed the {MAX_SAVED_PROJECTS}-project saved-list limit; no changes were saved."
            )
        })?;
        let contents = serde_json::to_vec_pretty(&projects)
            .map_err(|error| concise_error("Could not encode merged saved projects", error))?;
        ensure_saved_file_size(contents.len()).map_err(|_| {
            "Import would exceed the 10 MiB saved-project limit; no changes were saved.".to_string()
        })?;
        storage::atomic_write(&path, &contents)
            .map_err(|error| concise_error("Could not save imported projects", error))?;
        clear_saved_keys();
        Ok(added)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(owner: &str, name: &str) -> CoprProject {
        CoprProject {
            name: name.to_string(),
            owner: owner.to_string(),
            description: None,
            homepage: None,
        }
    }

    #[test]
    fn favorites_serializes_concurrent_updates() {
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
                    with_favorites_lock(|| {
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
    fn recovery_preserves_invalid_saved_projects_without_overwriting_them() {
        let path = std::env::temp_dir().join(format!(
            "copr-hub-favorites-corrupt-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&path, b"{broken json").unwrap();

        let backup = preserve_invalid_saved_file(&path).unwrap();

        assert!(!path.exists());
        assert_eq!(fs::read(&backup).unwrap(), b"{broken json");
        fs::remove_file(backup).unwrap();
    }

    #[test]
    fn recovery_refuses_to_move_a_valid_saved_project_file() {
        let path = std::env::temp_dir().join(format!(
            "copr-hub-favorites-valid-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&path, b"[]").unwrap();

        assert!(preserve_invalid_saved_file(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"[]");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn backup_preview_separates_local_saves_from_internal_duplicates() {
        let imported = vec![
            project("alice", "saved"),
            project("alice", "saved"),
            project("bob", "new"),
            project("bob", "new"),
            project("carol", "new"),
        ];
        let existing = vec![project("alice", "saved")];

        assert_eq!(
            preview_counts(&imported, &existing),
            ImportPreview {
                incoming: 5,
                already_saved: 1,
                updated: 0,
                duplicate_in_backup: 2,
                new_projects: 2,
            }
        );
    }

    #[test]
    fn importing_merges_new_projects_without_duplicates() {
        let existing = project("alice", "demo");
        let mut projects = vec![existing.clone()];
        let added = merge_projects(
            &mut projects,
            vec![
                existing,
                project("bob", "demo"),
                project("bob", "demo"),
                project("carol", "tool"),
            ],
        );

        assert_eq!(added, 2);
        assert_eq!(projects.len(), 3);
        assert!(projects
            .iter()
            .any(|item| item.owner == "bob" && item.name == "demo"));
        assert!(projects
            .iter()
            .any(|item| item.owner == "carol" && item.name == "tool"));
    }

    #[test]
    fn backup_parser_sanitizes_untrusted_project_descriptions() {
        let contents =
            r#"[{"owner":"alice","name":"demo","description":"A\u200bB\u202eC\u0007\nline"}]"#;
        let imported = parse_backup(contents).unwrap();
        assert_eq!(imported[0].description.as_deref(), Some("ABC\nline"));
    }

    #[test]
    fn saved_project_validation_rejects_unsanitized_descriptions() {
        let mut candidate = project("alice", "demo");
        candidate.description = Some("unsafe\u{200b}text".to_string());
        assert!(!project_has_valid_fields(&candidate));
    }

    #[test]
    fn backup_parser_rejects_invalid_json() {
        let error = parse_backup("{not json").unwrap_err();
        assert!(error.contains("valid Copr Hub saved-project backup"));
    }

    #[test]
    fn backup_parser_rejects_projects_without_identity() {
        let contents = r#"[{"owner":"alice","name":"  "},{"owner":"bob","name":"tool"}]"#;
        let error = parse_backup(contents).unwrap_err();
        assert!(error.contains("invalid or oversized project entry"));
    }

    #[test]
    fn backup_parser_rejects_oversized_files_and_project_lists() {
        let too_large = " ".repeat(MAX_BACKUP_BYTES + 1);
        assert!(parse_backup(&too_large)
            .unwrap_err()
            .contains("10 MiB import limit"));

        let projects = vec![project("owner", "project"); MAX_IMPORTED_PROJECTS + 1];
        let contents = serde_json::to_string(&projects).unwrap();
        assert!(parse_backup(&contents)
            .unwrap_err()
            .contains("more than 10000 saved projects"));
    }

    #[test]
    fn backup_parser_rejects_oversized_project_fields() {
        let mut oversized = project("owner", "project");
        oversized.homepage = Some("x".repeat(4097));
        let contents = serde_json::to_string(&vec![oversized]).unwrap();
        assert!(parse_backup(&contents)
            .unwrap_err()
            .contains("invalid or oversized project entry"));
    }

    #[test]
    fn saved_project_field_validation_rejects_blank_and_oversized_values() {
        assert!(!project_has_valid_fields(&project(" ", "demo")));
        assert!(!project_has_valid_fields(&project("alice", "")));
        assert!(!project_has_valid_fields(&project(
            "alice",
            &"x".repeat(513)
        )));

        let mut oversized_description = project("alice", "demo");
        oversized_description.description = Some("x".repeat(16_385));
        assert!(!project_has_valid_fields(&oversized_description));

        let mut oversized_homepage = project("alice", "demo");
        oversized_homepage.homepage = Some("x".repeat(4097));
        assert!(!project_has_valid_fields(&oversized_homepage));
    }

    #[test]
    fn saved_project_validation_rejects_unsafe_homepage_schemes() {
        for homepage in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/plain,hello",
            "not a URL",
            "",
        ] {
            let mut candidate = project("alice", "demo");
            candidate.homepage = Some(homepage.to_string());
            assert!(!project_has_valid_fields(&candidate), "{homepage}");
        }

        for homepage in ["https://example.com", "http://example.com/path"] {
            let mut candidate = project("alice", "demo");
            candidate.homepage = Some(homepage.to_string());
            assert!(project_has_valid_fields(&candidate), "{homepage}");
        }
    }

    #[test]
    fn saved_project_validation_rejects_unsafe_identifiers() {
        assert!(!project_has_valid_fields(&project("alice\nadmin", "demo")));
        assert!(!project_has_valid_fields(&project("alice", "../demo")));
        assert!(!project_has_valid_fields(&project("alice\u{200b}", "demo")));
    }

    #[test]
    fn saved_file_size_limit_accepts_boundary_and_rejects_overflow() {
        assert!(ensure_saved_file_size(MAX_SAVED_FILE_BYTES as usize).is_ok());
        assert!(ensure_saved_file_size(MAX_SAVED_FILE_BYTES as usize + 1)
            .unwrap_err()
            .contains("10 MiB safety limit"));
    }

    #[test]
    fn import_limits_match_saved_list_limits() {
        assert_eq!(MAX_IMPORTED_PROJECTS, MAX_SAVED_PROJECTS);
        assert_eq!(MAX_BACKUP_BYTES as u64, MAX_SAVED_FILE_BYTES);
    }

    #[test]
    fn saved_project_limits_allow_regular_backups() {
        assert!(ensure_saved_project_limit(MAX_SAVED_PROJECTS).is_ok());
        assert!(ensure_saved_project_limit(MAX_SAVED_PROJECTS + 1).is_err());
    }

    #[test]
    fn backup_parser_accepts_an_empty_backup() {
        assert!(parse_backup("[]").unwrap().is_empty());
    }

    #[test]
    fn saved_project_identity_uses_owner_and_name() {
        let first = project("alice", "demo");
        let second = project("bob", "demo");
        assert_ne!(
            (first.owner.as_str(), first.name.as_str()),
            (second.owner.as_str(), second.name.as_str())
        );
    }

    #[test]
    fn toggling_saved_project_removes_only_the_targeted_entry() {
        let target = project("alice", "demo");
        let other = project("bob", "demo");
        let mut projects = vec![target.clone(), other.clone(), target.clone()];

        assert!(!toggle_in_list(&mut projects, &target));
        assert_eq!(projects.len(), 2);
        assert!(projects
            .iter()
            .any(|item| item.owner == "alice" && item.name == "demo"));
        assert!(projects
            .iter()
            .any(|item| item.owner == "bob" && item.name == "demo"));
    }

    #[test]
    fn toggling_unsaved_project_adds_it_once() {
        let target = project("alice", "demo");
        let mut projects = Vec::new();

        assert!(toggle_in_list(&mut projects, &target));
        assert_eq!(projects.len(), 1);
        assert!(toggle_in_list(&mut projects, &project("bob", "demo")));
        assert_eq!(projects.len(), 2);
    }

    #[test]
    fn concise_errors_hide_internal_details() {
        let message = concise_error(
            "Could not open saved projects",
            "Permission denied (os error 13)",
        );
        assert_eq!(message, "Could not open saved projects");
        assert!(!message.contains("Permission denied"));
    }

    #[test]
    fn validated_import_applies_previewed_counts() {
        let incoming = vec![project("alice", "demo"), project("bob", "other")];
        let existing = vec![project("alice", "demo")];
        let preview = preview_counts(&incoming, &existing);
        assert_eq!(preview.new_projects, 1);

        let mut projects = existing;
        let added = merge_projects(&mut projects, incoming);
        assert_eq!(added, preview.new_projects);
    }

    #[test]
    fn importing_existing_project_updates_its_metadata() {
        let mut existing = vec![project("alice", "demo")];
        let mut incoming = project("alice", "demo");
        incoming.description = Some("New description".to_string());
        incoming.homepage = Some("https://example.com".to_string());

        let added = merge_projects(&mut existing, vec![incoming]);
        assert_eq!(added, 0);
        assert_eq!(existing.len(), 1);
        assert_eq!(existing[0].description.as_deref(), Some("New description"));
        assert_eq!(existing[0].homepage.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn export_requires_explicit_overwrite_confirmation() {
        let path = std::env::temp_dir().join(format!(
            "copr-hub-export-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        assert!(matches!(
            export_to(&path, false),
            Ok(ExportOutcome::Written(_))
        ));
        assert_eq!(export_to(&path, false), Ok(ExportOutcome::AlreadyExists));
        assert!(matches!(
            export_to(&path, true),
            Ok(ExportOutcome::Written(_))
        ));
        let _ = fs::remove_file(path);
    }
}
