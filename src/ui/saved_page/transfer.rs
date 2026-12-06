use super::*;

pub(super) fn run_export(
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
            Ok(Err(error)) => feedback.set_text(&crate::ui::user_error(
                "Saved-project export failed",
                &error,
            )),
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



pub(super) fn connect_import_button(
    import: &gtk::Button,
    refresh: &gtk::Button,
    refresh_generation: &Rc<Cell<u64>>,
    navigation: &adw::NavigationView,
    status: &adw::StatusPage,
    parent: &adw::ApplicationWindow,
    list: &gtk::ListBox,
    feedback: &gtk::Label,
) {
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
                                                            Ok(Err(error)) => feedback.set_text(&crate::ui::user_error(
                                                                "Saved-project import failed",
                                                                &error,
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
                                                feedback.set_text(&crate::ui::user_error("Saved-project import preview failed", &error));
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
}
