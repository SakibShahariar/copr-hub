use super::*;

pub(super) fn show_repository_details(
    navigation: &adw::NavigationView,
    repository: &system::CoprRepository,
    actions_group: &adw::PreferencesGroup,
) {
    let page = adw::NavigationPage::builder()
        .title(repository.name.as_str())
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let title = gtk::Label::builder()
        .label(&repository.name)
        .xalign(0.0)
        .build();
    title.add_css_class("title-1");
    content.append(&title);
    let subtitle = gtk::Label::builder()
        .label(&repository.id)
        .xalign(0.0)
        .wrap(true)
        .build();
    subtitle.add_css_class("dim-label");
    content.append(&subtitle);

    let overview = adw::PreferencesGroup::builder()
        .title("Repository")
        .description("Configuration read from this system.")
        .build();
    overview.add(
        &adw::ActionRow::builder()
            .title("Status")
            .subtitle(if repository.enabled {
                "Enabled"
            } else {
                "Disabled"
            })
            .build(),
    );
    overview.add(
        &adw::ActionRow::builder()
            .title("Configuration file")
            .subtitle(esc(&repository.file.display().to_string()))
            .subtitle_lines(2)
            .build(),
    );
    content.append(&overview);

    let actions_heading = gtk::Label::builder().label("Actions").xalign(0.0).build();
    actions_heading.add_css_class("title-3");
    content.append(&actions_heading);
    content.append(actions_group);

    let header = adw::HeaderBar::new();
    header.set_show_back_button(true);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&content)
        .build();
    toolbar.set_content(Some(&scroll));
    page.set_child(Some(&toolbar));
    navigation.push(&page);
}

pub(super) fn set_installed_origin_summary(row: &adw::ActionRow, packages: &[String]) {
    if packages.is_empty() {
        row.set_subtitle("No RPMs report this as their recorded install origin");
        row.set_tooltip_text(Some(
            "This is DNF recorded install-origin data, not proof that the repository currently provides the package or would supply an upgrade.",
        ));
        return;
    }

    let names = packages.join(", ");
    let preview = packages.iter().take(5).cloned().collect::<Vec<_>>();
    let remaining = packages.len().saturating_sub(preview.len());
    let text = if remaining == 0 {
        format!("Recorded install origin: {}", preview.join(", "))
    } else {
        format!(
            "Recorded install origin: {}, +{remaining} more",
            preview.join(", ")
        )
    };
    row.set_subtitle(&esc(&text));
    row.set_tooltip_text(Some(&format!(
        "DNF recorded these RPM install origins. This does not prove the repository currently provides them or would supply an upgrade.\n\nPackages: {names}"
    )));
}

pub(super) fn confirm_repository_toggle(
    context: &RepositoryContext<'_>,
    repository: &system::CoprRepository,
    action_button: &gtk::Button,
) {
    let RepositoryContext {
        parent,
        navigation,
        status,
        list,
        feedback,
        refresh_button,
    } = *context;
    action_button.set_sensitive(false);
    let fedora_release = system::current_fedora_release();
    if repository.enabled {
        show_repository_toggle_dialog(context, repository, action_button, None);
        return;
    }

    let Some(project_spec) = system::copr_project_spec_from_repository_id(&repository.id) else {
        show_repository_toggle_dialog(
            context,
            repository,
            action_button,
            Some((fedora_release, copr::FedoraCompatibility::Unknown)),
        );
        return;
    };
    let Some((owner, project)) = project_spec.split_once('/') else {
        show_repository_toggle_dialog(
            context,
            repository,
            action_button,
            Some((fedora_release, copr::FedoraCompatibility::Unknown)),
        );
        return;
    };

    if fedora_release.is_none() {
        show_repository_toggle_dialog(
            context,
            repository,
            action_button,
            Some((None, copr::FedoraCompatibility::Unknown)),
        );
        return;
    }

    feedback.set_visible(true);
    feedback.set_text("Checking COPR build targets for Fedora compatibility…");
    let owner = owner.to_string();
    let project = project.to_string();
    let parent = parent.clone();
    let navigation = navigation.clone();
    let status = status.clone();
    let repository = repository.clone();
    let list = list.clone();
    let feedback = feedback.clone();
    let action_button = action_button.clone();
    let refresh_button = refresh_button.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result =
            gtk::gio::spawn_blocking(move || copr::fetch_project_monitor(&owner, &project)).await;
        let compatibility = match result {
            Ok(Ok(monitor)) => copr::fedora_compatibility(&monitor, fedora_release),
            Ok(Err(_)) | Err(_) => copr::FedoraCompatibility::Unknown,
        };
        let dialog_context = RepositoryContext {
            parent: &parent,
            navigation: &navigation,
            status: &status,
            list: &list,
            feedback: &feedback,
            refresh_button: &refresh_button,
        };
        show_repository_toggle_dialog(
            &dialog_context,
            &repository,
            &action_button,
            Some((fedora_release, compatibility)),
        );
    });
}

fn show_repository_toggle_dialog(
    context: &RepositoryContext<'_>,
    repository: &system::CoprRepository,
    action_button: &gtk::Button,
    compatibility: Option<(Option<u32>, copr::FedoraCompatibility)>,
) {
    let RepositoryContext {
        parent,
        navigation,
        status,
        list,
        feedback,
        refresh_button,
    } = *context;
    let enabling = !repository.enabled;
    let action = if enabling { "Enable" } else { "Disable" };
    let action_past = if enabling { "enabled" } else { "disabled" };
    let (secondary_text, action_label) = if !enabling {
        (
            "This changes system-wide DNF repository configuration. You will be asked to authenticate."
                .to_string(),
            action.to_string(),
        )
    } else {
        match compatibility.unwrap_or((None, copr::FedoraCompatibility::Unknown)) {
            (Some(release), copr::FedoraCompatibility::Compatible) => (
                format!(
                    "COPR reports build targets for Fedora {release} on this architecture. Compatibility is informational; package availability can still vary."
                ),
                "Enable".to_string(),
            ),
            (Some(release), copr::FedoraCompatibility::PartiallyCompatible) => (
                format!(
                    "COPR reports Fedora {release} targets on this architecture for some packages, but not all. Some packages may be unavailable."
                ),
                "Enable".to_string(),
            ),
            (Some(release), copr::FedoraCompatibility::Incompatible) => (
                format!(
                    "No Fedora {release} build targets were reported. Packages may fail to install, target another release, or stop receiving updates. Choose Enable anyway to continue."
                ),
                "Enable anyway".to_string(),
            ),
            _ => (
                "Compatibility is unknown because the current Fedora release or COPR build-target data could not be determined. Review the project before enabling."
                    .to_string(),
                "Enable".to_string(),
            ),
        }
    };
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
        .heading(format!("{action} {}?", repository.name))
        .body(secondary_text)
        .extra_child(&cancel_button)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("accept", &action_label);
    if !enabling || action_label == "Enable anyway" {
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Destructive);
    } else {
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
    }
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    dialog.connect_response(Some("cancel"), {
        let action_button = action_button.clone();
        move |_dialog, _response| {
            action_button.set_sensitive(true);
        }
    });
    dialog.connect_response(Some("accept"), {
        let parent = parent.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let repository = repository.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let action_button = action_button.clone();
        let refresh_button = refresh_button.clone();
        let action_past = action_past.to_string();
        let cancel_button = cancel_button.clone();
        let cancel = cancel.clone();
        move |dialog, _response| {
            dialog.set_can_close(false);
            cancel_button.set_visible(true);
            feedback.set_visible(true);
            feedback.set_text("Applying repository change…");
            let repository_id = repository.id.clone();
            let activity_repository_id = repository.id.clone();
            let list = list.clone();
            let navigation = navigation.clone();
            let status = status.clone();
            let feedback = feedback.clone();
            let parent = parent.clone();
            let action_button = action_button.clone();
            let refresh_button = refresh_button.clone();
            let action_past = action_past.clone();
            let dialog = dialog.clone();
            let operation_cancel = cancel.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let result = gtk::gio::spawn_blocking(move || {
                    system::set_copr_repository_enabled_with_cancel(
                        &repository_id,
                        enabling,
                        &operation_cancel,
                    )
                })
                .await;
                dialog.set_can_close(true);
                dialog.close();
                match result {
                    Ok(Ok(())) => {
                        let notice = super::record_activity(
                            "Repository configuration".to_string(),
                            activity_repository_id.clone(),
                            format!("Repository {action_past}"),
                        )
                        .await
                        .err()
                        .map(|error| {
                            crate::ui::user_error(
                                "Repository changed, but activity history could not be saved",
                                &error,
                            )
                        });
                        refresh_repositories_with_notice(
                            &parent,
                            &navigation,
                            &status,
                            &list,
                            &feedback,
                            &refresh_button,
                            notice,
                        );
                    }
                    Ok(Err(error)) => {
                        action_button.set_sensitive(true);
                        feedback.set_text(&crate::ui::user_error(
                            "Repository operation failed",
                            &error,
                        ));
                    }
                    Err(_) => {
                        action_button.set_sensitive(true);
                        feedback.set_text("The repository operation failed unexpectedly.");
                    }
                }
            });
        }
    });
    dialog.present(Some(parent));
}

pub(super) fn confirm_repository_removal(
    context: &RepositoryContext<'_>,
    repository: &system::CoprRepository,
    action_button: &gtk::Button,
) {
    let RepositoryContext {
        parent,
        navigation,
        status,
        list,
        feedback,
        refresh_button,
    } = *context;
    action_button.set_sensitive(false);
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
        .heading(format!("Remove {}?", repository.name))
        .body(
            "This removes the COPR repository configuration from this system; it does not uninstall packages already installed from it. You will be asked to authenticate.",
        )
        .extra_child(&cancel_button)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("remove", "Remove repository");
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    dialog.connect_response(Some("cancel"), {
        let action_button = action_button.clone();
        move |_dialog, _response| {
            action_button.set_sensitive(true);
        }
    });
    dialog.connect_response(Some("remove"), {
        let parent = parent.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let repository = repository.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let action_button = action_button.clone();
        let refresh_button = refresh_button.clone();
        let cancel_button = cancel_button.clone();
        let cancel = cancel.clone();
        move |dialog, _response| {
            dialog.set_can_close(false);
            cancel_button.set_visible(true);
            feedback.set_visible(true);
            feedback.set_text("Removing repository…");
            let repository_id = repository.id.clone();
            let activity_repository_id = repository.id.clone();
            let list = list.clone();
            let navigation = navigation.clone();
            let status = status.clone();
            let feedback = feedback.clone();
            let parent = parent.clone();
            let action_button = action_button.clone();
            let refresh_button = refresh_button.clone();
            let dialog = dialog.clone();
            let operation_cancel = cancel.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let result = gtk::gio::spawn_blocking(move || {
                    system::remove_copr_repository_with_cancel(&repository_id, &operation_cancel)
                })
                .await;
                dialog.set_can_close(true);
                dialog.close();
                match result {
                    Ok(Ok(())) => {
                        let notice = super::record_activity(
                            "Repository configuration".to_string(),
                            activity_repository_id.clone(),
                            "Repository removed".to_string(),
                        )
                        .await
                        .err()
                        .map(|error| {
                            crate::ui::user_error(
                                "Repository changed, but activity history could not be saved",
                                &error,
                            )
                        });
                        refresh_repositories_with_notice(
                            &parent,
                            &navigation,
                            &status,
                            &list,
                            &feedback,
                            &refresh_button,
                            notice,
                        );
                    }
                    Ok(Err(error)) => {
                        action_button.set_sensitive(true);
                        feedback.set_text(&crate::ui::user_error(
                            "Repository operation failed",
                            &error,
                        ));
                    }
                    Err(_) => {
                        action_button.set_sensitive(true);
                        feedback.set_text("The repository operation failed unexpectedly.");
                    }
                }
            });
        }
    });
    dialog.present(Some(parent));
}
