use super::*;

mod header;
mod loading;
mod logic;
mod monitor;
mod refresh;
mod sections;

pub(super) use monitor::confirm_package_operation;
use monitor::{render_build_history, render_project_monitor};

use logic::{format_build_timestamp, update_release_notes_link};
pub(super) use logic::{is_web_url, newer_matched_package_count, package_matches_filter};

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

    loading::load_build_history(
        project,
        &snapshot_state,
        &timeline,
        &timeline_status,
        &last_checked,
    );

    let homepage = project.homepage.clone();
    if homepage.is_none() {
        upstream_status.set_subtitle(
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
                &upstream_status,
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
            status.set_subtitle(&format!(
                "Showing cached build data ({cache_note}{stale_note}) until the live refresh completes."
            ));
        }
        if let Some(release) = snapshot.upstream_release.as_ref() {
            update_release_notes_link(&release_notes, release);
            upstream_status.set_subtitle(&format!(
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

            let newer = newer_matched_package_count(
                snapshot
                    .monitor
                    .as_ref()
                    .map(|monitor| monitor.packages.as_slice())
                    .unwrap_or(&[]),
                homepage_for_comparison.as_deref(),
                Some(release),
            );
            if newer > 0 {
                if let Some(current) = upstream_status.subtitle().as_deref() {
                    upstream_status.set_subtitle(&format!(
                        "{current} · {newer} package(s) with a newer upstream release"
                    ));
                }
            }
        }
    }

    refresh::load_project_monitor(refresh::MonitorRefreshContext {
        owner: project.owner.clone(),
        name: project.name.clone(),
        parent: page.clone(),
        packages: packages.clone(),
        status: status.clone(),
        compatibility_status: compatibility_status.clone(),
        upstream_status: upstream_status.clone(),
        homepage: homepage_for_comparison.clone(),
        matrix: matrix.clone(),
        last_checked: last_checked.clone(),
        project_data: project_for_snapshot.clone(),
        snapshot_state: snapshot_state.clone(),
        initial_monitor: initial_monitor.clone(),
        refresh: refresh.clone(),
        refresh_in_flight: refresh_in_flight.clone(),
        monitor_state: monitor_state.clone(),
        release_state: release_state.clone(),
    });

    refresh::load_upstream_release(refresh::UpstreamRefreshContext {
        homepage,
        upstream_status: upstream_status.clone(),
        release_notes: release_notes.clone(),
        monitor_state: monitor_state.clone(),
        release_state: release_state.clone(),
        parent: page.clone(),
        packages: packages.clone(),
        status: status.clone(),
        compatibility_status: compatibility_status.clone(),
        matrix: matrix.clone(),
        last_checked: last_checked.clone(),
        project_data: project_for_snapshot,
        snapshot_state,
    });
}
