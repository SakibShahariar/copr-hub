use super::project_details::show_project_details;
use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const MAX_RESULTS: usize = 300;
const MAX_DOWNLOAD_LOOKUPS: usize = 100;

pub(super) fn build_discover_page(
    _parent: &adw::ApplicationWindow,
    navigation: &adw::NavigationView,
) -> gtk::Widget {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    content.set_valign(gtk::Align::Start);
    content.set_hexpand(true);

    let title = gtk::Label::builder().label("Discover").xalign(0.0).build();
    title.add_css_class("title-1");
    content.append(&title);
    let subtitle = gtk::Label::builder()
        .label("Find community-built software for Fedora. Search projects, inspect their details, and decide what to add to your system.")
        .xalign(0.0)
        .wrap(true)
        .build();
    subtitle.add_css_class("dim-label");
    content.append(&subtitle);

    let search_group = adw::PreferencesGroup::builder()
        .title("Search COPR")
        .description("Look up projects by name, package, or owner.")
        .build();

    let search_row = adw::ActionRow::builder()
        .title("Project or owner")
        .subtitle("Press Enter to search the COPR catalogue")
        .build();
    let search = gtk::SearchEntry::builder()
        .placeholder_text("e.g. zen-browser")
        .tooltip_text("Enter a query and press Enter to search COPR")
        .width_request(240)
        .hexpand(true)
        .build();
    let search_button = gtk::Button::with_label("Search");
    search_button.set_icon_name("system-search-symbolic");
    search_button.add_css_class("suggested-action");
    search_button.set_valign(gtk::Align::Center);
    search_row.add_suffix(&search);
    search_row.add_suffix(&search_button);
    search_group.add(&search_row);

    let sort_row = adw::ActionRow::builder()
        .title("Sort results")
        .subtitle("Most downloaded checks up to 100 projects")
        .build();
    let sort = gtk::DropDown::from_strings(&[
        "Most relevant",
        "COPR order",
        "Project name",
        "Owner",
        "Newest first",
        "Most downloaded",
    ]);
    sort.set_tooltip_text(Some("Sort the current search results"));
    sort_row.add_suffix(&sort);
    search_group.add(&sort_row);

    let filter_row = adw::ActionRow::builder()
        .title("Filter results")
        .subtitle("Narrow the current results without another request")
        .build();
    let result_filter = gtk::SearchEntry::builder()
        .placeholder_text("Project, owner, or description")
        .tooltip_text("Filter the current results locally without making another request")
        .width_request(240)
        .build();
    filter_row.add_suffix(&result_filter);
    search_group.add(&filter_row);
    content.append(&search_group);

    let status = adw::StatusPage::builder()
        .icon_name("system-search-symbolic")
        .title("Ready to search")
        .description("Enter a COPR project, package, or owner name above to see matching projects.")
        .build();
    status.set_vexpand(false);
    content.append(&status);

    let feedback = gtk::Label::builder()
        .label("Search the COPR catalogue to find community projects.")
        .wrap(true)
        .xalign(0.0)
        .build();
    feedback.add_css_class("dim-label");
    feedback.set_visible(false);
    content.append(&feedback);

    let activity_warning = gtk::Label::new(None);
    activity_warning.set_xalign(0.0);
    activity_warning.set_wrap(true);
    activity_warning.add_css_class("dim-label");
    activity_warning.set_visible(false);
    content.append(&activity_warning);

    let progress = add_loading_bar(&content);

    let results = gtk::ListBox::new();
    let latest_response: Rc<RefCell<Option<ProjectSearchResponse>>> = Rc::new(RefCell::new(None));
    let next_offset = Rc::new(RefCell::new(0usize));
    let has_more = Rc::new(RefCell::new(false));
    results.set_selection_mode(gtk::SelectionMode::None);
    results.add_css_class("boxed-list");
    results.set_visible(false);
    let download_counts: Rc<RefCell<HashMap<String, u64>>> = Rc::new(RefCell::new(HashMap::new()));
    let filter_query = Rc::new(RefCell::new(String::new()));
    results.set_filter_func({
        let query = filter_query.clone();
        move |row| {
            let query = query.borrow();
            query.is_empty()
                || discover_row_search_text(&row.widget_name())
                    .to_ascii_lowercase()
                    .contains(query.as_str())
        }
    });
    result_filter.connect_search_changed({
        let query = filter_query.clone();
        let results = results.clone();
        move |entry| {
            *query.borrow_mut() = entry.text().trim().to_ascii_lowercase();
            results.invalidate_filter();
        }
    });
    content.append(&results);

    let load_more = gtk::Button::with_label("Load more results");
    load_more.set_halign(gtk::Align::Center);
    load_more.set_visible(false);
    content.append(&load_more);

    let perform_search = {
        let search = search.clone();
        let results = results.clone();
        let status = status.clone();
        let feedback = feedback.clone();
        let activity_warning = activity_warning.clone();
        let search_button = search_button.clone();
        let progress = progress.clone();
        let navigation = navigation.clone();
        let latest_response = latest_response.clone();
        let next_offset = next_offset.clone();
        let has_more = has_more.clone();
        let load_more = load_more.clone();
        let sort = sort.clone();
        let download_counts = download_counts.clone();
        move || {
            let query = search.text().trim().to_string();
            if query.is_empty() {
                clear_list_box(&results);
                *latest_response.borrow_mut() = None;
                *next_offset.borrow_mut() = 0;
                *has_more.borrow_mut() = false;
                load_more.set_visible(false);
                activity_warning.set_visible(false);
                feedback.set_text("Enter a COPR project name to search.");
                show_status(
                    &status,
                    &results,
                    &feedback,
                    "system-search-symbolic",
                    "Ready to search",
                    "Enter a COPR project, package, or owner name above to see matching projects.",
                );
                return;
            }

            feedback.set_text("Searching COPR…");
            status.set_title("Searching COPR…");
            status.set_description(Some(
                if sort.selected() == 5 {
                    "Checking reported downloads for up to 100 matching projects; this can take a moment."
                } else {
                    "Fetching projects from the COPR catalogue."
                },
            ));
            activity_warning.set_visible(false);
            clear_list_box(&results);
            *latest_response.borrow_mut() = None;
            *next_offset.borrow_mut() = 0;
            *has_more.borrow_mut() = false;
            load_more.set_visible(false);
            load_more.set_sensitive(false);
            progress.set_visible(true);
            search.set_sensitive(false);
            search_button.set_sensitive(false);

            let activity_query = query.clone();
            let results = results.clone();
            let status = status.clone();
            let feedback = feedback.clone();
            let activity_warning = activity_warning.clone();
            let search_button = search_button.clone();
            let search = search.clone();
            let progress = progress.clone();
            let navigation = navigation.clone();
            let latest_response = latest_response.clone();
            let next_offset = next_offset.clone();
            let has_more = has_more.clone();
            let load_more = load_more.clone();
            let sort = sort.clone();
            let download_counts = download_counts.clone();
            let sort_order = sort.selected();
            let newest_first = sort_order == 4;
            let most_downloaded = sort_order == 5;
            let known_counts = download_counts.borrow().clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let response = gtk::gio::spawn_blocking(move || {
                    if most_downloaded {
                        fetch_most_downloaded_projects(&query).map(
                            |(projects, next_offset, has_more)| {
                                let candidate_count = projects.len().min(MAX_DOWNLOAD_LOOKUPS);
                                let missing: Vec<copr::CoprProject> = projects[..candidate_count]
                                    .iter()
                                    .filter(|project| {
                                        !known_counts.contains_key(&download_key(project))
                                    })
                                    .cloned()
                                    .collect();
                                let counts = fetch_download_counts(&missing);
                                (projects, next_offset, has_more, counts)
                            },
                        )
                    } else if newest_first {
                        copr::search_projects_page_ordered(&query, 0, true)
                            .map(|page| (page.projects, page.next_offset, page.has_more, HashMap::new()))
                    } else {
                        copr::search_projects_page(&query, 0)
                            .map(|page| (page.projects, page.next_offset, page.has_more, HashMap::new()))
                    }
                })
                .await;
                search.set_sensitive(true);
                search_button.set_sensitive(true);
                progress.set_visible(false);
                let page = match response {
                    Ok(result) => result,
                    Err(_) => Err("The background search task failed unexpectedly.".to_string()),
                };
                let response: ProjectSearchResponse = match page {
                    Ok((projects, page_next_offset, page_has_more, counts)) => {
                        download_counts.borrow_mut().extend(counts);
                        *next_offset.borrow_mut() = page_next_offset;
                        *has_more.borrow_mut() = page_has_more;
                        load_more.set_visible(page_has_more);
                        load_more.set_sensitive(page_has_more);
                        Ok(projects)
                    }
                    Err(error) => {
                        load_more.set_visible(false);
                        Err(error)
                    }
                };
                let summary = match &response {
                    Ok(projects) => format!("{} result(s)", projects.len()),
                    Err(error) => crate::ui::user_error("Search failed", &error),
                };
                let activity_result = super::record_activity(
                    "Project search".to_string(),
                    activity_query.clone(),
                    summary,
                )
                .await;
                if response.is_ok() {
                    *latest_response.borrow_mut() = Some(response.clone());
                }
                let counts_snapshot = download_counts.borrow().clone();
                render_projects(
                    &ResultsView {
                        navigation: &navigation,
                        list: &results,
                        status: &status,
                        feedback: &feedback,
                        counts: &counts_snapshot,
                    },
                    response,
                    &activity_query,
                    sort.selected(),
                );
                if let Err(error) = activity_result {
                    eprintln!("Could not record Discover search activity: {error}");
                    activity_warning.set_text(
                        "Search results are ready, but local activity history could not be saved. Check the app log for details.",
                    );
                    activity_warning.set_visible(true);
                }
            });
        }
    };

    search.connect_activate({
        let perform_search = perform_search.clone();
        move |_| perform_search()
    });
    search_button.connect_clicked({
        let perform_search = perform_search.clone();
        move |_| perform_search()
    });

    load_more.connect_clicked({
        let download_counts = download_counts.clone();
        let navigation = navigation.clone();
        let results = results.clone();
        let feedback = feedback.clone();
        let search = search.clone();
        let search_button = search_button.clone();
        let latest_response = latest_response.clone();
        let next_offset = next_offset.clone();
        let has_more = has_more.clone();
        let load_more = load_more.clone();
        let progress = progress.clone();
        let sort = sort.clone();
        move |_| {
            let query = search.text().trim().to_string();
            let offset = *next_offset.borrow();
            if query.is_empty() || !*has_more.borrow() {
                return;
            }
            load_more.set_sensitive(false);
            search.set_sensitive(false);
            search_button.set_sensitive(false);
            feedback.set_text(&format!("Loading more results after {offset}…"));
            progress.set_visible(true);

            let download_counts = download_counts.clone();
            let navigation = navigation.clone();
            let results = results.clone();
            let feedback = feedback.clone();
            let search = search.clone();
            let search_button = search_button.clone();
            let latest_response = latest_response.clone();
            let next_offset = next_offset.clone();
            let has_more = has_more.clone();
            let load_more = load_more.clone();
            let progress = progress.clone();
            let sort = sort.clone();
            let newest_first = sort.selected() == 4;
            gtk::glib::MainContext::default().spawn_local(async move {
                let response = gtk::gio::spawn_blocking(move || {
                    if newest_first {
                        copr::search_projects_page_ordered(&query, offset, true)
                    } else {
                        copr::search_projects_page(&query, offset)
                    }
                })
                .await;
                progress.set_visible(false);
                search.set_sensitive(true);
                search_button.set_sensitive(true);
                match response {
                    Ok(Ok(page)) => {
                        let mut combined = latest_response
                            .borrow()
                            .clone()
                            .unwrap_or_else(|| Ok(Vec::new()));
                        if let Ok(projects) = &mut combined {
                            let previous_len = projects.len();
                            copr::append_unique_projects(projects, page.projects);
                            let capped = projects.len() > MAX_RESULTS;
                            if capped {
                                projects.truncate(MAX_RESULTS);
                            }
                            let can_load_more = page.has_more && !capped;
                            let sort_order = sort.selected();
                            let query_text = search.text().trim().to_string();
                            let appended: Vec<(usize, copr::CoprProject)> = if capped {
                                Vec::new()
                            } else {
                                projects[previous_len..]
                                    .iter()
                                    .cloned()
                                    .enumerate()
                                    .map(|(offset, project)| (previous_len + offset, project))
                                    .collect()
                            };
                            *next_offset.borrow_mut() = page.next_offset;
                            *has_more.borrow_mut() = can_load_more;
                            if capped {
                                feedback.set_text(&format!(
                                    "Showing the first {MAX_RESULTS} results. Refine your search to narrow them down."
                                ));
                            } else {
                                if sort_order == 5 {
                                    let missing: Vec<copr::CoprProject> = appended
                                        .iter()
                                        .map(|(_, project)| project.clone())
                                        .filter(|project| {
                                            !download_counts
                                                .borrow()
                                                .contains_key(&download_key(project))
                                        })
                                        .collect();
                                    if !missing.is_empty() {
                                        if let Ok(counts) = gtk::gio::spawn_blocking(move || {
                                            fetch_download_counts(&missing)
                                        })
                                        .await
                                        {
                                            download_counts.borrow_mut().extend(counts);
                                        }
                                    }
                                }
                                let counts_snapshot = download_counts.borrow().clone();
                                append_project_rows(
                                    &results,
                                    &navigation,
                                    &appended,
                                    &query_text,
                                    sort_order,
                                    &counts_snapshot,
                                );
                                feedback.set_text(&format!(
                                    "Found {} project(s). Select one for details.",
                                    projects.len()
                                ));
                            }
                            *latest_response.borrow_mut() = Some(combined.clone());
                            load_more.set_visible(can_load_more);
                            load_more.set_sensitive(can_load_more);
                        } else {
                            load_more.set_sensitive(true);
                        }
                    }
                    Ok(Err(error)) => {
                        feedback.set_text(&crate::ui::user_error("Could not load more projects", &error));
                        load_more.set_sensitive(true);
                    }
                    Err(_) => {
                        feedback.set_text("The background load-more task failed unexpectedly.");
                        load_more.set_sensitive(true);
                    }
                }
            });
        }
    });

    sort.connect_selected_notify({
        let perform_search = perform_search.clone();
        let download_counts = download_counts.clone();
        let navigation = navigation.clone();
        let results = results.clone();
        let status = status.clone();
        let feedback = feedback.clone();
        let latest_response = latest_response.clone();
        let search = search.clone();
        let sort = sort.clone();
        move |_| {
            if sort.selected() == 4 || sort.selected() == 5 {
                // These orderings are resolved by COPR/download totals, so
                // refresh the query instead of only reordering cached rows.
                perform_search();
                return;
            }
            if let Some(response) = latest_response.borrow().clone() {
                let counts_snapshot = download_counts.borrow().clone();
                render_projects(
                    &ResultsView {
                        navigation: &navigation,
                        list: &results,
                        status: &status,
                        feedback: &feedback,
                        counts: &counts_snapshot,
                    },
                    response,
                    search.text().trim(),
                    sort.selected(),
                );
            }
        }
    });

    let clamp = adw::Clamp::builder()
        .maximum_size(820)
        .child(&content)
        .build();
    scroll_page(&clamp)
}

fn normalize_search_text(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();

    for (left_index, left_character) in left.chars().enumerate() {
        let mut current = vec![left_index + 1; right.len() + 1];
        for (right_index, right_character) in right.iter().enumerate() {
            let substitution_cost = if left_character == *right_character {
                0
            } else {
                1
            };
            current[right_index + 1] = (previous[right_index + 1] + 1)
                .min(current[right_index] + 1)
                .min(previous[right_index] + substitution_cost);
        }
        previous = current;
    }

    previous[right.len()]
}

fn fuzzy_name_distance(name: &str, query: &str) -> Option<usize> {
    let query_length = query.chars().count();
    if query_length < 4 {
        return None;
    }

    let max_distance = if query_length <= 6 { 1 } else { 2 };
    let name: Vec<char> = name.chars().collect();
    let shortest = query_length.saturating_sub(max_distance).max(1);
    let longest = (query_length + max_distance).min(name.len());
    if shortest > longest {
        return None;
    }

    (shortest..=longest)
        .flat_map(|window_length| name.windows(window_length))
        .map(|window| {
            let candidate: String = window.iter().collect();
            edit_distance(&candidate, query)
        })
        .filter(|distance| *distance <= max_distance)
        .min()
}

fn project_relevance(project: &copr::CoprProject, query: &str) -> (u8, usize) {
    let query = normalize_search_text(query);
    if query.is_empty() {
        return (0, 0);
    }

    let name = normalize_search_text(&project.name);
    if name == query {
        return (0, 0);
    }
    if name.starts_with(&query) {
        return (1, name.chars().count() - query.chars().count());
    }
    if name.contains(&query) {
        return (2, name.find(&query).unwrap_or_default());
    }

    let owner = normalize_search_text(&project.owner);
    if owner == query {
        return (3, 0);
    }
    if owner.starts_with(&query) {
        return (4, owner.chars().count() - query.chars().count());
    }
    if owner.contains(&query) {
        return (5, owner.find(&query).unwrap_or_default());
    }

    // COPR does not expose which field matched. Keep opaque results in
    // server order so possible exact package-name matches are not demoted.
    if !description_is_match(project, &query) {
        if let Some(distance) = fuzzy_name_distance(&name, &query) {
            return (8, distance);
        }
        if let Some(distance) = fuzzy_name_distance(&owner, &query) {
            return (9, distance);
        }
    }

    if description_is_match(project, &query) {
        let description = project
            .description
            .as_deref()
            .map(normalize_search_text)
            .unwrap_or_default();
        return (7, description.find(&query).unwrap_or_default());
    }

    (6, 0)
}

fn description_is_match(project: &copr::CoprProject, query: &str) -> bool {
    project
        .description
        .as_deref()
        .map(normalize_search_text)
        .is_some_and(|description| description.contains(query))
}

#[cfg(test)]
fn rank_projects(projects: &mut [copr::CoprProject], query: &str) {
    // Stable sorting keeps COPR's server order when relevance scores tie.
    projects.sort_by_key(|project| project_relevance(project, query));
}

fn download_key(project: &copr::CoprProject) -> String {
    format!("{}/{}", project.owner, project.name)
}

fn fetch_most_downloaded_projects(
    query: &str,
) -> Result<(Vec<copr::CoprProject>, usize, bool), String> {
    let mut projects = Vec::new();
    let mut offset = 0;
    let mut has_more = false;
    // Four pages of 25 gives the download ranking a 100-project candidate pool.
    for _ in 0..4 {
        let page = copr::search_projects_page(query, offset)?;
        offset = page.next_offset;
        has_more = page.has_more;
        copr::append_unique_projects(&mut projects, page.projects);
        if !has_more {
            break;
        }
    }
    Ok((projects, offset, has_more))
}

fn fetch_download_counts(projects: &[copr::CoprProject]) -> HashMap<String, u64> {
    const WORKERS: usize = 4;
    let next = AtomicUsize::new(0);
    let results = Mutex::new(HashMap::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(projects.len()) {
            let next = &next;
            let results = &results;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(project) = projects.get(index) else {
                    break;
                };
                if let Ok(count) = copr::fetch_project_download_count(&project.owner, &project.name)
                {
                    if let Ok(mut results) = results.lock() {
                        results.insert(download_key(project), count);
                    }
                }
            });
        }
    });
    results.into_inner().unwrap_or_default()
}

fn result_sort_name(
    project: &copr::CoprProject,
    query: &str,
    sort_order: u32,
    index: usize,
    counts: &HashMap<String, u64>,
) -> String {
    match sort_order {
        0 => {
            let (group, score) = project_relevance(project, query);
            format!("{:02}-{:08}-{:05}", group, score.min(99_999_999), index)
        }
        2 => format!("00-{}-{:05}", project.name.to_ascii_lowercase(), index),
        3 => format!("00-{}-{:05}", project.owner.to_ascii_lowercase(), index),
        5 => match counts.get(&download_key(project)) {
            Some(count) => format!("00-{:020}-{:05}", u64::MAX - count, index),
            None => format!("01-{:05}", index),
        },
        _ => format!("00-{:08}-{:05}", index, index),
    }
}

fn discover_row_search_text(widget_name: &str) -> &str {
    widget_name
        .split_once('|')
        .map(|(_, visible)| visible)
        .unwrap_or(widget_name)
}

fn create_project_row(
    navigation: &adw::NavigationView,
    project: &copr::CoprProject,
    sort_name: String,
    counts: &HashMap<String, u64>,
) -> adw::ActionRow {
    let subtitle = compact_description(
        project
            .description
            .as_deref()
            .unwrap_or("No project description provided"),
        180,
    );
    let subtitle = if subtitle.is_empty() {
        "No project description provided".to_string()
    } else {
        subtitle
    };
    let row = adw::ActionRow::builder()
        .title(gtk::glib::markup_escape_text(&project.name))
        .subtitle(esc(&subtitle))
        .subtitle_lines(2)
        .activatable(true)
        .build();
    // The sort key before the separator is internal ordering metadata; the
    // filter intentionally sees only the visible name, owner and subtitle.
    row.set_widget_name(&format!(
        "{}|{} {} {}",
        sort_name, project.name, project.owner, subtitle
    ));
    row.add_prefix(&app_icon_image(
        &[&project.name],
        "package-x-generic-symbolic",
        32,
    ));
    if let Some(count) = counts.get(&download_key(project)) {
        let badge = gtk::Label::new(Some(&format!("{count} downloads")));
        badge.add_css_class("dim-label");
        row.add_suffix(&badge);
    }
    let owner = gtk::Label::new(Some(&format!("@{}", project.owner)));
    owner.add_css_class("dim-label");
    row.add_suffix(&owner);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let navigation = navigation.clone();
    let project = project.clone();
    row.connect_activated(move |_| show_project_details(&navigation, &project));
    row
}

fn append_project_rows(
    list: &gtk::ListBox,
    navigation: &adw::NavigationView,
    projects: &[(usize, copr::CoprProject)],
    query: &str,
    sort_order: u32,
    counts: &HashMap<String, u64>,
) {
    for (index, project) in projects {
        let sort_name = result_sort_name(project, query, sort_order, *index, counts);
        let row = create_project_row(navigation, project, sort_name.clone(), counts);
        let mut position = 0;
        while let Some(child) = list.row_at_index(position) {
            let existing = child.widget_name();
            let existing_key = existing.split('|').next().unwrap_or("");
            if existing_key > sort_name.as_str() {
                break;
            }
            position += 1;
        }
        list.insert(&row, position);
    }
}

struct ResultsView<'a> {
    navigation: &'a adw::NavigationView,
    list: &'a gtk::ListBox,
    status: &'a adw::StatusPage,
    feedback: &'a gtk::Label,
    counts: &'a HashMap<String, u64>,
}

fn render_projects(
    view: &ResultsView<'_>,
    response: Result<Vec<copr::CoprProject>, String>,
    query: &str,
    sort_order: u32,
) {
    let navigation = view.navigation;
    let list = view.list;
    let status = view.status;
    let feedback = view.feedback;
    let counts = view.counts;
    match response {
        Ok(projects) if projects.is_empty() => {
            clear_list_box(list);
            show_status(
                status,
                list,
                feedback,
                "system-search-symbolic",
                "No projects found",
                "Try a different project name, owner, or filter.",
            );
        }
        Ok(projects) => {
            show_content(status, list, feedback);
            clear_list_box(list);
            let mut indexed: Vec<(usize, copr::CoprProject)> =
                projects.into_iter().enumerate().collect();
            indexed.sort_by_key(|(index, project)| {
                result_sort_name(project, query, sort_order, *index, counts)
            });
            if sort_order == 5 {
                let unavailable = indexed
                    .iter()
                    .filter(|(_, project)| !counts.contains_key(&download_key(project)))
                    .count();
                if unavailable > 0 {
                    feedback.set_text(&format!(
                        "Ranked {} project(s) by reported downloads. Counts were unavailable for {unavailable} project(s), shown last.",
                        indexed.len()
                    ));
                } else {
                    feedback.set_text(&format!(
                        "Ranked {} project(s) by reported downloads. Select one for details.",
                        indexed.len()
                    ));
                }
            } else {
                feedback.set_text(&format!(
                    "Found {} project(s). Select one for details.",
                    indexed.len()
                ));
            }
            for (index, project) in &indexed {
                let sort_name = result_sort_name(project, query, sort_order, *index, counts);
                list.append(&create_project_row(navigation, project, sort_name, counts));
            }
        }
        Err(error) => {
            clear_list_box(list);
            show_status(
                status,
                list,
                feedback,
                "dialog-error-symbolic",
                "Search failed",
                &error,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str, owner: &str, description: &str) -> copr::CoprProject {
        copr::CoprProject {
            name: name.to_string(),
            owner: owner.to_string(),
            description: Some(description.to_string()),
            homepage: None,
        }
    }

    #[test]
    fn compact_description_keeps_short_text_and_truncates_long_markdown() {
        assert_eq!(
            compact_description("A short description", 40),
            "A short description"
        );
        let markdown = format!(
            "# Zen Browser\n[X](https://example.com) {}",
            "word ".repeat(40)
        );
        let preview = compact_description(&markdown, 40);
        assert!(preview.ends_with('…'));
        assert!(preview.chars().count() <= 41);
        assert!(!preview.contains("https://"));
    }

    #[test]
    fn relevance_ranks_exact_and_prefix_project_names_first() {
        let mut projects = vec![
            project("applications", "alice", "Includes Zen Browser"),
            project("zen-browser-alpha", "bob", "Nightly builds"),
            project("zen-browser", "carol", "The browser"),
        ];

        rank_projects(&mut projects, "zen-browser");

        assert_eq!(projects[0].name, "zen-browser");
        assert_eq!(projects[1].name, "zen-browser-alpha");
        assert_eq!(projects[2].name, "applications");
    }

    #[test]
    fn description_match_ranks_above_fuzzy_name_guess() {
        let mut projects = vec![
            project("zen-brower", "bob", "A browser build"),
            project("applications", "alice", "Includes Zen Browser"),
        ];

        rank_projects(&mut projects, "zen-browser");

        assert_eq!(projects[0].name, "applications");
        assert_eq!(projects[1].name, "zen-brower");
    }

    #[test]
    fn exact_owner_match_ranks_above_description_match() {
        let mut projects = vec![
            project("applications", "alice", "Zen Browser packages"),
            project("unrelated", "zen-browser", "Other software"),
        ];

        rank_projects(&mut projects, "zen-browser");

        assert_eq!(projects[0].owner, "zen-browser");
    }

    #[test]
    fn equal_relevance_preserves_copr_server_order() {
        let mut projects = vec![
            project("zen-browser-alpha", "alice", "Nightly"),
            project("zen-browser-bravo", "bob", "Stable"),
        ];

        rank_projects(&mut projects, "zen-browser");

        assert_eq!(projects[0].name, "zen-browser-alpha");
        assert_eq!(projects[1].name, "zen-browser-bravo");
    }

    #[test]
    fn fuzzy_matching_checks_inside_compound_project_names() {
        let fuzzy_match = project("zen-brower-nightly", "bob", "Nightly builds");

        assert_eq!(project_relevance(&fuzzy_match, "zen-browser"), (8, 1));
    }

    #[test]
    fn unknown_matches_keep_server_order_ahead_of_fuzzy_guesses() {
        let mut projects = vec![
            project("unrelated-project", "alice", "Package name is not exposed"),
            project("zen-brower", "bob", "A typo in the project name"),
        ];

        rank_projects(&mut projects, "zen-browser");

        assert_eq!(projects[0].name, "unrelated-project");
        assert_eq!(projects[1].name, "zen-brower");
    }

    #[test]
    fn short_queries_do_not_trigger_fuzzy_name_matches() {
        let exact = project("zena", "alice", "Example");
        let typo = project("zeb", "bob", "Example");

        assert_eq!(project_relevance(&typo, "zen"), (6, 0));
        assert_eq!(project_relevance(&exact, "zena"), (0, 0));
    }

    #[test]
    fn compact_description_truncates_on_unicode_character_boundaries() {
        let description = format!("{} فارسی 👩‍💻", "word ".repeat(30));
        let preview = compact_description(&description, 20);
        assert!(preview.ends_with('…'));
        assert!(preview.chars().count() <= 21);
        assert!(preview.is_char_boundary(preview.len()));
    }

    #[test]
    fn result_sort_keys_match_the_selected_mode() {
        let empty_counts = HashMap::new();
        let alpha = project("alpha", "bob", "First");
        let beta = project("beta", "alice", "Second");
        assert!(
            result_sort_name(&alpha, "", 2, 0, &empty_counts)
                < result_sort_name(&beta, "", 2, 1, &empty_counts),
            "project-name sort"
        );
        assert!(
            result_sort_name(&beta, "", 3, 0, &empty_counts)
                < result_sort_name(&alpha, "", 3, 1, &empty_counts),
            "owner sort"
        );
        assert!(
            result_sort_name(&alpha, "", 1, 0, &empty_counts)
                < result_sort_name(&beta, "", 1, 1, &empty_counts),
            "COPR order"
        );
        let counts = HashMap::from([(download_key(&alpha), 10), (download_key(&beta), 100)]);
        assert!(
            result_sort_name(&beta, "", 5, 0, &counts)
                < result_sort_name(&alpha, "", 5, 1, &counts),
            "most downloaded"
        );
    }

    #[test]
    fn discover_filter_ignores_internal_sort_key() {
        assert_eq!(
            discover_row_search_text("00-00000001|zen-browser @alice A browser"),
            "zen-browser @alice A browser"
        );
        assert_eq!(discover_row_search_text("zen-browser"), "zen-browser");
    }
}

#[cfg(test)]
mod download_ranking_regression_tests {
    use super::*;
    #[test]
    fn unknown_download_counts_sort_after_reported_zero_counts() {
        let project = copr::CoprProject {
            name: "example".into(),
            owner: "owner".into(),
            description: None,
            homepage: None,
        };
        let mut counts = HashMap::new();
        counts.insert(download_key(&project), 0);
        let known = result_sort_name(&project, "", 5, 0, &counts);
        counts.clear();
        let unknown = result_sort_name(&project, "", 5, 1, &counts);
        assert!(known.starts_with("00-") && unknown.starts_with("01-") && known < unknown);
    }
}
