use super::*;

pub(super) struct ProjectSections {
    pub(super) status: gtk::Label,
    pub(super) compatibility_status: gtk::Label,
    pub(super) intelligence: gtk::Label,
    pub(super) upstream_status: gtk::Label,
    pub(super) release_notes: gtk::LinkButton,
    pub(super) packages: gtk::ListBox,
    pub(super) matrix: gtk::Grid,
    pub(super) timeline_status: gtk::Label,
    pub(super) timeline: gtk::ListBox,
}

pub(super) fn append_project_sections(content: &gtk::Box) -> ProjectSections {
    let section_title = gtk::Label::builder()
        .label("Packages and build targets")
        .xalign(0.0)
        .build();
    section_title.add_css_class("title-3");
    content.append(&section_title);

    let status = gtk::Label::builder()
        .label("Loading COPR build information…")
        .xalign(0.0)
        .wrap(true)
        .build();
    status.add_css_class("dim-label");

    let compatibility_status = gtk::Label::builder()
        .label("Fedora compatibility: waiting for COPR build targets…")
        .xalign(0.0)
        .wrap(true)
        .build();
    compatibility_status.add_css_class("dim-label");

    let intelligence = gtk::Label::builder()
        .label("Update intelligence will appear when COPR build data and upstream release metadata are available.")
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    intelligence.add_css_class("caption");

    let upstream_status = gtk::Label::builder()
        .label("Checking for a latest upstream release when the project homepage points to GitHub or GitLab…")
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    upstream_status.add_css_class("dim-label");

    // Keep the four related health signals together instead of scattering
    // status sentences across the page with competing visual emphasis.
    let status_panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    status_panel.set_margin_top(12);
    status_panel.set_margin_bottom(12);
    status_panel.set_margin_start(14);
    status_panel.set_margin_end(14);
    status_panel.add_css_class("card");
    status_panel.append(&status);
    status_panel.append(&compatibility_status);
    status_panel.append(&intelligence);
    status_panel.append(&upstream_status);
    content.append(&status_panel);

    let release_notes = gtk::LinkButton::with_label("https://example.invalid/", "Release notes");
    release_notes.set_halign(gtk::Align::Start);
    release_notes.set_visible(false);
    content.append(&release_notes);

    let package_filter_mode = gtk::DropDown::from_strings(&[
        "All packages",
        "Upstream updates",
        "Failed builds",
        "In progress",
    ]);
    package_filter_mode.set_tooltip_text(Some("Show packages by update or build status"));
    package_filter_mode.set_size_request(190, -1);

    let package_filter = gtk::SearchEntry::builder()
        .placeholder_text("Search packages, versions, targets, or build states")
        .tooltip_text("Filter the loaded package list locally")
        .hexpand(true)
        .build();

    let package_controls = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    package_controls.set_hexpand(true);
    package_controls.append(&package_filter_mode);
    package_controls.append(&package_filter);
    content.append(&package_controls);

    let packages = gtk::ListBox::new();
    packages.set_selection_mode(gtk::SelectionMode::None);
    packages.add_css_class("boxed-list");
    packages.set_filter_func({
        let package_filter = package_filter.clone();
        let package_filter_mode = package_filter_mode.clone();
        move |row| {
            package_matches_filter(
                &row.widget_name(),
                &package_filter.text(),
                package_filter_mode.selected(),
            )
        }
    });
    package_filter.connect_search_changed({
        let packages = packages.clone();
        move |_| packages.invalidate_filter()
    });
    package_filter_mode.connect_selected_notify({
        let packages = packages.clone();
        move |_| packages.invalidate_filter()
    });
    content.append(&packages);

    let matrix_title = gtk::Label::builder()
        .label("Build-target matrix")
        .xalign(0.0)
        .build();
    matrix_title.add_css_class("title-3");
    content.append(&matrix_title);

    let matrix_note = gtk::Label::builder()
        .label("Each cell shows the status COPR reports for a package and target. A dash means COPR did not report that package/target combination.")
        .xalign(0.0)
        .wrap(true)
        .build();
    matrix_note.add_css_class("dim-label");
    content.append(&matrix_note);

    let matrix = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(8)
        .hexpand(true)
        .build();
    let matrix_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .height_request(240)
        .child(&matrix)
        .build();
    matrix_scroll.add_css_class("card");
    content.append(&matrix_scroll);

    let timeline_title = gtk::Label::builder()
        .label("Recent build timeline")
        .xalign(0.0)
        .build();
    timeline_title.add_css_class("title-3");
    content.append(&timeline_title);

    let timeline_status = gtk::Label::builder()
        .label("Loading recent COPR build history…")
        .xalign(0.0)
        .wrap(true)
        .build();
    timeline_status.add_css_class("dim-label");
    content.append(&timeline_status);

    let timeline = gtk::ListBox::new();
    timeline.set_selection_mode(gtk::SelectionMode::None);
    timeline.add_css_class("boxed-list");
    content.append(&timeline);

    ProjectSections {
        status,
        compatibility_status,
        intelligence,
        upstream_status,
        release_notes,
        packages,
        matrix,
        timeline_status,
        timeline,
    }
}
