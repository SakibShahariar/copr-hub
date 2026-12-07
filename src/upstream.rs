use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_STALE_CACHE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const CACHE_CAPACITY: usize = 128;
const MAX_PERSISTED_CACHE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone)]
struct ReleaseCacheEntry {
    cached_at: SystemTime,
    last_accessed: SystemTime,
    release: Option<UpstreamRelease>,
}

type ReleaseCache = Mutex<HashMap<String, ReleaseCacheEntry>>;

static RELEASE_CACHE: OnceLock<ReleaseCache> = OnceLock::new();
static CACHE_LOADED: OnceLock<()> = OnceLock::new();

#[derive(Debug, Serialize, Deserialize)]
struct PersistedCacheEntry {
    cached_at_unix: u64,
    release: Option<UpstreamRelease>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedReleaseCache {
    entries: HashMap<String, PersistedCacheEntry>,
}

fn persistent_cache_path() -> PathBuf {
    gtk::glib::user_cache_dir()
        .join("copr-hub")
        .join("upstream-releases.json")
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn persisted_entry_age(cached_at_unix: u64, now_unix: u64) -> Option<Duration> {
    let age = now_unix.checked_sub(cached_at_unix)?;
    (age <= MAX_STALE_CACHE_AGE.as_secs()).then(|| Duration::from_secs(age))
}

fn persisted_entry_time(cached_at_unix: u64, now_unix: u64) -> Option<SystemTime> {
    persisted_entry_age(cached_at_unix, now_unix)?;
    UNIX_EPOCH.checked_add(Duration::from_secs(cached_at_unix))
}

fn read_persistent_cache(
    path: &Path,
    now: u64,
) -> Result<Option<HashMap<String, ReleaseCacheEntry>>, String> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not inspect cache file: {error}")),
    };
    if metadata.len() > MAX_PERSISTED_CACHE_BYTES {
        return Err("cache file exceeds the 2 MiB safety limit".to_string());
    }
    let contents =
        fs::read_to_string(path).map_err(|error| format!("could not read cache file: {error}"))?;
    let saved = serde_json::from_str::<PersistedReleaseCache>(&contents)
        .map_err(|error| format!("cache file contains invalid JSON: {error}"))?;
    let entries = saved
        .entries
        .into_iter()
        .filter_map(|(key, entry)| {
            let stored_at = persisted_entry_time(entry.cached_at_unix, now)?;
            if key.len() > 1024 {
                return None;
            }
            Some((
                key,
                ReleaseCacheEntry {
                    cached_at: stored_at,
                    last_accessed: stored_at,
                    release: entry.release,
                },
            ))
        })
        .take(CACHE_CAPACITY)
        .collect::<HashMap<_, _>>();
    Ok(Some(entries))
}

/// Load recent release metadata once so offline launches can still show useful
/// version/date information. The cache is advisory and can always be discarded.
fn load_persistent_cache() {
    let path = persistent_cache_path();
    let entries = match read_persistent_cache(&path, unix_now()) {
        Ok(Some(entries)) => entries,
        Ok(None) => return,
        Err(error) => {
            eprintln!(
                "Could not load persistent upstream release cache {}: {error}",
                path.display()
            );
            return;
        }
    };
    if let Ok(mut cache) = RELEASE_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        cache.extend(entries);
    }
}

fn save_persistent_cache() {
    let Some(cache) = RELEASE_CACHE.get() else {
        return;
    };
    let Ok(cache) = cache.lock() else {
        return;
    };
    let now = unix_now();
    let entries = cache
        .iter()
        .filter_map(|(key, entry)| {
            let age = entry.cached_at.elapsed().ok()?.as_secs();
            (age <= MAX_STALE_CACHE_AGE.as_secs()).then(|| {
                (
                    key.clone(),
                    PersistedCacheEntry {
                        cached_at_unix: now.saturating_sub(age),
                        release: entry.release.clone(),
                    },
                )
            })
        })
        .collect();
    let saved = PersistedReleaseCache { entries };
    let Ok(contents) = serde_json::to_vec(&saved) else {
        return;
    };
    let path = persistent_cache_path();
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_ok() {
        let _ = crate::storage::atomic_write(&path, &contents);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpstreamRelease {
    pub version: String,
    pub name: String,
    pub published_at: Option<String>,
    pub url: Option<String>,
    pub stale_cache: bool,
    #[serde(default)]
    pub prerelease: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
    draft: Option<bool>,
    prerelease: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct GitLabRelease {
    tag_name: String,
    name: Option<String>,
    released_at: Option<String>,
    /// GitLab documents no prerelease boolean; `upcoming_release` (a future
    /// `released_at`) is the only metadata signal that a release is not yet
    /// generally available, so it is treated like a prerelease for stable
    /// comparison purposes. Tag heuristics remain the fallback.
    upcoming_release: Option<bool>,
    _links: Option<GitLabLinks>,
}

/// Whether a GitLab release must be excluded from stable-release comparison:
/// either it is scheduled for the future (`upcoming_release`) or its tag
/// carries a common prerelease marker.
fn gitlab_release_is_prerelease(release: &GitLabRelease) -> bool {
    release.upcoming_release.unwrap_or(false) || is_prerelease_tag(&release.tag_name)
}

#[derive(Debug, Deserialize)]
struct GitLabLinks {
    #[serde(rename = "self")]
    self_url: Option<String>,
}

fn client() -> Result<reqwest::blocking::Client, String> {
    // Share the connection pool between details views and monitoring sweeps.
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .user_agent(concat!("Copr-Hub/", env!("CARGO_PKG_VERSION")))
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(|error| format!("Could not prepare upstream release lookup: {error}"))
        })
        .clone()
}

const MAX_RETRY_AFTER_SECS: u64 = 30;

fn retry_delay(retry_after: Option<&str>) -> Option<Duration> {
    let Some(value) = retry_after else {
        return Some(Duration::from_millis(350));
    };
    match value.trim().parse::<u64>() {
        Ok(0) => Some(Duration::from_millis(350)),
        Ok(seconds) if seconds <= MAX_RETRY_AFTER_SECS => Some(Duration::from_secs(seconds)),
        // An explicit delay beyond our bounded wait is respected by not retrying.
        // An HTTP-date or malformed value is also safer to treat as non-retryable
        // than to retry earlier than the server requested.
        Ok(_) | Err(_) => None,
    }
}

fn is_retryable_status(status: reqwest::StatusCode) -> bool {
    status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
}

fn has_rate_limit_headers(headers: &reqwest::header::HeaderMap) -> bool {
    headers.contains_key(reqwest::header::RETRY_AFTER)
        || headers
            .get("x-ratelimit-remaining")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|remaining| remaining == "0")
}

fn is_rate_limited_response(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
) -> bool {
    status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || (status == reqwest::StatusCode::FORBIDDEN && has_rate_limit_headers(headers))
}

fn is_retryable_response(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
) -> bool {
    is_retryable_status(status) || is_rate_limited_response(status, headers)
}

fn upstream_status_error(
    provider: &str,
    status: reqwest::StatusCode,
    rate_limited: bool,
) -> String {
    if rate_limited {
        format!("{provider} API rate limit reached; wait a moment before checking releases again.")
    } else if status.is_server_error() {
        format!("{provider} is temporarily unavailable (HTTP {status}); try again later.")
    } else {
        format!("{provider} release lookup failed (HTTP {status}).")
    }
}

/// Retry one time for temporary upstream failures; release lookups are safe GET requests.
fn send_with_retry_opt(
    request: reqwest::blocking::RequestBuilder,
    retry: bool,
) -> Result<reqwest::blocking::Response, reqwest::Error> {
    if !retry {
        return request.send();
    }
    let retry_request = request.try_clone();
    match request.send() {
        Ok(response)
            if is_retryable_response(response.status(), response.headers())
                && retry_request.is_some() =>
        {
            let Some(delay) = retry_delay(
                response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok()),
            ) else {
                return Ok(response);
            };
            drop(response);
            thread::sleep(delay);
            retry_request
                .expect("retry request was checked above")
                .send()
        }
        Ok(response) => Ok(response),
        Err(error) if (error.is_timeout() || error.is_connect()) && retry_request.is_some() => {
            thread::sleep(Duration::from_millis(350));
            retry_request
                .expect("retry request was checked above")
                .send()
        }
        Err(error) => Err(error),
    }
}

fn repository_parts(homepage: &str) -> Option<(String, String, String, bool)> {
    let url = reqwest::Url::parse(homepage).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    // Include a non-default port so future self-hosted instances cannot
    // collide with the public hosts under one cache key.
    let default_port = if url.scheme() == "https" { 443 } else { 80 };
    let host = match url.port() {
        Some(port) if port != default_port => format!("{host}:{port}"),
        _ => host,
    };
    let is_gitlab = host == "gitlab.com";
    if host != "github.com" && !is_gitlab {
        return None;
    }
    let segments: Vec<_> = url
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .take_while(|segment| *segment != "-")
        .map(str::to_string)
        .collect();
    let (namespace, project) = if is_gitlab {
        if segments.len() < 2 {
            return None;
        }
        let project = segments.last()?.trim_end_matches(".git").trim();
        let namespace = segments[..segments.len() - 1].join("/");
        (namespace, project.to_string())
    } else {
        if segments.len() < 2 {
            return None;
        }
        (
            segments[0].trim().to_string(),
            segments[1].trim_end_matches(".git").trim().to_string(),
        )
    };
    if namespace.is_empty()
        || project.is_empty()
        || namespace.split('/').any(|part| matches!(part, "." | ".."))
        || matches!(project.as_str(), "." | "..")
    {
        return None;
    }
    Some((host, namespace, project, is_gitlab))
}

/// Cache key for upstream release lookups. The normalized host is part of
/// the key so future GitHub Enterprise / self-hosted GitLab hosts cannot
/// collide with github.com/gitlab.com entries for the same owner/repo.
fn release_cache_key(host: &str, owner: &str, repo: &str) -> String {
    format!("{host}:{owner}/{repo}")
}

pub fn latest_release(homepage: &str) -> Result<Option<UpstreamRelease>, String> {
    latest_release_internal(homepage, true, true)
}

/// Look up release metadata without writing the persistent cache after each project.
/// Call `flush_persistent_cache` once when the monitoring batch finishes.
pub fn latest_release_for_monitoring_batch(
    homepage: &str,
) -> Result<Option<UpstreamRelease>, String> {
    latest_release_internal(homepage, false, false)
}

pub fn flush_persistent_cache() {
    save_persistent_cache();
}

/// Run a monitoring operation and flush deferred release-cache updates exactly once
/// after it returns, including when the operation returns an error.
pub fn monitoring_cache_batch<T>(operation: impl FnOnce() -> T) -> T {
    run_cache_batch(operation, flush_persistent_cache)
}

fn run_cache_batch<T>(operation: impl FnOnce() -> T, flush: impl FnOnce()) -> T {
    let result = operation();
    flush();
    result
}

fn latest_release_internal(
    homepage: &str,
    persist_after_fetch: bool,
    retry: bool,
) -> Result<Option<UpstreamRelease>, String> {
    let Some((host, owner, repo, is_gitlab)) = repository_parts(homepage) else {
        return Ok(None);
    };
    let key = release_cache_key(&host, &owner, &repo);
    CACHE_LOADED.get_or_init(load_persistent_cache);
    let cache = RELEASE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let stale_candidate = if let Ok(mut cache) = cache.lock() {
        touch_cache_entry(&mut cache, &key, SystemTime::now());
        if let Some(entry) = cache.get(&key) {
            if entry.cached_at.elapsed().is_ok_and(|age| age < CACHE_TTL) {
                return Ok(entry.release.clone());
            }
            stale_cache_fallback(entry.cached_at, entry.release.clone())
        } else {
            None
        }
    } else {
        None
    };

    let result = fetch_release_opt(&owner, &repo, is_gitlab, retry);
    if let Some(release) = cached_release(&result) {
        if let Ok(mut cache) = cache.lock() {
            insert_release_cache_entry(&mut cache, key, Some(release), SystemTime::now());
        }
        if persist_after_fetch {
            save_persistent_cache();
        }
        return result;
    }
    if result.is_ok() {
        return result;
    }

    if let Some(mut release) = stale_candidate {
        release.stale_cache = true;
        return Ok(Some(release));
    }
    result
}

fn cached_release(result: &Result<Option<UpstreamRelease>, String>) -> Option<UpstreamRelease> {
    result.as_ref().ok().and_then(|release| release.clone())
}

fn insert_release_cache_entry(
    cache: &mut HashMap<String, ReleaseCacheEntry>,
    key: String,
    release: Option<UpstreamRelease>,
    stored_at: SystemTime,
) {
    if cache.len() >= CACHE_CAPACITY && !cache.contains_key(&key) {
        if let Some(least_recently_used_key) = cache
            .iter()
            .min_by_key(|(_, entry)| entry.last_accessed)
            .map(|(key, _)| key.clone())
        {
            cache.remove(&least_recently_used_key);
        }
    }
    cache.insert(
        key,
        ReleaseCacheEntry {
            cached_at: stored_at,
            last_accessed: stored_at,
            release,
        },
    );
}

fn touch_cache_entry(
    cache: &mut HashMap<String, ReleaseCacheEntry>,
    key: &str,
    accessed_at: SystemTime,
) -> bool {
    if let Some(entry) = cache.get_mut(key) {
        entry.last_accessed = accessed_at;
        true
    } else {
        false
    }
}

fn stale_cache_fallback(
    stored_at: SystemTime,
    release: Option<UpstreamRelease>,
) -> Option<UpstreamRelease> {
    if stored_at
        .elapsed()
        .map_or(true, |age| age > MAX_STALE_CACHE_AGE)
    {
        return None;
    }
    let mut release = release?;
    release.stale_cache = true;
    Some(release)
}

fn fetch_release_opt(
    owner: &str,
    repo: &str,
    is_gitlab: bool,
    retry: bool,
) -> Result<Option<UpstreamRelease>, String> {
    let client = client()?;
    if is_gitlab {
        let project_path = format!("{owner}/{repo}");
        let mut endpoint = reqwest::Url::parse("https://gitlab.com/api/v4/projects/")
            .map_err(|error| error.to_string())?;
        endpoint
            .path_segments_mut()
            .map_err(|_| "Could not prepare GitLab release URL".to_string())?
            .push(&project_path)
            .push("releases")
            .push("permalink")
            .push("latest");
        let response = send_with_retry_opt(client.get(endpoint), retry)
            .map_err(|error| format!("GitLab release lookup failed: {error}"))?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(upstream_status_error(
                "GitLab",
                response.status(),
                is_rate_limited_response(response.status(), response.headers()),
            ));
        }
        let release: GitLabRelease = response
            .json()
            .map_err(|error| format!("Could not read GitLab release metadata: {error}"))?;
        let prerelease = gitlab_release_is_prerelease(&release);
        let url = release._links.and_then(|links| links.self_url);
        return Ok(Some(UpstreamRelease {
            version: release.tag_name.clone(),
            name: release
                .name
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| release.tag_name.clone()),
            published_at: release.released_at,
            url,
            stale_cache: false,
            prerelease,
        }));
    }

    let endpoint = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    let response = send_with_retry_opt(client.get(endpoint), retry)
        .map_err(|error| format!("GitHub release lookup failed: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(upstream_status_error(
            "GitHub",
            response.status(),
            is_rate_limited_response(response.status(), response.headers()),
        ));
    }
    let release: GitHubRelease = response
        .json()
        .map_err(|error| format!("Could not read GitHub release metadata: {error}"))?;
    if release.draft.unwrap_or(false) || release.prerelease.unwrap_or(false) {
        return Ok(None);
    }
    Ok(Some(UpstreamRelease {
        version: release.tag_name.clone(),
        name: release
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| release.tag_name.clone()),
        published_at: release.published_at,
        url: release.html_url,
        stale_cache: false,
        prerelease: false,
    }))
}

/// Identify common prerelease markers without assuming every hyphen means a prerelease.
fn is_prerelease_tag(tag: &str) -> bool {
    let normalized = tag
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_ascii_lowercase();
    [
        "-alpha",
        ".alpha",
        "-beta",
        ".beta",
        "-rc",
        ".rc",
        "-pre",
        ".pre",
        "-preview",
        ".preview",
        "-dev",
        ".dev",
        "-nightly",
        ".nightly",
        "-snapshot",
        ".snapshot",
        "-canary",
        ".canary",
    ]
    .iter()
    .any(|marker| normalized.contains(*marker))
}

/// Compare a numeric upstream tag with a package version only when the repository
/// slug matches the package name. Prereleases and unsupported RPM/version schemes
/// deliberately return None rather than being reported as stable update signals.
pub fn package_name_matches_repository(homepage: &str, package_name: &str) -> Option<bool> {
    let (_, _, repository, _) = repository_parts(homepage)?;
    let normalize_name = |name: &str| {
        name.chars()
            .filter(|character| *character != '-' && *character != '_')
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let normalized_repository = normalize_name(&repository);
    Some(
        normalized_repository == normalize_name(package_name)
            || package_name
                .strip_prefix("python3-")
                .or_else(|| package_name.strip_prefix("python-"))
                .or_else(|| package_name.strip_prefix("perl-"))
                .or_else(|| package_name.strip_prefix("golang-"))
                .or_else(|| package_name.strip_prefix("rust-"))
                .or_else(|| package_name.strip_prefix("lib"))
                .is_some_and(|upstream_name| {
                    normalize_name(upstream_name) == normalized_repository
                }),
    )
}

pub fn compare_package_version(
    homepage: &str,
    release_version: &str,
    package_name: &str,
    package_version: &str,
) -> Option<std::cmp::Ordering> {
    if !package_name_matches_repository(homepage, package_name)? {
        return None;
    }

    if is_prerelease_tag(release_version) {
        return None;
    }
    let upstream = parse_numeric_version(release_version, false)?;
    let packaged = parse_numeric_version(package_version, true)?;
    let width = upstream.len().max(packaged.len());
    for index in 0..width {
        let upstream_part = upstream.get(index).copied().unwrap_or(0);
        let packaged_part = packaged.get(index).copied().unwrap_or(0);
        match upstream_part.cmp(&packaged_part) {
            std::cmp::Ordering::Equal => {}
            ordering => return Some(ordering),
        }
    }
    Some(std::cmp::Ordering::Equal)
}

/// Supported version formats (anything else returns `None`):
/// - Upstream release tags: optional leading `v`/`V`, then dot-separated
///   numeric components (for example `1.2.3`).
/// - Package versions (RPM EVR without an epoch): dotted numeric version
///   followed by `-` and a release suffix starting with a digit (for
///   example `1.2.3-1.fc44`). Only the text before the **last** hyphen is
///   compared, so prerelease-looking versions such as `1.2.3-alpha.1-2`
///   stay unsupported instead of being silently truncated to `1.2.3`.
/// - Epochs (`1:1.2.3-1`) are unsupported: they change ordering and cannot
///   safely be ignored.
fn parse_numeric_version(value: &str, is_package_version: bool) -> Option<Vec<u64>> {
    let value = value.trim();
    if value.contains(':') {
        // RPM epochs change ordering and cannot safely be ignored.
        return None;
    }
    let value = if is_package_version {
        match value.rfind('-') {
            Some(index)
                if value
                    .get(index + 1..)
                    .is_some_and(|suffix| suffix.starts_with(|c: char| c.is_ascii_digit())) =>
            {
                &value[..index]
            }
            _ => value,
        }
    } else {
        value
    };
    let value = value
        .strip_prefix('v')
        .or_else(|| value.strip_prefix('V'))
        .unwrap_or(value);
    if value.is_empty() {
        return None;
    }
    value
        .split('.')
        .map(|part| {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            part.parse::<u64>().ok()
        })
        .collect()
}

fn date_to_epoch_days(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 10 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    if bytes
        .get(10)
        .is_some_and(|next| !matches!(next, b'T' | b't' | b' '))
    {
        return None;
    }
    let year = value.get(..4)?.parse::<i64>().ok()?;
    let month = value.get(5..7)?.parse::<i64>().ok()?;
    let day = value.get(8..10)?.parse::<i64>().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }

    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 if leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=month_days).contains(&day) {
        return None;
    }

    let adjusted_year = year - i64::from(month <= 2);
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

fn release_is_older_than(
    published_at: Option<&str>,
    now_unix_seconds: u64,
    threshold_days: u64,
) -> Option<bool> {
    let published_days = date_to_epoch_days(published_at?)?;
    let current_days = (now_unix_seconds / 86_400) as i64;
    if published_days > current_days {
        return Some(false);
    }
    Some((current_days - published_days) as u64 > threshold_days)
}

/// Returns true when a stable release date is known to be more than one year old.
pub fn release_is_stale(published_at: Option<&str>) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    release_is_older_than(published_at, now, 365).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{read_persistent_cache, repository_parts, unix_now, MAX_PERSISTED_CACHE_BYTES};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn persistent_cache_reader_reports_corrupt_and_oversized_files() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "copr-hub-upstream-cache-{}-{unique}.json",
            std::process::id()
        ));

        fs::write(&path, "{not json").unwrap();
        assert!(matches!(
            read_persistent_cache(&path, unix_now()),
            Err(error) if error.contains("invalid JSON")
        ));

        fs::write(&path, vec![b'x'; MAX_PERSISTED_CACHE_BYTES as usize + 1]).unwrap();
        assert!(matches!(
            read_persistent_cache(&path, unix_now()),
            Err(error) if error.contains("2 MiB safety limit")
        ));

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn persistent_release_cache_evicts_the_least_recently_used_entry_at_capacity() {
        use super::{insert_release_cache_entry, touch_cache_entry, CACHE_CAPACITY};
        use std::collections::HashMap;
        use std::time::{Duration, UNIX_EPOCH};

        let mut cache = HashMap::new();
        for index in 0..CACHE_CAPACITY {
            insert_release_cache_entry(
                &mut cache,
                format!("project-{index:03}"),
                None,
                UNIX_EPOCH + Duration::from_secs(index as u64),
            );
        }

        assert!(touch_cache_entry(
            &mut cache,
            "project-000",
            UNIX_EPOCH + Duration::from_secs((CACHE_CAPACITY + 1) as u64),
        ));
        insert_release_cache_entry(
            &mut cache,
            "new-project".into(),
            None,
            UNIX_EPOCH + Duration::from_secs((CACHE_CAPACITY + 2) as u64),
        );

        assert_eq!(cache.len(), CACHE_CAPACITY);
        assert!(cache.contains_key("project-000"));
        assert!(!cache.contains_key("project-001"));
        assert!(cache.contains_key("project-127"));
        assert!(cache.contains_key("new-project"));
    }

    #[test]
    fn monitoring_cache_batch_flushes_once_after_early_error() {
        use super::run_cache_batch;

        let mut flushes = 0;
        let result: Result<(), &str> =
            run_cache_batch(|| Err("project lookup failed"), || flushes += 1);

        assert_eq!(result, Err("project lookup failed"));
        assert_eq!(flushes, 1);
    }

    #[test]
    fn monitoring_cache_batch_flushes_once_after_success() {
        use super::run_cache_batch;

        let mut flushes = 0;
        let result = run_cache_batch(|| vec!["first", "second"], || flushes += 1);

        assert_eq!(result, vec!["first", "second"]);
        assert_eq!(flushes, 1);
    }

    #[test]
    fn retries_only_rate_limits_and_server_errors() {
        use super::is_retryable_status;
        use reqwest::StatusCode;

        assert!(is_retryable_status(StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable_status(StatusCode::INTERNAL_SERVER_ERROR));
        assert!(is_retryable_status(StatusCode::BAD_GATEWAY));
        assert!(is_retryable_status(StatusCode::SERVICE_UNAVAILABLE));
        assert!(!is_retryable_status(StatusCode::NOT_FOUND));
        assert!(!is_retryable_status(StatusCode::FORBIDDEN));
        assert!(!is_retryable_status(StatusCode::OK));
    }

    #[test]
    fn persisted_cache_entries_reject_future_and_expired_timestamps() {
        use super::{persisted_entry_age, MAX_STALE_CACHE_AGE};
        use std::time::Duration;

        assert_eq!(
            persisted_entry_age(900, 1_000),
            Some(Duration::from_secs(100))
        );
        assert_eq!(
            persisted_entry_age(1_000, 900),
            None,
            "future timestamps should not be treated as fresh cache entries"
        );
        assert_eq!(
            persisted_entry_age(1_000, 1_000 + MAX_STALE_CACHE_AGE.as_secs() + 1),
            None,
            "entries older than the stale-cache window should be discarded"
        );
    }

    #[test]
    fn persisted_cache_timestamp_survives_reboot_independent_of_uptime() {
        use super::persisted_entry_time;
        use std::time::{Duration, UNIX_EPOCH};

        let now = 1_800_000_000;
        let cached_at = now - 20 * 60 * 60;
        assert_eq!(
            persisted_entry_time(cached_at, now),
            UNIX_EPOCH.checked_add(Duration::from_secs(cached_at))
        );
    }

    #[test]
    fn persisted_cache_payload_round_trips_release_metadata() {
        use super::{PersistedCacheEntry, PersistedReleaseCache, UpstreamRelease};
        use std::collections::HashMap;

        let release = UpstreamRelease {
            version: "v2.4.1".into(),
            name: "Stable release".into(),
            published_at: Some("2026-10-01T12:00:00Z".into()),
            url: Some("https://github.com/example/project/releases/tag/v2.4.1".into()),
            stale_cache: false,
            prerelease: false,
        };
        let payload = PersistedReleaseCache {
            entries: HashMap::from([(
                "github:example/project".into(),
                PersistedCacheEntry {
                    cached_at_unix: 1_800_000_000,
                    release: Some(release),
                },
            )]),
        };

        let encoded = serde_json::to_vec(&payload).unwrap();
        let decoded: PersistedReleaseCache = serde_json::from_slice(&encoded).unwrap();
        let entry = decoded.entries.get("github:example/project").unwrap();
        assert_eq!(entry.cached_at_unix, 1_800_000_000);
        let release = entry.release.as_ref().unwrap();
        assert_eq!(release.version, "v2.4.1");
        assert_eq!(
            release.published_at.as_deref(),
            Some("2026-10-01T12:00:00Z")
        );
    }

    #[test]
    fn stale_cache_fallback_is_limited_and_marked() {
        use super::{stale_cache_fallback, UpstreamRelease, MAX_STALE_CACHE_AGE};
        use std::time::{Duration, SystemTime};

        let release = || UpstreamRelease {
            version: "v1.2.3".into(),
            name: "Release 1.2.3".into(),
            published_at: Some("2026-09-01T00:00:00Z".into()),
            url: Some("https://github.com/demo/tool/releases/tag/v1.2.3".into()),
            stale_cache: false,
            prerelease: false,
        };

        let cached = stale_cache_fallback(SystemTime::now(), Some(release())).unwrap();
        assert!(cached.stale_cache);
        assert!(stale_cache_fallback(SystemTime::now(), None).is_none());

        let expired_at = SystemTime::now() - MAX_STALE_CACHE_AGE - Duration::from_secs(1);
        assert!(stale_cache_fallback(expired_at, Some(release())).is_none());
    }

    #[test]
    fn upstream_http_errors_explain_rate_limits_and_temporary_outages() {
        use super::upstream_status_error;
        use reqwest::StatusCode;

        assert!(upstream_status_error("GitHub", StatusCode::FORBIDDEN, true)
            .contains("rate limit reached"));
        assert!(
            upstream_status_error("GitLab", StatusCode::SERVICE_UNAVAILABLE, false)
                .contains("temporarily unavailable")
        );
        assert!(upstream_status_error("GitHub", StatusCode::FORBIDDEN, false).contains("HTTP 403"));
    }

    #[test]
    fn retries_github_forbidden_responses_only_when_rate_limited() {
        use super::is_retryable_response;
        use reqwest::header::{HeaderMap, HeaderValue};
        use reqwest::StatusCode;

        let mut headers = HeaderMap::new();
        assert!(!is_retryable_response(StatusCode::FORBIDDEN, &headers));

        headers.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        assert!(is_retryable_response(StatusCode::FORBIDDEN, &headers));

        headers.clear();
        headers.insert(reqwest::header::RETRY_AFTER, HeaderValue::from_static("2"));
        assert!(is_retryable_response(StatusCode::FORBIDDEN, &headers));
        assert!(!is_retryable_response(StatusCode::NOT_FOUND, &headers));
    }

    #[test]
    fn bounds_retry_after_delays_and_uses_a_safe_default() {
        use super::retry_delay;
        use std::time::Duration;

        assert_eq!(retry_delay(Some("2")), Some(Duration::from_secs(2)));
        assert_eq!(retry_delay(Some("30")), Some(Duration::from_secs(30)));
        assert_eq!(retry_delay(Some("60")), None);
        assert_eq!(retry_delay(Some("invalid")), None);
        assert_eq!(retry_delay(Some("0")), Some(Duration::from_millis(350)));
        assert_eq!(retry_delay(None), Some(Duration::from_millis(350)));
    }

    #[test]
    fn retries_a_transient_server_response_once() {
        use super::send_with_retry_opt;
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for status in ["503 Service Unavailable", "200 OK"] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0_u8; 1024];
                let _ = stream.read(&mut request).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
        });

        let response = send_with_retry_opt(
            reqwest::blocking::Client::new().get(format!("http://{address}/release")),
            true,
        )
        .unwrap();

        assert_eq!(response.status(), reqwest::StatusCode::OK);
        server.join().unwrap();
    }

    #[test]
    fn recognizes_github_and_gitlab_project_homepages() {
        assert_eq!(
            repository_parts("https://github.com/owner/project"),
            Some(("github.com".into(), "owner".into(), "project".into(), false))
        );
        assert_eq!(
            repository_parts("https://gitlab.com/group/project.git"),
            Some(("gitlab.com".into(), "group".into(), "project".into(), true))
        );
        assert_eq!(
            repository_parts("https://gitlab.com/group/subgroup/project"),
            Some((
                "gitlab.com".into(),
                "group/subgroup".into(),
                "project".into(),
                true
            ))
        );
        assert_eq!(
            repository_parts("https://gitlab.com/group/subgroup/project/-/tree/main"),
            Some((
                "gitlab.com".into(),
                "group/subgroup".into(),
                "project".into(),
                true
            ))
        );
    }

    #[test]
    fn release_cache_key_includes_normalized_host() {
        use super::release_cache_key;
        assert_eq!(
            release_cache_key("github.com", "owner", "project"),
            release_cache_key("github.com", "owner", "project")
        );
        assert_ne!(
            release_cache_key("github.com", "owner", "project"),
            release_cache_key("gitlab.com", "owner", "project")
        );
        assert_ne!(
            release_cache_key("github.com", "owner", "project"),
            release_cache_key("git.example.com:8443", "owner", "project")
        );
    }

    #[test]
    fn parse_numeric_version_handles_documented_formats_only() {
        use super::parse_numeric_version;
        // Upstream tags: optional v prefix, dotted numeric components.
        assert_eq!(parse_numeric_version("v1.2.3", false), Some(vec![1, 2, 3]));
        assert_eq!(parse_numeric_version("1.2.3", false), Some(vec![1, 2, 3]));
        assert_eq!(parse_numeric_version("1.2.3-alpha", false), None);
        // Package versions: release suffix after the last hyphen is stripped.
        assert_eq!(
            parse_numeric_version("1.2.3-1.fc44", true),
            Some(vec![1, 2, 3])
        );
        assert_eq!(
            parse_numeric_version("1.2.3-12.fc44", true),
            Some(vec![1, 2, 3])
        );
        // Prerelease-looking versions stay unsupported rather than truncating.
        assert_eq!(parse_numeric_version("1.2.3-alpha.1-2.fc44", true), None);
        assert_eq!(parse_numeric_version("1.2.3-alpha", true), None);
        // Epochs are unsupported.
        assert_eq!(parse_numeric_version("1:1.2.3-1.fc44", true), None);
    }

    #[test]
    fn compares_versions_only_for_matching_packages_and_supported_syntax() {
        use super::compare_package_version;
        use std::cmp::Ordering;

        let homepage = "https://github.com/demo/tool";
        assert_eq!(
            compare_package_version(homepage, "v1.3.0", "tool", "1.2.9-2.fc44"),
            Some(Ordering::Greater)
        );
        assert_eq!(
            compare_package_version(homepage, "1.3.0", "tool", "1.3-1.fc44"),
            Some(Ordering::Equal)
        );
        assert_eq!(
            compare_package_version(homepage, "1.2.0", "tool", "1.4.0-1.fc44"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_package_version(homepage, "2.0.0", "different-package", "1.0.0-1"),
            None
        );
        assert_eq!(
            compare_package_version(
                "https://github.com/demo/tool",
                "2.0.0",
                "python3-tool",
                "1.0.0-1"
            ),
            Some(Ordering::Greater)
        );
        assert_eq!(
            compare_package_version(homepage, "2.0.0-rc1", "tool", "1.0.0-1"),
            None
        );
        assert_eq!(
            compare_package_version(homepage, "release-2.0", "tool", "1.0.0-1"),
            None
        );
        assert_eq!(
            compare_package_version(homepage, "2.0.0", "tool", "1:1.0.0-1"),
            None
        );
    }

    #[test]
    fn identifies_old_release_dates_without_guessing_invalid_dates() {
        use super::release_is_older_than;

        let now = 1_800_000_000;
        assert_eq!(
            release_is_older_than(Some("2026-12-31T00:00:00Z"), now, 365),
            Some(false)
        );
        assert_eq!(
            release_is_older_than(Some("2025-01-01T00:00:00Z"), now, 365),
            Some(true)
        );
        assert_eq!(release_is_older_than(None, now, 365), None);
        assert_eq!(
            release_is_older_than(Some("2025-01-01"), now, 365),
            Some(true)
        );
        assert_eq!(
            release_is_older_than(Some("2025-01-01 12:30:00+00:00"), now, 365),
            Some(true)
        );
        assert_eq!(release_is_older_than(Some("01/01/2025"), now, 365), None);
        assert_eq!(release_is_older_than(Some("not-a-date"), now, 365), None);
        assert_eq!(
            release_is_older_than(Some("2025-02-30T00:00:00Z"), now, 365),
            None
        );
    }

    #[test]
    fn rejects_unverified_or_ambiguous_homepages() {
        assert_eq!(repository_parts("https://example.com/owner/project"), None);
        assert_eq!(repository_parts("file:///etc/passwd"), None);
        assert_eq!(repository_parts("https://github.com/owner"), None);
        assert_eq!(
            repository_parts("https://github.com/owner/project/-/tree/main"),
            Some(("github.com".into(), "owner".into(), "project".into(), false))
        );
    }

    #[test]
    fn gitlab_upcoming_releases_and_prerelease_tags_are_not_stable() {
        use super::{gitlab_release_is_prerelease, is_prerelease_tag, GitLabRelease};

        let upcoming: GitLabRelease = serde_json::from_str(
            r#"{"tag_name":"v2.0.0","name":"Release 2.0","released_at":"2027-01-01T00:00:00Z","upcoming_release":true}"#,
        )
        .unwrap();
        assert!(gitlab_release_is_prerelease(&upcoming));

        let released: GitLabRelease =
            serde_json::from_str(r#"{"tag_name":"v1.2.3","released_at":"2026-01-01T00:00:00Z"}"#)
                .unwrap();
        assert!(!gitlab_release_is_prerelease(&released));

        let beta: GitLabRelease =
            serde_json::from_str(r#"{"tag_name":"v1.3.0-beta.1","upcoming_release":false}"#)
                .unwrap();
        assert!(gitlab_release_is_prerelease(&beta));

        for tag in [
            "1.0-alpha",
            "1.0-nightly20260101",
            "1.0-snapshot2024",
            "1.0-canary.1",
        ] {
            assert!(is_prerelease_tag(tag), "{tag} should be detected");
        }
        assert!(is_prerelease_tag("v1.0-nightly"));
        assert!(is_prerelease_tag("1.0-snapshot20240101"));
        assert!(!is_prerelease_tag("v1.2.3"));
    }

    #[test]
    fn negative_release_results_are_not_cacheable() {
        use super::{cached_release, UpstreamRelease};
        let release = UpstreamRelease {
            version: "v1.2.3".into(),
            name: "Release 1.2.3".into(),
            published_at: None,
            url: None,
            stale_cache: false,
            prerelease: false,
        };
        assert!(cached_release(&Ok(None)).is_none());
        assert!(cached_release(&Err("network".into())).is_none());
        assert_eq!(
            cached_release(&Ok(Some(release))).map(|r| r.version),
            Some("v1.2.3".into())
        );
    }
}
