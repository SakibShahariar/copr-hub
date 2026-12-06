use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

const STALE_BUILD_AFTER_DAYS: i64 = 90;

const COPR_API_BASE: &str = "https://copr.fedorainfracloud.org/api_3";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const SEARCH_LIMIT: usize = 25;

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct CoprProject {
    #[serde(alias = "projectname")]
    pub name: String,
    #[serde(default, alias = "ownername")]
    pub owner: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
}

/// Validate the owner/project pair before using it in COPR API requests or URLs.
pub fn valid_project_identity(owner: &str, project: &str) -> bool {
    fn valid_identifier(value: &str) -> bool {
        !value.trim().is_empty()
            && value.len() <= 512
            && value != "."
            && value != ".."
            && !value.chars().any(|character| {
                character.is_control()
                    || character.is_whitespace()
                    || matches!(
                        character,
                        '/' | '\\' | '?' | '#' | '%' | '\u{200b}'..='\u{200f}'
                            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
                    )
            })
    }

    valid_identifier(owner) && valid_identifier(project)
}

/**
 * Remove control and invisible formatting characters from untrusted project
 * descriptions while preserving normal whitespace, Unicode text, and ZWJ
 * sequences used by many scripts and emoji.
 */
pub fn sanitize_project_description(value: &str) -> String {
    value
        .chars()
        .filter(|character| {
            (!character.is_control() || matches!(character, '\n' | '\r' | '\t'))
                && !matches!(
                    character,
                    '\u{061c}'
                        | '\u{200b}'
                        | '\u{200e}'..='\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{206f}'
                        | '\u{feff}'
                        | '\u{fff9}'..='\u{fffb}'
                )
        })
        .collect()
}

/// Render common Markdown from COPR descriptions as plain text suitable for a
/// compact row subtitle. Links keep their label, images keep their alt text,
/// and headings/lists keep their content without the Markdown punctuation.
#[allow(clippy::while_let_on_iterator)]
pub fn plain_text_description(value: &str) -> String {
    let mut chars = value.chars().peekable();
    let mut output = String::with_capacity(value.len());
    let mut line_start = true;

    while let Some(character) = chars.next() {
        if character == '!' && chars.peek() == Some(&'[') {
            continue;
        }
        if matches!(character, '[' | '`') {
            continue;
        }
        if character == ']' {
            if chars.peek() == Some(&'(') {
                let _ = chars.next();
                let mut depth = 1usize;
                while let Some(next) = chars.next() {
                    match next {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            line_start = false;
            continue;
        }
        if matches!(character, '#' | '>' | '*' | '-' | '+')
            && chars.peek().is_some_and(|next| next.is_whitespace())
            && line_start
        {
            continue;
        }
        output.push(character);
        line_start = character == '\n';
    }

    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn validate_project_identity(owner: &str, project: &str) -> Result<(), String> {
    if valid_project_identity(owner, project) {
        Ok(())
    } else {
        Err("The COPR project has a missing or invalid owner/project identifier.".to_string())
    }
}

pub fn copr_project_url(owner: &str, project: &str) -> Option<String> {
    if !valid_project_identity(owner, project) {
        return None;
    }
    let mut url = reqwest::Url::parse("https://copr.fedorainfracloud.org/coprs/").ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push(owner)
        .push(project)
        .push("");
    Some(url.to_string())
}

#[derive(Debug, Deserialize)]
struct ProjectListResponse {
    // API v3 wraps paginated project results in "items" + "meta".
    // Keep "projects" as an alias for older response variants.
    #[serde(default, alias = "projects")]
    items: Vec<CoprProject>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct ProjectMonitor {
    #[serde(default)]
    pub packages: Vec<MonitoredPackage>,
    #[serde(default)]
    pub latest_build: Option<ProjectBuildSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FedoraCompatibility {
    Compatible,
    PartiallyCompatible,
    Incompatible,
    Unknown,
}

pub fn current_fedora_arch() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("x86_64"),
        "aarch64" => Some("aarch64"),
        "powerpc64" => Some("ppc64le"),
        "s390x" => Some("s390x"),
        _ => None,
    }
}

pub fn fedora_compatibility(
    monitor: &ProjectMonitor,
    fedora_release: Option<u32>,
) -> FedoraCompatibility {
    fedora_compatibility_for_arch(monitor, fedora_release, current_fedora_arch())
}

pub fn fedora_compatibility_for_arch(
    monitor: &ProjectMonitor,
    fedora_release: Option<u32>,
    arch: Option<&str>,
) -> FedoraCompatibility {
    let Some(fedora_release) = fedora_release else {
        return FedoraCompatibility::Unknown;
    };
    if monitor.packages.is_empty() {
        return FedoraCompatibility::Unknown;
    }
    let target_prefix = match arch {
        Some(arch) => format!("fedora-{fedora_release}-{arch}"),
        None => format!("fedora-{fedora_release}-"),
    };
    let mut compatible_packages = 0usize;
    let mut has_targets = false;
    for package in &monitor.packages {
        let mut package_compatible = false;
        for target in package.chroots.keys() {
            has_targets = true;
            if target == &target_prefix || (arch.is_none() && target.starts_with(&target_prefix)) {
                package_compatible = true;
            }
        }
        if package_compatible {
            compatible_packages += 1;
        }
    }
    if compatible_packages == monitor.packages.len() && compatible_packages > 0 {
        FedoraCompatibility::Compatible
    } else if compatible_packages > 0 {
        FedoraCompatibility::PartiallyCompatible
    } else if has_targets {
        FedoraCompatibility::Incompatible
    } else {
        FedoraCompatibility::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct ProjectBuildSummary {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub started_on: Option<i64>,
    #[serde(default)]
    pub ended_on: Option<i64>,
    #[serde(default)]
    pub submitted_on: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct BuildListResponse {
    #[serde(default)]
    builds: Vec<ProjectBuildSummary>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct ProjectBuildEvent {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub submitted_on: Option<i64>,
    #[serde(default)]
    pub started_on: Option<i64>,
    #[serde(default)]
    pub ended_on: Option<i64>,
    #[serde(default)]
    pub chroots: Vec<String>,
    #[serde(default)]
    pub source_package: Option<BuildSourcePackage>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct BuildSourcePackage {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct MonitoredPackage {
    pub name: String,
    #[serde(default)]
    pub chroots: HashMap<String, ChrootBuild>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct ChrootBuild {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub pkg_version: Option<String>,
}

fn client() -> Result<reqwest::blocking::Client, String> {
    // Reuse one connection pool across searches, snapshots and monitoring
    // sweeps instead of renegotiating TLS for every request.
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .user_agent(concat!("Copr-Hub/", env!("CARGO_PKG_VERSION")))
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(|error| format!("Could not prepare the network client: {error}"))
        })
        .clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoprErrorKind {
    ClientUnavailable,
    Network,
    RateLimited,
    ServiceUnavailable,
    ProjectNotFound,
    RequestRejected,
    InvalidResponse,
    InvalidInput,
}

#[derive(Debug, Clone)]
pub(crate) struct CoprError {
    kind: CoprErrorKind,
    message: String,
}

impl CoprError {
    fn new(kind: CoprErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for CoprError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

/// Whether a typed COPR failure is likely to affect every saved project.
pub(crate) fn should_stop_monitoring_scan(error: &CoprError) -> bool {
    matches!(
        error.kind,
        CoprErrorKind::ClientUnavailable
            | CoprErrorKind::Network
            | CoprErrorKind::RateLimited
            | CoprErrorKind::ServiceUnavailable
    )
}

fn request_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "The COPR request timed out. Check your connection and try again.".to_string()
    } else if error.is_connect() {
        "Could not connect to COPR. Check your network connection.".to_string()
    } else {
        format!("The COPR service request failed: {error}")
    }
}

fn typed_request_error(error: reqwest::Error) -> CoprError {
    let kind = if error.is_timeout() || error.is_connect() {
        CoprErrorKind::Network
    } else {
        CoprErrorKind::RequestRejected
    };
    let message = request_error(error);
    CoprError::new(kind, message)
}

fn typed_service_response_error(error: reqwest::Error, operation: &str) -> CoprError {
    let Some(status) = error.status() else {
        return typed_request_error(error);
    };
    let kind = match status {
        reqwest::StatusCode::TOO_MANY_REQUESTS => CoprErrorKind::RateLimited,
        reqwest::StatusCode::NOT_FOUND => CoprErrorKind::ProjectNotFound,
        status if status.is_server_error() => CoprErrorKind::ServiceUnavailable,
        _ => CoprErrorKind::RequestRejected,
    };
    CoprError::new(kind, service_status_message(status, operation))
}

fn send_with_retry_typed_opt(
    request: reqwest::blocking::RequestBuilder,
    retry: bool,
) -> Result<reqwest::blocking::Response, CoprError> {
    if !retry {
        return request.send().map_err(typed_request_error);
    }
    let retry_request = request.try_clone();
    match request.send() {
        Ok(response) if is_retryable_status(response.status()) && retry_request.is_some() => {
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
                .map_err(typed_request_error)
        }
        Ok(response) => Ok(response),
        Err(error) if (error.is_timeout() || error.is_connect()) && retry_request.is_some() => {
            thread::sleep(Duration::from_millis(350));
            retry_request
                .expect("retry request was checked above")
                .send()
                .map_err(typed_request_error)
        }
        Err(error) => Err(typed_request_error(error)),
    }
}

fn client_for_monitoring() -> Result<reqwest::blocking::Client, CoprError> {
    client().map_err(|message| CoprError::new(CoprErrorKind::ClientUnavailable, message))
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

/// Retry one time for transient connection failures and temporary COPR outages.
/// GET requests are safe to retry; the short backoff avoids hammering an unhealthy service.
fn send_with_retry(
    request: reqwest::blocking::RequestBuilder,
) -> Result<reqwest::blocking::Response, String> {
    let retry_request = request.try_clone();
    match request.send() {
        Ok(response) if is_retryable_status(response.status()) && retry_request.is_some() => {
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
                .map_err(request_error)
        }
        Ok(response) => Ok(response),
        Err(error) if (error.is_timeout() || error.is_connect()) && retry_request.is_some() => {
            thread::sleep(Duration::from_millis(350));
            retry_request
                .expect("retry request was checked above")
                .send()
                .map_err(request_error)
        }
        Err(error) => Err(request_error(error)),
    }
}

fn service_status_message(status: reqwest::StatusCode, operation: &str) -> String {
    match status {
        reqwest::StatusCode::TOO_MANY_REQUESTS => {
            "COPR is receiving too many requests. Wait a moment and try again.".to_string()
        }
        reqwest::StatusCode::NOT_FOUND => format!("COPR could not find the requested {operation}."),
        status if status.is_server_error() => {
            format!("COPR is temporarily unavailable (HTTP {status}). Try again later.")
        }
        status => format!("COPR rejected the {operation} request (HTTP {status})."),
    }
}

fn service_response_error(error: reqwest::Error, operation: &str) -> String {
    error
        .status()
        .map(|status| service_status_message(status, operation))
        .unwrap_or_else(|| format!("The COPR service request failed: {error}"))
}

#[derive(Debug, Clone)]
pub struct ProjectSearchPage {
    pub projects: Vec<CoprProject>,
    pub next_offset: usize,
    pub has_more: bool,
}

fn build_project_search_page(items: Vec<CoprProject>, offset: usize) -> ProjectSearchPage {
    let returned = items.len();
    let projects = items
        .into_iter()
        .filter(|project| valid_project_identity(&project.owner, &project.name))
        .map(|mut project| {
            if let Some(description) = project.description.as_mut() {
                *description = sanitize_project_description(description);
            }
            project
        })
        .collect();

    ProjectSearchPage {
        projects,
        next_offset: offset.saturating_add(returned),
        has_more: returned >= SEARCH_LIMIT,
    }
}

pub(crate) fn append_unique_projects(existing: &mut Vec<CoprProject>, incoming: Vec<CoprProject>) {
    let mut seen: HashSet<(String, String)> = existing
        .iter()
        .map(|project| (project.owner.clone(), project.name.clone()))
        .collect();
    for project in incoming {
        if seen.insert((project.owner.clone(), project.name.clone())) {
            existing.push(project);
        }
    }
}

fn search_order_type(newest_first: bool) -> &'static str {
    if newest_first {
        "DESC"
    } else {
        "ASC"
    }
}

pub fn search_projects_page(pattern: &str, offset: usize) -> Result<ProjectSearchPage, String> {
    search_projects_page_ordered(pattern, offset, false)
}

/// COPR search has no popularity or last-update field. Its stable ordering key
/// is the project id, so "newest first" maps to `order_type=DESC`.
pub fn search_projects_page_ordered(
    pattern: &str,
    offset: usize,
    newest_first: bool,
) -> Result<ProjectSearchPage, String> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Ok(build_project_search_page(Vec::new(), offset));
    }

    // COPR's project/list endpoint only lists projects; full-text discovery
    // belongs to project/search and supports limit/offset pagination.
    let limit = SEARCH_LIMIT.to_string();
    let offset_value = offset;
    let offset = offset_value.to_string();
    let order_type = search_order_type(newest_first);
    let response = client()?
        .get(format!("{COPR_API_BASE}/project/search"))
        .query(&[
            ("query", pattern),
            ("limit", limit.as_str()),
            ("offset", offset.as_str()),
            ("order_type", order_type),
        ]);
    let response = send_with_retry(response)?
        .error_for_status()
        .map_err(|error| service_response_error(error, "search"))?;

    let result: ProjectListResponse = response
        .json()
        .map_err(|error| format!("Could not read the COPR response: {error}"))?;

    Ok(build_project_search_page(result.items, offset_value))
}

/// Fetch recent real project build records for a chronological build timeline.
fn sort_build_history(builds: &mut [ProjectBuildEvent]) {
    builds.sort_by_key(|build| {
        std::cmp::Reverse((
            build
                .submitted_on
                .or(build.started_on)
                .or(build.ended_on)
                .unwrap_or(0),
            build.id.unwrap_or(0),
        ))
    });
}

#[cfg(test)]
fn build_summary_from_event(build: &ProjectBuildEvent) -> ProjectBuildSummary {
    ProjectBuildSummary {
        state: build.state.clone(),
        started_on: build.started_on,
        ended_on: build.ended_on,
        submitted_on: build.submitted_on,
    }
}

pub fn fetch_project_build_history(
    owner: &str,
    project: &str,
) -> Result<Vec<ProjectBuildEvent>, String> {
    validate_project_identity(owner, project)?;

    #[derive(Deserialize)]
    struct BuildHistoryResponse {
        #[serde(default)]
        builds: Vec<ProjectBuildEvent>,
    }

    let response = send_with_retry(
        client()?
            .get(format!("{}/build/list/", COPR_API_BASE))
            .query(&[
                ("ownername", owner),
                ("projectname", project),
                ("limit", "20"),
            ]),
    )?
    .error_for_status()
    .map_err(|error| service_response_error(error, "build history"))?;

    let result: BuildHistoryResponse = response
        .json()
        .map_err(|error| format!("Could not read project build history: {error}"))?;
    let mut builds = result.builds;
    sort_build_history(&mut builds);
    Ok(builds)
}

fn fetch_project_monitor_data_typed_opt(
    owner: &str,
    project: &str,
    retry: bool,
) -> Result<ProjectMonitor, CoprError> {
    validate_project_identity(owner, project)
        .map_err(|message| CoprError::new(CoprErrorKind::InvalidInput, message))?;
    let response = send_with_retry_typed_opt(
        client_for_monitoring()?
            .get(format!("{COPR_API_BASE}/monitor"))
            .query(&[("ownername", owner), ("projectname", project)]),
        retry,
    )?
    .error_for_status()
    .map_err(|error| typed_service_response_error(error, "project"))?;

    response.json().map_err(|error| {
        CoprError::new(
            CoprErrorKind::InvalidResponse,
            format!("Could not read the project build information: {error}"),
        )
    })
}

fn fetch_project_monitor_data_typed(
    owner: &str,
    project: &str,
) -> Result<ProjectMonitor, CoprError> {
    fetch_project_monitor_data_typed_opt(owner, project, true)
}

/// Monitoring-sweep lookup: one request, no retry, no build-history follow-up.
pub(crate) fn fetch_project_monitor_for_monitoring(
    owner: &str,
    project: &str,
) -> Result<ProjectMonitor, CoprError> {
    fetch_project_monitor_data_typed_opt(owner, project, false)
}

fn fetch_project_monitor_data(owner: &str, project: &str) -> Result<ProjectMonitor, String> {
    fetch_project_monitor_data_typed(owner, project).map_err(|error| error.to_string())
}

fn fetch_latest_build(owner: &str, project: &str) -> Result<Option<ProjectBuildSummary>, String> {
    validate_project_identity(owner, project)?;
    let response = send_with_retry(
        client()?
            .get(format!("{}/build/list/", COPR_API_BASE))
            .query(&[
                ("ownername", owner),
                ("projectname", project),
                ("limit", "1"),
            ]),
    )?
    .error_for_status()
    .map_err(|error| service_response_error(error, "recent build"))?
    .json::<BuildListResponse>()
    .map_err(|error| format!("Could not read recent build information: {error}"))?;
    Ok(response.builds.into_iter().next())
}

fn parse_download_count(html: &str) -> u64 {
    let bytes = html.as_bytes();
    let mut total = 0u64;
    let mut search_from = 0;
    while let Some(index) = html[search_from..].find(" downloads)") {
        let end = search_from + index;
        let mut start = end;
        while start > 0 && bytes[start - 1].is_ascii_digit() {
            start -= 1;
        }
        if start < end && start > 0 && bytes[start - 1] == b'(' {
            if let Ok(count) = html[start..end].parse::<u64>() {
                total = total.saturating_add(count);
            }
        }
        search_from = end + 1;
    }
    total
}

/// Total package downloads reported on a COPR project's web page. The API does
/// not expose this value, so the public HTML is the only available source.
pub fn fetch_project_download_count(owner: &str, project: &str) -> Result<u64, String> {
    validate_project_identity(owner, project)?;
    let url = copr_project_url(owner, project)
        .ok_or_else(|| "Could not prepare the COPR project URL.".to_string())?;
    let response = client()?
        .get(url)
        .send()
        .map_err(|error| format!("Could not open the COPR project page: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Could not open the COPR project page: {error}"))?;
    let html = response
        .text()
        .map_err(|error| format!("Could not read the COPR project page: {error}"))?;
    Ok(parse_download_count(&html))
}

const MAX_ICON_BYTES: u64 = 512 * 1024;
const MAX_HOMEPAGE_BYTES: u64 = 1024 * 1024;
const MAX_ICON_CANDIDATES: usize = 8;

fn is_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let o = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_unspecified()
                || ip.is_multicast()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 100 && (64..=127).contains(&o[1]))
                || (o[0] == 192 && o[1] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || (o[0] == 198 && o[1] == 51 && o[2] == 100)
                || (o[0] == 203 && o[1] == 0 && o[2] == 113))
        }
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(mapped));
            }
            let s = ip.segments();
            if s[..6].iter().all(|segment| *segment == 0) {
                let embedded = std::net::Ipv4Addr::new(
                    (s[6] >> 8) as u8,
                    s[6] as u8,
                    (s[7] >> 8) as u8,
                    s[7] as u8,
                );
                return is_public_ip(IpAddr::V4(embedded));
            }
            !(ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || s[0] == 0x2002
                || (s[0] == 0x2001 && s[1] <= 0x01ff)
                || (s[0] == 0x2001 && s[1] == 0x0db8))
        }
    }
}

fn icon_request_client(url: &reqwest::Url) -> Result<reqwest::blocking::Client, String> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Project icon URL must be a plain HTTP or HTTPS URL.".into());
    }
    let host = url.host_str().ok_or("Project icon URL has no host.")?;
    let port = url
        .port_or_known_default()
        .ok_or("Project icon URL has no valid port.")?;
    if port != if url.scheme() == "https" { 443 } else { 80 } {
        return Err("Project icon URL uses a non-standard port.".into());
    }
    // Resolve once and pin the selected public address; redirects are disabled
    // so untrusted project metadata cannot redirect requests into private nets.
    let address = if let Ok(ip) = host.parse::<IpAddr>() {
        SocketAddr::new(ip, port)
    } else {
        (host, port)
            .to_socket_addrs()
            .map_err(|_| "Could not resolve the project icon host.".to_string())?
            .find(|address| is_public_ip(address.ip()))
            .ok_or("Project icon host does not resolve to a public address.")?
    };
    if !is_public_ip(address.ip()) {
        return Err("Project icon host does not resolve to a public address.".into());
    }
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Copr-Hub/", env!("CARGO_PKG_VERSION")))
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve(host, address)
        .build()
        .map_err(|error| format!("Could not prepare the project icon client: {error}"))
}

fn fetch_limited_icon_resource(
    url: &reqwest::Url,
    max_bytes: u64,
    require_image: bool,
) -> Result<Vec<u8>, String> {
    let response = icon_request_client(url)?
        .get(url.clone())
        .send()
        .map_err(|error| format!("Could not download the project icon resource: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Project icon server returned HTTP {}.",
            response.status()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes)
    {
        return Err("Project icon resource exceeds its size limit.".into());
    }
    if require_image
        && response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| !value.to_ascii_lowercase().starts_with("image/"))
    {
        return Err("Project icon response is not an image.".into());
    }
    let mut bytes = Vec::new();
    response
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the project icon resource: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > max_bytes {
        return Err("Project icon resource is empty or too large.".into());
    }
    Ok(bytes)
}

fn usable_icon_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || host == "shields.io"
        || host.ends_with(".shields.io")
        || host == "copr.fedorainfracloud.org"
    {
        return false;
    }
    let path = url.path().to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".svg", ".gif", ".ico"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

fn image_urls_from_text(text: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut search_from = 0;
    while let Some(start) = text[search_from..].find("![") {
        let start = search_from + start;
        let Some(url_start) = text[start..].find("](").map(|index| start + index + 2) else {
            break;
        };
        let Some(end) = text[url_start..].find(')').map(|index| url_start + index) else {
            break;
        };
        let raw = text[url_start..end]
            .trim()
            .trim_matches(['<', '>'])
            .split_whitespace()
            .next()
            .unwrap_or_default();
        if usable_icon_url(raw) && !urls.iter().any(|existing| existing == raw) {
            urls.push(raw.to_string());
        }
        search_from = end + 1;
        if urls.len() >= MAX_ICON_CANDIDATES {
            return urls;
        }
    }

    let lower = text.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(start) = lower[search_from..].find("<img") {
        let start = search_from + start;
        let Some(tag_end) = text[start..].find('>').map(|index| start + index) else {
            break;
        };
        let tag = &text[start..tag_end];
        if let Some(src) = tag.to_ascii_lowercase().find("src=") {
            let rest = &tag[src + 4..];
            let rest = rest.trim_start_matches(['=', ' ', '\t']);
            if let Some(quote) = rest.chars().next().filter(|q| *q == '"' || *q == '\'') {
                if let Some(end) = rest[1..].find(quote) {
                    let raw = &rest[1..1 + end];
                    if usable_icon_url(raw) && !urls.iter().any(|existing| existing == raw) {
                        urls.push(raw.to_string());
                    }
                }
            }
        }
        search_from = tag_end + 1;
        if urls.len() >= MAX_ICON_CANDIDATES {
            break;
        }
    }
    urls
}

fn favicon_urls(html: &str, base: &reqwest::Url) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut candidates: Vec<(u32, String)> = Vec::new();
    let mut search_from = 0;
    while let Some(start) = lower[search_from..].find("<link") {
        let start = search_from + start;
        let Some(tag_end) = html[start..].find('>').map(|index| start + index) else {
            break;
        };
        let tag = &html[start..tag_end];
        let tag_lower = tag.to_ascii_lowercase();
        if tag_lower.contains("icon") {
            if let Some(href_index) = tag_lower.find("href=") {
                let rest = tag[href_index + 5..].trim_start_matches(['=', ' ', '\t']);
                if let Some(quote) = rest.chars().next().filter(|q| *q == '"' || *q == '\'') {
                    if let Some(end) = rest[1..].find(quote) {
                        let raw = &rest[1..1 + end];
                        if let Ok(url) = base.join(raw) {
                            let size = tag_lower
                                .find("sizes=")
                                .and_then(|index| {
                                    tag[index + 6..]
                                        .trim_start_matches(['=', '"', '\''])
                                        .split('x')
                                        .next()
                                })
                                .and_then(|value| {
                                    value.trim_matches(['"', '\'']).parse::<u32>().ok()
                                })
                                .unwrap_or(0);
                            let url = url.to_string();
                            if !candidates.iter().any(|(_, existing)| existing == &url) {
                                candidates.push((size, url));
                            }
                        }
                    }
                }
            }
        }
        search_from = tag_end + 1;
        if candidates.len() >= MAX_ICON_CANDIDATES * 8 {
            break;
        }
    }
    candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)));
    candidates
        .into_iter()
        .take(MAX_ICON_CANDIDATES)
        .map(|(_, url)| url)
        .collect()
}

fn download_icon_bytes(url: &str) -> Result<Vec<u8>, String> {
    let parsed = reqwest::Url::parse(url)
        .map_err(|error| format!("Could not prepare the project icon URL: {error}"))?;
    fetch_limited_icon_resource(&parsed, MAX_ICON_BYTES, true)
}

/// Best-effort project icon image bytes from a logo embedded in the COPR
/// description, or from the homepage favicon. GitHub/GitLab hostnames are
/// skipped for favicons because their generic host icons are not app icons.
pub fn fetch_project_icon_image(
    description: Option<&str>,
    homepage: Option<&str>,
) -> Result<Vec<u8>, String> {
    if let Some(description) = description {
        for url in image_urls_from_text(description) {
            if let Ok(bytes) = download_icon_bytes(&url) {
                return Ok(bytes);
            }
        }
    }

    let Some(homepage) = homepage else {
        return Err("No project icon image was found.".to_string());
    };
    let Ok(base) = reqwest::Url::parse(homepage.trim()) else {
        return Err("No project icon image was found.".to_string());
    };
    let host = base.host_str().unwrap_or_default().to_ascii_lowercase();
    if host == "github.com"
        || host.ends_with(".github.com")
        || host == "gitlab.com"
        || host.ends_with(".gitlab.com")
    {
        return Err("No project icon image was found.".to_string());
    }
    if let Ok(html) = fetch_limited_icon_resource(&base, MAX_HOMEPAGE_BYTES, false) {
        let html = String::from_utf8_lossy(&html);
        for url in favicon_urls(&html, &base) {
            if let Ok(bytes) = download_icon_bytes(&url) {
                return Ok(bytes);
            }
        }
    }
    for fallback in ["/favicon.ico", "/apple-touch-icon.png"] {
        if let Ok(url) = base.join(fallback) {
            if let Ok(bytes) = download_icon_bytes(url.as_str()) {
                return Ok(bytes);
            }
        }
    }
    Err("No project icon image was found.".to_string())
}

fn latest_build_after_refresh(
    fetched: Result<Option<ProjectBuildSummary>, String>,
    cached: Option<ProjectBuildSummary>,
) -> Option<ProjectBuildSummary> {
    match fetched {
        Ok(latest_build) => latest_build,
        Err(error) => {
            eprintln!("Could not refresh latest build for COPR project: {error}");
            cached
        }
    }
}

pub fn fetch_project_monitor(owner: &str, project: &str) -> Result<ProjectMonitor, String> {
    let mut monitor = fetch_project_monitor_data(owner, project)?;
    let identity = CoprProject {
        name: project.to_string(),
        owner: owner.to_string(),
        description: None,
        homepage: None,
    };
    let cached_latest_build = crate::snapshots::load(&identity)
        .and_then(|snapshot| snapshot.monitor)
        .and_then(|cached| cached.latest_build);
    monitor.latest_build =
        latest_build_after_refresh(fetch_latest_build(owner, project), cached_latest_build);
    Ok(monitor)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStateKind {
    Succeeded,
    Failed,
    InProgress,
    Other,
}

/// Central mapping of COPR build-state strings to UI/monitoring categories.
/// Unrecognized states classify as `Other` and are logged once per distinct
/// value per process, so new upstream aliases become visible instead of
/// silently landing in "other/unknown" forever.
pub fn classify_build_state(state: &str) -> BuildStateKind {
    let normalized = state.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "succeeded" | "success" | "complete" | "completed" => BuildStateKind::Succeeded,
        "failed" | "error" => BuildStateKind::Failed,
        "pending" | "waiting" | "starting" | "running" | "building" => BuildStateKind::InProgress,
        _ => {
            static LOGGED_UNKNOWN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
            if let Ok(mut logged) = LOGGED_UNKNOWN
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
            {
                if logged.insert(normalized.clone()) {
                    eprintln!("Unrecognized COPR build state: {normalized}");
                }
            }
            BuildStateKind::Other
        }
    }
}

/// Summarize reported build states for each Fedora chroot in stable target order.
pub fn build_target_health_summary(packages: &[MonitoredPackage]) -> String {
    use std::collections::BTreeMap;

    // Counts are succeeded, failed, in-progress, and other/unknown states.
    let mut targets: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    for package in packages {
        for (target, build) in &package.chroots {
            let counts = targets.entry(target.clone()).or_default();
            match classify_build_state(build.state.as_deref().unwrap_or("unknown")) {
                BuildStateKind::Succeeded => counts[0] += 1,
                BuildStateKind::Failed => counts[1] += 1,
                BuildStateKind::InProgress => counts[2] += 1,
                BuildStateKind::Other => counts[3] += 1,
            }
        }
    }

    if targets.is_empty() {
        return "No per-target build states were reported".to_string();
    }

    let total_targets = targets.len();
    let summaries = targets
        .into_iter()
        .take(5)
        .map(|(target, counts)| {
            let mut parts = Vec::new();
            if counts[0] > 0 {
                parts.push(format!("{} succeeded", counts[0]));
            }
            if counts[1] > 0 {
                parts.push(format!("{} failed", counts[1]));
            }
            if counts[2] > 0 {
                parts.push(format!("{} in progress", counts[2]));
            }
            if counts[3] > 0 {
                parts.push(format!("{} other/unknown", counts[3]));
            }
            format!("{target}: {}", parts.join(", "))
        })
        .collect::<Vec<_>>();
    let remaining = total_targets.saturating_sub(summaries.len());
    let summary = summaries.join(" · ");
    if remaining > 0 {
        format!("{summary} · and {remaining} more target(s)")
    } else {
        summary
    }
}

pub fn build_freshness_message(build: Option<&ProjectBuildSummary>, now: i64) -> String {
    let Some(build) = build else {
        return "Recent build age is unavailable; COPR did not provide build timestamps."
            .to_string();
    };
    let state = build.state.as_deref().unwrap_or("unknown");
    let is_active = matches!(
        state.to_ascii_lowercase().as_str(),
        "pending" | "waiting" | "starting" | "running" | "building"
    );
    let (timestamp, activity) = if is_active {
        if build.started_on.is_some() {
            (build.started_on, "started")
        } else if build.submitted_on.is_some() {
            (build.submitted_on, "submitted")
        } else {
            (build.ended_on, "last reported")
        }
    } else if build.ended_on.is_some() {
        (build.ended_on, "completed")
    } else if build.submitted_on.is_some() {
        (build.submitted_on, "submitted")
    } else {
        (build.started_on, "started")
    };
    let Some(timestamp) = timestamp.filter(|timestamp| *timestamp > 0) else {
        return format!("Latest project build state: {state} · build age unavailable.");
    };
    let age_days = now.saturating_sub(timestamp).max(0) / 86_400;
    let age = if age_days == 0 {
        "less than a day ago".to_string()
    } else if age_days == 1 {
        "1 day ago".to_string()
    } else {
        format!("{age_days} days ago")
    };
    if is_active {
        format!("Latest project build is {state}: {activity} {age}.")
    } else if age_days >= STALE_BUILD_AFTER_DAYS {
        format!("No recent project build: latest build {activity} {age} (state: {state}).")
    } else {
        format!("Latest project build: {activity} {age} (state: {state}).")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_build_summary_uses_history_timestamp_fallback_order() {
        let event = ProjectBuildEvent {
            id: Some(7),
            state: Some("succeeded".into()),
            submitted_on: None,
            started_on: Some(200),
            ended_on: Some(300),
            chroots: Vec::new(),
            source_package: None,
        };

        let summary = build_summary_from_event(&event);
        assert_eq!(summary.state.as_deref(), Some("succeeded"));
        assert_eq!(summary.started_on, Some(200));
        assert_eq!(summary.ended_on, Some(300));
        assert_eq!(summary.submitted_on, None);
    }

    #[test]
    fn retryable_statuses_are_limited_to_rate_limits_and_server_errors() {
        assert!(is_retryable_status(reqwest::StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable_status(reqwest::StatusCode::BAD_GATEWAY));
        assert!(is_retryable_status(
            reqwest::StatusCode::SERVICE_UNAVAILABLE
        ));
        assert!(!is_retryable_status(reqwest::StatusCode::NOT_FOUND));
        assert!(!is_retryable_status(reqwest::StatusCode::FORBIDDEN));
        assert!(!is_retryable_status(reqwest::StatusCode::OK));
    }

    #[test]
    fn service_status_messages_cover_common_api_failures() {
        assert!(
            service_status_message(reqwest::StatusCode::TOO_MANY_REQUESTS, "search")
                .contains("too many requests")
        );
        assert!(
            service_status_message(reqwest::StatusCode::NOT_FOUND, "project")
                .contains("could not find")
        );
        assert!(
            service_status_message(reqwest::StatusCode::BAD_GATEWAY, "search")
                .contains("temporarily unavailable")
        );
        assert!(
            service_status_message(reqwest::StatusCode::FORBIDDEN, "search").contains("HTTP 403")
        );
    }

    #[test]
    fn active_build_freshness_uses_start_time_without_reporting_staleness() {
        let now = 1_800_000_000;
        let build = ProjectBuildSummary {
            state: Some("running".into()),
            started_on: Some(now - 3_600),
            ended_on: None,
            submitted_on: Some(now - 100 * 86_400),
        };

        let message = build_freshness_message(Some(&build), now);
        assert!(message.contains("started less than a day ago"));
        assert!(!message.contains("No recent project build"));
    }

    #[test]
    fn build_freshness_distinguishes_recent_stale_and_missing_timestamps() {
        let now = 2_000_000_000_i64;
        let recent = ProjectBuildSummary {
            state: Some("succeeded".into()),
            started_on: None,
            ended_on: Some(now - 7 * 86_400),
            submitted_on: None,
        };
        assert!(build_freshness_message(Some(&recent), now).contains("7 days ago"));
        assert!(!build_freshness_message(Some(&recent), now).contains("No recent"));
        let stale = ProjectBuildSummary {
            state: Some("failed".into()),
            started_on: None,
            ended_on: Some(now - 100 * 86_400),
            submitted_on: None,
        };
        let message = build_freshness_message(Some(&stale), now);
        assert!(message.contains("No recent project build"));
        assert!(message.contains("failed"));
        let missing = ProjectBuildSummary {
            state: None,
            started_on: None,
            ended_on: None,
            submitted_on: None,
        };
        assert!(build_freshness_message(Some(&missing), now).contains("age unavailable"));
        assert!(build_freshness_message(None, now).contains("unavailable"));
    }

    #[test]
    fn build_target_health_groups_states_by_target_and_handles_unknowns() {
        let packages: Vec<MonitoredPackage> = serde_json::from_str(
            r#"[
                {"name":"one","chroots":{
                    "fedora-44-x86_64":{"state":"succeeded"},
                    "fedora-43-x86_64":{"state":"failed"}
                }},
                {"name":"two","chroots":{
                    "fedora-44-x86_64":{"state":"running"},
                    "fedora-43-x86_64":{"state":"unknown"}
                }}
            ]"#,
        )
        .unwrap();

        let summary = build_target_health_summary(&packages);
        assert!(summary.contains("fedora-43-x86_64: 1 failed, 1 other/unknown"));
        assert!(summary.contains("fedora-44-x86_64: 1 succeeded, 1 in progress"));
        assert_eq!(
            build_target_health_summary(&[]),
            "No per-target build states were reported"
        );
    }

    #[test]
    fn classify_build_state_covers_known_aliases() {
        use super::{classify_build_state, BuildStateKind};
        for state in ["succeeded", "success", "complete", "completed"] {
            assert_eq!(
                classify_build_state(state),
                BuildStateKind::Succeeded,
                "{state}"
            );
        }
        for state in ["failed", "error"] {
            assert_eq!(
                classify_build_state(state),
                BuildStateKind::Failed,
                "{state}"
            );
        }
        for state in ["pending", "waiting", "starting", "running", "building"] {
            assert_eq!(
                classify_build_state(state),
                BuildStateKind::InProgress,
                "{state}"
            );
        }
        assert_eq!(classify_build_state("unknown"), BuildStateKind::Other);
        assert_eq!(
            classify_build_state("some-future-state"),
            BuildStateKind::Other
        );
    }

    #[test]
    fn build_target_health_summary_reports_targets_beyond_the_first_five() {
        let chroots = (0..6)
            .map(|index| {
                (
                    format!("fedora-{index}-x86_64"),
                    ChrootBuild {
                        state: Some("succeeded".to_string()),
                        pkg_version: None,
                    },
                )
            })
            .collect();
        let packages = [MonitoredPackage {
            name: "demo".to_string(),
            chroots,
        }];

        let summary = build_target_health_summary(&packages);

        assert!(summary.contains("and 1 more target(s)"));
    }

    #[test]
    fn empty_search_does_not_make_a_request() {
        assert!(search_projects_page("   ", 0).unwrap().projects.is_empty());
    }

    #[test]
    fn monitoring_scan_error_classification_uses_typed_kinds() {
        for kind in [
            CoprErrorKind::ClientUnavailable,
            CoprErrorKind::Network,
            CoprErrorKind::RateLimited,
            CoprErrorKind::ServiceUnavailable,
        ] {
            let error = CoprError::new(kind, "generic failure");
            assert!(should_stop_monitoring_scan(&error), "{kind:?}");
        }

        for kind in [
            CoprErrorKind::ProjectNotFound,
            CoprErrorKind::RequestRejected,
            CoprErrorKind::InvalidResponse,
            CoprErrorKind::InvalidInput,
        ] {
            let error = CoprError::new(kind, "generic failure");
            assert!(!should_stop_monitoring_scan(&error), "{kind:?}");
        }
    }

    #[test]
    fn project_search_page_advances_by_raw_results_and_detects_more() {
        let mut items: Vec<CoprProject> = (0..SEARCH_LIMIT)
            .map(|index| CoprProject {
                name: format!("project-{index}"),
                owner: "alice".to_string(),
                description: None,
                homepage: None,
            })
            .collect();
        items[0].owner.clear();

        let page = build_project_search_page(items, 50);

        assert_eq!(page.projects.len(), SEARCH_LIMIT - 1);
        assert_eq!(page.next_offset, 50 + SEARCH_LIMIT);
        assert!(page.has_more);
    }

    #[test]
    fn appending_search_pages_deduplicates_owner_project_pairs() {
        let project = |owner: &str, name: &str| CoprProject {
            name: name.to_string(),
            owner: owner.to_string(),
            description: None,
            homepage: None,
        };
        let mut existing = vec![project("alice", "demo")];

        append_unique_projects(
            &mut existing,
            vec![project("alice", "demo"), project("bob", "demo")],
        );

        assert_eq!(existing.len(), 2);
        assert_eq!(existing[0].owner, "alice");
        assert_eq!(existing[1].owner, "bob");
    }

    #[test]
    fn short_project_search_page_marks_the_end_of_results() {
        let items = vec![CoprProject {
            name: "demo".to_string(),
            owner: "alice".to_string(),
            description: None,
            homepage: None,
        }];

        let page = build_project_search_page(items, 25);

        assert_eq!(page.projects.len(), 1);
        assert_eq!(page.next_offset, 26);
        assert!(!page.has_more);
    }

    #[test]
    fn project_search_response_deserializes_full_text_results() {
        let response: ProjectListResponse = serde_json::from_str(
            r#"{"items":[
                {"projectname":"applications","ownername":"aahsnr-work",
                 "description":"Desktop applications including Zen Browser"}
            ],"meta":{"limit":25,"offset":0}}"#,
        )
        .unwrap();

        assert_eq!(response.items.len(), 1);
        assert_eq!(response.items[0].name, "applications");
        assert_eq!(response.items[0].owner, "aahsnr-work");
    }

    #[test]
    fn project_identity_validation_rejects_missing_and_path_unsafe_values() {
        assert!(valid_project_identity("alice", "demo"));
        assert!(!valid_project_identity("", "demo"));
        assert!(!valid_project_identity("alice", "  "));
        assert!(!valid_project_identity("alice/demo", "project"));
        assert!(!valid_project_identity("alice", "../project"));
        assert!(!valid_project_identity("alice", "project?query"));
        assert!(!valid_project_identity("alice", "project\nname"));
        assert!(!valid_project_identity("alice", &"x".repeat(513)));
    }

    #[test]
    fn copr_project_url_encodes_validated_path_segments() {
        assert_eq!(
            copr_project_url("alice", "demo"),
            Some("https://copr.fedorainfracloud.org/coprs/alice/demo/".to_string())
        );
        assert!(copr_project_url("alice/demo", "project").is_none());
    }

    #[test]
    fn project_response_deserializes_optional_metadata() {
        let project: CoprProject = serde_json::from_str(
            r#"{"name":"demo","owner":"alice","description":"Example project","homepage":"https://example.com"}"#,
        )
        .unwrap();

        assert_eq!(project.name, "demo");
        assert_eq!(project.owner, "alice");
        assert_eq!(project.description.as_deref(), Some("Example project"));
        assert_eq!(project.homepage.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn project_response_accepts_api_v3_field_names() {
        let project: CoprProject =
            serde_json::from_str(r#"{"projectname":"demo","ownername":"alice"}"#).unwrap();

        assert_eq!(project.name, "demo");
        assert_eq!(project.owner, "alice");
    }

    #[test]
    fn missing_optional_metadata_is_supported() {
        let project: CoprProject = serde_json::from_str(r#"{"name":"demo"}"#).unwrap();

        assert!(project.description.is_none());
        assert!(project.homepage.is_none());
    }

    #[test]
    fn project_descriptions_strip_invisible_controls_and_preserve_unicode_text() {
        let description = "A\u{200b}B\u{202e}C\u{0007}\nemoji 👩‍💻 and فارسی";
        assert_eq!(
            sanitize_project_description(description),
            "ABC\nemoji 👩‍💻 and فارسی"
        );
    }

    #[test]
    fn plain_text_description_removes_markdown_without_losing_labels() {
        let description = "# Zen Browser\n\
            [⚡ Powered By: Copr](https://img.shields.io/badge/copr-blue) \
            ![Architecture](https://img.shields.io/badge/x86_64) `source`\n\
            - A Firefox-based browser";
        assert_eq!(
            super::plain_text_description(description),
            "Zen Browser ⚡ Powered By: Copr Architecture source A Firefox-based browser"
        );
    }

    #[test]
    fn plain_text_description_handles_nested_and_unclosed_links() {
        assert_eq!(
            super::plain_text_description("[[text](https://one)](https://two)"),
            "text"
        );
        assert_eq!(
            super::plain_text_description("plain [unclosed"),
            "plain unclosed"
        );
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
    fn monitor_response_parses_package_build_statuses() {
        let monitor: ProjectMonitor = serde_json::from_str(
            r#"{"packages":[{"name":"demo","chroots":{"fedora-44-x86_64":{"state":"succeeded","pkg_version":"1.2-1"}}}]}"#,
        )
        .unwrap();

        assert_eq!(monitor.packages.len(), 1);
        assert_eq!(monitor.packages[0].name, "demo");
        let build = monitor.packages[0].chroots.get("fedora-44-x86_64").unwrap();
        assert_eq!(build.state.as_deref(), Some("succeeded"));
        assert_eq!(build.pkg_version.as_deref(), Some("1.2-1"));
    }

    #[test]
    fn detects_fedora_compatibility_without_guessing_missing_targets() {
        let monitor: ProjectMonitor = serde_json::from_str(
            r#"{"packages":[{"name":"demo","chroots":{"fedora-44-x86_64":{"state":"succeeded"},"fedora-43-aarch64":{"state":"failed"}}}]}"#,
        )
        .unwrap();
        assert_eq!(
            fedora_compatibility_for_arch(&monitor, Some(44), Some("x86_64")),
            FedoraCompatibility::Compatible
        );
        assert_eq!(
            fedora_compatibility_for_arch(&monitor, Some(44), Some("aarch64")),
            FedoraCompatibility::Incompatible
        );
        assert_eq!(
            fedora_compatibility_for_arch(&monitor, Some(45), Some("x86_64")),
            FedoraCompatibility::Incompatible
        );
        assert_eq!(
            fedora_compatibility(&monitor, None),
            FedoraCompatibility::Unknown
        );

        let empty = ProjectMonitor {
            packages: Vec::new(),
            latest_build: None,
        };
        assert_eq!(
            fedora_compatibility(&empty, Some(44)),
            FedoraCompatibility::Unknown
        );
    }

    #[test]
    fn fedora_compatibility_is_partial_when_only_some_packages_match() {
        let monitor: ProjectMonitor = serde_json::from_str(
            r#"{"packages":[
                {"name":"demo","chroots":{"fedora-44-x86_64":{"state":"succeeded"}}},
                {"name":"other","chroots":{"fedora-43-x86_64":{"state":"succeeded"}}}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            fedora_compatibility_for_arch(&monitor, Some(44), Some("x86_64")),
            FedoraCompatibility::PartiallyCompatible
        );
    }

    #[test]
    fn project_download_totals_are_parsed_from_web_page() {
        let html = "<small>(0 downloads)</small><small>(12656 downloads)</small><small>(15097 downloads)</small>";
        assert_eq!(super::parse_download_count(html), 27753);
        assert_eq!(super::parse_download_count("<p>no stats</p>"), 0);
    }

    #[test]
    fn project_icon_urls_skip_badges_and_prefer_logo_images() {
        let text = "![Version](https://img.shields.io/badge/version-blue) \
            ![logo](https://example.com/logo.png) \
            <img src=\"https://copr.fedorainfracloud.org/status.png\">";
        assert_eq!(
            super::image_urls_from_text(text),
            vec!["https://example.com/logo.png".to_string()]
        );
    }

    #[test]
    fn favicon_urls_prefer_larger_sizes() {
        let base = reqwest::Url::parse("https://example.com/app/").unwrap();
        let html = "<link rel=\"icon\" sizes=\"16x16\" href=\"/favicon-16.png\">\
            <link rel=\"icon\" sizes=\"192x192\" href=\"icon.png\">";
        let urls = super::favicon_urls(html, &base);
        assert_eq!(
            urls.first().map(String::as_str),
            Some("https://example.com/app/icon.png")
        );
    }

    #[test]
    fn newest_first_maps_to_descending_copr_project_ids() {
        assert_eq!(super::search_order_type(false), "ASC");
        assert_eq!(super::search_order_type(true), "DESC");
    }

    #[test]
    fn build_history_sort_uses_id_when_timestamps_are_missing() {
        let build = |id| ProjectBuildEvent {
            id,
            state: None,
            submitted_on: None,
            started_on: None,
            ended_on: None,
            chroots: Vec::new(),
            source_package: None,
        };
        let mut builds = vec![build(Some(1)), build(Some(5)), build(None)];
        sort_build_history(&mut builds);
        assert_eq!(
            builds.iter().map(|build| build.id).collect::<Vec<_>>(),
            vec![Some(5), Some(1), None]
        );
    }
}

#[cfg(test)]
mod audit_regression_tests {
    use super::*;
    #[test]
    fn icon_host_validation_rejects_non_public_addresses() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::192.168.1.1",
            "2002:0a00:0001::1",
            "2001:0000::1",
        ] {
            assert!(
                !is_public_ip(address.parse::<IpAddr>().unwrap()),
                "{address}"
            );
        }
        assert!(is_public_ip("1.1.1.1".parse().unwrap()));
        assert!(is_public_ip("2606:4700:4700::1111".parse().unwrap()));
    }
    #[test]
    fn latest_build_refresh_failure_preserves_cache_and_success_can_clear_it() {
        let cached = ProjectBuildSummary {
            state: Some("succeeded".into()),
            started_on: Some(10),
            ended_on: Some(20),
            submitted_on: Some(5),
        };
        assert_eq!(
            latest_build_after_refresh(Err("temporary outage".into()), Some(cached.clone())),
            Some(cached)
        );
        assert_eq!(latest_build_after_refresh(Ok(None), None), None);
    }
}
