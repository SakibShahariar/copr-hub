use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const REPOSITORY_DIRECTORY: &str = "/etc/yum.repos.d";
const DNF5_SYSTEM_STATE_DIRECTORY: &str = "/usr/lib/sysimage/libdnf5";
const DNF5_SYSTEM_STATE_FILES: &[&str] = &[
    "environments.toml",
    "groups.toml",
    "modules.toml",
    "nevras.toml",
    "packages.toml",
    "system.toml",
];
const DNF5_SYSTEM_STATE_MODE: u32 = 0o644;
const DNF_EXECUTABLE: &str = "/usr/bin/dnf";
const MAX_COMMAND_DETAILS_CHARS: usize = 1200;
const QUERY_COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const PRIVILEGED_COMMAND_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const INSTALLED_COPR_QUERY_FORMAT: &str = "%{name}\t%{evr}\t%{from_repo}\\n";
const PACKAGE_UPDATES_QUERY_FORMAT: &str = "%{name}\t%{evr}\t%{repoid}\\n";
const INSTALLED_ORIGINS_QUERY_FORMAT: &str = "%{name}|%{from_repo}\\n";

fn system_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.env("LC_ALL", "C");
    for variable in ["GTK_PATH", "GTK_MODULES", "GTK_THEME", "GDK_BACKEND"] {
        command.env_remove(variable);
    }
    command
}

/// Run a system command with a bounded lifetime while draining both output
/// streams concurrently so a verbose child cannot block on a full pipe.
fn concise_system_error(message: &str, error: impl std::fmt::Display) -> String {
    eprintln!("{message}: {error}");
    message.to_string()
}

pub type CancelHandle = Arc<AtomicBool>;

pub const METADATA_REFRESH_HINT: &str = "Refresh DNF metadata and retry";
const MAX_COMMAND_STDOUT_BYTES: usize = 1024 * 1024;
const MAX_COMMAND_STDERR_BYTES: usize = 512 * 1024;

fn read_bounded(mut reader: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut output = Vec::with_capacity(limit.min(8192));
    let mut buffer = [0u8; 8192];
    let mut truncated = false;
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let remaining = limit.saturating_sub(output.len());
        output.extend_from_slice(&buffer[..count.min(remaining)]);
        truncated |= count > remaining;
    }
    if truncated {
        output.extend_from_slice(
            format!("\n[command output truncated after {limit} bytes]\n").as_bytes(),
        );
    }
    Ok(output)
}

pub fn new_cancel_handle() -> CancelHandle {
    Arc::new(AtomicBool::new(false))
}

static NO_CANCEL: AtomicBool = AtomicBool::new(false);

fn output_with_timeout_cancellable(
    command: &mut Command,
    timeout: Duration,
    cancel: &AtomicBool,
) -> std::io::Result<Output> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().expect("stdout was configured as piped");
    let stderr = child.stderr.take().expect("stderr was configured as piped");
    let stdout_reader = thread::spawn(move || read_bounded(stdout, MAX_COMMAND_STDOUT_BYTES));
    let stderr_reader = thread::spawn(move || read_bounded(stderr, MAX_COMMAND_STDERR_BYTES));
    let started = Instant::now();

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "Operation cancelled by the user",
            ));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => {
                thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("Command exceeded its {timeout:?} timeout"),
                ));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    };

    // A child may exit while a descendant still holds an inherited output
    // pipe open. Bound reader completion by the same deadline as the process.
    while !stdout_reader.is_finished() || !stderr_reader.is_finished() {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "Operation cancelled by the user",
            ));
        }
        if started.elapsed() >= timeout {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("Command output exceeded its {timeout:?} timeout"),
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }

    let stdout = stdout_reader
        .join()
        .map_err(|_| std::io::Error::other("The command stdout reader failed"))??;
    let stderr = stderr_reader
        .join()
        .map_err(|_| std::io::Error::other("The command stderr reader failed"))??;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn output_with_timeout(command: &mut Command, timeout: Duration) -> std::io::Result<Output> {
    output_with_timeout_cancellable(command, timeout, &NO_CANCEL)
}

/// Read the major Fedora release from a parsed /etc/os-release file.
pub fn parse_fedora_release(os_release: &str) -> Option<u32> {
    let mut is_fedora = false;
    let mut version_id = None;

    for line in os_release.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'');
        match key.trim() {
            "ID" => is_fedora = value.eq_ignore_ascii_case("fedora"),
            "VERSION_ID" => version_id = Some(value.to_string()),
            _ => {}
        }
    }

    if !is_fedora {
        return None;
    }

    version_id?.split('.').next()?.parse().ok()
}

pub fn current_fedora_release() -> Option<u32> {
    static RELEASE: OnceLock<Option<u32>> = OnceLock::new();
    *RELEASE.get_or_init(|| {
        fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|contents| parse_fedora_release(&contents))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoprRepository {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub file: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct CoprRepositoryScan {
    pub repositories: Vec<CoprRepository>,
    pub unreadable_files: Vec<PathBuf>,
}

fn read_repository_file(path: &Path, unreadable_files: &mut Vec<PathBuf>) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(contents) => Some(contents),
        Err(_) => {
            unreadable_files.push(path.to_path_buf());
            None
        }
    }
}

pub fn scan_copr_repositories() -> Result<CoprRepositoryScan, String> {
    let directory = Path::new(REPOSITORY_DIRECTORY);
    let directory_entries = fs::read_dir(directory)
        .map_err(|error| format!("Could not read {}: {error}", directory.display()))?;
    let mut repositories = Vec::new();
    let mut unreadable_files = Vec::new();
    let mut entries = Vec::new();
    for entry in directory_entries {
        match entry {
            Ok(entry) => entries.push(entry),
            Err(error) => {
                eprintln!(
                    "Could not inspect an entry in {}: {error}",
                    directory.display()
                );
                unreadable_files.push(directory.to_path_buf());
            }
        }
    }
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("repo") {
            continue;
        }
        if let Some(contents) = read_repository_file(&path, &mut unreadable_files) {
            repositories.extend(parse_copr_repositories(&contents, &path));
        }
    }
    let mut overrides = HashMap::new();
    let override_directory = Path::new("/etc/dnf/repos.override.d");
    match fs::read_dir(override_directory) {
        Ok(directory_entries) => {
            let mut entries = Vec::new();
            for entry in directory_entries {
                match entry {
                    Ok(entry) => entries.push(entry),
                    Err(error) => {
                        eprintln!(
                            "Could not inspect an entry in {}: {error}",
                            override_directory.display()
                        );
                        unreadable_files.push(override_directory.to_path_buf());
                    }
                }
            }
            entries.sort_by_key(|entry| entry.path());
            for entry in entries {
                let path = entry.path();
                if path.extension().and_then(|extension| extension.to_str()) != Some("repo") {
                    continue;
                }
                if let Some(contents) = read_repository_file(&path, &mut unreadable_files) {
                    overrides.extend(parse_enabled_overrides(&contents));
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            eprintln!("Could not read {}: {error}", override_directory.display());
            unreadable_files.push(override_directory.to_path_buf());
        }
    }
    for repository in &mut repositories {
        if let Some(enabled) = overrides.get(&repository.id) {
            repository.enabled = *enabled;
        }
    }
    repositories.sort_by(|left, right| left.id.cmp(&right.id));
    unreadable_files.sort();
    unreadable_files.dedup();
    Ok(CoprRepositoryScan {
        repositories,
        unreadable_files,
    })
}

fn strip_repo_inline_comment(value: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    let mut previous = None;

    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
            previous = Some(character);
            continue;
        }
        if quote.is_some() && character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(delimiter) = quote {
            if character == delimiter {
                quote = None;
            }
        } else if matches!(character, '"' | '\'') {
            quote = Some(character);
        } else if matches!(character, '#' | ';') && previous.is_none_or(char::is_whitespace) {
            return value[..index].trim_end();
        }
        previous = Some(character);
    }

    value
}

fn parse_enabled_value(value: &str) -> bool {
    !matches!(
        strip_repo_inline_comment(value)
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "no" | "off"
    )
}

fn parse_enabled_overrides(contents: &str) -> HashMap<String, bool> {
    let mut overrides = HashMap::new();
    let mut current_id: Option<String> = None;

    for line in contents.lines() {
        let line = strip_repo_inline_comment(line.trim()).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let id = &line[1..line.len() - 1];
            current_id = if id.starts_with("copr:") && is_safe_repository_id(id) {
                Some(id.to_string())
            } else {
                None
            };
            continue;
        }

        if let (Some(id), Some((key, value))) = (current_id.as_ref(), line.split_once('=')) {
            if key.trim().eq_ignore_ascii_case("enabled") {
                overrides.insert(id.clone(), parse_enabled_value(value));
            }
        }
    }

    overrides
}

fn parse_copr_repositories(contents: &str, path: &Path) -> Vec<CoprRepository> {
    let mut repositories = Vec::new();
    let mut current_id: Option<String> = None;
    let mut current_name = String::new();
    let mut current_enabled = true;

    let flush = |repositories: &mut Vec<CoprRepository>,
                 id: &mut Option<String>,
                 name: &mut String,
                 enabled: &mut bool| {
        if let Some(id) = id.take() {
            repositories.push(CoprRepository {
                id,
                name: if name.trim().is_empty() {
                    "COPR repository".to_string()
                } else {
                    name.trim().to_string()
                },
                enabled: *enabled,
                file: path.to_path_buf(),
            });
        }
        name.clear();
        *enabled = true;
    };

    for line in contents.lines() {
        let line = strip_repo_inline_comment(line.trim()).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush(
                &mut repositories,
                &mut current_id,
                &mut current_name,
                &mut current_enabled,
            );
            let id = &line[1..line.len() - 1];
            if id.starts_with("copr:") && is_safe_repository_id(id) {
                current_id = Some(id.to_string());
            }
            continue;
        }

        if current_id.is_none() {
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                key if key.trim().eq_ignore_ascii_case("name") => {
                    current_name = value.trim().to_string()
                }
                key if key.trim().eq_ignore_ascii_case("enabled") => {
                    current_enabled = parse_enabled_value(value);
                }
                _ => {}
            }
        }
    }

    flush(
        &mut repositories,
        &mut current_id,
        &mut current_name,
        &mut current_enabled,
    );
    repositories
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledCoprPackage {
    pub name: String,
    pub version: String,
    pub repository: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailablePackageUpdate {
    pub name: String,
    pub version: String,
    pub repository: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageDependencyImpact {
    pub requirements: Vec<String>,
    pub requirements_total: usize,
    pub required_by: Vec<String>,
    pub required_by_total: usize,
}

/// Whether the DNF5 package-state file has the ownership and permissions
/// expected by the Fedora DNF5 package, and is a safe repair candidate.
fn dnf5_state_metadata() -> Result<(Vec<(PathBuf, fs::Metadata)>, fs::Metadata), String> {
    let directory = Path::new(DNF5_SYSTEM_STATE_DIRECTORY);
    let directory_metadata = fs::symlink_metadata(directory).map_err(|error| {
        concise_system_error("Could not inspect the DNF5 state directory", error)
    })?;
    let mut files = Vec::new();

    for name in DNF5_SYSTEM_STATE_FILES {
        let path = directory.join(name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) => files.push((path, metadata)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect DNF5 state file {}: {error}",
                    path.display()
                ));
            }
        }
    }

    if files.is_empty() {
        return Err("No known DNF5 system-state TOML files were found.".to_string());
    }

    Ok((files, directory_metadata))
}

fn dnf5_state_files_have_single_links(files: &[(PathBuf, fs::Metadata)]) -> bool {
    files.iter().all(|(_, file)| file.nlink() == 1)
}

fn dnf5_state_files_are_safe(files: &[(PathBuf, fs::Metadata)], directory: &fs::Metadata) -> bool {
    directory.uid() == 0
        && directory.file_type().is_dir()
        && directory.mode() & 0o022 == 0
        && files
            .iter()
            .all(|(_, file)| file.uid() == 0 && file.file_type().is_file())
        && dnf5_state_files_have_single_links(files)
}

fn dnf5_state_error_is_permission_related(error: &str) -> bool {
    error.contains(DNF5_SYSTEM_STATE_DIRECTORY)
        && error.contains("error opening file")
        && DNF5_SYSTEM_STATE_FILES
            .iter()
            .any(|name| error.contains(&format!("{DNF5_SYSTEM_STATE_DIRECTORY}/{name}")))
}

/// Whether a DNF failure is specifically caused by restrictive permissions on
/// a known state file and the complete state-file set is safe to repair.
pub fn dnf5_system_state_permission_repair_available(error: &str) -> bool {
    // Show the repair action when DNF identifies a known system-state file.
    // The repair operation performs the ownership and directory safety checks
    // before requesting authorization or changing any permissions.
    dnf5_state_error_is_permission_related(error)
}

/// Restore readable permissions on all known DNF5 state TOML files. The paths
/// are fixed, and every existing target must be a root-owned regular file in
/// the root-owned, non-writable DNF5 state directory before pkexec is invoked.
pub fn repair_dnf5_system_state_permissions() -> Result<(), String> {
    let (files, directory) = dnf5_state_metadata()?;
    if !dnf5_state_files_are_safe(&files, &directory) {
        return Err(
            "For safety, Copr Hub will not change DNF5 state files because their ownership or directory permissions are unexpected."
                .to_string(),
        );
    }

    if files
        .iter()
        .all(|(_, file)| file.mode() & 0o7777 == DNF5_SYSTEM_STATE_MODE)
    {
        return Ok(());
    }

    let mut command = system_command("pkexec");
    command.arg("/usr/bin/chmod").arg("0644").arg("--");
    for (path, _) in &files {
        command.arg(path);
    }
    let output =
        output_with_timeout(&mut command, PRIVILEGED_COMMAND_TIMEOUT).map_err(|error| {
            concise_system_error("Could not complete the privileged permission repair", error)
        })?;

    if !output.status.success() {
        return Err(format!(
            "Could not repair DNF5 system-state permissions: {}",
            command_failure_details(
                &String::from_utf8_lossy(&output.stderr),
                &String::from_utf8_lossy(&output.stdout),
                "Administrator authorization was cancelled or the permission change failed.",
            )
        ));
    }

    let (repaired_files, repaired_directory) = dnf5_state_metadata()?;
    if !dnf5_state_files_are_safe(&repaired_files, &repaired_directory)
        || repaired_files
            .iter()
            .any(|(_, file)| file.mode() & 0o7777 != DNF5_SYSTEM_STATE_MODE)
    {
        return Err(
            "One or more DNF5 state files did not have the expected root-owned 0644 mode after repair."
                .to_string(),
        );
    }

    Ok(())
}

pub fn list_installed_copr_packages() -> Result<Vec<InstalledCoprPackage>, String> {
    let output = output_with_timeout(
        system_command("dnf").args([
            "repoquery",
            "--installed",
            "--queryformat",
            INSTALLED_COPR_QUERY_FORMAT,
        ]),
        QUERY_COMMAND_TIMEOUT,
    )
    .map_err(|error| {
        concise_system_error("Could not complete the DNF installed-package query", error)
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(format!(
            "DNF could not query installed packages. {}",
            command_failure_details(&stderr, "", "Check that DNF5 is installed and try again.")
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut packages = parse_installed_copr_packages(&stdout);
    packages.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(packages)
}

/// Query enabled repositories for upgrade candidates. DNF handles RPM EVR
/// ordering and repository policy; callers should only display returned candidates.
pub fn list_package_updates() -> Result<Vec<AvailablePackageUpdate>, String> {
    let output = output_with_timeout(
        system_command("dnf").args([
            "repoquery",
            "--upgrades",
            "--queryformat",
            PACKAGE_UPDATES_QUERY_FORMAT,
        ]),
        QUERY_COMMAND_TIMEOUT,
    )
    .map_err(|error| concise_system_error("Could not complete the DNF update query", error))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(format!(
            "DNF could not check available package updates. {}",
            command_failure_details(
                &stderr,
                "",
                "Check enabled repositories and connectivity, then try again."
            )
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut updates = parse_package_updates(&stdout);
    updates.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.repository.cmp(&right.repository))
            .then_with(|| left.version.cmp(&right.version))
    });
    Ok(updates)
}

fn parse_package_updates(output: &str) -> Vec<AvailablePackageUpdate> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let name = fields.next()?.trim();
            let version = fields.next()?.trim();
            let repository = fields.next()?.trim();
            if !is_valid_package_name(name) || version.is_empty() || repository.is_empty() {
                return None;
            }
            Some(AvailablePackageUpdate {
                name: name.to_string(),
                version: version.to_string(),
                repository: repository.to_string(),
            })
        })
        .collect()
}

/// Inspect the local RPM database only. No repository refresh or network request
/// is made, so this view remains useful offline.
pub fn inspect_package_dependency_impact(
    package_name: &str,
) -> Result<PackageDependencyImpact, String> {
    if !is_valid_package_name(package_name) {
        return Err("The package name contains unsupported characters.".to_string());
    }

    let requirements = run_rpm_query(&["-q", "--requires", package_name])?;
    let reverse_output = run_rpm_query_allow_empty(&["-q", "--whatrequires", package_name])?;
    let (requirements, requirements_total) = bounded_lines(&requirements);
    let (required_by, required_by_total) = bounded_lines(&reverse_output);
    Ok(PackageDependencyImpact {
        requirements,
        requirements_total,
        required_by,
        required_by_total,
    })
}

fn run_rpm_query(arguments: &[&str]) -> Result<String, String> {
    let output = output_with_timeout(system_command("rpm").args(arguments), QUERY_COMMAND_TIMEOUT)
        .map_err(|error| {
            concise_system_error("Could not complete the RPM dependency query", error)
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(format!(
            "RPM dependency query failed. {}",
            command_failure_details(
                &stderr,
                "",
                "Check that the RPM database is available, then try again."
            )
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_rpm_query_allow_empty(arguments: &[&str]) -> Result<String, String> {
    let output = output_with_timeout(system_command("rpm").args(arguments), QUERY_COMMAND_TIMEOUT)
        .map_err(|error| {
            concise_system_error("Could not complete the RPM reverse-dependency query", error)
        })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let combined = format!("{stdout} {stderr}").to_ascii_lowercase();
    if combined.contains("no package requires") || combined.contains("no package provides") {
        return Ok(String::new());
    }
    Err(format!(
        "RPM reverse-dependency query failed. {}",
        command_failure_details(
            &stderr,
            &stdout,
            "Check that the RPM database is available, then try again."
        )
    ))
}

fn bounded_lines(output: &str) -> (Vec<String>, usize) {
    let mut lines = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let visible = lines
        .by_ref()
        .take(100)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let total = visible.len() + lines.count();
    (visible, total)
}

fn is_valid_package_name(package_name: &str) -> bool {
    package_name
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_alphanumeric())
        && package_name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "+._-".contains(character))
}

fn parse_installed_copr_packages(output: &str) -> Vec<InstalledCoprPackage> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let name = fields.next()?.trim();
            let version = fields.next()?.trim();
            let repository = fields.next()?.trim();
            if name.is_empty() || version.is_empty() || repository.is_empty() {
                return None;
            }
            if !repository.to_ascii_lowercase().starts_with("copr:") {
                return None;
            }
            Some(InstalledCoprPackage {
                name: name.to_string(),
                version: version.to_string(),
                repository: repository.to_string(),
            })
        })
        .collect()
}

fn is_valid_copr_repository_id(repository_id: &str) -> bool {
    repository_id
        .strip_prefix("copr:")
        .is_some_and(|suffix| !suffix.is_empty())
        && repository_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || ":._-".contains(character))
}

/// Cache installed RPM origins for the current app session so each repository row
/// does not launch a separate DNF query. Refreshing the repository page invalidates it.
type InstalledOrigins = Result<HashMap<String, Vec<String>>, String>;
static INSTALLED_ORIGINS: OnceLock<Mutex<Option<InstalledOrigins>>> = OnceLock::new();

fn lock_installed_origins(
    cache: &Mutex<Option<InstalledOrigins>>,
) -> MutexGuard<'_, Option<InstalledOrigins>> {
    match cache.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            eprintln!("Installed package-origin cache mutex was poisoned; resetting the cache.");
            let mut guard = poisoned.into_inner();
            *guard = None;
            cache.clear_poison();
            guard
        }
    }
}

pub fn invalidate_installed_package_origins() {
    if let Some(cache) = INSTALLED_ORIGINS.get() {
        *lock_installed_origins(cache) = None;
    }
}

/// Populate the installed-origin cache once, before repository rows start
/// querying it. Callers can invoke this from a single blocking task so N rows
/// do not all wait on the same mutex while DNF runs.
pub fn warm_installed_package_origins() {
    let cache = INSTALLED_ORIGINS.get_or_init(|| Mutex::new(None));
    let mut cached = lock_installed_origins(cache);
    if cached.is_none() {
        *cached = Some(query_installed_package_origins());
    }
}

/// Installed RPMs whose recorded source repository matches the supplied COPR ID.
/// DNF metadata can be unavailable offline; callers receive an explicit error.
pub fn installed_packages_from_repository(repository_id: &str) -> Result<Vec<String>, String> {
    if !is_safe_repository_id(repository_id) {
        return Err("Invalid repository ID.".to_string());
    }
    warm_installed_package_origins();
    let cache = INSTALLED_ORIGINS.get_or_init(|| Mutex::new(None));
    let cached = lock_installed_origins(cache);
    match cached.as_ref().expect("cache initialized") {
        Ok(origins) => Ok(origins.get(repository_id).cloned().unwrap_or_default()),
        Err(error) => Err(error.clone()),
    }
}

fn query_installed_package_origins() -> InstalledOrigins {
    let output = output_with_timeout(
        system_command("dnf").args([
            "repoquery",
            "--installed",
            "--queryformat",
            INSTALLED_ORIGINS_QUERY_FORMAT,
        ]),
        QUERY_COMMAND_TIMEOUT,
    )
    .map_err(|error| {
        concise_system_error("Could not complete the DNF installed-origin query", error)
    })?;
    if !output.status.success() {
        return Err(format!(
            "DNF could not inspect installed package origins: {}",
            command_failure_details(
                &String::from_utf8_lossy(&output.stderr),
                "",
                "DNF returned no error details.",
            )
        ));
    }
    Ok(parse_installed_package_origins(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn parse_installed_package_origins(output: &str) -> HashMap<String, Vec<String>> {
    let mut origins: HashMap<String, Vec<String>> = HashMap::new();
    for line in output.lines() {
        let Some((name, origin)) = line.split_once('|') else {
            continue;
        };
        let name = name.trim();
        let origin = origin.trim();
        if is_valid_package_name(name) && is_safe_repository_id(origin) {
            origins
                .entry(origin.to_string())
                .or_default()
                .push(name.to_string());
        }
    }
    for packages in origins.values_mut() {
        packages.sort();
        packages.dedup();
    }
    origins
}

fn is_safe_repository_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+' | b':' | b'@')
        })
}

pub fn copr_project_spec_from_repository_id(repository_id: &str) -> Option<String> {
    let suffix = repository_id.strip_prefix("copr:copr.fedorainfracloud.org:")?;
    let (owner, project) = suffix.split_once(':')?;
    let valid_owner = !owner.is_empty()
        && owner
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "@._-".contains(character));
    let valid_project = !project.is_empty()
        && project
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || ":._-".contains(character));
    (valid_owner && valid_project).then(|| format!("{owner}/{project}"))
}

/// Build a copyable DNF command for a supported standard COPR repository.
pub fn copr_repository_command(repository_id: &str, enable: bool) -> Option<String> {
    let project_spec = copr_project_spec_from_repository_id(repository_id)?;
    let action = if enable { "enable" } else { "disable" };
    Some(format!("dnf copr {action} {project_spec}"))
}

pub fn remove_copr_repository_with_cancel(
    repository_id: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let project_spec = copr_project_spec_from_repository_id(repository_id).ok_or_else(|| {
        "This repository ID is not a supported standard Fedora COPR project; it was left unchanged."
            .to_string()
    })?;

    let output = output_with_timeout_cancellable(
        system_command("pkexec").args([
            DNF_EXECUTABLE,
            "--assumeyes",
            "copr",
            "remove",
            &project_spec,
        ]),
        PRIVILEGED_COMMAND_TIMEOUT,
        cancel,
    )
    .map_err(|error| {
        concise_system_error("Could not complete the privileged DNF removal", error)
    })?;

    if output.status.success() {
        return Ok(());
    }

    let details = command_failure_details(
        &String::from_utf8_lossy(&output.stderr),
        &String::from_utf8_lossy(&output.stdout),
        "Authentication may have been cancelled, or the DNF COPR plugin may be unavailable.",
    );
    Err(format!("DNF could not remove the repository: {details}"))
}

pub fn set_copr_repository_enabled_with_cancel(
    repository_id: &str,
    enabled: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if !is_valid_copr_repository_id(repository_id) {
        return Err("The repository identifier is not a valid COPR repository ID.".to_string());
    }

    let setting = format!(
        "{repository_id}.enabled={}",
        if enabled { "1" } else { "0" }
    );
    let output = output_with_timeout_cancellable(
        system_command("pkexec").args([DNF_EXECUTABLE, "config-manager", "setopt", &setting]),
        PRIVILEGED_COMMAND_TIMEOUT,
        cancel,
    )
    .map_err(|error| {
        concise_system_error(
            "Could not complete the privileged DNF repository change",
            error,
        )
    })?;

    if output.status.success() {
        return Ok(());
    }

    let details = command_failure_details(
        &String::from_utf8_lossy(&output.stderr),
        &String::from_utf8_lossy(&output.stdout),
        "Authentication may have been cancelled, or the DNF config-manager plugin may be unavailable.",
    );
    Err(format!("DNF could not change the repository: {details}"))
}

#[cfg(test)]
pub fn set_package_installed(package_name: &str, install: bool) -> Result<(), String> {
    set_package_installed_with_cancel(package_name, install, &NO_CANCEL)
}

pub fn refresh_dnf_metadata_with_cancel(cancel: &AtomicBool) -> Result<(), String> {
    let output = output_with_timeout_cancellable(
        system_command("pkexec").args([DNF_EXECUTABLE, "makecache"]),
        PRIVILEGED_COMMAND_TIMEOUT,
        cancel,
    )
    .map_err(|error| concise_system_error("Could not complete the DNF metadata refresh", error))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "DNF could not refresh metadata. {}",
        command_failure_details(
            &String::from_utf8_lossy(&output.stderr),
            &String::from_utf8_lossy(&output.stdout),
            "Check network connectivity and repository configuration, then try again.",
        )
    ))
}

pub fn set_package_installed_with_cancel(
    package_name: &str,
    install: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if !is_valid_package_name(package_name) {
        return Err("The package name contains unsupported characters.".to_string());
    }

    let action = if install { "install" } else { "remove" };
    let mut command = system_command("pkexec");
    command.args([DNF_EXECUTABLE, action, "--assumeyes"]);
    if !install {
        // Removing a package should use local metadata when offline instead of
        // attempting a repository refresh. DNF may still fail if its cache is
        // insufficient to resolve the transaction.
        command.arg("--cacheonly");
    }
    let output = output_with_timeout_cancellable(
        command.arg(package_name),
        PRIVILEGED_COMMAND_TIMEOUT,
        cancel,
    )
    .map_err(|error| {
        concise_system_error(
            "Could not complete the privileged DNF package operation",
            error,
        )
    })?;

    if output.status.success() {
        return Ok(());
    }

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let combined = format!("{stdout} {stderr}").to_ascii_lowercase();
    let fallback = if !install
        && (combined.contains("cacheonly")
            || combined.contains("metadata")
            || combined.contains("no match for argument")
            || combined.contains("failed to synchronize cache")
            || combined.contains("unable to resolve"))
    {
        "The local DNF cache does not have enough metadata to remove this package. Refresh DNF metadata and retry."
    } else {
        "Authentication may have been cancelled, or DNF could not complete the transaction."
    };
    let details = command_failure_details(&stderr, &stdout, fallback);
    Err(format!("DNF could not {action} {package_name}: {details}"))
}

fn command_failure_details(stderr: &str, stdout: &str, fallback: &str) -> String {
    let mut details = Vec::new();
    if !stderr.trim().is_empty() {
        details.push(format!("Error: {}", stderr.trim()));
    }
    if !stdout.trim().is_empty() {
        details.push(format!("Output: {}", stdout.trim()));
    }
    if !details.is_empty() {
        let joined = details.join("\n");
        let mut bounded: String = joined.chars().take(MAX_COMMAND_DETAILS_CHARS).collect();
        if joined.chars().count() > MAX_COMMAND_DETAILS_CHARS {
            bounded.push_str("… (output truncated)");
        }
        eprintln!("Command failed:\n{bounded}");
    }
    fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(unix)]
    #[test]
    fn timed_command_captures_both_streams_and_exit_status() {
        let mut command = Command::new("sh");
        command.args(["-c", "printf stdout; printf stderr >&2; exit 23"]);
        let output = output_with_timeout(&mut command, Duration::from_secs(2)).unwrap();

        assert_eq!(output.status.code(), Some(23));
        assert_eq!(output.stdout, b"stdout");
        assert_eq!(output.stderr, b"stderr");
    }

    #[cfg(unix)]
    #[test]
    fn timed_command_kills_a_child_that_exceeds_its_deadline() {
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 2"]);
        let started = Instant::now();
        let error = output_with_timeout(&mut command, Duration::from_millis(100)).unwrap_err();

        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[cfg(unix)]
    #[test]
    fn timed_command_does_not_wait_for_descendants_holding_output_pipes() {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 2 & exit 0"]);
        let started = Instant::now();
        let error = output_with_timeout(&mut command, Duration::from_millis(100)).unwrap_err();

        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn dnf5_state_permission_error_matches_any_known_state_file() {
        for name in DNF5_SYSTEM_STATE_FILES {
            let error = format!(
                "Loading system state TOML file failed: toml::parse: error opening file \"{DNF5_SYSTEM_STATE_DIRECTORY}/{name}\""
            );
            assert!(dnf5_state_error_is_permission_related(&error), "{name}");
        }
        assert!(!dnf5_state_error_is_permission_related(
            "toml::parse: error opening file \"/etc/dnf/other.toml\""
        ));
        assert!(!dnf5_state_error_is_permission_related(
            "packages.toml: invalid TOML syntax"
        ));
        assert_eq!(
            DNF5_SYSTEM_STATE_FILES,
            &[
                "environments.toml",
                "groups.toml",
                "modules.toml",
                "nevras.toml",
                "packages.toml",
                "system.toml",
            ]
        );
    }

    #[test]
    fn poisoned_installed_origin_cache_is_reset_and_reusable() {
        let cache = std::sync::Arc::new(Mutex::new(Some(Ok(HashMap::from([(
            "copr:copr.fedorainfracloud.org:alice:demo".to_string(),
            vec!["demo".to_string()],
        )])))));
        let poisoner = cache.clone();
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.lock().unwrap();
            panic!("simulate a panic while the cache lock is held");
        })
        .join();

        assert!(cache.is_poisoned());
        let guard = lock_installed_origins(&cache);
        assert!(guard.is_none());
        drop(guard);
        assert!(!cache.is_poisoned());
    }

    #[test]
    fn dnf5_state_repair_rejects_hard_linked_files() {
        let directory =
            std::env::temp_dir().join(format!("copr-hub-dnf5-hardlink-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let original = directory.join("packages.toml");
        let alias = directory.join("packages-alias.toml");
        fs::write(&original, b"state").unwrap();

        let single_link = fs::metadata(&original).unwrap();
        assert!(dnf5_state_files_have_single_links(&[(
            original.clone(),
            single_link
        )]));

        fs::hard_link(&original, &alias).unwrap();
        let linked = fs::metadata(&original).unwrap();
        assert!(!dnf5_state_files_have_single_links(&[(original, linked)]));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn privileged_dnf_operations_use_the_system_binary_path() {
        assert_eq!(DNF_EXECUTABLE, "/usr/bin/dnf");
        assert!(Path::new(DNF_EXECUTABLE).is_absolute());
    }

    #[test]
    fn command_failure_details_hide_raw_output_from_users() {
        let details =
            command_failure_details(" permission denied ", "transaction failed", "fallback");
        assert_eq!(details, "fallback");
        assert!(!details.contains("permission denied"));
        assert!(!details.contains("transaction failed"));
    }

    #[test]
    fn command_failure_details_use_fallback_when_streams_are_empty() {
        assert_eq!(
            command_failure_details("  ", "\n", "Authentication was cancelled."),
            "Authentication was cancelled."
        );
    }

    #[test]
    fn converts_only_standard_fedora_copr_ids_to_project_specs() {
        assert_eq!(
            copr_project_spec_from_repository_id("copr:copr.fedorainfracloud.org:alice:demo"),
            Some("alice/demo".to_string())
        );
        assert_eq!(
            copr_project_spec_from_repository_id(
                "copr:copr.fedorainfracloud.org:@team:demo:custom"
            ),
            Some("@team/demo:custom".to_string())
        );
        assert_eq!(
            copr_project_spec_from_repository_id("copr:other.example:alice:demo"),
            None
        );
        assert_eq!(
            copr_project_spec_from_repository_id("copr:copr.fedorainfracloud.org:alice:../unsafe"),
            None
        );
        assert_eq!(copr_project_spec_from_repository_id("fedora"), None);
    }

    #[test]
    fn validates_copr_repository_ids_before_invoking_privileged_commands() {
        assert!(is_valid_copr_repository_id(
            "copr:copr.fedorainfracloud.org:alice:demo"
        ));
        assert!(!is_valid_copr_repository_id("fedora"));
        assert!(!is_valid_copr_repository_id("copr:"));
        assert!(!is_valid_copr_repository_id("copr:demo;touch /tmp/bad"));
        assert!(!is_valid_copr_repository_id("copr:demo/../../bad"));
    }

    #[test]
    fn rejects_package_names_with_option_or_shell_characters() {
        assert!(set_package_installed("--assumeyes", true).is_err());
        assert!(set_package_installed("demo;touch /tmp/bad", true).is_err());
    }

    #[test]
    fn unreadable_repository_files_are_reported_without_failing_the_scan() {
        let path = std::env::temp_dir().join(format!(
            "copr-hub-unreadable-repo-{}-{}.repo",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut unreadable = Vec::new();

        assert!(read_repository_file(&path, &mut unreadable).is_none());
        assert_eq!(unreadable, vec![path]);
    }

    #[test]
    fn repository_parser_strips_inline_comments_but_preserves_quoted_markers() {
        let contents = r#"
[copr:copr.fedorainfracloud.org:alice:demo] # section comment
name=Theme # trailing comment
enabled=0 ; disabled comment

[copr:copr.fedorainfracloud.org:alice:hash]
name=C# Tools
enabled=1 # enabled comment

[copr:copr.fedorainfracloud.org:alice:quoted]
name="Theme #1" # trailing comment
enabled="false # literal"
"#;
        let repositories = parse_copr_repositories(contents, Path::new("/tmp/test.repo"));
        assert_eq!(repositories.len(), 3);
        assert_eq!(repositories[0].name, "Theme");
        assert!(!repositories[0].enabled);
        assert_eq!(repositories[1].name, "C# Tools");
        assert!(repositories[1].enabled);
        assert_eq!(repositories[2].name, r#""Theme #1""#);
        assert!(repositories[2].enabled);
    }

    #[test]
    fn repository_overrides_reject_unsafe_ids_and_accept_at_owners() {
        let contents = r#"
[copr:copr.fedorainfracloud.org:@team:demo]
enabled=0
[copr:copr.fedorainfracloud.org:alice:bad project]
enabled=0
[copr:copr.fedorainfracloud.org:alice:demo;touch]
enabled=0
"#;
        let overrides = parse_enabled_overrides(contents);
        assert_eq!(
            overrides.get("copr:copr.fedorainfracloud.org:@team:demo"),
            Some(&false)
        );
        assert_eq!(overrides.len(), 1);
        assert!(is_safe_repository_id(
            "copr:copr.fedorainfracloud.org:@team:demo"
        ));
        assert!(
            copr_project_spec_from_repository_id("copr:copr.fedorainfracloud.org:@team:demo")
                .is_some()
        );
    }

    #[test]
    fn parses_dnf5_repository_enabled_overrides() {
        let contents = r#"
[copr:copr.fedorainfracloud.org:alice:demo]
enabled=0
[fedora]
enabled=1
"#;
        let overrides = parse_enabled_overrides(contents);
        assert_eq!(
            overrides.get("copr:copr.fedorainfracloud.org:alice:demo"),
            Some(&false)
        );
        assert!(!overrides.contains_key("fedora"));
    }

    #[test]
    fn parses_common_boolean_spellings_case_insensitively() {
        for value in ["0", "false", "FALSE", "False", "no", "NO", "off", "OFF"] {
            assert!(
                !parse_enabled_value(value),
                "{value} should disable a repository"
            );
        }
        for value in ["1", "true", "TRUE", "yes", "on", "unexpected"] {
            assert!(parse_enabled_value(value), "{value} should remain enabled");
        }
    }

    #[test]
    fn repository_option_names_are_case_insensitive() {
        let contents = "[copr:copr.fedorainfracloud.org:alice:demo]\nNAME=Demo\nENABLED=OFF\n";
        let repositories = parse_copr_repositories(contents, Path::new("/tmp/test.repo"));
        assert_eq!(repositories.len(), 1);
        assert_eq!(repositories[0].name, "Demo");
        assert!(!repositories[0].enabled);

        let overrides = parse_enabled_overrides(contents);
        assert_eq!(
            overrides.get("copr:copr.fedorainfracloud.org:alice:demo"),
            Some(&false)
        );
    }

    #[test]
    fn repository_files_and_overrides_share_boolean_parsing() {
        let contents = "[copr:copr.fedorainfracloud.org:alice:demo]\nenabled=FALSE\n";
        let repositories = parse_copr_repositories(contents, Path::new("/tmp/test.repo"));
        assert_eq!(repositories.len(), 1);
        assert!(!repositories[0].enabled);

        let overrides = parse_enabled_overrides(contents);
        assert_eq!(
            overrides.get("copr:copr.fedorainfracloud.org:alice:demo"),
            Some(&false)
        );
    }

    #[test]
    fn parses_update_candidates_and_ignores_malformed_rows() {
        let output = "demo\t2.0-1.fc44\tcopr:alice:demo\nbase\t3.0-1.fc44\tfedora\nmissing-version\t\tfedora\n--bad\t1.0\tfedora\n";
        let updates = parse_package_updates(output);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "demo");
        assert_eq!(updates[0].version, "2.0-1.fc44");
        assert_eq!(updates[1].name, "base");
        assert_eq!(updates[1].repository, "fedora");
    }

    #[test]
    fn dependency_output_is_trimmed_and_bounded() {
        let output = (0..105)
            .map(|index| format!(" capability-{index} "))
            .collect::<Vec<_>>()
            .join("\n");
        let (lines, total) = bounded_lines(&output);
        assert_eq!(lines.len(), 100);
        assert_eq!(total, 105);
        assert_eq!(lines[0], "capability-0");
        assert_eq!(lines[99], "capability-99");
    }

    #[test]
    fn dependency_output_of_exactly_one_hundred_entries_is_not_marked_truncated() {
        let output = (0..100)
            .map(|index| format!("capability-{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (lines, total) = bounded_lines(&output);
        assert_eq!(lines.len(), 100);
        assert_eq!(total, 100);
    }

    #[test]
    fn package_name_validation_rejects_options_and_shell_syntax() {
        assert!(is_valid_package_name("gtk4"));
        assert!(is_valid_package_name("python3.13"));
        assert!(!is_valid_package_name("--requires"));
        assert!(!is_valid_package_name("demo;touch"));
        assert!(!is_valid_package_name(""));
    }

    #[test]
    fn filters_installed_packages_to_copr_sources() {
        let output = "demo\t1.2-1.fc44\tcopr:copr.fedorainfracloud.org:alice:demo\nbase\t2.0-1.fc44\tfedora\nfalse-positive\t1.0-1\tnotcopr:example\n";
        let packages = parse_installed_copr_packages(output);
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "demo");
        assert_eq!(packages[0].version, "1.2-1.fc44");
    }

    #[test]
    fn ignores_malformed_installed_package_rows() {
        let output = "missing-version\t\tcopr:copr.fedorainfracloud.org:alice:demo\nmissing-repo\t1.0-1\t\nmissing-columns\nvalid\t1.0-1\tcopr:copr.fedorainfracloud.org:alice:demo\n";
        let packages = parse_installed_copr_packages(output);
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "valid");
    }

    #[test]
    fn dnf_query_formats_explicitly_terminate_each_result_row() {
        assert!(INSTALLED_COPR_QUERY_FORMAT.ends_with("\\n"));
        assert!(PACKAGE_UPDATES_QUERY_FORMAT.ends_with("\\n"));
        assert!(INSTALLED_ORIGINS_QUERY_FORMAT.ends_with("\\n"));
    }

    #[test]
    fn parses_dnf5_installed_origins_as_separate_rows() {
        let output = concat!(
            "gowall|copr:copr.fedorainfracloud.org:achno:gowall\n",
            "gowall-cli|copr:copr.fedorainfracloud.org:achno:gowall\n",
            "fedora-package|fedora\n",
            "gowall|copr:copr.fedorainfracloud.org:achno:gowall\n",
            "malformed-row\n",
            "--invalid|copr:copr.fedorainfracloud.org:achno:gowall\n",
        );

        let origins = parse_installed_package_origins(output);
        assert_eq!(
            origins.get("copr:copr.fedorainfracloud.org:achno:gowall"),
            Some(&vec!["gowall".to_string(), "gowall-cli".to_string()])
        );
        assert_eq!(
            origins.get("fedora"),
            Some(&vec!["fedora-package".to_string()])
        );
    }

    #[test]
    fn installed_origin_parser_returns_empty_map_for_empty_output() {
        assert!(parse_installed_package_origins("").is_empty());
    }

    #[test]
    fn builds_copyable_commands_only_for_standard_copr_repositories() {
        let id = "copr:copr.fedorainfracloud.org:alice:demo";
        assert_eq!(
            copr_repository_command(id, true).as_deref(),
            Some("dnf copr enable alice/demo")
        );
        assert_eq!(
            copr_repository_command(id, false).as_deref(),
            Some("dnf copr disable alice/demo")
        );
        assert_eq!(
            copr_repository_command("copr:example:alice:demo", true),
            None
        );
    }

    #[test]
    fn parses_enabled_and_disabled_copr_sections() {
        let contents = r#"
[copr:copr.fedorainfracloud.org:alice:editor]
name=Alice's Editor
enabled=1

[fedora]
name=Fedora
enabled=1

[copr:copr.fedorainfracloud.org:bob:theme]
name=Bob's Theme
enabled=0
"#;

        let repositories = parse_copr_repositories(contents, Path::new("/tmp/test.repo"));
        assert_eq!(repositories.len(), 2);
        assert_eq!(
            repositories[0].id,
            "copr:copr.fedorainfracloud.org:alice:editor"
        );
        assert!(repositories[0].enabled);
        assert_eq!(repositories[0].name, "Alice's Editor");
        assert!(!repositories[1].enabled);
        assert_eq!(repositories[1].name, "Bob's Theme");
    }

    #[test]
    fn defaults_repository_to_enabled_when_key_is_missing() {
        let contents = "[copr:copr.fedorainfracloud.org:alice:demo]\nname=Demo\n";
        let repositories = parse_copr_repositories(contents, Path::new("/tmp/test.repo"));
        assert_eq!(repositories.len(), 1);
        assert!(repositories[0].enabled);
    }

    #[test]
    fn ignores_non_copr_sections() {
        let contents = "[fedora]\nname=Fedora\n[copr:example:owner:project]\nname=Project\n";
        let repositories = parse_copr_repositories(contents, Path::new("/tmp/test.repo"));
        assert_eq!(repositories.len(), 1);
        assert_eq!(repositories[0].name, "Project");
    }

    #[test]
    fn detects_only_a_valid_fedora_release_from_os_release() {
        assert_eq!(
            parse_fedora_release("NAME=Fedora Linux\nID=fedora\nVERSION_ID=44\n"),
            Some(44)
        );
        assert_eq!(
            parse_fedora_release("ID=fedora\nVERSION_ID=44.2026\n"),
            Some(44)
        );
        assert_eq!(parse_fedora_release("ID=nobara\nVERSION_ID=44\n"), None);
        assert_eq!(
            parse_fedora_release("ID=fedora\nVERSION_ID=rawhide\n"),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn system_command_runs_fake_dnf_rpm_and_pkexec_with_safe_environment() {
        use std::os::unix::fs::PermissionsExt;

        let directory = std::env::temp_dir().join(format!(
            "copr-hub-fake-system-command-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&directory).unwrap();

        for program in ["dnf", "rpm", "pkexec"] {
            let executable = directory.join(program);
            let staged = directory.join(format!("{program}.staged"));
            fs::write(
                &staged,
                "#!/bin/sh\nprintf '%s|%s|%s' \"$LC_ALL\" \"$HTTP_PROXY\" \"$1\"\nprintf 'simulated command failure' >&2\nexit 23\n",
            )
            .unwrap();
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).unwrap();
            // Replace the directory entry with a fresh inode so a stale or
            // still-open executable from another run cannot cause ETXTBSY.
            fs::rename(&staged, &executable).unwrap();

            let mut command = system_command(&executable);
            command
                .env("HTTP_PROXY", "http://proxy.example:8080")
                .arg("probe");
            // A just-renamed executable can still report ETXTBSY on spawn
            // while the filesystem settles; retry briefly instead of
            // failing the suite spuriously.
            let mut attempts = 0;
            let output = loop {
                attempts += 1;
                match command.output() {
                    Ok(output) => break output,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::ExecutableFileBusy
                            && attempts < 10 =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(error) => panic!("failed to run {program}: {error}"),
                }
            };

            assert_eq!(output.status.code(), Some(23), "{program}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "C|http://proxy.example:8080|probe",
                "{program}"
            );
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                "simulated command failure",
                "{program}"
            );
        }

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn cancellable_command_stops_when_requested() {
        use super::{new_cancel_handle, output_with_timeout_cancellable};
        let cancel = new_cancel_handle();
        let flag = cancel.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            flag.store(true, Ordering::Relaxed);
        });
        let result = output_with_timeout_cancellable(
            system_command("sh").args(["-c", "sleep 5"]),
            Duration::from_secs(10),
            &cancel,
        );
        canceller.join().unwrap();
        assert_eq!(
            result.expect_err("cancelled command should fail").kind(),
            std::io::ErrorKind::Interrupted
        );
    }
}

#[cfg(test)]
mod bounded_command_output_tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn command_output_is_capped_and_truncation_is_reported() {
        let output = read_bounded(Cursor::new(vec![b'x'; 32 * 1024]), 1024).unwrap();
        assert!(output.starts_with(&vec![b'x'; 1024]));
        assert!(String::from_utf8_lossy(&output).contains("command output truncated"));
        assert!(output.len() < 1200);
    }
    #[test]
    fn output_at_limit_is_not_marked_truncated() {
        let source = vec![b'x'; 1024];
        assert_eq!(
            read_bounded(Cursor::new(source.clone()), 1024).unwrap(),
            source
        );
    }
}

#[cfg(test)]
mod repository_scan_diagnostics_tests {
    use super::*;

    fn temporary_repo_path(suffix: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "copr-hub-repo-scan-{}-{nonce}-{suffix}.repo",
            std::process::id()
        ))
    }

    #[test]
    fn unreadable_repository_file_is_recorded_without_aborting_the_scan() {
        let path = temporary_repo_path("missing");
        let mut unreadable_files = Vec::new();
        assert!(read_repository_file(&path, &mut unreadable_files).is_none());
        assert_eq!(unreadable_files, vec![path]);
    }

    #[test]
    fn readable_repository_file_does_not_add_a_diagnostic() {
        let path = temporary_repo_path("readable");
        fs::write(&path, "[copr:owner:project]\nenabled=1\n").unwrap();
        let mut unreadable_files = Vec::new();
        let contents = read_repository_file(&path, &mut unreadable_files);
        assert!(contents.is_some());
        assert!(unreadable_files.is_empty());
        let _ = fs::remove_file(path);
    }
}
