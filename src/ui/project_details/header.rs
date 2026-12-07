use super::*;

pub(super) struct ProjectHeader {
    pub(super) last_checked: gtk::Label,
    pub(super) refresh: gtk::Button,
}

pub(super) fn append_project_header(
    content: &gtk::Box,
    page: &adw::NavigationPage,
    project: &copr::CoprProject,
    scroll_position: Rc<RefCell<f64>>,
    refresh_in_flight: Rc<Cell<bool>>,
) -> ProjectHeader {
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
    project_description.set_lines(3);
    project_description.set_ellipsize(gtk::pango::EllipsizeMode::End);
    project_description.set_max_width_chars(110);
    heading_text.append(&project_description);
    heading.append(&heading_text);
    content.append(&heading);

    // Keep secondary project metadata compact: ActionRows are intentionally
    // tall and made this header consume the same space as the package content.
    let details = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    details.set_hexpand(true);

    let owner_card = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    owner_card.set_hexpand(true);
    owner_card.set_valign(gtk::Align::Center);
    owner_card.set_margin_top(10);
    owner_card.set_margin_bottom(10);
    owner_card.set_margin_start(12);
    owner_card.set_margin_end(12);
    owner_card.add_css_class("card");
    let owner_icon = gtk::Image::from_icon_name("avatar-default-symbolic");
    owner_icon.add_css_class("dim-label");
    owner_card.append(&owner_icon);
    let owner_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let owner_title = gtk::Label::new(Some("PROJECT OWNER"));
    owner_title.set_xalign(0.0);
    owner_title.add_css_class("caption");
    owner_title.add_css_class("dim-label");
    let owner_value = gtk::Label::new(Some(&format!("@{}", project.owner)));
    owner_value.set_xalign(0.0);
    owner_value.set_ellipsize(gtk::pango::EllipsizeMode::End);
    owner_value.set_max_width_chars(32);
    owner_value.add_css_class("heading");
    owner_text.append(&owner_title);
    owner_text.append(&owner_value);
    owner_card.append(&owner_text);
    details.append(&owner_card);

    let downloads_card = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    downloads_card.set_hexpand(true);
    downloads_card.set_valign(gtk::Align::Center);
    downloads_card.set_margin_top(10);
    downloads_card.set_margin_bottom(10);
    downloads_card.set_margin_start(12);
    downloads_card.set_margin_end(12);
    downloads_card.add_css_class("card");
    let downloads_icon = gtk::Image::from_icon_name("folder-download-symbolic");
    downloads_icon.add_css_class("dim-label");
    downloads_card.append(&downloads_icon);
    let downloads_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let downloads_title = gtk::Label::new(Some("PACKAGE DOWNLOADS"));
    downloads_title.set_xalign(0.0);
    downloads_title.add_css_class("caption");
    downloads_title.add_css_class("dim-label");
    let downloads_value = gtk::Label::new(Some("Checking COPR…"));
    downloads_value.set_xalign(0.0);
    downloads_value.set_ellipsize(gtk::pango::EllipsizeMode::End);
    downloads_value.set_max_width_chars(32);
    downloads_value.add_css_class("heading");
    downloads_text.append(&downloads_title);
    downloads_text.append(&downloads_value);
    downloads_card.append(&downloads_text);
    details.append(&downloads_card);
    content.append(&details);

    let download_owner = project.owner.clone();
    let download_project = project.name.clone();
    let downloads_value = downloads_value.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        let result = gtk::gio::spawn_blocking(move || {
            copr::fetch_project_download_count(&download_owner, &download_project)
        })
        .await;
        match result {
            Ok(Ok(count)) => downloads_value.set_text(&count.to_string()),
            Ok(Err(error)) => downloads_value.set_text(&crate::ui::user_error(
                "Project download count is unavailable",
                &error,
            )),
            Err(_) => downloads_value.set_text("Unavailable"),
        }
    });

    // FlowBox wraps action controls when a project has several long links.
    // A plain horizontal Box can impose their combined natural width on the
    // NavigationPage and make the whole application window grow.
    let project_actions = gtk::FlowBox::new();
    project_actions.set_selection_mode(gtk::SelectionMode::None);
    project_actions.set_homogeneous(false);
    project_actions.set_min_children_per_line(1);
    project_actions.set_max_children_per_line(4);
    project_actions.set_row_spacing(6);
    project_actions.set_column_spacing(8);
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
                    Err(_) => {
                        save_feedback.set_text("The background save operation failed unexpectedly.")
                    }
                }
            });
        }
    });
    project_actions.insert(&save_button, -1);

    let command_feedback = gtk::Label::new(None);
    command_feedback.add_css_class("dim-label");
    if let Some(copr_url) = copr::copr_project_url(&project.owner, &project.name) {
        let copr_link = gtk::LinkButton::with_label(&copr_url, "Open on COPR");
        copr_link.add_css_class("flat");
        copr_link.set_valign(gtk::Align::Center);
        project_actions.insert(&copr_link, -1);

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
            project_actions.insert(&copy_command, -1);
        }
    }

    if let Some(homepage) = project.homepage.as_deref().filter(|url| is_web_url(url)) {
        let link = gtk::LinkButton::with_label(homepage, "Open project homepage");
        link.add_css_class("flat");
        link.set_valign(gtk::Align::Center);
        project_actions.insert(&link, -1);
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
    project_actions.insert(&refresh, -1);

    let last_checked = gtk::Label::new(Some("Last checked: waiting for the first refresh…"));
    last_checked.set_xalign(0.0);
    last_checked.add_css_class("dim-label");

    content.append(&project_actions);
    content.append(&save_feedback);
    content.append(&command_feedback);
    content.append(&last_checked);

    ProjectHeader {
        last_checked,
        refresh,
    }
}
