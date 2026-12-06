mod activity_page;
mod discover_page;
mod installed_page;
mod project_details;
mod repositories_page;
mod saved_page;
use crate::{activity, backups, copr, favorites, monitoring, snapshots, system, upstream};
use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::fs;
use std::rc::Rc;

type ProjectSearchResponse = Result<Vec<copr::CoprProject>, String>;

/// Log internal diagnostics without exposing paths, command output, or parser details in the UI.
pub(crate) fn user_error(context: &str, error: &impl std::fmt::Display) -> String {
    eprintln!("Copr Hub: {context}: {error}");
    format!("{context}. Try again. If this continues, launch Copr Hub from a terminal to view diagnostic details.")
}

fn clear_legacy_search_cache() {
    let path = gtk::glib::user_cache_dir()
        .join("copr-hub")
        .join("last-search.json");
    // Older versions restored the previous query and results on startup.
    // The cache is no longer used; remove it so stale results do not linger.
    if let Err(error) = fs::remove_file(path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!("Could not remove the legacy Copr Hub search cache: {error}");
        }
    }
}

pub(crate) fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Copr Hub")
        .default_width(1080)
        .default_height(720)
        .build();

    // Keep the app's interface readable even when the desktop's chosen UI font
    // is monospace. The generic family follows the user's installed sans-serif
    // font; colors remain entirely theme-driven for Adwaita and Matugen palettes.
    let typography = gtk::CssProvider::new();
    typography.load_from_data("window.copr-hub { font-family: sans-serif; }");
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&window),
        &typography,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    window.add_css_class("copr-hub");

    let stack = adw::ViewStack::new();
    stack.set_vexpand(true);
    let navigation = adw::NavigationView::new();

    let discover = discover_page::build_discover_page(&window, &navigation);
    let repositories = repositories_page::build_repositories_page(&window, &navigation);
    let installed = installed_page::build_installed_page(&window, &navigation);
    let saved = saved_page::build_saved_page(&window, &stack, app, &navigation);
    let activity = activity_page::build_activity_page(&window, &stack);

    add_page(
        &stack,
        &discover,
        "discover",
        "Discover",
        "system-search-symbolic",
    );
    add_page(
        &stack,
        &repositories,
        "repositories",
        "Repositories",
        "folder-symbolic",
    );
    add_page(
        &stack,
        &installed,
        "installed",
        "Installed",
        "package-x-generic-symbolic",
    );
    add_page(&stack, &saved, "saved", "Saved", "starred-symbolic");
    add_page(
        &stack,
        &activity,
        "activity",
        "Activity",
        "document-properties-symbolic",
    );

    // ViewSwitcherTitle was deprecated in libadwaita 1.4. Use the
    // adaptive ViewSwitcher directly for the application's primary navigation.
    let switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&switcher));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));
    let main_page = adw::NavigationPage::builder()
        .title("Copr Hub")
        .child(&toolbar)
        .build();
    navigation.add(&main_page);

    window.set_content(Some(&navigation));
    window.present();
    cleanup_startup_state();
    start_monitoring(app);
    start_scheduled_backups(app);
}

fn cleanup_startup_state() {
    gtk::glib::MainContext::default().spawn_local(async {
        let result = gtk::gio::spawn_blocking(|| {
            clear_legacy_search_cache();
            favorites::load().map(|projects| {
                let _ = monitoring::prune_to_projects(&projects);
            })
        })
        .await;
        if result.is_err() {
            eprintln!("Startup cleanup task failed unexpectedly.");
        }
    });
}

const MONITOR_INTERVAL_SECONDS: u32 = 6 * 60 * 60;

fn start_monitoring(app: &adw::Application) {
    let periodic_app = app.clone();
    gtk::glib::timeout_add_seconds_local(MONITOR_INTERVAL_SECONDS, move || {
        if monitoring::load_config().enabled {
            launch_monitoring_check(&periodic_app);
        }
        gtk::glib::ControlFlow::Continue
    });

    if monitoring::load_config().enabled {
        let startup_app = app.clone();
        gtk::glib::timeout_add_seconds_local(45, move || {
            launch_monitoring_check(&startup_app);
            gtk::glib::ControlFlow::Break
        });
    }
}

fn launch_monitoring_check(app: &adw::Application) {
    if !monitoring::load_config().enabled {
        return;
    }
    let Some(guard) = monitoring::try_begin_monitoring_check() else {
        return;
    };
    let app = app.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result = gtk::gio::spawn_blocking(move || {
            let _guard = guard;
            check_saved_projects()
        })
        .await;
        if !monitoring::load_config().enabled {
            return;
        }
        match result {
            Ok(notifications) => {
                for (id, title, body) in notifications {
                    let notification = gtk::gio::Notification::new(&title);
                    notification.set_body(Some(&body));
                    app.send_notification(Some(&id), &notification);
                }
                if let Some(notice) = monitoring::state_save_notice() {
                    let notification =
                        gtk::gio::Notification::new("Monitoring data could not be saved");
                    notification.set_body(Some(&notice));
                    app.send_notification(Some("copr-hub-monitoring-state-save"), &notification);
                }
            }
            Err(_) => {
                // Monitoring is best-effort; a failed background worker must not
                // interrupt the main UI or generate repeated failure notifications.
            }
        }
    });
}

fn start_scheduled_backups(app: &adw::Application) {
    let periodic_app = app.clone();
    gtk::glib::timeout_add_seconds_local(6 * 60 * 60, move || {
        launch_scheduled_backup(&periodic_app);
        gtk::glib::ControlFlow::Continue
    });
    let startup_app = app.clone();
    gtk::glib::timeout_add_seconds_local(60, move || {
        launch_scheduled_backup(&startup_app);
        gtk::glib::ControlFlow::Break
    });
}

fn launch_scheduled_backup(app: &adw::Application) {
    if !backups::load_config().enabled {
        return;
    }
    let app = app.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result = gtk::gio::spawn_blocking(backups::run_if_due).await;
        match result {
            Ok(Ok(Some(path))) => {
                if backups::load_config().notify_backup_results {
                    let notification = gtk::gio::Notification::new("Copr Hub backup created");
                    notification
                        .set_body(Some(&format!("Saved-project backup: {}", path.display())));
                    app.send_notification(Some("copr-hub-scheduled-backup"), &notification);
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => {
                eprintln!("Scheduled saved-project backup failed: {error}");
                if backups::load_config().notify_backup_results {
                    let notification = gtk::gio::Notification::new("Copr Hub backup failed");
                    notification.set_body(Some(scheduled_backup_failure_summary(&error)));
                    app.send_notification(Some("copr-hub-scheduled-backup-error"), &notification);
                }
            }
            Err(error) => {
                eprintln!("Scheduled saved-project backup worker failed: {error:?}");
                if backups::load_config().notify_backup_results {
                    let notification = gtk::gio::Notification::new("Copr Hub backup failed");
                    notification.set_body(Some(
                        "The backup task could not finish. Reopen Copr Hub and try again.",
                    ));
                    app.send_notification(Some("copr-hub-scheduled-backup-error"), &notification);
                }
            }
        }
    });
}

fn scheduled_backup_failure_summary(error: &str) -> &'static str {
    // Match both the raw OS error strings and the cause guidance that
    // storage::atomic_write now attaches to save failures.
    if error.contains("Permission denied") || error.contains("permission was denied") {
        "Copr Hub cannot write to its backup folder. Check your user-folder permissions."
    } else if error.contains("No space left on device") || error.contains("disk is full") {
        "Your disk is full. Free up space before the next scheduled backup."
    } else if error.contains("Read-only file system") || error.contains("read-only") {
        "The backup folder is on a read-only filesystem."
    } else if error.contains("Disk quota exceeded") || error.contains("quota") {
        "Your user storage quota is full. Free up space before the next backup."
    } else {
        "Check that your user data folder is writable and has enough free space."
    }
}

pub(super) fn launch_manual_monitor(
    button: &gtk::Button,
    feedback: &gtk::Label,
    progress: &gtk::ProgressBar,
) {
    let Some(guard) = monitoring::try_begin_monitoring_check() else {
        feedback.set_text("A health check is already running.");
        return;
    };
    button.set_sensitive(false);
    feedback.set_text("Checking saved projects…");
    progress.set_text(Some("Checking saved projects…"));
    progress.set_fraction(0.0);
    progress.set_visible(true);
    let pulse_progress = progress.clone();
    let pulse_source =
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
            pulse_progress.pulse();
            gtk::glib::ControlFlow::Continue
        });
    let button = button.clone();
    let feedback = feedback.clone();
    let progress = progress.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        match gtk::gio::spawn_blocking(move || {
            let _guard = guard;
            check_saved_projects()
        })
        .await
        {
            Ok(notifications) => {
                let summary = manual_monitor_summary(notifications.len());
                if let Some(notice) = monitoring::state_save_notice() {
                    feedback.set_text(&format!("{summary} {notice}"));
                } else {
                    feedback.set_text(&summary);
                }
            }
            Err(error) => {
                eprintln!("Manual monitoring worker failed: {error:?}");
                feedback
                    .set_text("The health check could not finish. Reopen Copr Hub and try again.");
            }
        }
        pulse_source.remove();
        progress.set_visible(false);
        button.set_sensitive(true);
    });
}

fn manual_monitor_summary(alert_count: usize) -> String {
    format!("Health check finished. {alert_count} alert(s) generated.")
}

fn check_saved_projects() -> Vec<(String, String, String)> {
    let Ok(projects) = favorites::load() else {
        return Vec::new();
    };
    let observations = upstream::monitoring_cache_batch(|| {
        const MAX_WORKERS: usize = 3;
        let total = projects.len();
        let slots: Vec<std::sync::Mutex<Option<monitoring::MonitoringObservation>>> =
            (0..total).map(|_| std::sync::Mutex::new(None)).collect();
        let projects = std::sync::Arc::new(projects);
        let slots = std::sync::Arc::new(slots);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        std::thread::scope(|scope| {
            for worker in 0..total.min(MAX_WORKERS) {
                let projects = std::sync::Arc::clone(&projects);
                let slots = std::sync::Arc::clone(&slots);
                let stop = std::sync::Arc::clone(&stop);
                scope.spawn(move || {
                    for index in (worker..total).step_by(MAX_WORKERS) {
                        if stop.load(std::sync::atomic::Ordering::Relaxed) {
                            break;
                        }
                        let project = &projects[index];
                        // Monitoring uses one no-retry monitor request per project;
                        // full build history stays on-demand in the details view.
                        let monitor = match copr::fetch_project_monitor_for_monitoring(
                            &project.owner,
                            &project.name,
                        ) {
                            Ok(result) => result,
                            Err(error) if copr::should_stop_monitoring_scan(&error) => {
                                // Network failures, rate limits, and service outages affect
                                // the whole scan. Stop remaining workers rather than
                                // hammering the service for every saved project.
                                eprintln!("Stopping COPR monitoring scan: {error}");
                                stop.store(true, std::sync::atomic::Ordering::Relaxed);
                                break;
                            }
                            Err(error) => {
                                // A project-specific failure should not prevent checks
                                // for later projects.
                                eprintln!(
                                    "Skipping COPR monitoring for @{} / {}: {error}",
                                    project.owner, project.name
                                );
                                continue;
                            }
                        };
                        let (release, upstream_lookup_failed) =
                            if let Some(homepage) = project.homepage.as_deref() {
                                match upstream::latest_release_for_monitoring_batch(homepage) {
                                    Ok(release) => (release, false),
                                    Err(error) => {
                                        eprintln!(
                                            "Could not refresh upstream release metadata for @{} / {}: {error}",
                                            project.owner, project.name
                                        );
                                        (None, true)
                                    }
                                }
                            } else {
                                (None, false)
                            };
                        let cached_release = release
                            .as_ref()
                            .filter(|release| !release.stale_cache)
                            .cloned();
                        let _ = snapshots::save_monitoring_data(
                            project,
                            monitor.clone(),
                            None,
                            cached_release,
                        );
                        if let Ok(mut slot) = slots[index].lock() {
                            *slot = Some(monitoring::MonitoringObservation {
                                project: project.clone(),
                                monitor,
                                release,
                                upstream_lookup_failed,
                            });
                        }
                    }
                });
            }
        });

        let observations: Vec<monitoring::MonitoringObservation> = slots
            .iter()
            .filter_map(|slot| slot.lock().ok().and_then(|slot| slot.clone()))
            .collect();
        observations
    });
    let recorded = match monitoring::record_observations(&observations) {
        Ok(recorded) => recorded,
        Err(error) => {
            eprintln!(
                "Could not save monitoring state; this cycle's alerts were suppressed: {error}"
            );
            return Vec::new();
        }
    };
    let notification_config = monitoring::load_config();
    recorded
        .into_iter()
        .filter_map(|(owner, name, mut alerts)| {
            alerts.retain(|alert| {
                monitoring::notification_enabled_for_alert(&notification_config, alert)
            });
            if alerts.is_empty() {
                return None;
            }
            Some((
                format!("copr-hub-{owner}-{name}"),
                format!("{name} · @{owner}"),
                alerts.join(" "),
            ))
        })
        .collect()
}

fn add_loading_bar(parent: &gtk::Box) -> gtk::ProgressBar {
    let progress = gtk::ProgressBar::new();
    progress.set_show_text(false);
    progress.set_pulse_step(0.08);
    progress.set_visible(false);
    progress.add_css_class("osd");
    parent.append(&progress);

    progress.connect_notify_local(Some("visible"), |progress, _| {
        if !progress.is_visible() {
            return;
        }
        let progress = progress.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(90), move || {
            if !progress.is_visible() {
                return gtk::glib::ControlFlow::Break;
            }
            progress.pulse();
            gtk::glib::ControlFlow::Continue
        });
    });
    progress
}

fn scroll_page(child: &impl IsA<gtk::Widget>) -> gtk::Widget {
    // Keep page content comfortably readable on wide displays while allowing
    // the clamp to tighten naturally on smaller windows and larger text scales.
    let clamp = adw::Clamp::builder()
        .maximum_size(960)
        .tightening_threshold(720)
        .child(child)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&clamp)
        .build();
    scroll.upcast()
}

fn add_page(
    stack: &adw::ViewStack,
    child: &impl IsA<gtk::Widget>,
    name: &str,
    title: &str,
    icon_name: &str,
) {
    let page = stack.add_titled(child, Some(name), title);
    page.set_icon_name(Some(icon_name));
}

pub(super) fn icon_name_candidates(name: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let mut push = |candidate: &str| {
        if !candidate.is_empty() && !candidates.iter().any(|existing| existing == candidate) {
            candidates.push(candidate.to_string());
        }
    };
    push(name);
    let lower = name.to_ascii_lowercase();
    push(&lower);
    for suffix in ["-bin", "-git", "-nightly", "-stable", "-beta", "-alpha"] {
        if let Some(base) = lower.strip_suffix(suffix) {
            push(base);
        }
    }
    let mut kebab = String::new();
    for character in name.chars() {
        if character.is_ascii_uppercase() {
            if !kebab.is_empty()
                && kebab.chars().last().is_some_and(|previous| {
                    previous.is_ascii_lowercase() || previous.is_ascii_digit()
                })
            {
                kebab.push('-');
            }
            kebab.push(character.to_ascii_lowercase());
        } else if character == '_' {
            kebab.push('-');
        } else {
            kebab.push(character);
        }
    }
    push(&kebab);
    candidates
}

pub(super) fn find_local_icon(names: &[&str]) -> Option<String> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    names
        .iter()
        .flat_map(|name| icon_name_candidates(name))
        .find(|candidate| theme.has_icon(candidate))
}

pub(super) fn app_icon_image(names: &[&str], fallback: &str, pixel_size: i32) -> gtk::Image {
    let image = match find_local_icon(names) {
        Some(icon_name) => gtk::Image::from_icon_name(&icon_name),
        None => gtk::Image::from_icon_name(fallback),
    };
    image.set_pixel_size(pixel_size);
    image
}

pub(super) async fn record_activity(
    action: String,
    target: String,
    summary: String,
) -> Result<(), String> {
    gtk::gio::spawn_blocking(move || activity::record(&action, &target, &summary))
        .await
        .unwrap_or_else(|_| Err("The background activity task failed unexpectedly.".to_string()))
}

pub(super) fn esc(s: &str) -> gtk::glib::GString {
    gtk::glib::markup_escape_text(s)
}

pub(super) fn build_action_menu(
    actions: &[(&str, &str, &gtk::Button)],
    tooltip: &str,
) -> gtk::MenuButton {
    let group = adw::PreferencesGroup::new();
    for (label, icon_name, button) in actions {
        let row = adw::ActionRow::builder()
            .title(esc(label))
            .activatable(true)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name(icon_name));
        row.connect_activate({
            let button = (*button).clone();
            move |_| {
                button.activate();
            }
        });
        group.add(&row);
    }
    let popover = gtk::Popover::new();
    popover.set_child(Some(&group));
    let menu = gtk::MenuButton::new();
    menu.set_icon_name("view-more-symbolic");
    menu.set_tooltip_text(Some(tooltip));
    menu.add_css_class("flat");
    menu.set_popover(Some(&popover));
    menu
}

pub(super) fn compact_description(value: &str, max_chars: usize) -> String {
    let plain = copr::plain_text_description(value);
    if plain.chars().count() <= max_chars {
        return plain;
    }
    let prefix: String = plain.chars().take(max_chars).collect();
    let boundary = prefix.rfind(char::is_whitespace).unwrap_or(prefix.len());
    format!("{}…", prefix[..boundary].trim_end())
}

pub(super) fn show_status(
    status: &adw::StatusPage,
    content: &impl IsA<gtk::Widget>,
    feedback: &gtk::Label,
    icon_name: &str,
    title: &str,
    description: &str,
) {
    status.set_icon_name(Some(icon_name));
    status.set_title(title);
    status.set_description(Some(description));
    status.set_visible(true);
    content.set_visible(false);
    feedback.set_visible(false);
}

pub(super) fn show_content(
    status: &adw::StatusPage,
    content: &impl IsA<gtk::Widget>,
    feedback: &gtk::Label,
) {
    status.set_visible(false);
    content.set_visible(true);
    feedback.set_visible(true);
}

fn clear_list_box(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

#[cfg(test)]
mod url_tests {
    use super::{
        manual_monitor_summary,
        project_details::{is_web_url, package_matches_filter, update_intelligence_summary},
        scheduled_backup_failure_summary, user_error,
    };
    use crate::{copr, upstream};

    #[test]
    fn user_facing_errors_hide_internal_diagnostics() {
        let detail = "/home/example/.config/copr-hub/settings.json: permission denied";
        let message = user_error("Could not load settings", &detail);

        assert!(message.contains("Could not load settings"));
        assert!(message.contains("launch Copr Hub from a terminal"));
        assert!(!message.contains("/home/example"));
        assert!(!message.contains("permission denied"));
    }

    #[test]
    fn manual_monitor_feedback_counts_alerts_not_projects() {
        assert_eq!(
            manual_monitor_summary(3),
            "Health check finished. 3 alert(s) generated."
        );
    }

    #[test]
    fn scheduled_backup_failure_guidance_covers_common_filesystem_errors() {
        assert!(scheduled_backup_failure_summary("Permission denied").contains("permissions"));
        assert!(
            scheduled_backup_failure_summary("No space left on device").contains("disk is full")
        );
        assert!(scheduled_backup_failure_summary("Read-only file system").contains("read-only"));
        assert!(scheduled_backup_failure_summary("Disk quota exceeded").contains("quota"));
        assert!(scheduled_backup_failure_summary("unexpected failure").contains("writable"));
        // The cause guidance attached by storage::atomic_write maps to the
        // same summaries as the raw OS error strings.
        assert!(scheduled_backup_failure_summary(
            "Could not save backup schedule: atomic save failed while creating a temporary file in the destination folder: permission was denied; check that the destination folder is writable by your user account"
        )
        .contains("permissions"));
        assert!(scheduled_backup_failure_summary(
            "atomic save failed while writing the new contents: the disk is full; free some space and try again"
        )
        .contains("disk is full"));
    }

    #[test]
    fn update_intelligence_counts_newer_packages_and_build_failures() {
        let packages: Vec<copr::MonitoredPackage> = serde_json::from_str(
            r#"[{"name":"tool","chroots":{
                "fedora-44-x86_64":{"state":"failed","pkg_version":"1.2.0-1.fc44"},
                "fedora-43-x86_64":{"state":"running","pkg_version":"1.2.0-1.fc43"}
            }}]"#,
        )
        .unwrap();
        let release = upstream::UpstreamRelease {
            version: "1.3.0".into(),
            name: "Tool 1.3.0".into(),
            published_at: Some("2026-09-01T00:00:00Z".into()),
            url: None,
            stale_cache: false,
            prerelease: false,
        };
        let summary = update_intelligence_summary(
            &packages,
            Some("https://github.com/demo/tool"),
            Some(&release),
            None,
            1_800_000_000,
        );

        assert!(summary.contains("1 package(s) with a newer matched upstream release"));
        assert!(summary.contains("1 failed build target(s)"));
        assert!(summary.contains("1 in-progress target(s)"));
    }

    #[test]
    fn update_intelligence_warns_when_release_comparison_uses_cached_metadata() {
        let release = upstream::UpstreamRelease {
            version: "1.3.0".into(),
            name: "Tool 1.3.0".into(),
            published_at: Some("2026-09-01T00:00:00Z".into()),
            url: None,
            stale_cache: true,
            prerelease: false,
        };
        let summary = update_intelligence_summary(
            &[],
            Some("https://github.com/demo/tool"),
            Some(&release),
            None,
            1_800_000_000,
        );

        assert!(summary.contains("cached metadata; may be out of date"));
    }

    #[test]
    fn update_intelligence_does_not_guess_when_release_data_is_missing() {
        let summary = update_intelligence_summary(&[], None, None, None, 1_800_000_000);
        assert!(summary.contains("upstream update comparison unavailable"));
        assert!(summary.contains("no project homepage was provided"));
        assert!(summary.contains("0 failed build target(s)"));
    }

    #[test]
    fn update_intelligence_explains_unmatched_and_unsupported_versions() {
        let release = upstream::UpstreamRelease {
            version: "1.3.0".into(),
            name: "Tool 1.3.0".into(),
            published_at: None,
            url: None,
            stale_cache: false,
            prerelease: false,
        };
        let unmatched: Vec<copr::MonitoredPackage> = serde_json::from_str(
            r#"[{"name":"other","chroots":{"fedora-44-x86_64":{"state":"succeeded","pkg_version":"1.2.0-1"}}}]"#,
        )
        .unwrap();
        let summary = update_intelligence_summary(
            &unmatched,
            Some("https://github.com/demo/tool"),
            Some(&release),
            None,
            1_800_000_000,
        );
        assert!(summary.contains("no package names matched the upstream repository"));

        let unsupported: Vec<copr::MonitoredPackage> = serde_json::from_str(
            r#"[{"name":"tool","chroots":{"fedora-44-x86_64":{"state":"succeeded","pkg_version":"1:1.2.0-1"}}}]"#,
        )
        .unwrap();
        let summary = update_intelligence_summary(
            &unsupported,
            Some("https://github.com/demo/tool"),
            Some(&release),
            None,
            1_800_000_000,
        );
        assert!(summary.contains("matched package versions are not in a supported numeric format"));
    }

    #[test]
    fn package_filters_match_status_and_search_metadata() {
        let metadata = "tool fedora-44 failed 1.2.0 [upstream-update] [failed-build]";
        assert!(package_matches_filter(metadata, "", 0));
        assert!(package_matches_filter(metadata, "TOOL", 0));
        assert!(package_matches_filter(metadata, "fedora-44", 0));
        assert!(package_matches_filter(metadata, "", 1));
        assert!(package_matches_filter(metadata, "tool", 1));
        assert!(!package_matches_filter(metadata, "", 2 + 1));
        assert!(package_matches_filter(metadata, "", 2));
        assert!(!package_matches_filter(metadata, "other", 0));
        assert!(!package_matches_filter(metadata, "", 3));
    }

    #[test]
    fn only_http_and_https_homepages_are_linked() {
        assert!(is_web_url("https://example.com/project"));
        assert!(is_web_url("http://example.com"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url("file:///etc/passwd"));
        assert!(!is_web_url("not a url"));
    }
}
