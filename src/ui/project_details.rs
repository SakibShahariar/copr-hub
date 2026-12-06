use super::*;

mod header;
mod logic;
mod monitor;
mod sections;

pub(super) use monitor::confirm_package_operation;
use monitor::{render_build_history, render_project_monitor};

use logic::{format_build_timestamp, update_release_notes_link};
pub(super) use logic::{is_web_url, package_matches_filter, update_intelligence_summary};

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
struct SnapshotState(Rc<RefCell<Option<snapshots::ProjectSnapshot>>>);

impl SnapshotState {
    fn load(project: &copr::CoprProject) -> Self {
        Self(Rc::new(RefCell::new(snapshots::load(project))))
    }

    fn get(&self) -> Option<snapshots::ProjectSnapshot> {
        self.0.borrow().clone()
    }

    fn refresh(&self, project: &copr::CoprProject) {
        *self.0.borrow_mut() = snapshots::load(project);
    }
}

fn update_last_checked(label: &gtk::Label, state: &SnapshotState) {
    let latest = state.get().and_then(|snapshot| {
        [
            snapshot.monitor_fetched_at_unix,
            snapshot.history_fetched_at_unix,
            snapshot.upstream_fetched_at_unix,
        ]
        .into_iter()
        .flatten()
        .max()
    });
    label.set_text(&format!(
        "Last checked: {}",
        snapshots::cache_age_label(latest)
    ));
}

pub(super) fn show_project_details(navigation: &adw::NavigationView, project: &copr::CoprProject) {
    let page = adw::NavigationPage::builder()
        .title(project.name.as_str())
        .build();
    let scroll_position = Rc::new(RefCell::new(0.0));
    let refresh_in_flight = Rc::new(Cell::new(false));
    populate_project_details(&page, project, scroll_position, 0.0, refresh_in_flight);
    navigation.push(&page);
}

fn populate_project_details(
    page: &adw::NavigationPage,
    project: &copr::CoprProject,
    scroll_position: Rc<RefCell<f64>>,
    initial_scroll_position: f64,
    refresh_in_flight: Rc<Cell<bool>>,
) {
    let snapshot_state = SnapshotState::load(project);
    let initial_monitor = snapshot_state.get().and_then(|snapshot| snapshot.monitor);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let header = header::append_project_header(
        &content,
        page,
        project,
        scroll_position.clone(),
        refresh_in_flight.clone(),
    );
    let last_checked = header.last_checked;
    let refresh = header.refresh;

    let sections = sections::append_project_sections(&content);
    let status = sections.status;
    let compatibility_status = sections.compatibility_status;
    let intelligence = sections.intelligence;
    let upstream_status = sections.upstream_status;
    let release_notes = sections.release_notes;
    let packages = sections.packages;
    let matrix = sections.matrix;
    let timeline_status = sections.timeline_status;
    let timeline = sections.timeline;

    let clamp = adw::Clamp::builder()
        .maximum_size(1000)
        .child(&content)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&clamp)
        .build();
    let adjustment = scroll.vadjustment();
    adjustment.connect_value_changed({
        let scroll_position = scroll_position.clone();
        move |adjustment| *scroll_position.borrow_mut() = adjustment.value()
    });
    scroll.connect_map({
        let adjustment = adjustment.clone();
        move |_| adjustment.set_value(initial_scroll_position)
    });
    if initial_scroll_position > 0.0 {
        // The new content may not have its final allocation yet when the
        // page is mapped (async sections render afterwards), so setting the
        // saved position on map can clamp to 0. Re-apply it once the
        // adjustment range is tall enough to reach it, then stop intervening.
        let handler_id = Rc::new(Cell::new(None));
        let connected_id = adjustment.connect_changed({
            let handler_id = handler_id.clone();
            move |adjustment| {
                let maximum = adjustment.upper() - adjustment.page_size();
                if maximum >= initial_scroll_position {
                    if let Some(id) = handler_id.take() {
                        adjustment.disconnect(id);
                    }
                    adjustment.set_value(initial_scroll_position);
                }
            }
        });
        handler_id.set(Some(connected_id));
    }
    let header = adw::HeaderBar::new();
    header.set_show_back_button(true);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));
    page.set_child(Some(&toolbar));

    let history_project_data = project.clone();
    if let Some(snapshot) = snapshot_state.get() {
        if let Some(builds) = snapshot.build_history.clone() {
            render_build_history(
                &timeline,
                &timeline_status,
                &history_project_data,
                &builds,
                snapshot.history_fetched_at_unix,
                true,
            );
        }
    }
    let history_owner = project.owner.clone();
    let history_project = project.name.clone();
    {
        let timeline = timeline.clone();
        let timeline_status = timeline_status.clone();
        let last_checked = last_checked.clone();
        let project_data = history_project_data.clone();
        let snapshot_state = snapshot_state.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let fetch_owner = history_owner.clone();
            let fetch_project = history_project.clone();
            let response = gtk::gio::spawn_blocking(move || {
                copr::fetch_project_build_history(&fetch_owner, &fetch_project)
            })
            .await;
            match response {
                Ok(Ok(builds)) => {
                    let _ = snapshots::save_history(&project_data, builds.clone());
                    snapshot_state.refresh(&project_data);
                    update_last_checked(&last_checked, &snapshot_state);
                    render_build_history(
                        &timeline,
                        &timeline_status,
                        &project_data,
                        &builds,
                        Some(
                            SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|v| v.as_secs())
                                .unwrap_or(0),
                        ),
                        false,
                    );
                }
                Ok(Err(error)) => {
                    if let Some(snapshot) = snapshot_state.get() {
                        if let Some(builds) = snapshot.build_history {
                            render_build_history(
                                &timeline,
                                &timeline_status,
                                &project_data,
                                &builds,
                                snapshot.history_fetched_at_unix,
                                true,
                            );
                            let refresh_error =
                                crate::ui::user_error("Live build-history refresh failed", &error);
                            timeline_status
                                .set_text(&format!("{} · {refresh_error}", timeline_status.text()));
                        } else {
                            timeline_status.set_text(&crate::ui::user_error(
                                "Could not load build history",
                                &error,
                            ));
                        }
                    } else {
                        timeline_status.set_text(&crate::ui::user_error(
                            "Could not load build history",
                            &error,
                        ));
                    }
                }
                Err(_) => {
                    if let Some(snapshot) = snapshot_state.get() {
                        if let Some(builds) = snapshot.build_history {
                            render_build_history(
                                &timeline,
                                &timeline_status,
                                &project_data,
                                &builds,
                                snapshot.history_fetched_at_unix,
                                true,
                            );
                            timeline_status.set_text(&format!(
                                "{} · The live background lookup failed.",
                                timeline_status.text()
                            ));
                        } else {
                            timeline_status.set_text(
                                "The background build-history lookup failed unexpectedly.",
                            );
                        }
                    } else {
                        timeline_status
                            .set_text("The background build-history lookup failed unexpectedly.");
                    }
                }
            }
        });
    }

    let homepage = project.homepage.clone();
    if homepage.is_none() {
        upstream_status.set_text(
            "Upstream release tracking unavailable: COPR does not provide a project homepage.",
        );
    }

    let homepage_for_comparison = homepage.clone();
    let monitor_state: Rc<RefCell<Option<Result<copr::ProjectMonitor, String>>>> =
        Rc::new(RefCell::new(None));
    let release_state: Rc<RefCell<Option<upstream::UpstreamRelease>>> = Rc::new(RefCell::new(None));
    let project_for_snapshot = project.clone();

    if let Some(snapshot) = snapshot_state.get() {
        update_last_checked(&last_checked, &snapshot_state);
        if let Some(release) = snapshot.upstream_release.clone() {
            *release_state.borrow_mut() = Some(release);
        }
        if let Some(monitor) = snapshot.monitor.clone() {
            *monitor_state.borrow_mut() = Some(Ok(monitor.clone()));
            render_project_monitor(
                page,
                &packages,
                (&status, &compatibility_status),
                &intelligence,
                &matrix,
                Ok(monitor),
                release_state
                    .borrow()
                    .as_ref()
                    .zip(homepage_for_comparison.as_deref()),
            );
            let cache_note = snapshots::cache_age_label(snapshot.monitor_fetched_at_unix);
            let stale_note = if snapshots::cache_is_stale(snapshot.monitor_fetched_at_unix) {
                " · STALE SNAPSHOT"
            } else {
                " · cached snapshot"
            };
            status.set_text(&format!(
                "Showing cached build data ({cache_note}{stale_note}) until the live refresh completes."
            ));
        }
        if let Some(release) = snapshot.upstream_release.as_ref() {
            update_release_notes_link(&release_notes, release);
            upstream_status.set_text(&format!(
                "Cached upstream release: {} ({}) · {} · {}{}",
                release.version,
                release.name,
                release
                    .published_at
                    .as_deref()
                    .unwrap_or("release date unavailable"),
                snapshots::cache_age_label(snapshot.upstream_fetched_at_unix),
                if snapshots::cache_is_stale(snapshot.upstream_fetched_at_unix) {
                    " · STALE SNAPSHOT"
                } else {
                    " · cached"
                }
            ));
        }
    }

    let owner = project.owner.clone();
    let name = project.name.clone();
    let parent = page.clone();
    {
        let monitor_state = monitor_state.clone();
        let release_state = release_state.clone();
        let parent = parent.clone();
        let packages = packages.clone();
        let status = status.clone();
        let compatibility_status = compatibility_status.clone();
        let intelligence = intelligence.clone();
        let homepage = homepage_for_comparison.clone();
        let matrix = matrix.clone();
        let last_checked = last_checked.clone();
        let project_data = project_for_snapshot.clone();
        let snapshot_state = snapshot_state.clone();
        let initial_monitor = initial_monitor.clone();
        let refresh = refresh.clone();
        let refresh_in_flight = refresh_in_flight.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let fetch_owner = owner.clone();
            let fetch_name = name.clone();
            let result = gtk::gio::spawn_blocking(move || {
                copr::fetch_project_monitor(&fetch_owner, &fetch_name)
            })
            .await;
            let (response, cache_note) = match result {
                Ok(Ok(monitor)) => {
                    let _ = snapshots::save_monitor(&project_data, monitor.clone());
                    snapshot_state.refresh(&project_data);
                    update_last_checked(&last_checked, &snapshot_state);
                    (Ok(monitor), None)
                }
                Ok(Err(error)) => {
                    let cached = snapshot_state.get().and_then(|snapshot| {
                        snapshot.monitor.map(|monitor| {
                            let refresh_error =
                                crate::ui::user_error("Live project refresh failed", &error);
                            let note = format!(
                                "{refresh_error} · showing offline snapshot: {}{}",
                                snapshots::cache_age_label(snapshot.monitor_fetched_at_unix),
                                if snapshots::cache_is_stale(snapshot.monitor_fetched_at_unix) {
                                    " · STALE"
                                } else {
                                    ""
                                }
                            );
                            (monitor, note)
                        })
                    });
                    match cached {
                        Some((monitor, note)) => (Ok(monitor), Some(note)),
                        None => (Err(error), None),
                    }
                }
                Err(_) => {
                    let error = "The background project lookup failed unexpectedly.".to_string();
                    let cached = snapshot_state.get().and_then(|snapshot| {
                        snapshot.monitor.map(|monitor| {
                            let note = format!(
                                "Live refresh failed · showing offline snapshot: {}{}",
                                snapshots::cache_age_label(snapshot.monitor_fetched_at_unix),
                                if snapshots::cache_is_stale(snapshot.monitor_fetched_at_unix) {
                                    " · STALE"
                                } else {
                                    ""
                                }
                            );
                            (monitor, note)
                        })
                    });
                    match cached {
                        Some((monitor, note)) => (Ok(monitor), Some(note)),
                        None => (Err(error), None),
                    }
                }
            };
            let monitor_changed = match &response {
                Ok(monitor) => Some(monitor.clone()) != initial_monitor,
                Err(_) => true,
            };
            *monitor_state.borrow_mut() = Some(response);
            let response = monitor_state.borrow().clone();
            let release = release_state.borrow().clone();
            if let Some(response) = response {
                if monitor_changed {
                    render_project_monitor(
                        &parent,
                        &packages,
                        (&status, &compatibility_status),
                        &intelligence,
                        &matrix,
                        response,
                        release.as_ref().zip(homepage.as_deref()),
                    );
                } else if cache_note.is_none() {
                    // The cached rows already match the live data; clear the
                    // temporary "until the live refresh completes" notice.
                    status.set_text("Build data is up to date.");
                }
                if let Some(note) = cache_note {
                    status.set_text(&format!("{} · {note}", status.text()));
                }
            }
            refresh_in_flight.set(false);
            refresh.set_sensitive(true);
        });
    }

    if let Some(homepage) = homepage {
        let upstream_status = upstream_status.clone();
        let release_notes = release_notes.clone();
        let monitor_state = monitor_state.clone();
        let release_state = release_state.clone();
        let parent = parent.clone();
        let packages = packages.clone();
        let status = status.clone();
        let compatibility_status = compatibility_status.clone();
        let intelligence = intelligence.clone();
        let homepage_for_comparison = Some(homepage.clone());
        let matrix = matrix.clone();
        let last_checked = last_checked.clone();
        let project_data = project_for_snapshot.clone();
        let snapshot_state = snapshot_state.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let response =
                gtk::gio::spawn_blocking(move || upstream::latest_release(&homepage)).await;
            let release = match response {
                Ok(Ok(Some(release))) => {
                    let date = release
                        .published_at
                        .as_deref()
                        .unwrap_or("release date unavailable");
                    let url = release.url.as_deref().unwrap_or("");
                    let stale_notice = if upstream::release_is_stale(release.published_at.as_deref()) {
                        " · Release is over one year old"
                    } else {
                        ""
                    };
                    let cache_notice = if release.stale_cache {
                        " · Showing cached metadata because the upstream service is unavailable"
                    } else {
                        ""
                    };
                    if !release.stale_cache {
                        let _ = snapshots::save_release(&project_data, Some(release.clone()));
                    snapshot_state.refresh(&project_data);
                    }
                    update_release_notes_link(&release_notes, &release);
                    upstream_status.set_text(&format!(
                        "Latest stable GitHub/GitLab release: {} ({}) · {}{}{}{}",
                        release.version,
                        release.name,
                        date,
                        if url.is_empty() {
                            String::new()
                        } else {
                            format!(" · {url}")
                        },
                        stale_notice,
                        cache_notice
                    ));
                    Some(release)
                }
                Ok(Ok(None)) => {
                    release_notes.set_visible(false);
                    let _ = snapshots::save_release(&project_data, None);
                    snapshot_state.refresh(&project_data);
                    upstream_status.set_text(
                        "No stable upstream release metadata is available for this project homepage.",
                    );
                    None
                }
                Ok(Err(error)) => {
                    if let Some(snapshot) = snapshot_state.get() {
                        if let Some(release) = snapshot.upstream_release {
                            update_release_notes_link(&release_notes, &release);
                            let refresh_error =
                                crate::ui::user_error("Could not refresh upstream releases", &error);
                            upstream_status.set_text(&format!(
                                "{refresh_error} · showing cached {} · {}{}",
                                release.version,
                                snapshots::cache_age_label(snapshot.upstream_fetched_at_unix),
                                if snapshots::cache_is_stale(snapshot.upstream_fetched_at_unix) {
                                    " · STALE SNAPSHOT"
                                } else {
                                    ""
                                }
                            ));
                            Some(release)
                        } else {
                            upstream_status.set_text(&crate::ui::user_error(
                                "Could not check upstream releases",
                                &error,
                            ));
                            None
                        }
                    } else {
                        upstream_status.set_text(&crate::ui::user_error(
                                "Could not check upstream releases",
                                &error,
                            ));
                        None
                    }
                }
                Err(_) => {
                    if let Some(snapshot) = snapshot_state.get() {
                        if let Some(release) = snapshot.upstream_release {
                            update_release_notes_link(&release_notes, &release);
                            upstream_status.set_text(&format!(
                                "Live upstream lookup failed · showing cached {} · {}{}",
                                release.version,
                                snapshots::cache_age_label(snapshot.upstream_fetched_at_unix),
                                if snapshots::cache_is_stale(snapshot.upstream_fetched_at_unix) {
                                    " · STALE SNAPSHOT"
                                } else {
                                    ""
                                }
                            ));
                            Some(release)
                        } else {
                            upstream_status.set_text("The background upstream release lookup failed unexpectedly.");
                            None
                        }
                    } else {
                        upstream_status.set_text("The background upstream release lookup failed unexpectedly.");
                        None
                    }
                }
            };
            update_last_checked(&last_checked, &snapshot_state);
            let release_changed = release_state.borrow().as_ref().map(|previous| {
                (
                    previous.version.as_str(),
                    previous.stale_cache,
                    previous.prerelease,
                )
            }) != release.as_ref().map(|next| {
                (
                    next.version.as_str(),
                    next.stale_cache,
                    next.prerelease,
                )
            });
            *release_state.borrow_mut() = release;
            if release_changed {
                if let Some(response) = monitor_state.borrow().clone() {
                    let release = release_state.borrow().clone();
                    render_project_monitor(
                        &parent,
                        &packages,
                        (&status, &compatibility_status),
                        &intelligence,
                        &matrix,
                        response,
                        release.as_ref().zip(homepage_for_comparison.as_deref()),
                    );
                }
            }
        });
    }
}
