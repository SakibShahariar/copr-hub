use super::*;

mod logic;
mod monitor;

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

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    heading.set_hexpand(true);
    let project_icon = app_icon_image(&[&project.name], "package-x-generic-symbolic", 48);
    project_icon.set_valign(gtk::Align::Start);
    heading.append(&project_icon);
    if find_local_icon(&[&project.name]).is_none() {
        let icon_description = project.description.clone();
        let icon_homepage = project.homepage.clone();
        let project_icon = project_icon.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let result = gtk::gio::spawn_blocking(move || {
                copr::fetch_project_icon_image(
                    icon_description.as_deref(),
                    icon_homepage.as_deref(),
                )
            })
            .await;
            if let Ok(Ok(bytes)) = result {
                let stream =
                    gtk::gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from(&bytes));
                if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
                    &stream,
                    96,
                    96,
                    true,
                    None::<&gtk::gio::Cancellable>,
                ) {
                    let texture = gtk::gdk::Texture::for_pixbuf(&pixbuf);
                    project_icon.set_paintable(Some(&texture));
                }
            }
        });
    }

    let heading_text = gtk::Box::new(gtk::Orientation::Vertical, 6);
    heading_text.set_hexpand(true);
    let project_title = gtk::Label::builder()
        .label(project.name.as_str())
        .xalign(0.0)
        .wrap(true)
        .build();
    project_title.add_css_class("title-1");
    heading_text.append(&project_title);
    let project_description = gtk::Label::builder()
        .label(copr::plain_text_description(
            project
                .description
                .as_deref()
                .unwrap_or("This project does not provide a description."),
        ))
        .xalign(0.0)
        .wrap(true)
        .build();
    project_description.add_css_class("dim-label");
    heading_text.append(&project_description);
    heading.append(&heading_text);
    content.append(&heading);

    let owner = adw::ActionRow::builder()
        .title("Project owner")
        .subtitle(esc(&format!("@{}", project.owner)))
        .build();
    owner.add_prefix(&gtk::Image::from_icon_name("avatar-default-symbolic"));
    let downloads_row = adw::ActionRow::builder()
        .title("Package downloads")
        .subtitle("Checking COPR project page…")
        .build();
    downloads_row.add_prefix(&gtk::Image::from_icon_name("folder-download-symbolic"));
    let details = gtk::ListBox::new();
    details.add_css_class("boxed-list");
    details.append(&owner);
    details.append(&downloads_row);
    content.append(&details);

    let download_owner = project.owner.clone();
    let download_project = project.name.clone();
    let downloads_row = downloads_row.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result = gtk::gio::spawn_blocking(move || {
            copr::fetch_project_download_count(&download_owner, &download_project)
        })
        .await;
        match result {
            Ok(Ok(count)) => {
                downloads_row.set_subtitle(&format!("{count} package download(s) reported by COPR"))
            }
            Ok(Err(error)) => downloads_row.set_subtitle(&esc(&crate::ui::user_error(
                "Project download count is unavailable",
                &error,
            ))),
            Err(_) => downloads_row.set_subtitle("The background download-count lookup failed."),
        }
    });

    let project_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    project_actions.set_hexpand(true);

    let saved_state = favorites::is_saved(project);
    let (saved, initial_error) = match saved_state {
        Ok(saved) => (saved, None),
        Err(error) => (false, Some(error)),
    };
    let save_button = gtk::Button::with_label(if saved {
        "Remove from saved"
    } else {
        "Save project"
    });
    save_button.set_halign(gtk::Align::Center);
    save_button.add_css_class("suggested-action");
    save_button.set_sensitive(initial_error.is_none());
    let save_feedback = gtk::Label::new(initial_error.as_deref());
    save_feedback.add_css_class("dim-label");
    let saved_value = Rc::new(RefCell::new(saved));
    save_button.connect_clicked({
        let project = project.clone();
        let saved_value = saved_value.clone();
        let save_button = save_button.clone();
        let save_feedback = save_feedback.clone();
        move |_| {
            let target_saved = !*saved_value.borrow();
            save_button.set_sensitive(false);
            save_feedback.set_text(if target_saved {
                "Saving project…"
            } else {
                "Removing project…"
            });

            let project = project.clone();
            let project_target = format!("{}/{}", project.owner, project.name);
            let saved_value = saved_value.clone();
            let save_button = save_button.clone();
            let save_feedback = save_feedback.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let result = gtk::gio::spawn_blocking(move || {
                    let saved = favorites::toggle(&project)?;
                    let activity_result = activity::record(
                        "Saved projects",
                        &project_target,
                        if saved {
                            "Project saved"
                        } else {
                            "Project removed"
                        },
                    );
                    Ok::<_, String>((saved, activity_result))
                })
                .await;

                save_button.set_sensitive(true);
                match result {
                    Ok(Ok((saved, activity_result))) => {
                        *saved_value.borrow_mut() = saved;
                        save_button.set_label(if saved {
                            "Remove from saved"
                        } else {
                            "Save project"
                        });
                        save_feedback.set_text(if saved {
                            "Project saved locally."
                        } else {
                            "Project removed from saved projects."
                        });
                        if let Err(error) = activity_result {
                            save_feedback.set_text(&crate::ui::user_error(
                                "Project state changed, but activity history could not be updated",
                                &error,
                            ));
                        }
                    }
                    Ok(Err(error)) => save_feedback.set_text(&crate::ui::user_error(
                        "Could not update saved-project status",
                        &error,
                    )),
                    Err(_) => save_feedback.set_text(
                        "The background save operation failed unexpectedly.",
                    ),
                }
            });
        }
    });
    project_actions.append(&save_button);

    let command_feedback = gtk::Label::new(None);
    command_feedback.add_css_class("dim-label");
    if let Some(copr_url) = copr::copr_project_url(&project.owner, &project.name) {
        let copr_link = gtk::LinkButton::with_label(&copr_url, "Open on COPR");
        copr_link.add_css_class("flat");
        copr_link.set_valign(gtk::Align::Center);
        project_actions.append(&copr_link);

        let repository_id = format!(
            "copr:copr.fedorainfracloud.org:{}:{}",
            project.owner, project.name
        );
        if let Some(command) = system::copr_repository_command(&repository_id, true) {
            let copy_command = gtk::Button::with_label("Copy enable command");
            copy_command.add_css_class("flat");
            copy_command.set_valign(gtk::Align::Center);
            copy_command.set_tooltip_text(Some("Copy the equivalent DNF command to the clipboard"));
            copy_command.connect_clicked({
                let command = command.clone();
                let command_feedback = command_feedback.clone();
                move |_| {
                    if let Some(display) = gtk::gdk::Display::default() {
                        display.clipboard().set_text(&command);
                        command_feedback.set_text("Command copied to clipboard.");
                    } else {
                        command_feedback.set_text("The system clipboard is unavailable.");
                    }
                }
            });
            project_actions.append(&copy_command);
        }
    }

    if let Some(homepage) = project.homepage.as_deref().filter(|url| is_web_url(url)) {
        let link = gtk::LinkButton::with_label(homepage, "Open project homepage");
        link.add_css_class("flat");
        link.set_valign(gtk::Align::Center);
        project_actions.append(&link);
    }

    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_sensitive(!refresh_in_flight.get());
    refresh.set_icon_name("view-refresh-symbolic");
    refresh.set_tooltip_text(Some(
        "Refresh build targets, history, and upstream release data",
    ));
    refresh.add_css_class("flat");
    refresh.set_valign(gtk::Align::Center);
    refresh.connect_clicked({
        let project = project.clone();
        let page = page.downgrade();
        let scroll_position = scroll_position.clone();
        let refresh_in_flight = refresh_in_flight.clone();
        move |_| {
            if refresh_in_flight.get() {
                return;
            }
            refresh_in_flight.set(true);
            if let Some(page) = page.upgrade() {
                let position = *scroll_position.borrow();
                page.set_child(None::<&gtk::Widget>);
                populate_project_details(
                    &page,
                    &project,
                    scroll_position.clone(),
                    position,
                    refresh_in_flight.clone(),
                );
            }
        }
    });
    project_actions.append(&refresh);

    let last_checked = gtk::Label::new(Some("Last checked: waiting for the first refresh…"));
    last_checked.set_xalign(0.0);
    last_checked.add_css_class("dim-label");

    content.append(&project_actions);
    content.append(&save_feedback);
    content.append(&command_feedback);
    content.append(&last_checked);

    let section_title = gtk::Label::builder()
        .label("Packages and build targets")
        .xalign(0.0)
        .build();
    section_title.add_css_class("title-3");
    content.append(&section_title);

    let status = gtk::Label::builder()
        .label("Loading COPR build information…")
        .xalign(0.0)
        .wrap(true)
        .build();
    status.add_css_class("dim-label");
    content.append(&status);

    let compatibility_status = gtk::Label::builder()
        .label("Fedora compatibility: waiting for COPR build targets…")
        .xalign(0.0)
        .wrap(true)
        .build();
    compatibility_status.add_css_class("dim-label");
    content.append(&compatibility_status);

    let intelligence = gtk::Label::builder()
        .label("Update intelligence will appear when COPR build data and upstream release metadata are available.")
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    intelligence.add_css_class("card");
    intelligence.add_css_class("caption");
    content.append(&intelligence);

    let upstream_status = gtk::Label::builder()
        .label("Checking for a latest upstream release when the project homepage points to GitHub or GitLab…")
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    upstream_status.add_css_class("dim-label");
    content.append(&upstream_status);

    let release_notes = gtk::LinkButton::with_label("https://example.invalid/", "Release notes");
    release_notes.set_halign(gtk::Align::Center);
    release_notes.set_visible(false);
    content.append(&release_notes);

    let package_filter_mode = gtk::DropDown::from_strings(&[
        "All packages",
        "Upstream updates",
        "Failed builds",
        "In progress",
    ]);
    package_filter_mode.set_tooltip_text(Some("Show packages by update or build status"));
    content.append(&package_filter_mode);

    let package_filter = gtk::SearchEntry::builder()
        .placeholder_text("Search packages, versions, targets, or build states")
        .tooltip_text("Filter the loaded package list locally")
        .build();
    content.append(&package_filter);

    let packages = gtk::ListBox::new();
    packages.set_selection_mode(gtk::SelectionMode::None);
    packages.add_css_class("boxed-list");
    packages.set_filter_func({
        let package_filter = package_filter.clone();
        let package_filter_mode = package_filter_mode.clone();
        move |row| {
            package_matches_filter(
                &row.widget_name(),
                &package_filter.text(),
                package_filter_mode.selected(),
            )
        }
    });
    package_filter.connect_search_changed({
        let packages = packages.clone();
        move |_| packages.invalidate_filter()
    });
    package_filter_mode.connect_selected_notify({
        let packages = packages.clone();
        move |_| packages.invalidate_filter()
    });
    content.append(&packages);

    let matrix_title = gtk::Label::builder()
        .label("Build-target matrix")
        .xalign(0.0)
        .build();
    matrix_title.add_css_class("title-3");
    content.append(&matrix_title);

    let matrix_note = gtk::Label::builder()
        .label("Each cell shows the status COPR reports for a package and target. A dash means COPR did not report that package/target combination.")
        .xalign(0.0)
        .wrap(true)
        .build();
    matrix_note.add_css_class("dim-label");
    content.append(&matrix_note);

    let matrix = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(8)
        .hexpand(true)
        .build();
    let matrix_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .height_request(240)
        .child(&matrix)
        .build();
    matrix_scroll.add_css_class("card");
    content.append(&matrix_scroll);

    let timeline_title = gtk::Label::builder()
        .label("Recent build timeline")
        .xalign(0.0)
        .build();
    timeline_title.add_css_class("title-3");
    content.append(&timeline_title);

    let timeline_status = gtk::Label::builder()
        .label("Loading recent COPR build history…")
        .xalign(0.0)
        .wrap(true)
        .build();
    timeline_status.add_css_class("dim-label");
    content.append(&timeline_status);

    let timeline = gtk::ListBox::new();
    timeline.set_selection_mode(gtk::SelectionMode::None);
    timeline.add_css_class("boxed-list");
    content.append(&timeline);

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
                            timeline_status.set_text(&format!(
                                "{} · {refresh_error}",
                                timeline_status.text()
                            ));
                        } else {
                            timeline_status
                                .set_text(&crate::ui::user_error(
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
