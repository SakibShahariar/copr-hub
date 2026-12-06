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

