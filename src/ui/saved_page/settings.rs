use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) enum NotificationPreference {
    FailedBuilds,
    UpstreamNewer,
    Stale,
    BackupResults,
}

fn apply_notification_preference(
    preference: NotificationPreference,
    enabled: bool,
) -> Result<(), String> {
    match preference {
        NotificationPreference::BackupResults => backups::set_notify_backup_results(enabled),
        NotificationPreference::FailedBuilds
        | NotificationPreference::UpstreamNewer
        | NotificationPreference::Stale => {
            let mut config = monitoring::load_config();
            match preference {
                NotificationPreference::FailedBuilds => config.notify_failed_builds = enabled,
                NotificationPreference::UpstreamNewer => config.notify_upstream_newer = enabled,
                NotificationPreference::Stale => config.notify_stale = enabled,
                NotificationPreference::BackupResults => unreachable!(),
            }
            monitoring::save_config(&config)
        }
    }
}

pub(super) fn notification_row(
    feedback: &gtk::Label,
    title: &str,
    subtitle: &str,
    tooltip: &str,
    initial: bool,
    preference: NotificationPreference,
) -> adw::ActionRow {
    let toggle = gtk::Switch::new();
    toggle.set_active(initial);
    toggle.set_valign(gtk::Align::Center);
    toggle.set_tooltip_text(Some(tooltip));
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .activatable_widget(&toggle)
        .build();
    row.add_suffix(&toggle);
    let applying = Rc::new(Cell::new(false));
    toggle.connect_active_notify({
        let feedback = feedback.clone();
        let applying = applying.clone();
        move |toggle| {
            if applying.get() {
                return;
            }
            let enabled = toggle.is_active();
            let revert_toggle = toggle.clone();
            let feedback = feedback.clone();
            let applying = applying.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let result = gtk::gio::spawn_blocking(move || {
                    apply_notification_preference(preference, enabled)
                })
                .await;
                match result {
                    Ok(Ok(())) => feedback.set_text("Notification preference saved."),
                    Ok(Err(error)) => {
                        applying.set(true);
                        revert_toggle.set_active(!enabled);
                        applying.set(false);
                        feedback.set_text(&crate::ui::user_error(
                            "Could not save notification preference",
                            &error,
                        ));
                    }
                    Err(_) => {
                        applying.set(true);
                        revert_toggle.set_active(!enabled);
                        applying.set(false);
                        feedback.set_text("The background settings save failed unexpectedly.");
                    }
                }
            });
        }
    });
    row
}

