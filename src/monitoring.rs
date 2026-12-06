use crate::{copr, storage, upstream};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_STATE_BYTES: u64 = 2 * 1024 * 1024;
const DEFAULT_FRESHNESS_THRESHOLD_DAYS: u32 = 90;

static MONITORING_CHECK_RUNNING: AtomicBool = AtomicBool::new(false);
static STATE_SAVE_NOTICE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn set_state_save_notice(notice: Option<String>) {
    if let Ok(mut current) = STATE_SAVE_NOTICE.get_or_init(|| Mutex::new(None)).lock() {
        *current = notice;
    }
}

pub fn state_save_notice() -> Option<String> {
    STATE_SAVE_NOTICE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|notice| notice.clone())
}

/// Exclusive guard for the app-wide monitoring scan.
pub(crate) struct MonitoringCheckGuard;

impl Drop for MonitoringCheckGuard {
    fn drop(&mut self) {
        MONITORING_CHECK_RUNNING.store(false, Ordering::Release);
    }
}

/// Prevent scheduled and manual triggers from running overlapping scans.
pub(crate) fn try_begin_monitoring_check() -> Option<MonitoringCheckGuard> {
    MONITORING_CHECK_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()
        .map(|_| MonitoringCheckGuard)
}
const MIN_FRESHNESS_THRESHOLD_DAYS: u32 = 7;
const MAX_FRESHNESS_THRESHOLD_DAYS: u32 = 3650;

fn default_freshness_threshold_days() -> u32 {
    DEFAULT_FRESHNESS_THRESHOLD_DAYS
}

fn default_notification_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoringConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_freshness_threshold_days")]
    pub freshness_threshold_days: u32,
    /// Whether newly failed build targets / a failed latest build notify.
    #[serde(default = "default_notification_enabled")]
    pub notify_failed_builds: bool,
    /// Whether newer upstream releases notify.
    #[serde(default = "default_notification_enabled")]
    pub notify_upstream_newer: bool,
    /// Whether crossing the freshness (staleness) threshold notifies.
    #[serde(default = "default_notification_enabled")]
    pub notify_stale: bool,
}

impl Default for MonitoringConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            freshness_threshold_days: DEFAULT_FRESHNESS_THRESHOLD_DAYS,
            notify_failed_builds: true,
            notify_upstream_newer: true,
            notify_stale: true,
        }
    }
}

/// Whether one alert string should become a desktop notification under the
/// user's notification preferences. Unknown alert kinds default to enabled
/// so new alert types are never silently swallowed.
pub fn notification_enabled_for_alert(config: &MonitoringConfig, alert: &str) -> bool {
    if alert.contains("newly failed build target")
        || alert.contains("latest project build has failed")
    {
        config.notify_failed_builds
    } else if alert.contains("become stale") {
        config.notify_stale
    } else if alert.contains("New upstream release detected") {
        config.notify_upstream_newer
    } else {
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedMonitoringState {
    #[serde(default)]
    projects: HashMap<String, ProjectState>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ProjectState {
    #[serde(default)]
    target_states: HashMap<String, String>,
    #[serde(default)]
    latest_build_state: Option<String>,
    #[serde(default)]
    upstream_version: Option<String>,
    #[serde(default)]
    upstream_comparison_unavailable: bool,
    #[serde(default)]
    stale: bool,
    #[serde(default)]
    stale_alerted: bool,
    #[serde(default = "default_freshness_threshold_days")]
    stale_after_days: u32,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn config_path() -> PathBuf {
    gtk::glib::user_config_dir()
        .join("copr-hub")
        .join("monitoring.json")
}

fn state_path() -> PathBuf {
    gtk::glib::user_data_dir()
        .join("copr-hub")
        .join("monitoring-state.json")
}

fn project_key(project: &copr::CoprProject) -> String {
    // Length-prefix the owner to keep identities unambiguous and stable.
    format!("{}:{}:{}", project.owner.len(), project.owner, project.name)
}

fn legacy_project_key(project: &copr::CoprProject) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    project.owner.hash(&mut hasher);
    "/".hash(&mut hasher);
    project.name.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn migrate_project_key(state: &mut PersistedMonitoringState, project: &copr::CoprProject) -> bool {
    let stable_key = project_key(project);
    if state.projects.contains_key(&stable_key) {
        return false;
    }
    if let Some(legacy_state) = state.projects.remove(&legacy_project_key(project)) {
        state.projects.insert(stable_key, legacy_state);
        return true;
    }
    false
}

/// Migrate legacy identity keys. Baselines are deliberately retained for
/// projects that are not currently saved: removing and re-adding a project
/// should not re-alert on failures that were already reported.
fn migrate_project_keys(
    state: &mut PersistedMonitoringState,
    saved_projects: &[copr::CoprProject],
) -> bool {
    let mut migrated = false;
    for project in saved_projects {
        migrated |= migrate_project_key(state, project);
    }
    migrated
}

pub fn prune_to_projects(projects: &[copr::CoprProject]) -> Result<bool, String> {
    let mut state = load_state();
    if !migrate_project_keys(&mut state, projects) {
        return Ok(false);
    }
    save_state(&state)?;
    Ok(true)
}

fn preserved_notice(path: &Path, reason: &str) -> Option<String> {
    match storage::preserve_corrupt_file(path) {
        Ok(backup) => Some(format!(
            "{reason} The original file was preserved at {}.",
            backup.display()
        )),
        Err(error) => {
            eprintln!("Could not preserve {}: {error}", path.display());
            Some(format!(
                "{reason} The original file could not be preserved."
            ))
        }
    }
}

fn read_json_with_notice<T: for<'de> Deserialize<'de>>(
    path: &PathBuf,
    max_bytes: u64,
) -> (Option<T>, Option<String>) {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (None, None),
        Err(error) => {
            return (
                None,
                Some(format!("Could not inspect monitoring data: {error}")),
            )
        }
    };
    if metadata.len() > max_bytes {
        return (
            None,
            preserved_notice(path, "Monitoring data exceeds its safety limit."),
        );
    }
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) => {
            return (
                None,
                Some(format!("Could not read monitoring data: {error}")),
            )
        }
    };
    match serde_json::from_slice(&contents) {
        Ok(value) => (Some(value), None),
        Err(error) => {
            eprintln!("Could not parse {}: {error}", path.display());
            (
                None,
                preserved_notice(path, "Monitoring data is damaged or invalid."),
            )
        }
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let contents = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not encode monitoring data: {error}"))?;
    if contents.len() as u64 > MAX_STATE_BYTES {
        return Err("Monitoring data exceeds the 2 MiB safety limit.".to_string());
    }
    let parent = path
        .parent()
        .ok_or_else(|| "Could not determine monitoring data directory.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create monitoring data directory: {error}"))?;
    storage::atomic_write(path, &contents)
        .map_err(|error| format!("Could not save monitoring data: {error}"))
}

pub fn load_config_with_notice() -> (MonitoringConfig, Option<String>) {
    let (config, notice) = read_json_with_notice(&config_path(), 64 * 1024);
    (config.unwrap_or_default(), notice)
}

pub fn load_config() -> MonitoringConfig {
    load_config_with_notice().0
}

pub fn save_config(config: &MonitoringConfig) -> Result<(), String> {
    write_json(&config_path(), config)
}

fn load_state() -> PersistedMonitoringState {
    load_state_with_notice().0
}

fn load_state_with_notice() -> (PersistedMonitoringState, Option<String>) {
    let (state, notice) = read_json_with_notice(&state_path(), MAX_STATE_BYTES);
    if let Some(notice) = &notice {
        eprintln!("Monitoring state: {notice}");
    }
    (state.unwrap_or_default(), notice)
}

pub fn state_load_notice() -> Option<String> {
    load_state_with_notice().1
}

fn save_state(state: &PersistedMonitoringState) -> Result<(), String> {
    write_json(&state_path(), state)
}

fn is_failed(value: &str) -> bool {
    copr::classify_build_state(value) == copr::BuildStateKind::Failed
}

fn current_state(monitor: &copr::ProjectMonitor, threshold_days: u32) -> ProjectState {
    let mut target_states = HashMap::new();
    for package in &monitor.packages {
        for (target, build) in &package.chroots {
            target_states.insert(
                format!("{}@{}", package.name, target),
                build
                    .state
                    .as_deref()
                    .unwrap_or("unknown")
                    .to_ascii_lowercase(),
            );
        }
    }
    let latest = monitor.latest_build.as_ref();
    let latest_build_timestamp = latest.and_then(|build| build.ended_on.or(build.submitted_on));
    let threshold_days =
        threshold_days.clamp(MIN_FRESHNESS_THRESHOLD_DAYS, MAX_FRESHNESS_THRESHOLD_DAYS);
    let stale = is_stale(latest_build_timestamp, now_unix(), threshold_days);
    ProjectState {
        target_states,
        latest_build_state: latest
            .and_then(|build| build.state.clone())
            .map(|state| state.to_ascii_lowercase()),
        upstream_version: None,
        upstream_comparison_unavailable: false,
        stale,
        stale_alerted: false,
        stale_after_days: threshold_days,
    }
}

fn is_stale(timestamp: Option<i64>, now: u64, threshold_days: u32) -> bool {
    let Some(timestamp) = timestamp else {
        return false;
    };
    let Ok(now) = i64::try_from(now) else {
        return false;
    };
    let threshold_secs =
        i64::from(threshold_days.clamp(MIN_FRESHNESS_THRESHOLD_DAYS, MAX_FRESHNESS_THRESHOLD_DAYS))
            * 24
            * 60
            * 60;
    now.saturating_sub(timestamp) >= threshold_secs
}

fn normalize_upstream_version(version: &str) -> &str {
    let version = version.trim();
    version
        .strip_prefix('v')
        .or_else(|| version.strip_prefix('V'))
        .unwrap_or(version)
}

fn compare_states(previous: Option<&ProjectState>, current: &ProjectState) -> Vec<String> {
    let Some(previous) = previous else {
        return Vec::new();
    };
    let mut alerts = Vec::new();
    let mut newly_failed = Vec::new();
    for (target, current_state) in &current.target_states {
        if is_failed(current_state)
            && !previous
                .target_states
                .get(target)
                .is_some_and(|old| is_failed(old))
        {
            newly_failed.push(target.clone());
        }
    }
    newly_failed.sort();
    if !newly_failed.is_empty() {
        let shown = newly_failed
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let more = if newly_failed.len() > 4 {
            format!(" and {} more", newly_failed.len() - 4)
        } else {
            String::new()
        };
        alerts.push(format!(
            "{} newly failed build target(s): {shown}{more}",
            newly_failed.len()
        ));
    }

    if current.stale && !previous.stale_alerted {
        alerts.push(format!(
            "Project build activity has become stale (no build in at least {} days).",
            current.stale_after_days
        ));
    }

    if let (Some(old), Some(new)) = (
        previous.upstream_version.as_deref(),
        current.upstream_version.as_deref(),
    ) {
        if normalize_upstream_version(old) != normalize_upstream_version(new) {
            alerts.push(format!(
                "New upstream release detected: {new} (previously {old})."
            ));
        }
    }

    if newly_failed.is_empty()
        && current.latest_build_state.as_deref().is_some_and(is_failed)
        && !previous
            .latest_build_state
            .as_deref()
            .is_some_and(is_failed)
    {
        alerts.push("The latest project build has failed.".to_string());
    }
    alerts
}

fn update_observation(
    state: &mut PersistedMonitoringState,
    project: &copr::CoprProject,
    monitor: &copr::ProjectMonitor,
    release: Option<&upstream::UpstreamRelease>,
    upstream_lookup_failed: bool,
    config: &MonitoringConfig,
) -> (Vec<String>, Option<String>) {
    migrate_project_key(state, project);
    let key = project_key(project);
    let previous = state.projects.get(&key).cloned();
    let mut current = current_state(monitor, config.freshness_threshold_days);
    current.upstream_comparison_unavailable = upstream_lookup_failed
        || release.is_some_and(|release| release.stale_cache);
    if let Some(release) = release.filter(|release| !release.stale_cache) {
        current.upstream_version = Some(release.version.clone());
    } else if let Some(previous) = previous.as_ref() {
        current.upstream_version = previous.upstream_version.clone();
    }

    let mut changes = Vec::new();
    let previous_comparison_unavailable = previous
        .as_ref()
        .is_some_and(|previous| previous.upstream_comparison_unavailable);
    if previous_comparison_unavailable != current.upstream_comparison_unavailable {
        changes.push(if current.upstream_comparison_unavailable {
            "upstream release comparison unavailable; retaining the last known release".to_string()
        } else {
            "upstream release comparison restored".to_string()
        });
    } else if previous.is_none() && current.upstream_comparison_unavailable {
        changes.push(
            "upstream release comparison unavailable; no fresh release metadata was available"
                .to_string(),
        );
    }
    if let Some(previous) = previous.as_ref() {
        if previous.target_states != current.target_states {
            let failed_before = previous
                .target_states
                .values()
                .filter(|value| is_failed(value))
                .count();
            let failed_now = current
                .target_states
                .values()
                .filter(|value| is_failed(value))
                .count();
            changes.push(format!("failed targets: {failed_before} → {failed_now}"));
        }
        if previous.latest_build_state != current.latest_build_state {
            changes.push(format!(
                "latest build: {} → {}",
                previous.latest_build_state.as_deref().unwrap_or("unknown"),
                current.latest_build_state.as_deref().unwrap_or("unknown")
            ));
        }
        if previous.stale != current.stale {
            changes.push(if current.stale {
                format!(
                    "build activity became stale after {} days",
                    current.stale_after_days
                )
            } else {
                "build activity is no longer stale".to_string()
            });
        }
        if previous.upstream_version != current.upstream_version {
            changes.push(format!(
                "upstream release: {} → {}",
                previous.upstream_version.as_deref().unwrap_or("unknown"),
                current.upstream_version.as_deref().unwrap_or("unknown")
            ));
        }
    }

    let alerts = compare_states(previous.as_ref(), &current);
    if current.stale {
        current.stale_alerted = true;
    }
    state.projects.insert(key, current);
    let activity_summary = (!changes.is_empty()).then(|| changes.join("; "));
    (alerts, activity_summary)
}

fn record_activity_change(project: &copr::CoprProject, summary: &str) {
    let _ = crate::activity::record(
        "Project health change",
        &format!("{}/{}", project.owner, project.name),
        summary,
    );
}

/// One successfully fetched project observation for a monitoring cycle.
#[derive(Clone)]
pub struct MonitoringObservation {
    pub project: copr::CoprProject,
    pub monitor: copr::ProjectMonitor,
    pub release: Option<upstream::UpstreamRelease>,
    pub upstream_lookup_failed: bool,
}

fn record_observations_with_state<F>(
    observations: &[MonitoringObservation],
    mut state: PersistedMonitoringState,
    config: &MonitoringConfig,
    save: F,
) -> Result<Vec<(String, String, Vec<String>)>, String>
where
    F: FnOnce(&PersistedMonitoringState) -> Result<(), String>,
{
    if observations.is_empty() {
        return Ok(Vec::new());
    }

    let mut results = Vec::with_capacity(observations.len());
    let mut activity_changes = Vec::new();
    for observation in observations {
        let (alerts, activity_summary) = update_observation(
            &mut state,
            &observation.project,
            &observation.monitor,
            observation.release.as_ref(),
            observation.upstream_lookup_failed,
            config,
        );
        results.push((
            observation.project.owner.clone(),
            observation.project.name.clone(),
            alerts,
        ));
        if let Some(summary) = activity_summary {
            activity_changes.push((observation.project.clone(), summary));
        }
    }

    match save(&state) {
        Ok(()) => set_state_save_notice(None),
        Err(error) => {
            eprintln!(
                "Could not save monitoring state; generated alerts will still be reported: {error}"
            );
            set_state_save_notice(Some(
                "Monitoring data could not be saved. Alerts from this check were still reported, but some may repeat after Copr Hub restarts."
                    .to_string(),
            ));
        }
    }
    for (project, summary) in activity_changes {
        record_activity_change(&project, &summary);
    }
    Ok(results)
}

/// Update all monitoring baselines from one cycle and write the state file once.
/// A failed state write is logged and does not suppress the cycle's alerts.
pub fn record_observations(
    observations: &[MonitoringObservation],
) -> Result<Vec<(String, String, Vec<String>)>, String> {
    if observations.is_empty() {
        return Ok(Vec::new());
    }
    record_observations_with_state(observations, load_state(), &load_config(), save_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitoring_check_guard_rejects_overlapping_scans_and_releases_on_drop() {
        let first = try_begin_monitoring_check().expect("first scan should start");
        assert!(try_begin_monitoring_check().is_none());
        drop(first);
        assert!(try_begin_monitoring_check().is_some());
    }

    #[test]
    fn migration_retains_baselines_for_removed_projects() {
        let active = copr::CoprProject {
            owner: "alice".into(),
            name: "active".into(),
            description: None,
            homepage: None,
        };
        let removed = copr::CoprProject {
            owner: "bob".into(),
            name: "removed".into(),
            description: None,
            homepage: None,
        };
        let mut state = PersistedMonitoringState {
            projects: HashMap::from([
                (project_key(&active), ProjectState::default()),
                (project_key(&removed), ProjectState::default()),
            ]),
        };

        assert!(!migrate_project_keys(
            &mut state,
            std::slice::from_ref(&active)
        ));
        assert_eq!(state.projects.len(), 2);
        assert!(state.projects.contains_key(&project_key(&active)));
        assert!(state.projects.contains_key(&project_key(&removed)));
    }

    #[test]
    fn legacy_project_baselines_migrate_to_stable_identity_keys() {
        let project = copr::CoprProject {
            owner: "alice".into(),
            name: "demo".into(),
            description: None,
            homepage: None,
        };
        let legacy_key = legacy_project_key(&project);
        let expected_state = ProjectState {
            latest_build_state: Some("failed".into()),
            ..ProjectState::default()
        };
        let mut state = PersistedMonitoringState {
            projects: HashMap::from([(legacy_key.clone(), expected_state.clone())]),
        };

        assert!(migrate_project_keys(
            &mut state,
            std::slice::from_ref(&project)
        ));

        let stable_key = project_key(&project);
        assert_ne!(stable_key, legacy_key);
        assert_eq!(state.projects.len(), 1);
        assert_eq!(
            state.projects.get(&stable_key).unwrap().latest_build_state,
            expected_state.latest_build_state
        );
        assert!(!state.projects.contains_key(&legacy_key));
    }

    #[test]
    fn batched_observations_update_each_project_baseline() {
        let first = copr::CoprProject {
            owner: "alice".into(),
            name: "first".into(),
            description: None,
            homepage: None,
        };
        let second = copr::CoprProject {
            owner: "bob".into(),
            name: "second".into(),
            description: None,
            homepage: None,
        };
        let monitor = copr::ProjectMonitor {
            packages: Vec::new(),
            latest_build: None,
        };
        let config = MonitoringConfig::default();
        let mut state = PersistedMonitoringState::default();

        let (first_alerts, first_activity) =
            update_observation(&mut state, &first, &monitor, None, false, &config);
        let (second_alerts, second_activity) =
            update_observation(&mut state, &second, &monitor, None, false, &config);

        assert!(first_alerts.is_empty());
        assert!(second_alerts.is_empty());
        assert!(first_activity.is_none());
        assert!(second_activity.is_none());
        assert_eq!(state.projects.len(), 2);
        assert!(state.projects.contains_key(&project_key(&first)));
        assert!(state.projects.contains_key(&project_key(&second)));
    }

    #[test]
    fn stale_upstream_cache_preserves_last_good_version_and_marks_comparison_unavailable() {
        let project = copr::CoprProject {
            owner: "alice".into(),
            name: "demo".into(),
            description: None,
            homepage: Some("https://github.com/alice/demo".into()),
        };
        let monitor = copr::ProjectMonitor {
            packages: Vec::new(),
            latest_build: None,
        };
        let mut persisted = PersistedMonitoringState::default();
        persisted
            .projects
            .insert(project_key(&project), state());
        let stale_release = upstream::UpstreamRelease {
            version: "2.0.0".into(),
            name: "2.0.0".into(),
            published_at: None,
            url: None,
            stale_cache: true,
            prerelease: false,
        };

        let (alerts, activity) = update_observation(
            &mut persisted,
            &project,
            &monitor,
            Some(&stale_release),
            false,
            &MonitoringConfig::default(),
        );
        let current = persisted.projects.get(&project_key(&project)).unwrap();
        assert_eq!(current.upstream_version.as_deref(), Some("1.0.0"));
        assert!(current.upstream_comparison_unavailable);
        assert!(!alerts
            .iter()
            .any(|alert| alert.contains("New upstream release")));
        assert!(activity
            .as_deref()
            .is_some_and(|summary| summary.contains("comparison unavailable")));

        let fresh_release = upstream::UpstreamRelease {
            stale_cache: false,
            ..stale_release
        };
        let (alerts, activity) = update_observation(
            &mut persisted,
            &project,
            &monitor,
            Some(&fresh_release),
            false,
            &MonitoringConfig::default(),
        );
        let current = persisted.projects.get(&project_key(&project)).unwrap();
        assert_eq!(current.upstream_version.as_deref(), Some("2.0.0"));
        assert!(!current.upstream_comparison_unavailable);
        assert!(alerts
            .iter()
            .any(|alert| alert.contains("New upstream release")));
        assert!(activity
            .as_deref()
            .is_some_and(|summary| summary.contains("comparison restored")));
    }

    #[test]
    fn failed_upstream_lookup_marks_comparison_unavailable_without_erasing_baseline() {
        let project = copr::CoprProject {
            owner: "alice".into(),
            name: "demo".into(),
            description: None,
            homepage: Some("https://github.com/alice/demo".into()),
        };
        let monitor = copr::ProjectMonitor {
            packages: Vec::new(),
            latest_build: None,
        };
        let mut persisted = PersistedMonitoringState::default();
        persisted
            .projects
            .insert(project_key(&project), state());

        let (alerts, activity) = update_observation(
            &mut persisted,
            &project,
            &monitor,
            None,
            true,
            &MonitoringConfig::default(),
        );
        let current = persisted.projects.get(&project_key(&project)).unwrap();
        assert_eq!(current.upstream_version.as_deref(), Some("1.0.0"));
        assert!(current.upstream_comparison_unavailable);
        assert!(!alerts
            .iter()
            .any(|alert| alert.contains("New upstream release")));
        assert!(activity
            .as_deref()
            .is_some_and(|summary| summary.contains("comparison unavailable")));
    }

    #[test]
    fn empty_batch_does_not_load_or_write_monitoring_state() {
        let mut writes = 0;
        let result = record_observations_with_state(
            &[],
            PersistedMonitoringState::default(),
            &MonitoringConfig::default(),
            |_| {
                writes += 1;
                Ok(())
            },
        )
        .unwrap();

        assert!(result.is_empty());
        assert_eq!(writes, 0);
    }

    #[test]
    fn single_observation_uses_one_write_and_establishes_baseline() {
        let observation = MonitoringObservation {
            project: copr::CoprProject {
                owner: "alice".into(),
                name: "demo".into(),
                description: None,
                homepage: None,
            },
            monitor: copr::ProjectMonitor {
                packages: Vec::new(),
                latest_build: None,
            },
            release: None,
            upstream_lookup_failed: false,
        };
        let mut writes = 0;
        let result = record_observations_with_state(
            &[observation],
            PersistedMonitoringState::default(),
            &MonitoringConfig::default(),
            |state| {
                writes += 1;
                assert_eq!(state.projects.len(), 1);
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(writes, 1);
        assert_eq!(result.len(), 1);
        assert!(result[0].2.is_empty());
    }

    #[test]
    fn batched_recording_persists_once_and_survives_save_errors() {
        let project = |owner: &str, name: &str| copr::CoprProject {
            owner: owner.into(),
            name: name.into(),
            description: None,
            homepage: None,
        };
        let monitor = copr::ProjectMonitor {
            packages: Vec::new(),
            latest_build: None,
        };
        let observations = vec![
            MonitoringObservation {
                project: project("alice", "first"),
                monitor: monitor.clone(),
                release: None,
                upstream_lookup_failed: false,
            },
            MonitoringObservation {
                project: project("bob", "second"),
                monitor,
                release: None,
                upstream_lookup_failed: false,
            },
        ];
        let mut writes = 0;
        let result = record_observations_with_state(
            &observations,
            PersistedMonitoringState::default(),
            &MonitoringConfig::default(),
            |state| {
                writes += 1;
                assert_eq!(state.projects.len(), 2);
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(writes, 1);
        assert_eq!(result.len(), 2);
        assert!(result.iter().all(|(_, _, alerts)| alerts.is_empty()));

        let result = record_observations_with_state(
            &observations,
            PersistedMonitoringState::default(),
            &MonitoringConfig::default(),
            |_| Err("disk full".to_string()),
        )
        .unwrap();
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn save_failure_does_not_suppress_new_failure_alert() {
        let project = copr::CoprProject {
            owner: "alice".into(),
            name: "demo".into(),
            description: None,
            homepage: None,
        };
        let previous = state();
        let state = PersistedMonitoringState {
            projects: HashMap::from([(project_key(&project), previous)]),
        };
        let mut chroots = HashMap::new();
        chroots.insert(
            "fedora-44-x86_64".to_string(),
            copr::ChrootBuild {
                state: Some("failed".to_string()),
                pkg_version: None,
            },
        );
        let observation = MonitoringObservation {
            project: project.clone(),
            monitor: copr::ProjectMonitor {
                packages: vec![copr::MonitoredPackage {
                    name: "demo".to_string(),
                    chroots,
                }],
                latest_build: Some(copr::ProjectBuildSummary {
                    state: Some("failed".to_string()),
                    started_on: None,
                    ended_on: None,
                    submitted_on: Some(1_800_000_000),
                }),
            },
            release: None,
            upstream_lookup_failed: false,
        };

        let result = record_observations_with_state(
            &[observation],
            state,
            &MonitoringConfig::default(),
            |_| Err("disk full".to_string()),
        )
        .unwrap();

        assert_eq!(result.len(), 1);
        assert!(result[0]
            .2
            .iter()
            .any(|alert| alert.contains("newly failed")));
    }

    #[test]
    fn failure_state_normalization_is_case_insensitive() {
        assert!(is_failed("FAILED"));
        assert!(is_failed("Error"));
        assert!(!is_failed("running"));
        assert!(!is_failed("unknown"));
    }

    #[test]
    fn config_defaults_to_opt_in_off() {
        assert!(!MonitoringConfig::default().enabled);
        assert_eq!(MonitoringConfig::default().freshness_threshold_days, 90);
    }

    fn state() -> ProjectState {
        ProjectState {
            target_states: HashMap::from([(
                "demo@fedora-44-x86_64".to_string(),
                "succeeded".to_string(),
            )]),
            latest_build_state: Some("succeeded".to_string()),
            upstream_version: Some("1.0.0".to_string()),
            upstream_comparison_unavailable: false,
            stale: false,
            stale_alerted: false,
            stale_after_days: DEFAULT_FRESHNESS_THRESHOLD_DAYS,
        }
    }

    #[test]
    fn first_observation_establishes_baseline_without_alerts() {
        assert!(compare_states(None, &state()).is_empty());
    }

    #[test]
    fn notification_preferences_default_on_and_gate_each_alert_kind() {
        use super::{notification_enabled_for_alert, MonitoringConfig};
        let defaults: MonitoringConfig = serde_json::from_str("{}").unwrap();
        assert!(defaults.notify_failed_builds);
        assert!(defaults.notify_upstream_newer);
        assert!(defaults.notify_stale);

        let failed_alert = "2 newly failed build target(s): demo@fedora-44-x86_64";
        let latest_failed_alert = "The latest project build has failed.";
        let stale_alert = "Project build activity has become stale (no build in at least 90 days).";
        let upstream_alert = "New upstream release detected: 2.0 (previously 1.0).";

        let all_on = MonitoringConfig::default();
        for alert in [
            failed_alert,
            latest_failed_alert,
            stale_alert,
            upstream_alert,
        ] {
            assert!(notification_enabled_for_alert(&all_on, alert));
        }

        let config = MonitoringConfig {
            notify_failed_builds: false,
            ..MonitoringConfig::default()
        };
        assert!(!notification_enabled_for_alert(&config, failed_alert));
        assert!(!notification_enabled_for_alert(
            &config,
            latest_failed_alert
        ));
        assert!(notification_enabled_for_alert(&config, stale_alert));

        let config = MonitoringConfig {
            notify_stale: false,
            ..MonitoringConfig::default()
        };
        assert!(!notification_enabled_for_alert(&config, stale_alert));
        assert!(notification_enabled_for_alert(&config, upstream_alert));

        let config = MonitoringConfig {
            notify_upstream_newer: false,
            ..MonitoringConfig::default()
        };
        assert!(!notification_enabled_for_alert(&config, upstream_alert));
        // Unknown alert kinds stay enabled rather than being swallowed.
        assert!(notification_enabled_for_alert(
            &config,
            "Something else happened."
        ));
    }

    #[test]
    fn alerts_only_on_new_failed_target_and_not_repeated_failures() {
        let previous = state();
        let mut current = previous.clone();
        current
            .target_states
            .insert("demo@fedora-44-x86_64".to_string(), "failed".to_string());
        current.latest_build_state = Some("failed".to_string());
        let alerts = compare_states(Some(&previous), &current);
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].contains("newly failed build target"));

        assert!(compare_states(Some(&current), &current).is_empty());
    }

    #[test]
    fn upstream_release_comparison_ignores_only_a_leading_v_prefix() {
        let previous = ProjectState {
            upstream_version: Some("v1.2.0".to_string()),
            ..state()
        };
        let mut current = previous.clone();
        current.upstream_version = Some("1.2.0".to_string());
        assert!(compare_states(Some(&previous), &current).is_empty());

        current.upstream_version = Some("1.2.0-1".to_string());
        let alerts = compare_states(Some(&previous), &current);
        assert!(alerts
            .iter()
            .any(|alert| alert.contains("New upstream release")));
    }

    #[test]
    fn detects_upstream_release_and_stale_transition() {
        let previous = state();
        let mut current = previous.clone();
        current.upstream_version = Some("1.1.0".to_string());
        current.stale = true;
        let alerts = compare_states(Some(&previous), &current);
        assert_eq!(alerts.len(), 2);
        assert!(alerts
            .iter()
            .any(|alert| alert.contains("New upstream release")));
        assert!(alerts.iter().any(|alert| alert.contains("become stale")));
    }

    #[test]
    fn stale_detection_handles_threshold_and_future_timestamps() {
        let threshold = i64::from(DEFAULT_FRESHNESS_THRESHOLD_DAYS) * 24 * 60 * 60;
        let now = 1_800_000_000_u64;
        assert!(!is_stale(Some(now as i64 - threshold + 1), now, 90));
        assert!(is_stale(Some(now as i64 - threshold), now, 90));
        assert!(!is_stale(Some(now as i64 + 60), now, 90));
        assert!(!is_stale(None, now, 90));
        assert!(is_stale(Some(i64::MIN), now, 90));
    }

    #[test]
    fn timestamp_helper_is_sane() {
        assert!(now_unix() > 1_600_000_000);
    }

    #[test]
    fn stale_alert_fires_only_once_even_after_recovery() {
        let previous = ProjectState {
            stale: false,
            stale_alerted: true,
            ..state()
        };
        let current = ProjectState {
            stale: true,
            stale_alerted: false,
            ..state()
        };
        assert!(compare_states(Some(&previous), &current)
            .iter()
            .all(|alert| !alert.contains("become stale")));

        let previous = ProjectState {
            stale: false,
            stale_alerted: false,
            ..state()
        };
        assert!(compare_states(Some(&previous), &current)
            .iter()
            .any(|alert| alert.contains("become stale")));
    }

    #[test]
    fn build_failure_alerts_are_combined_for_one_project() {
        let previous = state();
        let mut current = state();
        current
            .target_states
            .insert("demo@fedora-44-x86_64".to_string(), "failed".to_string());
        current.latest_build_state = Some("failed".to_string());
        let alerts = compare_states(Some(&previous), &current);
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].contains("newly failed"));
        assert!(!alerts
            .iter()
            .any(|alert| alert.contains("latest project build")));
    }

    #[test]
    fn corrupt_data_is_preserved_and_reported() {
        use super::read_json_with_notice;
        let dir = std::env::temp_dir().join(format!(
            "copr-hub-monitoring-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        fs::write(&path, b"{broken json").unwrap();

        let (value, notice): (Option<serde_json::Value>, Option<String>) =
            read_json_with_notice(&path, 1024);
        assert!(value.is_none());
        let notice = notice.expect("corrupt file should be reported");
        assert!(notice.contains("preserved"));
        assert!(!path.exists());

        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert_eq!(backups.len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_and_oversized_monitoring_data_are_distinguished() {
        use super::read_json_with_notice;
        let dir = std::env::temp_dir().join(format!(
            "copr-hub-monitoring-size-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();

        let missing = dir.join("missing.json");
        let (value, notice): (Option<serde_json::Value>, Option<String>) =
            read_json_with_notice(&missing, 1024);
        assert!(value.is_none());
        assert!(notice.is_none());
        assert!(!missing.exists());

        let oversized = dir.join("oversized.json");
        fs::write(&oversized, vec![b'x'; 2048]).unwrap();
        let (value, notice): (Option<serde_json::Value>, Option<String>) =
            read_json_with_notice(&oversized, 1024);
        assert!(value.is_none());
        assert!(notice
            .expect("oversized file should be reported")
            .contains("exceeds"));
        assert!(!oversized.exists());

        fs::remove_dir_all(dir).unwrap();
    }
}
