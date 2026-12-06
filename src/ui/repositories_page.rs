use super::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
struct RepositoryContext<'a> {
    parent: &'a adw::ApplicationWindow,
    navigation: &'a adw::NavigationView,
    status: &'a adw::StatusPage,
    list: &'a gtk::ListBox,
    feedback: &'a gtk::Label,
    refresh_button: &'a gtk::Button,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RepositoryOriginState {
    Loading,
    Available,
    Unavailable,
}

impl RepositoryOriginState {
    fn blocked_message(self) -> Option<&'static str> {
        match self {
            Self::Loading => Some(
                "Please wait for installed package-origin information before changing this repository.",
            ),
            Self::Available => None,
            Self::Unavailable => Some(
                "Recorded DNF install-origin information is unavailable. Refresh repositories before changing this repository.",
            ),
        }
    }
}

pub(super) fn build_repositories_page(
    parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
) -> gtk::Widget {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = gtk::Label::builder()
        .label("Repositories")
        .xalign(0.0)
        .hexpand(true)
        .build();
    title.add_css_class("title-1");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_icon_name("view-refresh-symbolic");
    heading.append(&title);
    heading.append(&refresh);
    content.append(&heading);
    let subtitle = gtk::Label::builder()
        .label("Enable, disable, and remove COPR repositories detected on this system.")
        .xalign(0.0)
        .wrap(true)
        .build();
    subtitle.add_css_class("dim-label");
    content.append(&subtitle);

    let controls = adw::PreferencesGroup::builder()
        .title("Repository list")
        .description("Filter the loaded repositories without rescanning the system.")
        .build();
    let filter_row = adw::ActionRow::builder()
        .title("Filter repositories")
        .subtitle("Name, ID, or configuration file")
        .build();
    let filter = gtk::SearchEntry::builder()
        .placeholder_text("Name, ID, or file")
        .tooltip_text("Filter the loaded repository list locally")
        .width_request(240)
        .hexpand(true)
        .build();
    filter_row.add_suffix(&filter);
    controls.add(&filter_row);
    content.append(&controls);

    let status = adw::StatusPage::builder()
        .icon_name("folder-symbolic")
        .title("Reading repositories")
        .description("Scanning COPR repository configuration…")
        .build();
    status.set_vexpand(false);
    content.append(&status);

    let feedback = gtk::Label::builder()
        .label("Reading repository configuration…")
        .xalign(0.0)
        .wrap(true)
        .build();
    feedback.add_css_class("dim-label");
    feedback.set_visible(false);
    content.append(&feedback);

    let list = gtk::ListBox::new();
    list.set_visible(false);
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_filter_func({
        let filter = filter.clone();
        move |row| {
            let query = filter.text().trim().to_ascii_lowercase();
            let name = row.widget_name().to_ascii_lowercase();
            if name == "repository-section" {
                return query.is_empty();
            }
            query.is_empty() || name.contains(&query)
        }
    });
    filter.connect_search_changed({
        let list = list.clone();
        move |_| list.invalidate_filter()
    });
    content.append(&list);

    refresh.connect_clicked({
        let refresh_button = refresh.clone();
        let navigation = navigation.clone();
        let status = status.clone();
        let list = list.clone();
        let feedback = feedback.clone();
        let parent = parent.clone();
        move |_| {
            refresh_repositories(
                &parent,
                &navigation,
                &status,
                &list,
                &feedback,
                &refresh_button,
            )
        }
    });
    refresh_repositories(parent, navigation, &status, &list, &feedback, &refresh);

    scroll_page(&content)
}

fn refresh_repositories(
    parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    refresh_button: &gtk::Button,
) {
    refresh_repositories_with_notice(
        parent,
        navigation,
        status,
        list,
        feedback,
        refresh_button,
        None,
    );
}

fn refresh_repositories_with_notice(
    parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    refresh_button: &gtk::Button,
    notice: Option<String>,
) {
    refresh_button.set_sensitive(false);
    system::invalidate_installed_package_origins();
    show_status(
        status,
        list,
        feedback,
        "folder-symbolic",
        "Reading repositories",
        "Scanning COPR repository configuration…",
    );
    clear_list_box(list);

    let parent = parent.clone();
    let navigation = navigation.clone();
    let status = status.clone();
    let list = list.clone();
    let feedback = feedback.clone();
    let refresh_button = refresh_button.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let response = gtk::gio::spawn_blocking(|| {
            let scan = system::scan_copr_repositories();
            // Prime the shared DNF origin cache here so repository rows can read
            // it without contending on a mutex or launching duplicate commands.
            system::warm_installed_package_origins();
            scan
        })
        .await;
        let mut notices = Vec::new();
        match response {
            Ok(Ok(scan)) => {
                if !scan.unreadable_files.is_empty() {
                    notices.push(format!(
                        "Skipped {} unreadable repository configuration file(s). Check file permissions and contents.",
                        scan.unreadable_files.len()
                    ));
                }
                render_repositories(
                    &parent,
                    &navigation,
                    &status,
                    &list,
                    &feedback,
                    &refresh_button,
                    Ok(scan.repositories),
                );
            }
            Ok(Err(error)) => {
                render_repositories(
                    &parent,
                    &navigation,
                    &status,
                    &list,
                    &feedback,
                    &refresh_button,
                    Err(error),
                );
            }
            Err(_) => {
                show_status(
                    &status,
                    &list,
                    &feedback,
                    "dialog-error-symbolic",
                    "Could not read repositories",
                    "The background repository scan failed unexpectedly.",
                );
            }
        }

        if let Some(notice) = notice {
            notices.push(notice);
        }
        if !notices.is_empty() {
            let current_feedback = feedback.text();
            feedback.set_visible(true);
            feedback.set_text(&format!("{current_feedback}\n{}", notices.join("\n")));
        }
        refresh_button.set_sensitive(true);
    });
}

fn render_repositories(
    parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
    refresh_button: &gtk::Button,
    response: Result<Vec<system::CoprRepository>, String>,
) {
    clear_list_box(list);
    match response {
        Ok(repositories) if repositories.is_empty() => {
            show_status(
                status,
                list,
                feedback,
                "folder-symbolic",
                "No COPR repositories found",
                "Add a COPR repository with DNF to see it here.",
            );
        }
        Ok(mut repositories) => {
            show_content(status, list, feedback);
            repositories.sort_by(|left, right| {
                right.enabled.cmp(&left.enabled).then_with(|| {
                    left.name
                        .to_ascii_lowercase()
                        .cmp(&right.name.to_ascii_lowercase())
                })
            });
            let enabled = repositories.iter().filter(|repo| repo.enabled).count();
            let disabled = repositories.len() - enabled;
            feedback.set_text(&format!(
                "{} COPR repositories found · {} enabled",
                repositories.len(),
                enabled
            ));

            let mut current_section = None;
            for repository in repositories {
                if current_section != Some(repository.enabled) {
                    current_section = Some(repository.enabled);
                    let section_title = if repository.enabled {
                        format!("Enabled · {enabled}")
                    } else {
                        format!("Disabled · {disabled}")
                    };
                    let section_row = adw::ActionRow::builder().title(esc(&section_title)).build();
                    section_row.set_selectable(false);
                    section_row.set_activatable(false);
                    section_row.add_css_class("dim-label");
                    section_row.set_widget_name("repository-section");
                    list.append(&section_row);
                }

                let status_text = if repository.enabled {
                    "Enabled"
                } else {
                    "Disabled"
                };
                let row = adw::ActionRow::builder()
                    .title(esc(&repository.name))
                    .subtitle(esc(&repository.id))
                    .subtitle_lines(1)
                    .build();
                row.set_widget_name(&format!(
                    "{} {} {}",
                    repository.name,
                    repository.id,
                    repository.file.display()
                ));
                row.set_tooltip_text(Some(&repository.file.display().to_string()));
                row.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));

                let status_label = gtk::Label::new(Some(status_text));
                status_label.add_css_class(if repository.enabled {
                    "success"
                } else {
                    "warning"
                });
                status_label.set_tooltip_text(Some("Repository enabled state"));
                row.add_suffix(&status_label);

                // Keep secondary information and less-used actions in a dialog,
                // rather than squeezing every control into the repository row.
                let actions_group = adw::PreferencesGroup::new();
                let file_name = repository
                    .file
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("repository file"))
                    .to_string_lossy();
                let file_row = adw::ActionRow::builder()
                    .title("Repository file")
                    .subtitle(esc(&file_name))
                    .subtitle_lines(3)
                    .build();
                file_row.set_tooltip_text(Some(&repository.file.display().to_string()));
                actions_group.add(&file_row);

                // Show installed package origins before a user disables or removes
                // a repository. A failed query is explicitly shown as unknown.
                let origin_state = Rc::new(Cell::new(RepositoryOriginState::Loading));
                let origin_row = adw::ActionRow::builder()
                    .title("Installed package origins")
                    .subtitle("Checking DNF recorded install origins…")
                    .subtitle_lines(6)
                    .build();
                actions_group.add(&origin_row);

                let repair_state = gtk::Button::with_label("Fix DNF permissions");
                repair_state.set_halign(gtk::Align::End);
                repair_state.add_css_class("flat");
                repair_state.set_visible(false);
                let repair_row = adw::ActionRow::builder()
                    .title("Repair permissions")
                    .build();
                repair_row.add_suffix(&repair_state);
                actions_group.add(&repair_row);
                {
                    let repository_id = repository.id.clone();
                    let origin_row = origin_row.clone();
                    let repair_state = repair_state.clone();
                    let origin_state = origin_state.clone();
                    gtk::glib::MainContext::default().spawn_local(async move {
                        let result = gtk::gio::spawn_blocking(move || {
                            system::installed_packages_from_repository(&repository_id)
                        })
                        .await;
                        match result {
                            Ok(Ok(packages)) if packages.is_empty() => {
                                origin_state.set(RepositoryOriginState::Available);
                                origin_row.set_subtitle(
                                    "No RPMs report this as their recorded install origin",
                                );
                                origin_row.set_tooltip_text(Some(
                                    "This is DNF recorded install-origin data, not proof that the repository currently provides the package or would supply an upgrade.",
                                ));
                            }
                            Ok(Ok(packages)) => {
                                origin_state.set(RepositoryOriginState::Available);
                                set_installed_origin_summary(&origin_row, &packages);
                            }
                            Ok(Err(error)) => {
                                origin_state.set(RepositoryOriginState::Unavailable);
                                origin_row.set_subtitle(&esc(&format!(
                                    "Could not read recorded DNF install origins: {error}"
                                )));
                                origin_row.set_tooltip_text(Some(&error));
                                repair_state.set_visible(
                                    system::dnf5_system_state_permission_repair_available(&error),
                                );
                            }
                            Err(_) => {
                                origin_state.set(RepositoryOriginState::Unavailable);
                                origin_row.set_subtitle("Recorded DNF install origins unavailable");
                                origin_row
                                    .set_tooltip_text(Some("The background DNF query failed."));
                            }
                        }
                    });
                }

                repair_state.connect_clicked({
                    let repository_id = repository.id.clone();
                    let origin_row = origin_row.clone();
                    let repair_state = repair_state.clone();
                    let origin_state = origin_state.clone();
                    move |button| {
                        origin_state.set(RepositoryOriginState::Loading);
                        button.set_sensitive(false);
                        button.set_label("Repairing…");
                        origin_row.set_subtitle(
                            "Requesting administrator authorization to repair DNF5 permissions…",
                        );
                        let repository_id = repository_id.clone();
                        let origin_row = origin_row.clone();
                        let repair_state = repair_state.clone();
                        let origin_state = origin_state.clone();
                        gtk::glib::MainContext::default().spawn_local(async move {
                            match gtk::gio::spawn_blocking(
                                system::repair_dnf5_system_state_permissions,
                            )
                            .await
                            {
                                Ok(Ok(())) => {
                                    system::invalidate_installed_package_origins();
                                    let query_id = repository_id.clone();
                                    match gtk::gio::spawn_blocking(move || {
                                        system::installed_packages_from_repository(&query_id)
                                    })
                                    .await
                                    {
                                        Ok(Ok(packages)) => {
                                            origin_state.set(RepositoryOriginState::Available);
                                            set_installed_origin_summary(&origin_row, &packages);
                                            repair_state.set_visible(false);
                                            repair_state.set_label("Fix DNF permissions");
                                            repair_state.set_sensitive(true);
                                        }
                                        Ok(Err(error)) => {
                                            origin_state.set(RepositoryOriginState::Unavailable);
                                            origin_row.set_subtitle(&esc(&format!(
                                                "Could not read installed package origins: {error}"
                                            )));
                                            repair_state.set_visible(
                                                system::dnf5_system_state_permission_repair_available(&error),
                                            );
                                            repair_state.set_label("Try again");
                                            repair_state.set_sensitive(true);
                                        }
                                        Err(_) => {
                                            origin_state.set(RepositoryOriginState::Unavailable);
                                            origin_row.set_subtitle(
                                                "The background DNF query failed unexpectedly.",
                                            );
                                            repair_state.set_label("Try again");
                                            repair_state.set_sensitive(true);
                                        }
                                    }
                                }
                                Ok(Err(error)) => {
                                    origin_state.set(RepositoryOriginState::Unavailable);
                                    origin_row.set_subtitle(&esc(&error));
                                    repair_state.set_label("Try again");
                                    repair_state.set_sensitive(true);
                                }
                                Err(_) => {
                                    origin_state.set(RepositoryOriginState::Unavailable);
                                    origin_row.set_subtitle(
                                        "The DNF5 permission repair failed unexpectedly.",
                                    );
                                    repair_state.set_label("Try again");
                                    repair_state.set_sensitive(true);
                                }
                            }
                        });
                    }
                });

                let action = if repository.enabled {
                    "Disable"
                } else {
                    "Enable"
                };
                let toggle = gtk::Button::with_label(action);
                toggle.set_halign(gtk::Align::End);
                toggle.add_css_class("flat");
                toggle.connect_clicked({
                    let refresh_button = refresh_button.clone();
                    let navigation = navigation.clone();
                    let parent = parent.clone();
                    let status = status.clone();
                    let repository = repository.clone();
                    let list = list.clone();
                    let feedback = feedback.clone();
                    let origin_state = origin_state.clone();
                    let action_button = toggle.clone();
                    move |_| {
                        if let Some(message) = origin_state.get().blocked_message() {
                            feedback.set_visible(true);
                            feedback.set_text(message);
                            return;
                        }
                        let context = RepositoryContext {
                            parent: &parent,
                            navigation: &navigation,
                            status: &status,
                            list: &list,
                            feedback: &feedback,
                            refresh_button: &refresh_button,
                        };
                        confirm_repository_toggle(&context, &repository, &action_button);
                    }
                });
                let toggle_row = adw::ActionRow::builder()
                    .title("Enable or disable")
                    .subtitle("Changes system-wide DNF configuration; requires authentication")
                    .build();
                toggle_row.add_suffix(&toggle);
                actions_group.add(&toggle_row);

                if let Some(command) =
                    system::copr_repository_command(&repository.id, !repository.enabled)
                {
                    let label = if repository.enabled {
                        "Copy disable command"
                    } else {
                        "Copy enable command"
                    };
                    let copy_command = gtk::Button::with_label(label);
                    copy_command.set_halign(gtk::Align::End);
                    copy_command.add_css_class("flat");
                    copy_command.set_tooltip_text(Some(&command));
                    copy_command.connect_clicked({
                        let command = command.clone();
                        let feedback = feedback.clone();
                        move |_| {
                            feedback.set_visible(true);
                            if let Some(display) = gtk::gdk::Display::default() {
                                display.clipboard().set_text(&command);
                                feedback.set_text("Command copied to clipboard.");
                            } else {
                                feedback.set_text("The system clipboard is unavailable.");
                            }
                        }
                    });
                    let copy_row = adw::ActionRow::builder()
                        .title("Equivalent DNF command")
                        .subtitle(esc(&command))
                        .subtitle_lines(3)
                        .build();
                    copy_row.add_suffix(&copy_command);
                    actions_group.add(&copy_row);
                }

                if system::copr_project_spec_from_repository_id(&repository.id).is_some() {
                    let remove = gtk::Button::with_label("Remove");
                    remove.set_halign(gtk::Align::End);
                    remove.add_css_class("destructive-action");
                    remove.connect_clicked({
                        let refresh_button = refresh_button.clone();
                        let navigation = navigation.clone();
                        let parent = parent.clone();
                        let status = status.clone();
                        let repository = repository.clone();
                        let list = list.clone();
                        let feedback = feedback.clone();
                        let origin_state = origin_state.clone();
                        let action_button = remove.clone();
                        move |_| {
                            if let Some(message) = origin_state.get().blocked_message() {
                                feedback.set_visible(true);
                                feedback.set_text(message);
                                return;
                            }
                            let context = RepositoryContext {
                                parent: &parent,
                                navigation: &navigation,
                                status: &status,
                                list: &list,
                                feedback: &feedback,
                                refresh_button: &refresh_button,
                            };
                            confirm_repository_removal(&context, &repository, &action_button);
                        }
                    });
                    let remove_row = adw::ActionRow::builder()
                        .title("Remove repository")
                        .subtitle("Deletes the repository configuration, not installed packages")
                        .build();
                    remove_row.add_suffix(&remove);
                    actions_group.add(&remove_row);
                }

                let menu = gtk::Button::new();
                menu.set_icon_name("view-more-symbolic");
                menu.set_tooltip_text(Some("Repository actions and details"));
                menu.add_css_class("flat");
                menu.connect_clicked({
                    let navigation = navigation.clone();
                    let repository = repository.clone();
                    let actions_group = actions_group.clone();
                    move |_| show_repository_details(&navigation, &repository, &actions_group)
                });
                row.add_suffix(&menu);
                row.set_activatable(true);
                row.connect_activated({
                    let navigation = navigation.clone();
                    let repository = repository.clone();
                    let actions_group = actions_group.clone();
                    move |_| show_repository_details(&navigation, &repository, &actions_group)
                });
                list.append(&row);
            }
        }
        Err(error) => {
            show_status(
                status,
                list,
                feedback,
                "dialog-error-symbolic",
                "Could not read repositories",
                &error,
            );
        }
    }
}

fn show_repository_details(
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

fn set_installed_origin_summary(row: &adw::ActionRow, packages: &[String]) {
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

fn confirm_repository_toggle(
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
                        .map(|error| format!("Activity history could not be saved: {error}"));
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
                        feedback.set_text(&error);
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

fn confirm_repository_removal(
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
                        .map(|error| format!("Activity history could not be saved: {error}"));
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
                        feedback.set_text(&error);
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

#[cfg(test)]
mod tests {
    use super::RepositoryOriginState;

    #[test]
    fn repository_changes_require_successful_package_origin_data() {
        assert!(RepositoryOriginState::Loading.blocked_message().is_some());
        assert!(RepositoryOriginState::Unavailable
            .blocked_message()
            .is_some());
        assert!(RepositoryOriginState::Available.blocked_message().is_none());
    }
}
