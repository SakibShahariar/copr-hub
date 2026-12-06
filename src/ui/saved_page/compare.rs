use super::*;
use crate::favorites;

pub(super) fn show_compare_picker(parent: &adw::ApplicationWindow) {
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
            .title(esc(&format!("{} (@{})", project.name, project.owner)))
            .subtitle(esc(&description))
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
