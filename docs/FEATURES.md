# Features and behavior

This document describes Copr Hub's detailed functionality. The [README](../README.md) is intentionally kept short as the project landing page.

## Discover projects

- Search COPR's full-text project catalogue by project and package names, owners, and descriptions.
- Sort by **Most relevant** by default. Exact, prefix, and substring project-name matches rank first, followed by owner matches. Results whose matching field COPR does not expose retain server order, protecting possible package-name matches from speculative ranking. Description matches follow those results; typo-tolerant project/owner matches are a last-resort ranking tier.
- Fuzzy ranking only reorders candidates already returned by COPR; it does not expand the server's result set to discover every possible typo variant.
- Switch to COPR order, project name, or owner sorting when preferred. Filter the current results locally by project, owner, or description without repeating the request. Load more appends pages up to 300 results; refine the query to narrow larger result sets. **Most downloaded** checks COPR-reported download totals for up to the first 100 matching projects in the background, caches them for the session, and ranks those candidates with a downloads badge on each row.
- A new search replaces the previous results and shows empty, missing-project and API/network feedback as text. Loading more appends results and keeps the existing rows on failure.
- Show project names, owners, descriptions, and optional homepage links. Open homepage links only when COPR metadata provides an HTTP or HTTPS URL.
- Run blocking network, package-manager and most filesystem work away from the GTK main thread; small configuration reads and writes may still happen synchronously.

## Project and package intelligence

- Inspect package names, build targets, reported build states, and package versions; open a dedicated details window to inspect every target for a package.
- Summarize succeeded, failed, in-progress, and unknown build states by Fedora target (up to five targets).
- Show a package-by-target build matrix with reported target state and package version; missing package/target combinations are marked explicitly instead of being treated as failures.
- Show a chronological timeline of up to 20 recent project build records, including package/version, reported state, submission/start/end timestamp when available, configured chroots, and a direct COPR build link.
- The timeline uses actual records returned by COPR. COPR may prune older build records, so the timeline is a recent history view, not a complete lifetime audit log; unavailable timestamps are not guessed.
- Show latest project-build age and state when COPR provides timestamps. The default stale threshold is 90 days; saved-project monitoring lets you configure it from 7 to 3,650 days. Missing timestamps remain unavailable.
- Recognize GitHub or GitLab repositories provided as project homepages and look up their latest stable upstream release, including version/tag, title, publication date, and link.
- Cache successful upstream release lookups for 15 minutes in memory and persist them locally. Cached metadata up to 24 hours old can be used after restart or when offline, with a stale-cache notice.
- Mark a known stable release older than 365 days as over one year old. This is a freshness hint, not proof of abandonment.
- Flag “Upstream newer” only when package/repository names match exactly after normalization or through a small set of common Fedora package prefixes (python3-, python-, perl-, golang-, rust-, lib) and both versions use supported numeric syntax. Unmatched and unsupported package/version formats are counted explicitly instead of being guessed. Prerelease tags are marked as prereleases and skipped for stable update comparisons.
- Show an update-intelligence summary of newer upstream releases, failed/in-progress build targets, and stale upstream/build signals. Cached comparisons are marked as potentially out of date.
- Filter packages by all packages, newer upstream releases, failed builds, or in-progress builds. Local package search also matches versions, target names, and build states.
- A build-health summary is informational, not a security or trust assessment.

## Saved projects and health checks

- Save and unsave projects locally; filter saved projects by name, owner, or description.
- Open a saved project's details or run an on-demand health check against current COPR build data.
- Optionally monitor saved projects while the app is open. Checks run at startup (after a short delay) and then every six hours; there is no always-running daemon.
- Send desktop notifications only when a later check detects a newly failed target/build, a changed stable upstream release, or a project crossing the configured no-build freshness threshold. The first successful check establishes a baseline and does not notify about pre-existing conditions.
- Monitoring is disabled by default and can be enabled or disabled with the checkbox on the Saved projects page. Checks run off the GTK main thread and stop after a connection failure rather than timing out on every remaining project.
- Store monitoring comparison state locally so unchanged conditions do not repeatedly notify. Notification delivery depends on the desktop notification service.
- Health checks summarize package count, build freshness, target states, and failed targets. Manual health checks are recorded in local activity history; periodic checks record detected changes rather than every unchanged cycle.
- Saved and Activity views refresh when opened.
- Validate saved metadata and cap the saved-project file at 10 MiB to help prevent oversized data from making the list unreadable.
- Export saved projects to portable JSON. Preview an import’s incoming, new, and duplicate entry counts before confirming. Import merges new entries without replacing existing saved projects; reject invalid or oversized imports without changing existing data.
- Optionally create daily local JSON backups while the app is open, retain the latest seven scheduled backups, and disable scheduling without deleting existing backup files. This is an app-session schedule, not a system service or guaranteed backup while the app is closed.

## Compare saved projects

- Select two or three saved COPR projects and compare their live package counts, succeeded/failed/in-progress/unknown build-target totals, and latest-build freshness side by side.
- Each project is fetched independently; a failed lookup is labeled unavailable instead of preventing other projects from being compared.
- Comparison data is fetched on demand and is not presented as a security or trust ranking.

## Manage repositories and packages

- Before enabling a standard COPR repository, compare its reported build targets with the detected Fedora release. Show Compatible, Not compatible, or Unknown; incompatible projects require an explicit **Enable anyway** choice, and missing data is never guessed.
- Read enabled and disabled COPR repository definitions from `/etc/yum.repos.d`, including DNF5 repository enablement overrides. Open a repository row to see DNF-reported installed package origins and manage the repository; unavailable origin metadata is labeled as unavailable rather than treated as an empty list.
- Enable or disable a repository after explicit confirmation, using `pkexec` and DNF's config-manager rather than running the app as root.
- Remove supported standard Fedora COPR repositories after separate confirmation. This removes repository configuration only; it does not uninstall packages installed from that source. Unrecognized repository IDs are not offered the removal action.
- List installed packages whose recorded source is a COPR repository using DNF's read-only `repoquery` command.
- Check enabled repositories for available upgrade candidates for those installed COPR packages. The check runs in the background, reports candidate versions and repositories, and leaves the installed-package list visible if update lookup fails. DNF resolves RPM version ordering; this is not a security advisory feed, and network-backed metadata may be needed.
- Inspect an installed COPR package's direct RPM requirements and installed packages that declare a dependency on it. This reads the local RPM database without refreshing repositories, caps each list at 100 entries, and is an impact hint rather than a full DNF transaction preview.
- Install packages from project details and remove installed COPR packages after explicit confirmation. DNF runs through `pkexec`; the application itself never runs as root.
- Package removal uses DNF cache-only mode to avoid refreshing remote repositories, but can fail offline if cached metadata or packages are insufficient.

## Activity history

- Record recent project searches, saved-project changes, package operations, and successful repository changes in a local history capped at 100 entries.
- Search activity locally, view local timestamps, export history to portable JSON, merge history backups without duplicating existing events, or clear history after confirmation.

## Security and repository trust

Copr Hub is a repository discovery and management tool, not a package security scanner. COPR projects are third-party build repositories; their build-health, compatibility, freshness, and upstream-release indicators do not establish that a project or its packages are safe.

Before enabling an unfamiliar repository:

- Review the project's COPR page, maintainer, source repository, build targets, and release history.
- Check the project's own security and support information, and verify that the repository is intended for your Fedora release and architecture.
- Prefer projects whose source, build process, and maintainers you can reasonably trust. A compatible build target only means that COPR reports a build for that target; it is not a security endorsement.

### Privileged package and repository actions

Copr Hub runs as your regular user. Repository enable/disable and package install/remove operations request authorization through `pkexec` and invoke DNF; the application does not run as root.

These actions can change system-wide package and repository state. DNF may install, upgrade, or remove packages and their dependencies, and RPM package installation scripts run with system-level privileges. Review the confirmation dialog and the package/repository details before approving an operation. Removing a repository configuration does not uninstall packages previously installed from it.

Copr Hub checks reported Fedora build compatibility before enabling a standard COPR project, and incompatible projects require an explicit **Enable anyway** choice. This check is a compatibility guard, not a trust or vulnerability check.

### Network and local data

Copr Hub requests public project/build metadata from COPR and, when a project homepage identifies a supported GitHub or GitLab repository, release metadata from those services. Opening project details may also fetch a logo image embedded in the COPR description or a homepage favicon (GitHub/GitLab host icons are skipped) to display the actual app icon when one is not available from the local icon theme. It does not upload saved projects, activity history, snapshots, or local monitoring state, and it has no telemetry feature.

Local history and saved-project exports are ordinary files chosen or stored by the user. Treat them as potentially revealing which projects you follow; review the contents and destination before sharing an export. Local application data is stored in your XDG directories, and application data files are written with owner-only permissions.

## Network and offline behavior

- Handle temporary COPR, GitHub, and GitLab API failures with one bounded retry for rate limits, server errors, connection failures, and timeouts.
- Retry GitHub `403` responses only when rate-limit headers indicate throttling. Rate-limit/server responses can use a `Retry-After` delay capped at 30 seconds; otherwise a short backoff is used on a background worker.
- Saved projects, activity history, repository configuration, and installed-package listings remain available offline to the extent they rely on local data.
- Persist per-project snapshots of the last successful package/target monitor response, recent build history (up to 20 records), and upstream release metadata. The project details view shows cached data immediately, refreshes it in the background, and labels cached timestamps and snapshots older than six hours as stale. Snapshots are retained for up to 180 days and limited to 4 MiB per project.
- When a live COPR or upstream request fails, use the last valid project snapshot when available rather than replacing it with an empty result. Cached data is informational and may no longer match the live project.
- Optional monitoring also refreshes project snapshots and recent build history on its six-hour cycle, so previously saved projects can be useful offline even if their details page has not been opened recently.
- Search results are not cached between sessions. A legacy `last-search.json` file from older versions is removed at startup; offline project information comes from per-project snapshots and the upstream release cache instead.
- Live COPR searches, fresh build details, upstream release lookups, and package operations requiring remote repositories need connectivity or usable local DNF metadata/packages.
- Upstream release cache files are size-limited and entries older than 24 hours are discarded. Cached information is explicitly labeled as potentially stale.

## Accessibility and interaction states

- Keep primary navigation in a keyboard-focusable GNOME-style header switcher; buttons, search entries, checkboxes, spin buttons, rows, and confirmation dialogs use native GTK/libadwaita controls and keyboard focus behavior.
- Expose loading, empty, and failure feedback as text rather than color alone, and use native GTK/libadwaita controls with keyboard focus behavior. A dedicated accessibility audit of names and contrast is still pending. Package-origin lookup errors remain visible and are not reported as “no installed packages.”

## Appearance and packaging

- Native GTK4/libadwaita widgets use the active system theme; accent colors are not hard-coded, so Matugen palette changes can flow through the existing GTK theme.
- Includes a desktop entry, SVG icon, AppStream metadata, and per-user install/uninstall scripts.

## Local data and privacy

Copr Hub keeps its local data under the current user's XDG directories and does not upload these files:

- Activity history: `$XDG_DATA_HOME/copr-hub/activity.json` (usually `~/.local/share/copr-hub/activity.json`).
- Saved projects: `$XDG_DATA_HOME/copr-hub/favorites.json`.
- Legacy search results cache: `$XDG_CACHE_HOME/copr-hub/last-search.json` is removed at startup and is no longer used.
- Upstream release cache: `$XDG_CACHE_HOME/copr-hub/upstream-releases.json` (usually `~/.cache/copr-hub/upstream-releases.json`).
- Project snapshots: `$XDG_CACHE_HOME/copr-hub/projects/` (hashed project filenames; cached build/target data and timestamps).
- Monitoring preference and freshness threshold: `$XDG_CONFIG_HOME/copr-hub/monitoring.json`.
- Scheduled-backup preference: `$XDG_CONFIG_HOME/copr-hub/backup-schedule.json`.
- Scheduled backups: `$XDG_DATA_HOME/copr-hub/backups/` (latest seven retained).
- Monitoring change baseline: `$XDG_DATA_HOME/copr-hub/monitoring-state.json`.

Files are written atomically with owner-only (`0600`) permissions, including when replacing an older file with broader permissions. The containing directory is synced after replacement to improve persistence across abrupt shutdowns.

## Limitations to keep in mind

- Build and freshness indicators are heuristics, not security assessments. A 90-day-old build does not prove that a project is abandoned or unsafe.
- COPR may omit timestamps. When timestamps are missing, the app reports them as unavailable rather than guessing.
- Project package names do not always match installable binary RPM names; DNF reports package-resolution and transaction failures.
- Installed-package update checks only consider upgrade candidates returned by DNF from enabled repositories. They do not independently assess CVEs, advisories, or whether an update is safe.
- The dependency-impact view uses installed RPM metadata and reports direct relationships only; it is not a complete dependency solver or a prediction of every package DNF would remove in a future transaction.
- Offline support is partial, not a full local mirror of COPR. Live searches, refreshes, repository changes, and package operations that require network metadata remain unavailable offline.
