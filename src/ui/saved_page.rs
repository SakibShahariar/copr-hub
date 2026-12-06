use super::project_details::show_project_details;
use super::*;

fn run_export(
    parent: &adw::ApplicationWindow,
    path: std::path::PathBuf,
    overwrite: bool,
    button: &gtk::Button,
    feedback: &gtk::Label,
) {
    button.set_sensitive(false);
    feedback.set_text("Exporting saved projects…");
    let parent = parent.clone();
    let button = button.clone();
    let feedback = feedback.clone();
    let export_path = path.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result =
            gtk::gio::spawn_blocking(move || favorites::export_to(&export_path, overwrite)).await;
        button.set_sensitive(true);
        match result {
            Ok(Ok(favorites::ExportOutcome::Written(count))) => feedback.set_text(&format!(
                "Exported {count} saved project(s) to {}.",
                path.display()
            )),
            Ok(Ok(favorites::ExportOutcome::AlreadyExists)) => {
                confirm_export_overwrite(&parent, path, &button, &feedback)
            }
            Ok(Err(error)) => feedback.set_text(&error),
            Err(_) => feedback.set_text("The background export task failed unexpectedly."),
        }
    });
}

fn confirm_export_overwrite(
    parent: &adw::ApplicationWindow,
    path: std::path::PathBuf,
    button: &gtk::Button,
    feedback: &gtk::Label,
) {
    let dialog = adw::AlertDialog::builder()
        .heading("Overwrite existing export?")
        .body(format!(
            "A file already exists at {}. Replace it with the current saved-project list?",
            path.display()
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("overwrite", "Overwrite");
    dialog.set_response_appearance("overwrite", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("cancel"), {
        let button = button.clone();
        let feedback = feedback.clone();
        move |_dialog, _response| {
            button.set_sensitive(true);
            feedback.set_text("Export cancelled; the existing file was left unchanged.");
        }
    });
    dialog.connect_response(Some("overwrite"), {
        let parent = parent.clone();
        let button = button.clone();
        let feedback = feedback.clone();
        move |dialog, _response| {
            dialog.close();
            run_export(&parent, path.clone(), true, &button, &feedback);
        }
    });
    dialog.present(Some(parent));
}

pub(super) fn build_saved_page(
    parent: &adw::ApplicationWindow,
    stack: &adw::ViewStack,
    app: &adw::Application,
    navigation: &adw::NavigationView,
) -> gtk::Widget {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = gtk::Label::builder()
        .label("Saved")
        .xalign(0.0)
        .hexpand(true)
        .build();
    title.add_css_class("title-1");
    let export = gtk::Button::with_label("Export");
    export.set_tooltip_text(Some("Save a JSON backup of your saved projects"));
    export.set_icon_name("document-save-symbolic");
    let import = gtk::Button::with_label("Import");
    import.set_tooltip_text(Some("Merge projects from a Copr Hub JSON backup"));
    import.set_icon_name("document-open-symbolic");
    let compare = gtk::Button::with_label("Compare");
    compare.set_tooltip_text(Some("Compare live build health for 2–3 saved projects"));
    compare.set_icon_name("view-grid-symbolic");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_icon_name("view-refresh-symbolic");
    let check_all = gtk::Button::with_label("Check all now");
    check_all.set_icon_name("system-search-symbolic");
    let menu = build_action_menu(
        &[
            ("Compare", "view-grid-symbolic", &compare),
            ("Export", "document-save-symbolic", &export),
            ("Import", "document-open-symbolic", &import),
            ("Refresh", "view-refresh-symbolic", &refresh),
            ("Check all now", "system-search-symbolic", &check_all),
        ],
        "Saved-project actions",
    );

    heading.append(&title);
    heading.append(&menu);
    content.append(&heading);
    let subtitle = gtk::Label::builder()
        .label("Saved projects are stored locally and can be monitored for build-health changes.")
        .xalign(0.0)
        .wrap(true)
        .build();
    subtitle.add_css_class("dim-label");
    content.append(&subtitle);

    let controls = adw::PreferencesGroup::builder()
        .title("Saved projects")
        .description("Search the saved collection without changing it.")
        .build();
    let filter_row = adw::ActionRow::builder()
        .title("Filter projects")
        .subtitle("Name, owner, or description")
        .build();
    let filter = gtk::SearchEntry::builder()
        .placeholder_text("Name, owner, or description")
        .tooltip_text("Search your locally saved projects")
        .width_request(240)
        .hexpand(true)
        .build();
    filter_row.add_suffix(&filter);
    controls.add(&filter_row);
    content.append(&controls);

    let feedback = gtk::Label::builder()
        .label("Saved projects are stored locally on this user account.")
        .xalign(0.0)
        .wrap(true)
        .build();
    feedback.add_css_class("dim-label");
    content.append(&feedback);

    let monitor_progress = gtk::ProgressBar::new();
    monitor_progress.set_show_text(true);
    monitor_progress.set_text(Some("Checking saved projects…"));
    monitor_progress.set_visible(false);
    content.append(&monitor_progress);

    let status = adw::StatusPage::builder()
        .icon_name("starred-symbolic")
        .title("No saved projects yet")
        .description("Explore projects in Discover and save the ones you want to monitor here.")
        .build();
    status.set_vexpand(true);
    status.set_height_request(420);
    status.set_visible(false);
    content.append(&status);

    check_all.connect_clicked({
        let feedback = feedback.clone();
        let check_all = check_all.clone();
        let monitor_progress = monitor_progress.clone();
        move |_| super::launch_manual_monitor(&check_all, &feedback, &monitor_progress)
    });

    let (initial_config, config_notice) = monitoring::load_config_with_notice();
    let monitoring_toggle = gtk::Switch::new();
    monitoring_toggle.set_active(initial_config.enabled);
    monitoring_toggle.set_valign(gtk::Align::Center);
    monitoring_toggle.set_tooltip_text(Some(
        "Checks run at most every six hours and stop when Copr Hub is closed.",
    ));
    let monitoring_row = adw::ActionRow::builder()
        .title("Monitor saved projects")
        .subtitle("Check for failed builds, upstream releases, and inactive projects while Copr Hub is open.")
        .activatable_widget(&monitoring_toggle)
        .build();
    monitoring_row.add_suffix(&monitoring_toggle);

    let monitoring_note_text = match config_notice {
        Some(notice) => format!(
            "{notice} Monitoring is using default settings until you change them. Checks run every six hours while the app is open."
        ),
        None => "Optional · checks run every six hours while the app is open; notifications are sent only for changes after the first baseline.".to_string(),
    };
    let monitoring_note = gtk::Label::builder()
        .label(monitoring_note_text)
        .xalign(0.0)
        .wrap(true)
        .build();
    monitoring_note.add_css_class("dim-label");

    let freshness_row = adw::ActionRow::builder()
        .title("Mark builds stale after")
        .subtitle("Projects without a reported build for this many days are marked stale.")
        .build();
    let freshness_days = gtk::SpinButton::with_range(7.0, 3650.0, 7.0);
    freshness_days.set_value(f64::from(
        initial_config.freshness_threshold_days.clamp(7, 3650),
    ));
    freshness_days.set_numeric(true);
    freshness_row.add_suffix(&freshness_days);
    freshness_days.set_tooltip_text(Some(
        "Choose how long without a reported build activity marks a project as stale.",
    ));

    let freshness_save_source: Rc<RefCell<Option<gtk::glib::source::SourceId>>> =
        Rc::new(RefCell::new(None));
    freshness_days.connect_value_changed({
        let feedback = feedback.clone();
        let freshness_days = freshness_days.clone();
        let save_source = freshness_save_source.clone();
        move |_| {
            let days = freshness_days.value_as_int().clamp(7, 3650) as u32;
            if let Some(source) = save_source.borrow_mut().take() {
                source.remove();
            }
            let feedback = feedback.clone();
            let timer_source = save_source.clone();
            let source = gtk::glib::timeout_add_local(
                std::time::Duration::from_millis(500),
                move || {
                    *timer_source.borrow_mut() = None;
                    let feedback = feedback.clone();
                    gtk::glib::MainContext::default().spawn_local(async move {
                        let result = gtk::gio::spawn_blocking(move || {
                            let mut config = monitoring::load_config();
                            config.freshness_threshold_days = days;
                            monitoring::save_config(&config)
                        })
                        .await;
                        match result {
                            Ok(Ok(())) => feedback.set_text(&format!("Project freshness threshold set to {days} days. New health observations will use this threshold.")),
                            Ok(Err(error)) => feedback.set_text(&format!("Could not save freshness threshold: {error}")),
                            Err(_) => feedback.set_text("The background settings save failed unexpectedly."),
                        }
                    });
                    gtk::glib::ControlFlow::Break
                },
            );
            *save_source.borrow_mut() = Some(source);
        }
    });

    let backup_toggle = gtk::Switch::new();
    backup_toggle.set_active(backups::load_config().enabled);
    backup_toggle.set_valign(gtk::Align::Center);
    backup_toggle.set_tooltip_text(Some(
        "Backups are stored in your Copr Hub data directory. No background system service is installed.",
    ));
    let backup_row = adw::ActionRow::builder()
        .title("Scheduled local backups")
        .subtitle(
            "Create a daily JSON backup while Copr Hub is open. Keep the latest seven backups.",
        )
        .activatable_widget(&backup_toggle)
        .build();
    backup_row.add_suffix(&backup_toggle);
    backup_toggle.connect_active_notify({
        let feedback = feedback.clone();
        let app = app.clone();
        move |toggle| {
            match backups::set_enabled(toggle.is_active()) {
                Ok(()) if toggle.is_active() => {
                    feedback.set_text("Scheduled backups enabled. The first backup will be created shortly while Copr Hub is open.");
                    launch_scheduled_backup(&app);
                }
                Ok(()) => feedback.set_text("Scheduled backups disabled. Existing backup files were kept."),
                Err(error) => {
                    feedback.set_text(&format!("Could not update backup schedule: {error}"));
                    toggle.set_active(!toggle.is_active());
                }
            }
        }
    });

    monitoring_toggle.connect_active_notify({
        let app = app.clone();
        let monitoring_note = monitoring_note.clone();
        move |toggle| {
            let mut config = monitoring::load_config();
            config.enabled = toggle.is_active();
            match monitoring::save_config(&config) {
                Ok(()) if config.enabled => {
                    monitoring_note.set_text("Monitoring enabled. A check will run shortly, then every six hours while Copr Hub remains open.");
                    launch_monitoring_check(&app);
                }
                Ok(()) => monitoring_note.set_text("Monitoring disabled. No background checks will run."),
                Err(error) => {
                    toggle.set_active(!config.enabled);
                    monitoring_note.set_text(&format!("Could not save monitoring settings: {error}"));
                }
            }
        }
    });

    let refresh_generation = Rc::new(RefCell::new(0u64));
    let list = gtk::ListBox::new();
    list.set_vexpand(true);
    list.set_height_request(420);
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    let filter_query = Rc::new(RefCell::new(String::new()));
    list.set_filter_func({
        let query = filter_query.clone();
        move |row| {
            let query = query.borrow();
            query.is_empty()
                || row
                    .widget_name()
                    .to_ascii_lowercase()
                    .contains(query.as_str())
        }
    });
    filter.connect_search_changed({
        let query = filter_query.clone();
        let list = list.clone();
        move |entry| {
            *query.borrow_mut() = entry.text().trim().to_ascii_lowercase();
            list.invalidate_filter();
        }
    });
    content.append(&list);

    let monitoring_group = adw::PreferencesGroup::builder()
        .title("Monitoring")
        .description("Choose how Copr Hub tracks the health and freshness of saved projects.")
        .build();
    monitoring_group.add(&monitoring_row);
    monitoring_group.add(&freshness_row);
    content.append(&monitoring_group);
    content.append(&monitoring_note);

    let backup_group = adw::PreferencesGroup::builder()
        .title("Backups")
        .description("Keep a local copy of your saved-project list.")
        .build();
    backup_group.add(&backup_row);
    content.append(&backup_group);

    export.connect_clicked({
        let parent_for_response = parent.clone();
        let export_button = export.clone();
        let parent = parent.clone();
        let feedback = feedback.clone();
        move |_| {
            export_button.set_sensitive(false);
            let dialog = gtk::FileChooserNative::new(
                Some("Export saved projects"),
                Some(&parent),
                gtk::FileChooserAction::Save,
                Some("Export"),
                Some("Cancel"),
            );
            dialog.set_current_name("copr-hub-saved-projects.json");
            dialog.connect_response({
                let parent = parent_for_response.clone();
                let export_button = export_button.clone();
                let feedback = feedback.clone();
                move |dialog, response| {
                    if response == gtk::ResponseType::Accept {
                        match dialog.file().and_then(|file| file.path()) {
                            Some(path) => {
                                run_export(&parent, path, false, &export_button, &feedback);
                            }
                            None => {
                                feedback.set_text("Could not access the selected export path.");
                                export_button.set_sensitive(true);
                            }
                        }
                    } else {
                        export_button.set_sensitive(true);
                    }
                    dialog.destroy();
                }
            });
            dialog.show();
        }
    });
    import.connect_clicked({
        let refresh_button = refresh.clone();
        let generation = refresh_generation.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let parent = parent.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let import_button = import.clone();
        move |_| {
            import_button.set_sensitive(false);
            let dialog = gtk::FileChooserNative::new(
                Some("Import saved projects"),
                Some(&parent),
                gtk::FileChooserAction::Open,
                Some("Import"),
                Some("Cancel"),
            );
            dialog.connect_response({
                let refresh_button = refresh_button.clone();
                let generation = generation.clone();
                let navigation = navigation.clone();
                let status = status.clone();
                let parent = parent.clone();
                let list = list.clone();
                let feedback = feedback.clone();
                let import_button = import_button.clone();
                move |dialog, response| {
                    if response == gtk::ResponseType::Accept {
                        match dialog.file().and_then(|file| file.path()) {
                            Some(path) => {
                                let refresh_button = refresh_button.clone();
                                let generation = generation.clone();
                                let navigation = navigation.clone();
                                let status = status.clone();
                                let parent = parent.clone();
                                let list = list.clone();
                                let feedback = feedback.clone();
                                let import_button = import_button.clone();
                                feedback.set_text("Previewing saved-project backup…");
                                gtk::glib::MainContext::default().spawn_local(async move {
                                    let preview_path = path.clone();
                                    let result = gtk::gio::spawn_blocking(move || {
                                        favorites::preview_import(&preview_path)
                                    })
                                    .await;
                                    match result {
                                        Ok(Ok(preview)) => {
                                    let confirmation = adw::AlertDialog::builder()
                                        .heading("Preview import changes")
                                        .body(format!(
                                            "{} project entries in backup\n{} new project(s) will be added\n{} already saved locally ({} with metadata to update)\n{} duplicate entry/entries within the backup will be skipped\n\nYour current saved projects will be preserved.",
                                            preview.preview.incoming,
                                            preview.preview.new_projects,
                                            preview.preview.already_saved,
                                            preview.preview.updated,
                                            preview.preview.duplicate_in_backup
                                        ))
                                        .build();
                                    confirmation.add_response("cancel", "Cancel");
                                    confirmation.add_response("import", "Import changes");
                                    confirmation.set_default_response(Some("cancel"));
                                    confirmation.set_close_response("cancel");
                                    confirmation.set_response_appearance("import", adw::ResponseAppearance::Suggested);
                                    confirmation.connect_response(
                                        Some("cancel"),
                                        {
                                            let import_button = import_button.clone();
                                            move |_confirmation, _response| {
                                                import_button.set_sensitive(true);
                                            }
                                        },
                                    );
                                    confirmation.connect_response(
                                        Some("import"),
                                        {
                                            let refresh_button = refresh_button.clone();
                                            let generation = generation.clone();
                                            let navigation = navigation.clone();
                                            let status = status.clone();
                                            let parent = parent.clone();
                                            let list = list.clone();
                                            let feedback = feedback.clone();
                                            let import_button = import_button.clone();
                                            let validated = preview;
                                            move |confirmation, _response| {
                                                confirmation.close();
                                                feedback.set_text("Importing saved projects…");
                                                let refresh_button = refresh_button.clone();
                                                let generation = generation.clone();
                                                let navigation = navigation.clone();
                                                let status = status.clone();
                                                let parent = parent.clone();
                                                let list = list.clone();
                                                let feedback = feedback.clone();
                                                let import_button = import_button.clone();
                                                let validated = validated.clone();
                                                gtk::glib::MainContext::default().spawn_local(async move {
                                                    let result = gtk::gio::spawn_blocking(move || {
                                                        favorites::import_validated(validated)
                                                    })
                                                    .await;
                                                    import_button.set_sensitive(true);
                                                    match result {
                                                        Ok(Ok(added)) => {
                                                            refresh_saved_projects(
                                                                &parent,
                                                                &navigation,
                                                                &status,
                                                                &list,
                                                                &feedback,
                                                                &generation,
                                                                &refresh_button,
                                                            );
                                                            feedback.set_text(&format!(
                                                                "Imported {added} new project(s); existing saved projects were preserved."
                                                            ));
                                                        }
                                                        Ok(Err(error)) => feedback.set_text(&format!(
                                                            "Import failed: {error}"
                                                        )),
                                                        Err(_) => feedback.set_text(
                                                            "The background import task failed unexpectedly.",
                                                        ),
                                                    }
                                                });
                                            }
                                        },
                                    );
                                    confirmation.present(Some(&parent));
                                }
                                        Ok(Err(error)) => {
                                            feedback.set_text(&format!("Import preview failed: {error}"));
                                            import_button.set_sensitive(true);
                                        }
                                        Err(_) => {
                                            feedback.set_text("The background preview task failed unexpectedly.");
                                            import_button.set_sensitive(true);
                                        }
                                    }
                                });
                            }
                            None => {
                                feedback.set_text("Could not access the selected backup file.");
                                import_button.set_sensitive(true);
                            }
                        }
                    } else {
                        import_button.set_sensitive(true);
                    }
                    dialog.destroy();
                }
            });
            dialog.show();
        }
    });
    compare.connect_clicked({
        let parent = parent.clone();
        move |_| show_compare_picker(&parent)
    });
    refresh.connect_clicked({
        let refresh_button = refresh.clone();
        let generation = refresh_generation.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let parent = parent.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        move |_| {
            refresh_saved_projects(
                &parent,
                &navigation,
                &status,
                &list,
                &feedback,
                &generation,
                &refresh_button,
            )
        }
    });
    refresh_saved_projects(
        parent,
        navigation,
        &status,
        &list,
        &feedback,
        &refresh_generation,
        &refresh,
    );
    stack.connect_visible_child_name_notify({
        let refresh_button = refresh.clone();
        let generation = refresh_generation.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let parent = parent.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let stack = stack.clone();
        move |_| {
            if stack.visible_child_name().as_deref() == Some("saved") {
                refresh_saved_projects(
                    &parent,
                    &navigation,
                    &status,
                    &list,
                    &feedback,
                    &generation,
                    &refresh_button,
                );
            }
        }
    });

    scroll_page(&content)
}

fn show_compare_picker(parent: &adw::ApplicationWindow) {
    let projects = match favorites::load() {
        Ok(projects) => projects,
        Err(error) => {
            let dialog = adw::AlertDialog::builder()
                .heading("Could not load saved projects")
                .body(error)
                .build();
            dialog.add_response("close", "Close");
            dialog.set_default_response(Some("close"));
            dialog.set_close_response("close");
            dialog.connect_response(Some("close"), |_dialog, _response| {});
            dialog.present(Some(parent));
            return;
        }
    };

    if projects.len() < 2 {
        let dialog = adw::AlertDialog::builder()
            .heading("Save at least two projects")
            .body("Project comparison needs at least two saved COPR projects. Save projects from their details windows, then try again.")
            .build();
        dialog.add_response("close", "Close");
        dialog.set_default_response(Some("close"));
        dialog.set_close_response("close");
        dialog.connect_response(Some("close"), |_dialog, _response| {});
        dialog.present(Some(parent));
        return;
    }

    let dialog = adw::Dialog::builder()
        .title("Choose projects to compare")
        .content_width(620)
        .content_height(560)
        .build();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let heading = adw::StatusPage::builder()
        .icon_name("view-grid-symbolic")
        .title("Compare COPR projects")
        .description("Select two or three saved projects. Copr Hub compares build health, package counts, target outcomes, build freshness, and reported downloads.")
        .build();
    heading.set_vexpand(false);
    content.append(&heading);

    let choices_group = adw::PreferencesGroup::builder()
        .title("Projects")
        .description("Choose two or three projects to compare.")
        .build();
    let mut choices = Vec::with_capacity(projects.len());
    for project in projects {
        let description = compact_description(
            project.description.as_deref().unwrap_or("No description"),
            120,
        );
        let check = gtk::CheckButton::new();
        let row = adw::ActionRow::builder()
            .title(format!("{} (@{})", project.name, project.owner))
            .subtitle(description)
            .subtitle_lines(2)
            .activatable_widget(&check)
            .build();
        row.add_suffix(&check);
        choices_group.add(&row);
        choices.push((check, project));
    }

    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&choices_group)
        .build();
    content.append(&scroll);

    let feedback = gtk::Label::new(Some("Choose 2–3 projects to compare."));
    feedback.set_xalign(0.0);
    feedback.set_wrap(true);
    feedback.add_css_class("dim-label");
    content.append(&feedback);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let compare = gtk::Button::with_label("Compare selected");
    compare.add_css_class("suggested-action");
    actions.append(&cancel);
    actions.append(&compare);
    content.append(&actions);

    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });

    let choices = std::rc::Rc::new(choices);
    compare.connect_clicked({
        let parent = parent.clone();
        let dialog = dialog.clone();
        let feedback = feedback.clone();
        let choices = choices.clone();
        move |_| {
            let selected: Vec<copr::CoprProject> = choices
                .iter()
                .filter(|(check, _)| check.is_active())
                .map(|(_, project)| project.clone())
                .collect();
            if !(2..=3).contains(&selected.len()) {
                feedback.set_text(
                    "Select exactly two or three projects to keep the comparison readable.",
                );
                return;
            }
            dialog.close();
            show_project_comparison(&parent, selected);
        }
    });

    dialog.set_child(Some(&content));
    dialog.present(Some(parent));
}

fn comparison_cell(text: &str, heading: bool) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .yalign(0.5)
        .wrap(true)
        .selectable(true)
        .build();
    if heading {
        label.add_css_class("heading");
    } else {
        label.add_css_class("dim-label");
    }
    label
}

fn show_project_comparison(parent: &adw::ApplicationWindow, projects: Vec<copr::CoprProject>) {
    let dialog = adw::Dialog::builder()
        .title("COPR project comparison")
        .content_width(900)
        .content_height(520)
        .build();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let title = gtk::Label::builder()
        .label("Project comparison")
        .xalign(0.0)
        .build();
    title.add_css_class("title-1");
    content.append(&title);

    let note = gtk::Label::builder()
        .label("Build data is fetched live from COPR; downloads come from each project's COPR page. Failed or unavailable lookups are shown explicitly; results are informational, not a security assessment.")
        .xalign(0.0)
        .wrap(true)
        .build();
    note.add_css_class("dim-label");
    content.append(&note);

    let grid = gtk::Grid::builder()
        .column_spacing(20)
        .row_spacing(14)
        .hexpand(true)
        .build();

    grid.attach(&comparison_cell("Metric", true), 0, 0, 1, 1);
    let metric_names = [
        "Packages",
        "Succeeded targets",
        "Failed targets",
        "In-progress targets",
        "Unknown targets",
        "Latest build",
        "Downloads",
    ];
    for (row, metric) in metric_names.iter().enumerate() {
        grid.attach(&comparison_cell(metric, true), 0, row as i32 + 1, 1, 1);
    }

    for (index, project) in projects.into_iter().enumerate() {
        let column = index as i32 + 1;
        grid.attach(
            &comparison_cell(&format!("{}/{}", project.owner, project.name), true),
            column,
            0,
            1,
            1,
        );

        let cells: Vec<gtk::Label> = (0..metric_names.len())
            .map(|_| comparison_cell("Loading…", false))
            .collect();
        for (row, cell) in cells.iter().enumerate() {
            grid.attach(cell, column, row as i32 + 1, 1, 1);
        }

        let owner = project.owner.clone();
        let name = project.name.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let download_owner = owner.clone();
            let download_name = name.clone();
            let result = gtk::gio::spawn_blocking(move || {
                (
                    copr::fetch_project_monitor(&owner, &name),
                    copr::fetch_project_download_count(&download_owner, &download_name),
                )
            })
            .await;

            match result {
                Ok((Ok(monitor), downloads)) => {
                    let mut succeeded = 0usize;
                    let mut failed = 0usize;
                    let mut active = 0usize;
                    let mut unknown = 0usize;
                    for build in monitor
                        .packages
                        .iter()
                        .flat_map(|package| package.chroots.values())
                    {
                        match build
                            .state
                            .as_deref()
                            .unwrap_or("unknown")
                            .to_ascii_lowercase()
                            .as_str()
                        {
                            "succeeded" | "success" | "complete" | "completed" => succeeded += 1,
                            "failed" | "error" => failed += 1,
                            "pending" | "running" | "starting" | "building" | "waiting" => {
                                active += 1
                            }
                            _ => unknown += 1,
                        }
                    }
                    let now = gtk::glib::DateTime::now_local()
                        .map(|date| date.to_unix())
                        .unwrap_or(0);
                    let freshness =
                        copr::build_freshness_message(monitor.latest_build.as_ref(), now);
                    let values = [
                        monitor.packages.len().to_string(),
                        succeeded.to_string(),
                        failed.to_string(),
                        active.to_string(),
                        unknown.to_string(),
                        freshness,
                        downloads
                            .map(|count| count.to_string())
                            .unwrap_or_else(|_| "Unavailable".to_string()),
                    ];
                    for (cell, value) in cells.iter().zip(values) {
                        cell.set_text(&value);
                        cell.remove_css_class("dim-label");
                    }
                }
                Ok((Err(error), _)) => {
                    for cell in &cells {
                        cell.set_text(&format!("Unavailable: {error}"));
                        cell.remove_css_class("dim-label");
                    }
                }
                Err(_) => {
                    for cell in &cells {
                        cell.set_text("Unavailable: background lookup failed");
                        cell.remove_css_class("dim-label");
                    }
                }
            }
        });
    }

    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .child(&grid)
        .build();
    content.append(&scroll);

    let close = gtk::Button::with_label("Close");
    close.set_halign(gtk::Align::End);
    close.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });
    content.append(&close);

    dialog.set_child(Some(&content));
    dialog.present(Some(parent));
}

fn refresh_saved_projects(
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
                feedback.set_text(&format!("Could not load saved projects: {error}"));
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
            .title(project.name.as_str())
            .subtitle(format!("@{} · {}", project.owner, description))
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
                                            matches!(
                                                build.state.as_deref().unwrap_or("unknown")
                                                    .to_ascii_lowercase().as_str(),
                                                "failed" | "error"
                                            )
                                        })
                                        .count();
                                    let summary = format!(
                                        "{} package(s) · {} · {}",
                                        monitor.packages.len(),
                                        freshness,
                                        targets
                                    );
                                    row.set_subtitle(&summary);
                                    feedback.set_text(&format!(
                                        "Health checked for {}/{}: {} failed target(s) reported. Build status is informational, not a security assessment.",
                                        name, owner, failed
                                    ));
                                    let _ = super::record_activity(
                                        "Project health check".to_string(),
                                        format!("{activity_owner}/{activity_name}"),
                                        format!("{} package(s); {failed} failed target(s)", monitor.packages.len()),
                                    )
                                    .await;
                                }
                                Ok(Err(error)) => {
                                    row.set_subtitle(&format!("Health check failed: {error}"));
                                    feedback.set_text(&format!(
                                        "Could not check {}/{}: {error}",
                                        name, owner
                                    ));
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
                                Ok(Err(error)) => feedback.set_text(&format!("Recovery failed: {error}")),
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
