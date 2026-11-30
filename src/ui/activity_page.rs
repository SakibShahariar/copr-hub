use super::*;

pub(super) fn build_activity_page(
    parent: &adw::ApplicationWindow,
    stack: &adw::ViewStack,
) -> gtk::Widget {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = gtk::Label::builder()
        .label("Activity")
        .xalign(0.0)
        .hexpand(true)
        .build();
    title.add_css_class("title-1");
    let export = gtk::Button::with_label("Export");
    export.set_icon_name("document-save-symbolic");
    export.set_tooltip_text(Some("Export activity history as JSON"));
    let import = gtk::Button::with_label("Import");
    import.set_icon_name("document-open-symbolic");
    import.set_tooltip_text(Some("Merge an activity-history JSON backup"));
    let clear = gtk::Button::with_label("Clear history");
    clear.add_css_class("destructive-action");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_icon_name("view-refresh-symbolic");

    let action_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    action_box.set_margin_top(12);
    action_box.set_margin_bottom(12);
    action_box.set_margin_start(12);
    action_box.set_margin_end(12);
    action_box.set_size_request(220, -1);
    for action in [&export, &import, &refresh, &clear] {
        action.set_halign(gtk::Align::Fill);
        action.add_css_class("flat");
        action_box.append(action);
    }
    let action_popover = gtk::Popover::new();
    action_popover.set_child(Some(&action_box));
    let action_menu = gtk::MenuButton::new();
    action_menu.set_icon_name("view-more-symbolic");
    action_menu.set_tooltip_text(Some("Activity history actions"));
    action_menu.add_css_class("flat");
    action_menu.set_popover(Some(&action_popover));

    heading.append(&title);
    heading.append(&action_menu);
    content.append(&heading);
    let subtitle = gtk::Label::builder()
        .label(
            "A local log of searches, saved projects, package operations, and repository changes.",
        )
        .xalign(0.0)
        .wrap(true)
        .build();
    subtitle.add_css_class("dim-label");
    content.append(&subtitle);

    let filters = adw::PreferencesGroup::builder()
        .title("Filter activity")
        .description("Narrow the local history without changing it.")
        .build();
    let filter = gtk::SearchEntry::builder()
        .placeholder_text("Action, target, or summary")
        .tooltip_text("Search the locally recorded activity without changing history")
        .width_request(240)
        .hexpand(true)
        .build();
    let search_row = adw::ActionRow::builder()
        .title("Search")
        .subtitle("Action, target, or summary")
        .build();
    search_row.add_suffix(&filter);
    filters.add(&search_row);

    let category =
        gtk::DropDown::from_strings(&["All", "Projects", "Packages", "Repositories", "Other"]);
    category.set_tooltip_text(Some("Filter activity by event category"));
    let category_row = adw::ActionRow::builder()
        .title("Category")
        .subtitle("Projects, packages, repositories, or other")
        .build();
    category_row.add_suffix(&category);
    filters.add(&category_row);

    let time_range =
        gtk::DropDown::from_strings(&["Any time", "Past 24 hours", "Past 7 days", "Past 30 days"]);
    time_range.set_tooltip_text(Some("Filter activity by age"));
    let time_row = adw::ActionRow::builder()
        .title("Time range")
        .subtitle("Any time, past day, week, or month")
        .build();
    time_row.add_suffix(&time_range);
    filters.add(&time_row);

    let clear_filters = gtk::Button::with_label("Clear filters");
    clear_filters.set_tooltip_text(Some("Reset text, category, and time filters"));
    let reset_row = adw::ActionRow::builder()
        .title("Reset filters")
        .subtitle("Restore the full history view")
        .build();
    reset_row.add_suffix(&clear_filters);
    filters.add(&reset_row);
    content.append(&filters);

    clear_filters.connect_clicked({
        let filter = filter.clone();
        let category = category.clone();
        let time_range = time_range.clone();
        move |_| {
            filter.set_text("");
            category.set_selected(0);
            time_range.set_selected(0);
        }
    });

    let status = adw::StatusPage::builder()
        .icon_name("document-properties-symbolic")
        .title("Loading activity")
        .description("Reading the local activity history…")
        .build();
    status.set_vexpand(false);
    content.append(&status);

    let feedback = gtk::Label::builder()
        .label("Activity history is stored locally on this user account.")
        .xalign(0.0)
        .wrap(true)
        .build();
    feedback.add_css_class("dim-label");
    feedback.set_visible(false);
    content.append(&feedback);

    let list = gtk::ListBox::new();
    list.set_visible(false);
    let refresh_generation = Rc::new(RefCell::new(0u64));
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_filter_func({
        let filter = filter.clone();
        let category = category.clone();
        let time_range = time_range.clone();
        move |row| {
            let query = filter.text().trim().to_lowercase();
            let category_name = match category.selected() {
                1 => "Projects",
                2 => "Packages",
                3 => "Repositories",
                4 => "Other",
                _ => "All",
            }
            .to_string();
            let range = match time_range.selected() {
                1 => "Past 24 hours",
                2 => "Past 7 days",
                3 => "Past 30 days",
                _ => "Any time",
            };
            let metadata = row.widget_name().to_lowercase();
            let mut parts = metadata.splitn(3, '|');
            let row_category = parts.next().unwrap_or_default();
            let timestamp = parts
                .next()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            let searchable = parts.next().unwrap_or_default();
            let now = gtk::glib::DateTime::now_utc()
                .map(|date_time| date_time.to_unix())
                .unwrap_or_default()
                .max(0) as u64;
            (query.is_empty() || searchable.contains(&query))
                && (category_name == "All" || row_category == category_name.to_lowercase())
                && activity::matches_time_range(timestamp, range, now)
        }
    });
    filter.connect_search_changed({
        let list = list.clone();
        move |_| list.invalidate_filter()
    });
    category.connect_selected_notify({
        let list = list.clone();
        move |_| list.invalidate_filter()
    });
    time_range.connect_selected_notify({
        let list = list.clone();
        move |_| list.invalidate_filter()
    });
    content.append(&list);

    export.connect_clicked({
        let parent = parent.clone();
        let feedback = feedback.clone();
        let filter = filter.clone();
        let category = category.clone();
        let time_range = time_range.clone();
        let export_button = export.clone();
        move |_| {
            let query = filter.text().to_string();
            let category_name = match category.selected() {
                1 => "Projects",
                2 => "Packages",
                3 => "Repositories",
                4 => "Other",
                _ => "All",
            }
            .to_string();
            let range = match time_range.selected() {
                1 => "Past 24 hours",
                2 => "Past 7 days",
                3 => "Past 30 days",
                _ => "Any time",
            }
            .to_string();
            let dialog = gtk::FileChooserNative::new(
                Some("Export activity history"),
                Some(&parent),
                gtk::FileChooserAction::Save,
                Some("Export"),
                Some("Cancel"),
            );
            dialog.set_current_name("copr-hub-activity.json");
            export_button.set_sensitive(false);
            dialog.connect_response({
                let feedback = feedback.clone();
                let export_button = export_button.clone();
                move |dialog, response| {
                    if response == gtk::ResponseType::Accept {
                        match dialog.file().and_then(|file| file.path()) {
                            Some(path) => {
                                let path_display = path.display().to_string();
                                feedback.set_text("Exporting activity history…");
                                let feedback = feedback.clone();
                                let export_button = export_button.clone();
                                let query = query.clone();
                                let category_name = category_name.clone();
                                let range = range.clone();
                                gtk::glib::MainContext::default().spawn_local(async move {
                                    let result = gtk::gio::spawn_blocking(move || {
                                        activity::export_filtered_to(
                                            &path,
                                            &query,
                                            &category_name,
                                            &range,
                                        )
                                    })
                                    .await;
                                    export_button.set_sensitive(true);
                                    match result {
                                        Ok(Ok(count)) => feedback.set_text(&format!(
                                            "Exported {count} activity event(s) to {path_display}."
                                        )),
                                        Ok(Err(error)) => feedback.set_text(&error),
                                        Err(_) => feedback.set_text(
                                            "The background activity export failed unexpectedly.",
                                        ),
                                    }
                                });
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
        let status = status.clone();
        let parent = parent.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let import_button = import.clone();
        let refresh_generation = refresh_generation.clone();
        move |_| {
            import_button.set_sensitive(false);
            let dialog = gtk::FileChooserNative::new(
                Some("Import activity history"),
                Some(&parent),
                gtk::FileChooserAction::Open,
                Some("Import"),
                Some("Cancel"),
            );
            dialog.connect_response({
                let status = status.clone();
                let list = list.clone();
                let feedback = feedback.clone();
                let import_button = import_button.clone();
                let refresh_generation = refresh_generation.clone();
                move |dialog, response| {
                    if response == gtk::ResponseType::Accept {
                        match dialog.file().and_then(|file| file.path()) {
                            Some(path) => {
                                feedback.set_text("Importing activity history…");
                                let status = status.clone();
                                let list = list.clone();
                                let feedback = feedback.clone();
                                let import_button = import_button.clone();
                                let refresh_generation = refresh_generation.clone();
                                gtk::glib::MainContext::default().spawn_local(async move {
                                    let result =
                                        gtk::gio::spawn_blocking(move || activity::import_from(&path))
                                            .await;
                                    import_button.set_sensitive(true);
                                    match result {
                                        Ok(Ok(summary)) => {
                                            refresh_activity(
                                                &status,
                                                &list,
                                                &feedback,
                                                &refresh_generation,
                                            );
                                            feedback.set_text(&format!(
                                                "Imported {} new event(s) from {} backup entries; skipped {} duplicate(s) and {} older event(s) beyond the history limit.",
                                                summary.added,
                                                summary.incoming,
                                                summary.duplicates,
                                                summary.dropped
                                            ));
                                        }
                                        Ok(Err(error)) => feedback.set_text(&error),
                                        Err(_) => feedback.set_text(
                                            "The background activity import failed unexpectedly.",
                                        ),
                                    }
                                });
                            }
                            None => {
                                feedback.set_text("Could not access the selected activity backup.");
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

    refresh.connect_clicked({
        let status = status.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let refresh_generation = refresh_generation.clone();
        move |_| refresh_activity(&status, &list, &feedback, &refresh_generation)
    });
    clear.connect_clicked({
        let status = status.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let parent = parent.clone();
        let clear_button = clear.clone();
        let refresh_generation = refresh_generation.clone();
        move |_| {
            let dialog = adw::AlertDialog::builder()
                .heading("Clear activity history?")
                .body("This permanently removes the local activity log. Saved projects will not be affected.")
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("clear", "Clear history");
            dialog.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            dialog.connect_response(Some("cancel"), |_dialog, _response| {});
            dialog.connect_response(
                Some("clear"),
                {
                    let status = status.clone();
                    let list = list.clone();
                    let feedback = feedback.clone();
                    let clear_button = clear_button.clone();
                    let refresh_generation = refresh_generation.clone();
                    move |dialog, _response| {
                        dialog.close();
                        feedback.set_visible(true);
                        feedback.set_text("Clearing activity history…");
                        clear_button.set_sensitive(false);
                        let status = status.clone();
                        let list = list.clone();
                        let feedback = feedback.clone();
                        let clear_button = clear_button.clone();
                        let refresh_generation = refresh_generation.clone();
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let result = gtk::gio::spawn_blocking(activity::clear).await;
                            clear_button.set_sensitive(true);
                            match result {
                                Ok(Ok(())) => {
                                    refresh_activity(
                                        &status,
                                        &list,
                                        &feedback,
                                        &refresh_generation,
                                    );
                                    feedback.set_visible(true);
                                    feedback.set_text("Activity history cleared.");
                                }
                                Ok(Err(error)) => feedback.set_text(&error),
                                Err(_) => feedback.set_text(
                                    "The background activity clear failed unexpectedly.",
                                ),
                            }
                        });
                    }
                },
            );
            dialog.present(Some(&parent));
        }
    });
    refresh_activity(&status, &list, &feedback, &refresh_generation);
    stack.connect_visible_child_name_notify({
        let status = status.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let stack = stack.clone();
        let refresh_generation = refresh_generation.clone();
        move |_| {
            if stack.visible_child_name().as_deref() == Some("activity") {
                refresh_activity(&status, &list, &feedback, &refresh_generation);
            }
        }
    });

    scroll_page(&content)
}

fn format_activity_timestamp(timestamp: u64) -> String {
    let Ok(timestamp) = i64::try_from(timestamp) else {
        return "Unknown time".to_string();
    };
    gtk::glib::DateTime::from_unix_local(timestamp)
        .and_then(|date_time| date_time.format("%Y-%m-%d %H:%M"))
        .map(|formatted| formatted.to_string())
        .unwrap_or_else(|_| "Unknown time".to_string())
}

fn refresh_activity(
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    generation: &Rc<RefCell<u64>>,
) {
    let request_id = {
        let mut generation = generation.borrow_mut();
        *generation = generation.wrapping_add(1);
        *generation
    };
    show_status(
        status,
        list,
        feedback,
        "document-properties-symbolic",
        "Loading activity",
        "Reading the local activity history…",
    );
    let status = status.clone();
    let list = list.clone();
    let feedback = feedback.clone();
    let generation = generation.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result = gtk::gio::spawn_blocking(activity::load).await;
        if *generation.borrow() != request_id {
            return;
        }
        clear_list_box(&list);
        match result {
            Ok(Ok(entries)) if entries.is_empty() => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "document-properties-symbolic",
                    "No activity yet",
                    "Project searches and repository changes will appear here.",
                );
            }
            Ok(Ok(entries)) => {
                show_content(&status, &list, &feedback);
                feedback.set_text(&format!(
                    "{} recent event(s) · stored locally",
                    entries.len()
                ));
                for entry in entries {
                    let row = adw::ActionRow::builder()
                        .title(format!("{} — {}", entry.action, entry.target))
                        .subtitle(format!(
                            "{} · {}",
                            format_activity_timestamp(entry.timestamp),
                            entry.summary
                        ))
                        .subtitle_lines(1)
                        .build();
                    row.set_widget_name(&format!(
                        "{}|{}|{} {} {}",
                        activity::category_for_action(&entry.action),
                        entry.timestamp,
                        entry.action,
                        entry.target,
                        entry.summary
                    ));
                    row.add_prefix(&gtk::Image::from_icon_name("document-properties-symbolic"));
                    list.append(&row);
                }
            }
            Ok(Err(error)) => {
                show_content(&status, &list, &feedback);
                feedback.set_text(&error);
                add_activity_recovery_action(&status, &list, &feedback, &generation);
            }
            Err(_) => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "dialog-error-symbolic",
                    "Could not read activity history",
                    "The background activity-history read failed unexpectedly.",
                );
            }
        }
    });
}

fn add_activity_recovery_action(
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    generation: &Rc<RefCell<u64>>,
) {
    let recover = gtk::Button::with_label("Preserve damaged history and start fresh…");
    recover.set_halign(gtk::Align::Start);
    recover.add_css_class("destructive-action");
    recover.connect_clicked({
        let status = status.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let generation = generation.clone();
        move |button| {
            feedback.set_visible(true);
            let status = status.clone();
            let dialog = adw::AlertDialog::builder()
                .heading("Preserve damaged activity history?")
                .body("Copr Hub will move the unreadable file to a timestamped .corrupt backup beside it, then start with an empty activity history. The original bytes will not be deleted.")
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("recover", "Preserve and recover");
            dialog.set_response_appearance("recover", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            dialog.connect_response(Some("cancel"), |_dialog, _response| {});
            dialog.connect_response(
                Some("recover"),
                {
                    let status = status.clone();
                    let list = list.clone();
                    let feedback = feedback.clone();
                    let generation = generation.clone();
                    let button = button.clone();
                    move |dialog, _response| {
                        dialog.close();
                        button.set_sensitive(false);
                        feedback.set_text("Preserving damaged activity history…");
                        let status = status.clone();
                        let list = list.clone();
                        let feedback = feedback.clone();
                        let generation = generation.clone();
                        let button = button.clone();
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let result = gtk::gio::spawn_blocking(activity::recover_corrupt).await;
                            button.set_sensitive(true);
                            match result {
                                Ok(Ok(backup)) => {
                                    refresh_activity(&status, &list, &feedback, &generation);
                                    feedback.set_visible(true);
                                    feedback.set_text(&format!(
                                        "Damaged history was preserved at {}. A fresh activity history is ready.",
                                        backup.display()
                                    ));
                                }
                                Ok(Err(error)) => feedback.set_text(&format!("Recovery failed: {error}")),
                                Err(_) => feedback.set_text("The activity-history recovery task failed unexpectedly."),
                            }
                        });
                    }
                },
            );
            dialog.present(None::<&gtk::Widget>);
        }
    });
    list.append(&recover);
}
