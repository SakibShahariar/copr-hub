use super::project_details::confirm_package_operation;
use super::*;

#[derive(Clone)]
struct StatusArea {
    status: adw::StatusPage,
    card: gtk::Box,
}

pub(super) fn build_installed_page(parent: &adw::ApplicationWindow) -> gtk::Widget {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = gtk::Label::builder()
        .label("Installed")
        .xalign(0.0)
        .hexpand(true)
        .build();
    title.add_css_class("title-1");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_icon_name("view-refresh-symbolic");
    let check_updates = gtk::Button::with_label("Check updates");
    check_updates.set_tooltip_text(Some(
        "Check enabled repositories for available upgrades to installed COPR packages",
    ));
    heading.append(&title);
    heading.append(&check_updates);
    heading.append(&refresh);
    content.append(&heading);
    let subtitle = gtk::Label::builder()
        .label("Packages installed from COPR repositories, with available upgrade candidates from enabled repositories.")
        .xalign(0.0)
        .wrap(true)
        .build();
    subtitle.add_css_class("dim-label");
    content.append(&subtitle);

    let controls = adw::PreferencesGroup::builder()
        .title("Package list")
        .description("Filter the installed packages without another DNF query.")
        .build();
    let search_row = adw::ActionRow::builder()
        .title("Filter packages")
        .subtitle("Package name, version, or repository")
        .build();
    let filter = gtk::SearchEntry::builder()
        .placeholder_text("Name, version, or repository")
        .tooltip_text("Filter the installed COPR package list without making another DNF query")
        .width_request(240)
        .hexpand(true)
        .build();
    search_row.add_suffix(&filter);
    controls.add(&search_row);

    let mode_row = adw::ActionRow::builder()
        .title("Show")
        .subtitle("All installed packages or only those with upgrade candidates")
        .build();
    let filter_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let all_filter = gtk::ToggleButton::with_label("All");
    all_filter.add_css_class("pill");
    all_filter.set_active(true);
    let updates_filter = gtk::ToggleButton::with_label("Updates available");
    updates_filter.add_css_class("pill");
    updates_filter.set_group(Some(&all_filter));
    filter_row.append(&all_filter);
    filter_row.append(&updates_filter);
    mode_row.add_suffix(&filter_row);
    controls.add(&mode_row);
    content.append(&controls);

    let status = adw::StatusPage::builder()
        .icon_name("package-x-generic-symbolic")
        .title("Reading installed packages")
        .description("Querying DNF for packages installed from COPR repositories…")
        .build();
    status.set_vexpand(false);
    content.append(&status);

    let filter_mode = Rc::new(std::cell::Cell::new(false));
    let feedback = gtk::Label::builder()
        .label("Checking installed packages…")
        .xalign(0.0)
        .wrap(true)
        .build();
    feedback.add_css_class("dim-label");
    feedback.set_hexpand(true);
    feedback.set_visible(false);
    let feedback_card = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    feedback_card.set_hexpand(true);
    feedback_card.set_margin_top(4);
    feedback_card.set_margin_bottom(4);
    feedback_card.set_margin_start(4);
    feedback_card.set_margin_end(4);
    feedback_card.add_css_class("card");
    let feedback_icon = gtk::Image::from_icon_name("dialog-information-symbolic");
    feedback_icon.set_valign(gtk::Align::Center);
    feedback_card.append(&feedback_icon);
    feedback_card.append(&feedback);
    let repair_permissions = gtk::Button::with_label("Fix DNF permissions");
    repair_permissions.set_tooltip_text(Some(
        "Restore the DNF5 package-state file permissions so regular-user package queries can work.",
    ));
    repair_permissions.set_visible(false);
    feedback_card.append(&repair_permissions);
    feedback_card.set_visible(false);
    content.append(&feedback_card);

    let list = gtk::ListBox::new();
    list.set_visible(false);
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    let filter_query = Rc::new(RefCell::new(String::new()));
    list.set_filter_func({
        let filter_query = filter_query.clone();
        let filter_mode = filter_mode.clone();
        move |row| {
            let metadata = row.widget_name().to_ascii_lowercase();
            let updates_only = filter_mode.get();
            if updates_only && !metadata.contains("[update-available]") {
                return false;
            }
            let query = filter_query.borrow().trim().to_ascii_lowercase();
            query.is_empty() || metadata.contains(&query)
        }
    });
    filter.connect_search_changed({
        let filter_query = filter_query.clone();
        let list = list.clone();
        let feedback_card = feedback_card.clone();
        let feedback = feedback.clone();
        move |entry| {
            let query = entry.text().trim().to_string();
            *filter_query.borrow_mut() = query.clone();
            list.invalidate_filter();
            feedback_card.set_visible(true);
            feedback.set_visible(true);
            if query.is_empty() {
                feedback.set_text("Showing all installed COPR packages.");
            } else {
                feedback.set_text(&format!("Filtering installed packages by “{query}”."));
            }
        }
    });
    content.append(&list);

    all_filter.connect_toggled({
        let filter_mode = filter_mode.clone();
        let list = list.clone();
        move |button| {
            if button.is_active() {
                filter_mode.set(false);
                list.invalidate_filter();
            }
        }
    });
    updates_filter.connect_toggled({
        let filter_mode = filter_mode.clone();
        let list = list.clone();
        move |button| {
            if button.is_active() {
                filter_mode.set(true);
                list.invalidate_filter();
            }
        }
    });

    refresh.connect_clicked({
        let status = status.clone();
        let feedback_card = feedback_card.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let repair_permissions = repair_permissions.clone();
        let parent = parent.clone();
        move |_| {
            refresh_installed_packages(
                &parent,
                &status,
                &list,
                &feedback_card,
                &feedback,
                &repair_permissions,
            )
        }
    });
    check_updates.connect_clicked({
        let status = status.clone();
        let feedback_card = feedback_card.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let repair_permissions = repair_permissions.clone();
        let parent = parent.clone();
        move |_| {
            refresh_installed_package_updates(
                &parent,
                &status,
                &list,
                &feedback_card,
                &feedback,
                &repair_permissions,
            )
        }
    });
    repair_permissions.connect_clicked({
        let status = status.clone();
        let feedback_card = feedback_card.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let repair_permissions = repair_permissions.clone();
        let parent = parent.clone();
        move |button| {
            button.set_sensitive(false);
            button.set_label("Repairing…");
            feedback_card.set_visible(true);
            feedback.set_visible(true);
            feedback.set_text("Requesting administrator authorization to repair DNF5 permissions…");
            let status = status.clone();
            let feedback_card = feedback_card.clone();
            let list = list.clone();
            let feedback = feedback.clone();
            let repair_permissions = repair_permissions.clone();
            let parent = parent.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                match gtk::gio::spawn_blocking(system::repair_dnf5_system_state_permissions).await {
                    Ok(Ok(())) => {
                        repair_permissions.set_visible(false);
                        repair_permissions.set_sensitive(true);
                        repair_permissions.set_label("Fix DNF permissions");
                        refresh_installed_packages(
                            &parent,
                            &status,
                            &list,
                            &feedback_card,
                            &feedback,
                            &repair_permissions,
                        );
                    }
                    Ok(Err(error)) => {
                        feedback.set_text(&error);
                        repair_permissions.set_sensitive(true);
                        repair_permissions.set_label("Try again");
                    }
                    Err(_) => {
                        feedback.set_text("The DNF5 permission repair failed unexpectedly.");
                        repair_permissions.set_sensitive(true);
                        repair_permissions.set_label("Try again");
                    }
                }
            });
        }
    });
    refresh_installed_packages(
        parent,
        &status,
        &list,
        &feedback_card,
        &feedback,
        &repair_permissions,
    );

    scroll_page(&content)
}

fn refresh_installed_packages(
    parent: &adw::ApplicationWindow,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback_card: &gtk::Box,
    feedback: &gtk::Label,
    repair_permissions: &gtk::Button,
) {
    repair_permissions.set_visible(false);
    repair_permissions.set_sensitive(true);
    repair_permissions.set_label("Fix DNF permissions");
    show_status(
        status,
        list,
        feedback,
        "package-x-generic-symbolic",
        "Reading installed packages",
        "Querying DNF for packages installed from COPR repositories…",
    );
    feedback_card.set_visible(false);
    clear_list_box(list);

    let parent = parent.clone();
    let status = status.clone();
    let list = list.clone();
    let feedback_card = feedback_card.clone();
    let area = StatusArea {
        status: status.clone(),
        card: feedback_card.clone(),
    };
    let feedback = feedback.clone();
    let repair_permissions = repair_permissions.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let response = gtk::gio::spawn_blocking(system::list_installed_copr_packages).await;
        match response {
            Ok(Ok(packages)) if packages.is_empty() => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "package-x-generic-symbolic",
                    "No COPR packages installed",
                    "DNF did not report any packages installed from COPR repositories.",
                );
            }
            Ok(Ok(packages)) => {
                let count = packages.len();
                show_content(&status, &list, &feedback);
                feedback_card.set_visible(true);
                render_installed_package_rows(
                    &parent,
                    &area,
                    &list,
                    &feedback,
                    &repair_permissions,
                    packages,
                    std::collections::HashMap::new(),
                );
                feedback.set_text(&format!(
                    "{count} installed COPR package(s). Use Check updates to compare them with enabled repositories."
                ));
            }
            Ok(Err(error)) => {
                clear_list_box(&list);
                if system::dnf5_system_state_permission_repair_available(&error) {
                    show_content(&status, &list, &feedback);
                    feedback_card.set_visible(true);
                    feedback.set_text(&format!(
                        "{error}\n\nCopr Hub can restore the expected DNF5 file permissions. Select Fix DNF permissions to authorize that repair."
                    ));
                    repair_permissions.set_visible(true);
                } else {
                    show_status(
                        &status,
                        &list,
                        &feedback,
                        "dialog-error-symbolic",
                        "Could not read installed packages",
                        &error,
                    );
                }
            }
            Err(_) => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "dialog-error-symbolic",
                    "Could not read installed packages",
                    "The background package query failed unexpectedly.",
                );
                repair_permissions.set_visible(false);
            }
        }
    });
}

fn refresh_installed_package_updates(
    parent: &adw::ApplicationWindow,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback_card: &gtk::Box,
    feedback: &gtk::Label,
    repair_permissions: &gtk::Button,
) {
    repair_permissions.set_visible(false);
    show_status(
        status,
        list,
        feedback,
        "package-x-generic-symbolic",
        "Checking for updates",
        "Comparing installed COPR packages with enabled repositories…",
    );
    feedback_card.set_visible(false);
    clear_list_box(list);

    let parent = parent.clone();
    let status = status.clone();
    let list = list.clone();
    let feedback_card = feedback_card.clone();
    let area = StatusArea {
        status: status.clone(),
        card: feedback_card.clone(),
    };
    let feedback = feedback.clone();
    let repair_permissions = repair_permissions.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let response = gtk::gio::spawn_blocking(|| {
            (
                system::list_installed_copr_packages(),
                system::list_package_updates(),
            )
        })
        .await;

        match response {
            Ok((Ok(packages), Ok(_candidates))) if packages.is_empty() => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "package-x-generic-symbolic",
                    "No COPR packages installed",
                    "DNF did not report any packages installed from COPR repositories.",
                );
            }
            Ok((Ok(packages), Ok(candidates))) => {
                show_content(&status, &list, &feedback);
                feedback_card.set_visible(true);
                let installed_names = packages
                    .iter()
                    .map(|package| package.name.as_str())
                    .collect::<std::collections::HashSet<_>>();
                let mut updates: std::collections::HashMap<
                    String,
                    Vec<system::AvailablePackageUpdate>,
                > = std::collections::HashMap::new();
                for candidate in candidates {
                    if installed_names.contains(candidate.name.as_str()) {
                        updates
                            .entry(candidate.name.clone())
                            .or_default()
                            .push(candidate);
                    }
                }
                let updated_packages = updates.len();
                let package_count = packages.len();
                render_installed_package_rows(
                    &parent,
                    &area,
                    &list,
                    &feedback,
                    &repair_permissions,
                    packages,
                    updates,
                );
                if updated_packages > 0 {
                    feedback.set_text(&format!(
                        "DNF found upgrade candidates in enabled repositories for {updated_packages} of {package_count} installed COPR package(s). Candidate versions and repository IDs are shown on each row. This is not a security audit."
                    ));
                } else {
                    feedback.set_text(&format!(
                        "DNF found no upgrade candidates in enabled repositories for {package_count} installed COPR package(s). This is not a security audit."
                    ));
                }
            }
            Ok((Ok(packages), Err(error))) => {
                show_content(&status, &list, &feedback);
                feedback_card.set_visible(true);
                render_installed_package_rows(
                    &parent,
                    &area,
                    &list,
                    &feedback,
                    &repair_permissions,
                    packages,
                    std::collections::HashMap::new(),
                );
                feedback.set_text(&format!(
                    "Could not check available updates: {error}. Installed packages are still shown."
                ));
            }
            Ok((Err(error), _)) => {
                clear_list_box(&list);
                if system::dnf5_system_state_permission_repair_available(&error) {
                    show_content(&status, &list, &feedback);
                    feedback_card.set_visible(true);
                    feedback.set_text(&format!(
                        "Could not read installed COPR packages: {error}\n\nCopr Hub can restore the expected DNF5 file permissions. Select Fix DNF permissions to authorize that repair."
                    ));
                    repair_permissions.set_visible(true);
                } else {
                    show_status(
                        &status,
                        &list,
                        &feedback,
                        "dialog-error-symbolic",
                        "Could not read installed packages",
                        &error,
                    );
                }
            }
            Err(_) => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "dialog-error-symbolic",
                    "Could not check for updates",
                    "The background update query failed unexpectedly.",
                );
                repair_permissions.set_visible(false);
            }
        }
    });
}

fn render_installed_package_rows(
    parent: &adw::ApplicationWindow,
    area: &StatusArea,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    repair_permissions: &gtk::Button,
    packages: Vec<system::InstalledCoprPackage>,
    updates: std::collections::HashMap<String, Vec<system::AvailablePackageUpdate>>,
) {
    clear_list_box(list);
    for package in packages {
        let update_text = updates.get(&package.name).map(|candidates| {
            let versions = candidates
                .iter()
                .take(3)
                .map(|candidate| format!("{} ({})", candidate.version, candidate.repository))
                .collect::<Vec<_>>()
                .join(", ");
            let extra = if candidates.len() > 3 {
                format!(" and {} more candidate(s)", candidates.len() - 3)
            } else {
                String::new()
            };
            format!(" · Upgrade candidate: {versions}{extra}")
        });
        let subtitle = format!(
            "{} · {}{}",
            package.version,
            package.repository,
            update_text.as_deref().unwrap_or("")
        );
        let row = adw::ActionRow::builder()
            .title(package.name.as_str())
            .subtitle(subtitle)
            .subtitle_lines(2)
            .build();
        row.set_widget_name(&format!(
            "{} {} {} {}{}",
            package.name,
            package.version,
            package.repository,
            update_text.as_deref().unwrap_or(""),
            if updates.contains_key(&package.name) {
                " [update-available]"
            } else {
                ""
            }
        ));
        row.add_prefix(&gtk::Image::from_icon_name("package-x-generic-symbolic"));
        if updates.contains_key(&package.name) {
            let update_badge = gtk::Label::new(Some("Update available"));
            update_badge.add_css_class("warning");
            update_badge.set_tooltip_text(Some(
                "DNF found an upgrade candidate in an enabled repository. The candidate version and repository ID are shown in the row details; this does not indicate security importance.",
            ));
            row.add_suffix(&update_badge);
        }

        let dependencies = gtk::Button::with_label("Dependencies");
        dependencies.set_tooltip_text(Some(
            "Inspect direct requirements and installed packages that require this package",
        ));
        dependencies.set_valign(gtk::Align::Center);
        dependencies.add_css_class("flat");
        dependencies.connect_clicked({
            let parent = parent.clone();
            let package_name = package.name.clone();
            let action_button = dependencies.clone();
            move |_| show_package_dependency_impact(&parent, &package_name, &action_button)
        });
        row.add_suffix(&dependencies);

        let remove = gtk::Button::with_label("Remove");
        remove.set_valign(gtk::Align::Center);
        remove.add_css_class("destructive-action");
        remove.connect_clicked({
            let parent = parent.clone();
            let status = area.status.clone();
            let feedback_card = area.card.clone();
            let package_name = package.name.clone();
            let list = list.clone();
            let feedback = feedback.clone();
            let repair_permissions = repair_permissions.clone();
            let action_button = remove.clone();
            move |_| {
                let refresh_status = status.clone();
                let refresh_card = feedback_card.clone();
                let refresh_list = list.clone();
                let refresh_feedback = feedback.clone();
                let refresh_parent = parent.clone();
                let refresh_repair_permissions = repair_permissions.clone();
                confirm_package_operation(
                    &parent,
                    package_name.clone(),
                    false,
                    feedback.clone(),
                    &action_button,
                    move || {
                        refresh_installed_packages(
                            &refresh_parent,
                            &refresh_status,
                            &refresh_list,
                            &refresh_card,
                            &refresh_feedback,
                            &refresh_repair_permissions,
                        )
                    },
                );
            }
        });
        row.add_suffix(&remove);
        list.append(&row);
    }
}

fn show_package_dependency_impact(
    parent: &adw::ApplicationWindow,
    package_name: &str,
    action_button: &gtk::Button,
) {
    action_button.set_sensitive(false);
    let dialog = adw::Dialog::builder()
        .title(format!("Dependency impact: {package_name}"))
        .content_width(560)
        .content_height(620)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(20);
    content.set_margin_bottom(20);
    content.set_margin_start(20);
    content.set_margin_end(20);

    let heading = gtk::Label::builder()
        .label(format!("Dependency impact for {package_name}"))
        .xalign(0.0)
        .wrap(true)
        .build();
    heading.add_css_class("title-2");
    content.append(&heading);

    let status = gtk::Label::builder()
        .label("Reading the local RPM database…")
        .xalign(0.0)
        .wrap(true)
        .build();
    status.add_css_class("dim-label");
    content.append(&status);

    let requires_heading = gtk::Label::builder()
        .label("Direct requirements")
        .xalign(0.0)
        .build();
    requires_heading.add_css_class("title-3");
    content.append(&requires_heading);
    let requirements = gtk::Label::builder()
        .label("Loading…")
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    content.append(&requirements);

    let required_by_heading = gtk::Label::builder()
        .label("Installed packages that require this package")
        .xalign(0.0)
        .wrap(true)
        .build();
    required_by_heading.add_css_class("title-3");
    content.append(&required_by_heading);
    let required_by = gtk::Label::builder()
        .label("Loading…")
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    content.append(&required_by);

    let note = gtk::Label::builder()
        .label("Local RPM database only; no network refresh. This is a direct dependency view, not a complete DNF transaction preview. Optional dependencies and dependencies resolved only from remote metadata may not appear.")
        .xalign(0.0)
        .wrap(true)
        .build();
    note.add_css_class("dim-label");
    content.append(&note);

    let close = gtk::Button::with_label("Close");
    close.set_halign(gtk::Align::End);
    close.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });
    content.append(&close);

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&content)
        .build();
    dialog.set_child(Some(&scroll));
    dialog.connect_closed({
        let action_button = action_button.clone();
        move |_| {
            action_button.set_sensitive(true);
        }
    });
    dialog.present(Some(parent));

    let package_name = package_name.to_string();
    gtk::glib::MainContext::default().spawn_local(async move {
        let query_name = package_name.clone();
        let result = gtk::gio::spawn_blocking(move || {
            system::inspect_package_dependency_impact(&query_name)
        })
        .await;
        match result {
            Ok(Ok(impact)) => {
                let mut truncation_notes = Vec::new();
                if impact.requirements_total > impact.requirements.len() {
                    truncation_notes.push(format!(
                        "showing first {} of {} direct requirements",
                        impact.requirements.len(),
                        impact.requirements_total
                    ));
                }
                if impact.required_by_total > impact.required_by.len() {
                    truncation_notes.push(format!(
                        "showing first {} of {} installed dependents",
                        impact.required_by.len(),
                        impact.required_by_total
                    ));
                }
                if truncation_notes.is_empty() {
                    status.set_text("Dependency data loaded from the local RPM database.");
                } else {
                    status.set_text(&format!(
                        "Dependency data loaded from the local RPM database; {}",
                        truncation_notes.join("; ")
                    ));
                }
                let requirements_text = if impact.requirements.is_empty() {
                    "No direct requirements were reported.".to_string()
                } else {
                    impact.requirements.join("\n")
                };
                requirements.set_text(&requirements_text);
                let required_by_text = if impact.required_by.is_empty() {
                    "No installed package was reported as requiring this package.".to_string()
                } else {
                    impact.required_by.join("\n")
                };
                required_by.set_text(&required_by_text);
            }
            Ok(Err(error)) => {
                status.set_text(&format!("Could not inspect dependencies: {error}"));
                requirements.set_text("Unavailable.");
                required_by.set_text("Unavailable.");
            }
            Err(_) => {
                status.set_text("The background dependency query failed unexpectedly.");
                requirements.set_text("Unavailable.");
                required_by.set_text("Unavailable.");
            }
        }
    });
}
