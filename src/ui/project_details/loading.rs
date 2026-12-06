use super::*;

pub(super) fn load_build_history(
    project: &copr::CoprProject,
    snapshot_state: &SnapshotState,
    timeline: &gtk::ListBox,
    timeline_status: &gtk::Label,
    last_checked: &gtk::Label,
) {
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
    
}
