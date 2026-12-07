use super::*;

pub(super) fn render_build_history(
    timeline: &gtk::ListBox,
    status: &gtk::Label,
    project: &copr::CoprProject,
    builds: &[copr::ProjectBuildEvent],
    fetched_at: Option<u64>,
    cached: bool,
) {
    clear_list_box(timeline);
    let source = if cached {
        format!(
            "Offline snapshot · {} · data may be stale",
            snapshots::cache_age_label(fetched_at)
        )
    } else {
        "Fetched live from COPR".to_string()
    };
    if builds.is_empty() {
        status.set_text(&format!("No recent build-history records. {source}"));
        return;
    }
    status.set_text(&format!(
        "Showing {} recent build record(s) · {source}. Older builds may be pruned by COPR, so this is not necessarily a complete lifetime history.",
        builds.len()
    ));
    for build in builds {
        let package_name = build
            .source_package
            .as_ref()
            .and_then(|source| source.name.as_deref())
            .unwrap_or("Unknown package");
        let version = build
            .source_package
            .as_ref()
            .and_then(|source| source.version.as_deref())
            .unwrap_or("version unavailable");
        let state = build.state.as_deref().unwrap_or("unknown");
        let timestamp = build
            .submitted_on
            .or(build.started_on)
            .or(build.ended_on)
            .and_then(format_build_timestamp);
        let date = timestamp.unwrap_or_else(|| "Timestamp unavailable".to_string());
        let target_summary = if build.chroots.is_empty() {
            "targets unavailable".to_string()
        } else {
            build.chroots.join(", ")
        };
        let row = adw::ActionRow::builder()
            .title(esc(&format!("{package_name} {version}")))
            .subtitle(esc(&format!("{state} · {date} · {target_summary}")))
            .subtitle_lines(2)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name(
            if copr::classify_build_state(state) == copr::BuildStateKind::Succeeded {
                "checkbox-checked-symbolic"
            } else if copr::classify_build_state(state) == copr::BuildStateKind::Failed {
                "dialog-error-symbolic"
            } else {
                "content-loading-symbolic"
            },
        ));
        if let Some(build_id) = build.id {
            let url = format!(
                "https://copr.fedorainfracloud.org/coprs/{}/{}/build/{}/",
                project.owner, project.name, build_id
            );
            let link = gtk::LinkButton::with_label(&url, "Open build");
            link.set_valign(gtk::Align::Center);
            row.add_suffix(&link);
        }
        timeline.append(&row);
    }
}

fn update_fedora_compatibility_status(label: &adw::ActionRow, monitor: &copr::ProjectMonitor) {
    match system::current_fedora_release() {
        Some(release) => match copr::fedora_compatibility(monitor, Some(release)) {
            copr::FedoraCompatibility::Compatible => label.set_subtitle(&format!(
                "Fedora compatibility: compatible · COPR reports Fedora {release} build targets for this architecture."
            )),
            copr::FedoraCompatibility::PartiallyCompatible => label.set_subtitle(&format!(
                "Fedora compatibility: partial · COPR reports Fedora {release} targets for this architecture for some packages, but not all."
            )),
            copr::FedoraCompatibility::Incompatible => label.set_subtitle(&format!(
                "Fedora compatibility: not compatible · no Fedora {release} build targets were reported."
            )),
            copr::FedoraCompatibility::Unknown => label.set_subtitle(
                "Fedora compatibility: unknown · this project has no reported build-target data.",
            ),
        },
        None => label.set_subtitle(
            "Fedora compatibility: unknown · the current Fedora release could not be detected.",
        ),
    }
}

pub(super) fn render_project_monitor(
    parent: &adw::NavigationPage,
    list: &gtk::ListBox,
    status: (&adw::ActionRow, &adw::ActionRow),
    upstream_status: &adw::ActionRow,
    matrix: &gtk::Grid,
    response: Result<copr::ProjectMonitor, String>,
    upstream_context: Option<(&upstream::UpstreamRelease, &str)>,
) {
    let (status, compatibility_status) = status;
    let upstream_release = upstream_context.map(|(release, _)| release);
    let homepage = upstream_context.map(|(_, homepage)| homepage);
    match &response {
        Ok(monitor) => update_fedora_compatibility_status(compatibility_status, monitor),
        Err(_) => compatibility_status
            .set_subtitle("Fedora compatibility: unknown · COPR build-target data is unavailable."),
    }
    clear_list_box(list);
    while let Some(child) = matrix.first_child() {
        matrix.remove(&child);
    }

    match response {
        Ok(monitor) if monitor.packages.is_empty() => {
            let empty = gtk::Label::new(Some(
                "No package/target data is available to build a matrix.",
            ));
            empty.set_xalign(0.0);
            matrix.attach(&empty, 0, 0, 1, 1);
            status.set_subtitle("COPR did not report any packages for this project.");
        }
        Ok(monitor) => {
            let target_count = monitor
                .packages
                .iter()
                .map(|package| package.chroots.len())
                .sum::<usize>();
            let freshness = copr::build_freshness_message(
                monitor.latest_build.as_ref(),
                gtk::glib::DateTime::now_local()
                    .map(|date| date.to_unix())
                    .unwrap_or(0),
            );
            render_build_target_matrix(matrix, &monitor.packages);
            let target_health = copr::build_target_health_summary(&monitor.packages);
            let newer = newer_matched_package_count(&monitor.packages, homepage, upstream_release);
            if newer > 0 {
                if let Some(current) = upstream_status.subtitle().as_deref() {
                    if !current.is_empty()
                        && !current.starts_with("Checking")
                        && !current.contains("package(s) with a newer upstream release")
                    {
                        upstream_status.set_subtitle(&format!(
                            "{current} · {newer} package(s) with a newer upstream release"
                        ));
                    }
                }
            }
            status.set_subtitle(&format!(
                "{} packages · {} package build-target entries. {} Build health by target: {}. Build status is informational, not a security assessment.",
                monitor.packages.len(),
                target_count,
                freshness,
                target_health
            ));

            for package in monitor.packages {
                let mut targets: Vec<_> = package.chroots.iter().collect();
                targets.sort_by_key(|(left, _)| *left);
                let summary = targets
                    .iter()
                    .take(3)
                    .map(|(target, build)| {
                        let state = build.state.as_deref().unwrap_or("unknown");
                        match build.pkg_version.as_deref() {
                            Some(version) => {
                                let freshness = upstream_release.zip(homepage).and_then(
                                    |(release, homepage)| {
                                        upstream::compare_package_version(
                                            homepage,
                                            &release.version,
                                            &package.name,
                                            version,
                                        )
                                    },
                                );
                                let indicator = if freshness == Some(std::cmp::Ordering::Greater) {
                                    " · upstream release newer"
                                } else {
                                    ""
                                };
                                format!("{target}: {state} ({version}){indicator}")
                            }
                            None => format!("{target}: {state}"),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                let row = adw::ActionRow::builder()
                    .title(esc(&package.name))
                    .subtitle(esc(&(if summary.is_empty() {
                        "No build-target information reported".to_string()
                    } else {
                        summary.clone()
                    })))
                    .subtitle_lines(2)
                    .build();
                row.add_prefix(&app_icon_image(
                    &[&package.name],
                    "package-x-generic-symbolic",
                    32,
                ));
                let has_newer_upstream = targets.iter().any(|(_, build)| {
                    build.pkg_version.as_deref().and_then(|version| {
                        upstream_release
                            .zip(homepage)
                            .and_then(|(release, homepage)| {
                                upstream::compare_package_version(
                                    homepage,
                                    &release.version,
                                    &package.name,
                                    version,
                                )
                            })
                    }) == Some(std::cmp::Ordering::Greater)
                });
                let has_failed_target = targets.iter().any(|(_, build)| {
                    copr::classify_build_state(build.state.as_deref().unwrap_or("unknown"))
                        == copr::BuildStateKind::Failed
                });
                let has_active_target = targets.iter().any(|(_, build)| {
                    copr::classify_build_state(build.state.as_deref().unwrap_or("unknown"))
                        == copr::BuildStateKind::InProgress
                });
                let mut searchable_metadata = format!("{} {}", package.name, summary);
                for (_, build) in &targets {
                    searchable_metadata.push(' ');
                    searchable_metadata.push_str(build.state.as_deref().unwrap_or("unknown"));
                    if let Some(version) = build.pkg_version.as_deref() {
                        searchable_metadata.push(' ');
                        searchable_metadata.push_str(version);
                    }
                }
                if has_newer_upstream {
                    searchable_metadata.push_str(" [upstream-update]");
                }
                if has_failed_target {
                    searchable_metadata.push_str(" [failed-build]");
                }
                if has_active_target {
                    searchable_metadata.push_str(" [active-build]");
                }
                row.set_widget_name(&searchable_metadata);

                if has_newer_upstream {
                    let label = gtk::Label::new(Some("Upstream newer"));
                    label.add_css_class("warning");
                    row.add_suffix(&label);
                }
                row.add_suffix(&gtk::Label::new(Some(&format!(
                    "{} targets",
                    targets.len()
                ))));

                let target_details: Vec<(String, String, Option<String>)> = targets
                    .iter()
                    .map(|(target, build)| {
                        (
                            (*target).to_string(),
                            build.state.as_deref().unwrap_or("unknown").to_string(),
                            build.pkg_version.clone(),
                        )
                    })
                    .collect();
                let details_button = gtk::Button::with_label("Build details");
                details_button.set_valign(gtk::Align::Center);
                details_button.add_css_class("flat");
                details_button.connect_clicked({
                    let parent = parent.clone();
                    let package_name = package.name.clone();
                    let target_details = target_details.clone();
                    move |_| show_build_targets(&parent, &package_name, &target_details)
                });
                row.add_suffix(&details_button);

                let install = gtk::Button::with_label("Install");
                install.set_valign(gtk::Align::Center);
                install.add_css_class("suggested-action");
                install.connect_clicked({
                    let parent = parent.clone();
                    let package_name = package.name.clone();
                    let status = status.clone();
                    let action_button = install.clone();
                    move |_| {
                        confirm_package_operation(
                            &parent,
                            package_name.clone(),
                            true,
                            status.clone(),
                            &action_button,
                            || {},
                        );
                    }
                });
                row.add_suffix(&install);
                list.append(&row);
            }
        }
        Err(error) => {
            status.set_subtitle(&crate::ui::user_error(
                "Could not load project build information",
                &error,
            ));
            let unavailable = gtk::Label::new(Some(
                "Build-target matrix unavailable because project data could not be loaded.",
            ));
            unavailable.set_xalign(0.0);
            matrix.attach(&unavailable, 0, 0, 1, 1);
        }
    }
}

fn render_build_target_matrix(matrix: &gtk::Grid, packages: &[copr::MonitoredPackage]) {
    let targets: std::collections::BTreeSet<String> = packages
        .iter()
        .flat_map(|package| package.chroots.keys().cloned())
        .collect();
    if targets.is_empty() {
        let empty = gtk::Label::new(Some("COPR did not report any build targets."));
        empty.set_xalign(0.0);
        matrix.attach(&empty, 0, 0, 1, 1);
        return;
    }

    let package_heading = gtk::Label::new(Some("Package"));
    package_heading.set_xalign(0.0);
    package_heading.add_css_class("heading");
    matrix.attach(&package_heading, 0, 0, 1, 1);

    let targets: Vec<String> = targets.into_iter().collect();
    for (column, target) in targets.iter().enumerate() {
        let heading = gtk::Label::builder()
            .label(target)
            .wrap(true)
            .max_width_chars(18)
            .build();
        heading.add_css_class("heading");
        matrix.attach(&heading, column as i32 + 1, 0, 1, 1);
    }

    for (row_index, package) in packages.iter().enumerate() {
        let row = row_index as i32 + 1;
        let package_label = gtk::Label::builder()
            .label(&package.name)
            .xalign(0.0)
            .wrap(true)
            .build();
        package_label.add_css_class("heading");
        matrix.attach(&package_label, 0, row, 1, 1);

        for (column, target) in targets.iter().enumerate() {
            let (label, class) = match package.chroots.get(target) {
                Some(build) => {
                    let state = build.state.as_deref().unwrap_or("unknown");
                    let class = match copr::classify_build_state(state) {
                        copr::BuildStateKind::Succeeded => "success",
                        copr::BuildStateKind::Failed => "error",
                        copr::BuildStateKind::InProgress => "warning",
                        copr::BuildStateKind::Other => "dim-label",
                    };
                    let version = build.pkg_version.as_deref().unwrap_or("");
                    let label = if version.is_empty() {
                        state.to_string()
                    } else {
                        format!("{state}\n{version}")
                    };
                    (label, class)
                }
                None => ("—".to_string(), "dim-label"),
            };
            let cell = gtk::Label::builder()
                .label(&label)
                .xalign(0.0)
                .yalign(0.5)
                .wrap(true)
                .selectable(true)
                .build();
            cell.set_margin_top(4);
            cell.set_margin_bottom(4);
            cell.set_margin_start(6);
            cell.set_margin_end(6);
            cell.add_css_class("caption");
            cell.add_css_class(class);
            matrix.attach(&cell, column as i32 + 1, row, 1, 1);
        }
    }
}

fn show_build_targets(
    parent: &adw::NavigationPage,
    package_name: &str,
    targets: &[(String, String, Option<String>)],
) {
    let dialog = adw::Dialog::builder()
        .title(esc(&format!("{package_name} build targets")))
        .content_width(520)
        .content_height(480)
        .build();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(20);
    content.set_margin_bottom(20);
    content.set_margin_start(20);
    content.set_margin_end(20);

    let heading = gtk::Label::builder()
        .label(format!("{} build target(s)", targets.len()))
        .xalign(0.0)
        .build();
    heading.add_css_class("title-2");
    content.append(&heading);

    let note = gtk::Label::builder()
        .label("Build states are reported by COPR and do not indicate whether a package is trustworthy.")
        .wrap(true)
        .xalign(0.0)
        .build();
    note.add_css_class("dim-label");
    content.append(&note);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    for (target, state, version) in targets {
        let subtitle = version
            .as_deref()
            .map(|version| format!("{state} · {version}"))
            .unwrap_or_else(|| state.clone());
        let row = adw::ActionRow::builder()
            .title(esc(target))
            .subtitle(esc(&subtitle))
            .subtitle_lines(2)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("package-x-generic-symbolic"));
        list.append(&row);
    }

    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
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

/// Destination for package-operation progress messages: a label on the
/// Installed page, or the status row subtitle on the project details page.
pub(crate) trait OperationFeedback: Clone + 'static {
    fn show(&self, text: &str);
}

impl OperationFeedback for gtk::Label {
    fn show(&self, text: &str) {
        self.set_text(text);
    }
}

impl OperationFeedback for adw::ActionRow {
    fn show(&self, text: &str) {
        self.set_subtitle(text);
    }
}

pub(crate) fn confirm_package_operation<F: Fn() + Clone + 'static, Feedback: OperationFeedback>(
    parent: &impl IsA<gtk::Widget>,
    package_name: String,
    install: bool,
    feedback: Feedback,
    action_button: &gtk::Button,
    on_success: F,
) {
    action_button.set_sensitive(false);
    let parent_widget = parent.upcast_ref::<gtk::Widget>().clone();
    let action = if install { "Install" } else { "Remove" };
    let cancel = system::new_cancel_handle();
    let cancel_button = gtk::Button::with_label("Cancel operation");
    cancel_button.add_css_class("destructive-action");
    cancel_button.set_halign(gtk::Align::End);
    cancel_button.set_visible(false);
    cancel_button.connect_clicked({
        let cancel = cancel.clone();
        let button = cancel_button.clone();
        move |_| {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            button.set_sensitive(false);
            button.set_label("Cancelling…");
        }
    });
    let dialog = adw::AlertDialog::builder()
        .heading(format!("{action} {package_name}?"))
        .body(
            "DNF will perform this system package operation and resolve dependencies. Administrator authentication is required. COPR is a community build service: install packages only from project owners you trust.",
        )
        .extra_child(&cancel_button)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("confirm", action);
    if install {
        dialog.set_response_appearance("confirm", adw::ResponseAppearance::Suggested);
    } else {
        dialog.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
    }
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    dialog.connect_response(Some("cancel"), {
        let action_button = action_button.clone();
        move |_dialog, _response| {
            action_button.set_sensitive(true);
        }
    });
    dialog.connect_response(
        Some("confirm"),
        {
            let package_name = package_name.clone();
            let feedback = feedback.clone();
            let action_button = action_button.clone();
            let cancel_button = cancel_button.clone();
            let cancel = cancel.clone();
            let parent_widget = parent_widget.clone();
            let action_lower = action.to_lowercase();
            move |dialog, _response| {
                dialog.set_can_close(false);
                cancel_button.set_visible(true);
                feedback.show(&format!(
                    "Waiting for DNF to {action_lower} {package_name}…"
                ));
                let package_name = package_name.clone();
                let feedback = feedback.clone();
                let action_button = action_button.clone();
                let dialog = dialog.clone();
                let parent_widget = parent_widget.clone();
                let on_success = on_success.clone();
                let operation_cancel = cancel.clone();
                gtk::glib::MainContext::default().spawn_local(async move {
                    let operation_name = package_name.clone();
                    let result = gtk::gio::spawn_blocking(move || {
                        system::set_package_installed_with_cancel(
                            &package_name,
                            install,
                            &operation_cancel,
                        )
                    })
                    .await;
                    dialog.set_can_close(true);
                    dialog.close();
                    match result {
                        Ok(Ok(())) => {
                            action_button.set_sensitive(true);
                            system::invalidate_installed_package_origins();
                            let action_past = if install { "installed" } else { "removed" };
                            match super::super::record_activity(
                                "Package operation".to_string(),
                                operation_name.clone(),
                                format!("Package {action_past} successfully"),
                            )
                            .await
                            {
                                Ok(()) => feedback.show(&format!("Package {action_past} successfully.")),
                                Err(error) => feedback.show(&crate::ui::user_error(
                                    &format!("Package {action_past} successfully, but activity history could not be saved"),
                                    &error,
                                )),
                            }
                            on_success();
                        }
                        Ok(Err(error)) => {
                            if !install && error.contains(system::METADATA_REFRESH_HINT) {
                                feedback.show(&error);
                                let retry_dialog = adw::AlertDialog::builder()
                                    .heading("Refresh DNF metadata?")
                                    .body("Removal needs newer repository metadata from the local DNF cache. Refresh it now and try the removal again?")
                                    .build();
                                retry_dialog.add_response("cancel", "Cancel");
                                retry_dialog.add_response("refresh", "Refresh and retry");
                                retry_dialog.set_response_appearance(
                                    "refresh",
                                    adw::ResponseAppearance::Suggested,
                                );
                                retry_dialog.set_default_response(Some("cancel"));
                                retry_dialog.set_close_response("cancel");
                                retry_dialog.connect_response(Some("cancel"), {
                                    let action_button = action_button.clone();
                                    move |_dialog, _response| {
                                        action_button.set_sensitive(true);
                                    }
                                });
                                retry_dialog.connect_response(Some("refresh"), {
                                    let parent_widget = parent_widget.clone();
                                    let feedback = feedback.clone();
                                    let action_button = action_button.clone();
                                    let on_success = on_success.clone();
                                    let operation_name = operation_name.clone();
                                    move |dialog, _response| {
                                        dialog.close();
                                        feedback.show("Refreshing DNF metadata…");
                                        let parent_widget = parent_widget.clone();
                                        let feedback = feedback.clone();
                                        let action_button = action_button.clone();
                                        let on_success = on_success.clone();
                                        let operation_name = operation_name.clone();
                                        gtk::glib::MainContext::default()
                                            .spawn_local(async move {
                                                let refresh_cancel =
                                                    system::new_cancel_handle();
                                                let refresh_result =
                                                    gtk::gio::spawn_blocking(move || {
                                                        system::refresh_dnf_metadata_with_cancel(
                                                            &refresh_cancel,
                                                        )
                                                    })
                                                    .await;
                                                match refresh_result {
                                                    Ok(Ok(())) => {
                                                        feedback.show(
                                                            "DNF metadata refreshed. Confirm the removal again.",
                                                        );
                                                        confirm_package_operation(
                                                            &parent_widget,
                                                            operation_name,
                                                            false,
                                                            feedback,
                                                            &action_button,
                                                            on_success,
                                                        );
                                                    }
                                                    Ok(Err(error)) => {
                                                        action_button.set_sensitive(true);
                                                        feedback.show(&error);
                                                    }
                                                    Err(_) => {
                                                        action_button.set_sensitive(true);
                                                        feedback.show(
                                                            "The background metadata refresh failed unexpectedly.",
                                                        );
                                                    }
                                                }
                                            });
                                    }
                                });
                                retry_dialog.present(Some(&parent_widget));
                            } else {
                                action_button.set_sensitive(true);
                                feedback.show(&error);
                            }
                        }
                        Err(_) => {
                            action_button.set_sensitive(true);
                            feedback.show("The background package operation failed unexpectedly.");
                        }
                    }
                });
            }
        },
    );
    dialog.present(Some(parent));
}
