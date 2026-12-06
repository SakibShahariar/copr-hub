use super::*;

pub(super) fn refresh_saved_projects(
    parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    generation: &Rc<RefCell<u64>>,
    refresh_button: &gtk::Button,
) {
    refresh_button.set_sensitive(false);
    let request_id = {
        let mut generation = generation.borrow_mut();
        *generation = generation.wrapping_add(1);
        *generation
    };
    show_status(
        status,
        list,
        feedback,
        "starred-symbolic",
        "Loading saved projects",
        "Reading the local saved-project list…",
    );
    clear_list_box(list);

    let parent = parent.clone();
    let navigation = navigation.clone();
    let status = status.clone();
    let list = list.clone();
    let feedback = feedback.clone();
    let generation = generation.clone();
    let refresh_button = refresh_button.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result = gtk::gio::spawn_blocking(favorites::load).await;
        if *generation.borrow() != request_id {
            return;
        }
        match result {
            Ok(Ok(projects)) if projects.is_empty() => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "starred-symbolic",
                    "No saved projects yet",
                    "Explore projects in Discover and save the ones you want to monitor here.",
                );
            }
            Ok(Ok(projects)) => {
                render_saved_projects(&navigation, &status, &list, &feedback, projects);
            }
            Ok(Err(error)) => {
                show_content(&status, &list, &feedback);
                feedback.set_text(&crate::ui::user_error(
                    "Could not load saved projects",
                    &error,
                ));
                add_saved_recovery_action(
                    &parent,
                    &navigation,
                    &status,
                    &list,
                    &feedback,
                    &generation,
                    &refresh_button,
                );
            }
            Err(_) => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "dialog-error-symbolic",
                    "Could not load saved projects",
                    "The background read failed unexpectedly.",
                );
            }
        }
        refresh_button.set_sensitive(true);
    });
}

fn render_saved_projects(
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    projects: Vec<copr::CoprProject>,
) {
    show_content(status, list, feedback);
    feedback.set_text(&format!(
        "{} saved project(s). Select Check health on a project to inspect its latest COPR build status.",
        projects.len()
    ));
    for project in projects {
        let description = compact_description(
            project.description.as_deref().unwrap_or("No description"),
            140,
        );
        let row = adw::ActionRow::builder()
            .title(esc(&project.name))
            .subtitle(esc(&format!("@{} · {}", project.owner, description)))
            .subtitle_lines(2)
            .activatable(true)
            .build();
        row.set_widget_name(&format!(
            "{} {} {}",
            project.name,
            project.owner,
            project.description.as_deref().unwrap_or("")
        ));
        row.add_prefix(&gtk::Image::from_icon_name("starred-symbolic"));
        row.connect_activated({
            let navigation = navigation.clone();
            let project = project.clone();
            move |_| show_project_details(&navigation, &project)
        });

        let health = gtk::Button::with_label("Check health");
        health.set_tooltip_text(Some(
            "Fetch current build status and target health from COPR",
        ));
        health.set_valign(gtk::Align::Center);
        health.add_css_class("flat");
        health.connect_clicked({
                    let row = row.clone();
                    let feedback = feedback.clone();
                    let owner = project.owner.clone();
                    let name = project.name.clone();
                    move |button| {
                        button.set_sensitive(false);
                        button.set_label("Checking…");
                        row.set_subtitle("Fetching current build health from COPR…");
                        let row = row.clone();
                        let feedback = feedback.clone();
                        let button = button.clone();
                        let owner = owner.clone();
                        let name = name.clone();
                        let activity_owner = owner.clone();
                        let activity_name = name.clone();
                        let fetch_owner = owner.clone();
                        let fetch_name = name.clone();
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let result = gtk::gio::spawn_blocking(move || {
                                copr::fetch_project_monitor(&fetch_owner, &fetch_name)
                            })
                            .await;
                            button.set_sensitive(true);
                            button.set_label("Check health");
                            match result {
                                Ok(Ok(monitor)) => {
                                    let now = gtk::glib::DateTime::now_local()
                                        .map(|date| date.to_unix())
                                        .unwrap_or(0);
                                    let freshness = copr::build_freshness_message(
                                        monitor.latest_build.as_ref(),
                                        now,
                                    );
                                    let targets = copr::build_target_health_summary(
                                        &monitor.packages,
                                    );
                                    let failed = monitor
                                        .packages
                                        .iter()
                                        .flat_map(|package| package.chroots.values())
                                        .filter(|build| {
                                            copr::classify_build_state(
                                                build.state.as_deref().unwrap_or("unknown"),
                                            ) == copr::BuildStateKind::Failed
                                        })
                                        .count();
                                    let summary = format!(
                                        "{} package(s) · {} · {}",
                                        monitor.packages.len(),
                                        freshness,
                                        targets
                                    );
                                    row.set_subtitle(&esc(&summary));
                                    feedback.set_text(&format!(
                                        "Health checked for {}/{}: {} failed target(s) reported. Build status is informational, not a security assessment.",
                                        name, owner, failed
                                    ));
                                    let _ = super::super::record_activity(
                                        "Project health check".to_string(),
                                        format!("{activity_owner}/{activity_name}"),
                                        format!("{} package(s); {failed} failed target(s)", monitor.packages.len()),
                                    )
                                    .await;
                                }
                                Ok(Err(error)) => {
                                    let message = crate::ui::user_error(
                                        "Could not check this project's health",
                                        &error,
                                    );
                                    row.set_subtitle(&esc(&message));
                                    feedback.set_text(&format!("Could not check {}/{}.", name, owner));
                                }
                                Err(_) => {
                                    row.set_subtitle("Health check failed: background task error.");
                                    feedback.set_text("The background health-check task failed.");
                                }
                            }
                        });
                    }
                });
        row.add_suffix(&health);
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        list.append(&row);
    }
}

fn add_saved_recovery_action(
    parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    generation: &Rc<RefCell<u64>>,
    refresh_button: &gtk::Button,
) {
    let recover = gtk::Button::with_label("Preserve damaged saved data and start fresh…");
    recover.set_halign(gtk::Align::Start);
    recover.add_css_class("destructive-action");
    recover.connect_clicked({
        let refresh_button = refresh_button.clone();
        let generation = generation.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let parent = parent.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        move |button| {
            feedback.set_visible(true);
            let dialog = adw::AlertDialog::builder()
                .heading("Preserve damaged saved-project data?")
                .body("Copr Hub will move the unreadable file to a timestamped .corrupt backup beside it, then start with an empty saved-project list. The original bytes will not be deleted.")
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("recover", "Preserve and recover");
            dialog.set_response_appearance("recover", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            dialog.connect_response(
                Some("cancel"),
                |_dialog, _response| {},
            );
            dialog.connect_response(
                Some("recover"),
                {
                    let refresh_button = refresh_button.clone();
                    let generation = generation.clone();
                    let navigation = navigation.clone();
                    let status = status.clone();
                    let parent = parent.clone();
                    let list = list.clone();
                    let feedback = feedback.clone();
                    let button = button.clone();
                    move |dialog, _response| {
                        dialog.close();
                        button.set_sensitive(false);
                        feedback.set_text("Preserving damaged saved-project data…");
                        let refresh_button = refresh_button.clone();
                        let generation = generation.clone();
                        let navigation = navigation.clone();
                        let status = status.clone();
                        let parent = parent.clone();
                        let list = list.clone();
                        let feedback = feedback.clone();
                        let button = button.clone();
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let result = gtk::gio::spawn_blocking(favorites::recover_corrupt).await;
                            button.set_sensitive(true);
                            match result {
                                Ok(Ok(backup)) => {
                                    refresh_saved_projects(
                                        &parent,
                                        &navigation,
                                        &status,
                                        &list,
                                        &feedback,
                                        &generation,
                                        &refresh_button,
                                    );
                                    feedback.set_visible(true);
                                    feedback.set_text(&format!(
                                        "Damaged data was preserved at {}. A fresh saved-project list is ready.",
                                        backup.display()
                                    ));
                                }
                                Ok(Err(error)) => feedback.set_text(&crate::ui::user_error("Saved-project recovery failed", &error)),
                                Err(_) => feedback.set_text("The saved-project recovery task failed unexpectedly."),
                            }
                        });
                    }
                },
            );
            dialog.present(Some(&parent));
        }
    });
    list.append(&recover);
}
