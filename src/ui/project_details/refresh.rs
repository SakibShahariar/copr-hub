use super::*;

pub(super) struct MonitorRefreshContext {
    pub(super) owner: String,
    pub(super) name: String,
    pub(super) parent: adw::NavigationPage,
    pub(super) packages: gtk::ListBox,
    pub(super) status: adw::ActionRow,
    pub(super) compatibility_status: adw::ActionRow,
    pub(super) intelligence: adw::ActionRow,
    pub(super) homepage: Option<String>,
    pub(super) matrix: gtk::Grid,
    pub(super) last_checked: gtk::Label,
    pub(super) project_data: copr::CoprProject,
    pub(super) snapshot_state: SnapshotState,
    pub(super) initial_monitor: Option<copr::ProjectMonitor>,
    pub(super) refresh: gtk::Button,
    pub(super) refresh_in_flight: Rc<Cell<bool>>,
    pub(super) monitor_state: Rc<RefCell<Option<Result<copr::ProjectMonitor, String>>>>,
    pub(super) release_state: Rc<RefCell<Option<upstream::UpstreamRelease>>>,
}

pub(super) fn load_project_monitor(context: MonitorRefreshContext) {
    let MonitorRefreshContext {
        owner,
        name,
        parent,
        packages,
        status,
        compatibility_status,
        intelligence,
        homepage,
        matrix,
        last_checked,
        project_data,
        snapshot_state,
        initial_monitor,
        refresh,
        refresh_in_flight,
        monitor_state,
        release_state,
    } = context;
    let monitor_state = monitor_state.clone();
    let release_state = release_state.clone();
    let parent = parent.clone();
    let packages = packages.clone();
    let status = status.clone();
    let compatibility_status = compatibility_status.clone();
    let intelligence = intelligence.clone();
    let homepage = homepage.clone();
    let matrix = matrix.clone();
    let last_checked = last_checked.clone();
    let project_data = project_data.clone();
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
                status.set_subtitle("Build data is up to date.");
            }
            if let Some(note) = cache_note {
                status.set_subtitle(&format!(
                    "{} · {note}",
                    status.subtitle().as_deref().unwrap_or("")
                ));
            }
        }
        refresh_in_flight.set(false);
        refresh.set_sensitive(true);
    });
}

pub(super) struct UpstreamRefreshContext {
    pub(super) homepage: Option<String>,
    pub(super) upstream_status: adw::ActionRow,
    pub(super) release_notes: gtk::LinkButton,
    pub(super) monitor_state: Rc<RefCell<Option<Result<copr::ProjectMonitor, String>>>>,
    pub(super) release_state: Rc<RefCell<Option<upstream::UpstreamRelease>>>,
    pub(super) parent: adw::NavigationPage,
    pub(super) packages: gtk::ListBox,
    pub(super) status: adw::ActionRow,
    pub(super) compatibility_status: adw::ActionRow,
    pub(super) intelligence: adw::ActionRow,
    pub(super) matrix: gtk::Grid,
    pub(super) last_checked: gtk::Label,
    pub(super) project_data: copr::CoprProject,
    pub(super) snapshot_state: SnapshotState,
}

pub(super) fn load_upstream_release(context: UpstreamRefreshContext) {
    let UpstreamRefreshContext {
        homepage,
        upstream_status,
        release_notes,
        monitor_state,
        release_state,
        parent,
        packages,
        status,
        compatibility_status,
        intelligence,
        matrix,
        last_checked,
        project_data,
        snapshot_state,
    } = context;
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
        let project_data = project_data.clone();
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
                    upstream_status.set_subtitle(&format!(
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
                    upstream_status.set_subtitle(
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
                            upstream_status.set_subtitle(&format!(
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
                            upstream_status.set_subtitle(&crate::ui::user_error(
                                "Could not check upstream releases",
                                &error,
                            ));
                            None
                        }
                    } else {
                        upstream_status.set_subtitle(&crate::ui::user_error(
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
                            upstream_status.set_subtitle(&format!(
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
                            upstream_status.set_subtitle("The background upstream release lookup failed unexpectedly.");
                            None
                        }
                    } else {
                        upstream_status.set_subtitle("The background upstream release lookup failed unexpectedly.");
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
