use crate::{copr, upstream};
use gtk::prelude::*;

pub(crate) fn is_web_url(value: &str) -> bool {
    reqwest::Url::parse(value)
        .map(|url| matches!(url.scheme(), "http" | "https"))
        .unwrap_or(false)
}

pub(super) fn release_notes_url(release: &upstream::UpstreamRelease) -> Option<&str> {
    if release.prerelease {
        return None;
    }
    release.url.as_deref().filter(|url| is_web_url(url))
}

pub(super) fn update_release_notes_link(
    link: &gtk::LinkButton,
    release: &upstream::UpstreamRelease,
) {
    if let Some(url) = release_notes_url(release) {
        link.set_uri(url);
        link.set_label(if release.stale_cache {
            "Release notes (cached)"
        } else {
            "Release notes"
        });
        link.set_visible(true);
    } else {
        link.set_visible(false);
    }
}

pub(crate) fn package_matches_filter(metadata: &str, query: &str, mode: u32) -> bool {
    let metadata = metadata.to_ascii_lowercase();
    let query = query.trim().to_ascii_lowercase();
    let matches_mode = match mode {
        1 => metadata.contains("[upstream-update]"),
        2 => metadata.contains("[failed-build]"),
        3 => metadata.contains("[active-build]"),
        _ => true,
    };
    matches_mode && (query.is_empty() || metadata.contains(&query))
}

pub(crate) fn update_intelligence_summary(
    packages: &[copr::MonitoredPackage],
    homepage: Option<&str>,
    release: Option<&upstream::UpstreamRelease>,
    latest_build: Option<&copr::ProjectBuildSummary>,
    now: i64,
) -> String {
    let mut newer_packages = 0;
    let mut compared_packages = 0;
    let mut unsupported_packages = 0;
    let mut name_matched = false;
    let mut failed_targets = 0;
    let mut active_targets = 0;

    for package in packages {
        let mut has_newer_release = false;
        if let Some((release, homepage)) = release.zip(homepage) {
            if upstream::package_name_matches_repository(homepage, &package.name) == Some(true) {
                name_matched = true;
            }
            let versions: Vec<_> = package
                .chroots
                .values()
                .filter_map(|build| build.pkg_version.as_deref())
                .collect();
            if !versions.is_empty() {
                let comparisons: Vec<_> = versions
                    .iter()
                    .map(|version| {
                        upstream::compare_package_version(
                            homepage,
                            &release.version,
                            &package.name,
                            version,
                        )
                    })
                    .collect();
                if comparisons.iter().any(Option::is_some) {
                    compared_packages += 1;
                    has_newer_release = comparisons.contains(&Some(std::cmp::Ordering::Greater));
                } else {
                    unsupported_packages += 1;
                }
            }
        }
        if has_newer_release {
            newer_packages += 1;
        }

        for build in package.chroots.values() {
            match build
                .state
                .as_deref()
                .unwrap_or("unknown")
                .to_ascii_lowercase()
                .as_str()
            {
                "failed" | "error" => failed_targets += 1,
                "pending" | "waiting" | "starting" | "running" | "building" => {
                    active_targets += 1;
                }
                _ => {}
            }
        }
    }

    let update_summary = match (homepage.is_some(), release) {
        (true, Some(release)) if release.prerelease => format!(
            "upstream tag {} is a prerelease; stable update comparison skipped",
            release.version
        ),
        (true, Some(release)) if compared_packages == 0 && unsupported_packages > 0 => {
            let reason = if name_matched {
                "matched package versions are not in a supported numeric format"
            } else {
                "no package names matched the upstream repository"
            };
            if release.stale_cache {
                format!(
                    "upstream update comparison unavailable: {reason} (cached metadata; may be out of date)"
                )
            } else {
                format!("upstream update comparison unavailable: {reason}")
            }
        }
        (true, Some(release)) if release.stale_cache => format!(
            "{newer_packages} package(s) with a newer matched upstream release; {compared_packages} compared and {unsupported_packages} unsupported/unmatched (cached metadata; may be out of date)"
        ),
        (true, Some(_)) => format!(
            "{newer_packages} package(s) with a newer matched upstream release; {compared_packages} compared and {unsupported_packages} unsupported/unmatched"
        ),
        (false, _) => {
            "upstream update comparison unavailable: no project homepage was provided".to_string()
        }
        (true, None) => {
            "upstream update comparison unavailable: no stable GitHub/GitLab release was available"
                .to_string()
        }
    };
    let build_age = copr::build_freshness_message(latest_build, now);
    let stale_release = release
        .filter(|release| upstream::release_is_stale(release.published_at.as_deref()))
        .map(|_| " · upstream release is over one year old")
        .unwrap_or("");
    let stale_build = if build_age.starts_with("No recent project build") {
        " · latest project build is at least 90 days old"
    } else {
        ""
    };

    format!(
        "Update intelligence: {update_summary} · {failed_targets} failed build target(s) · {active_targets} in-progress target(s){}{}. Signals are informational, not a security assessment.",
        stale_build, stale_release
    )
}

pub(super) fn format_build_timestamp(timestamp: i64) -> Option<String> {
    let date = gtk::glib::DateTime::from_unix_local(timestamp).ok()?;
    date.format("%Y-%m-%d %H:%M")
        .ok()
        .map(|value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upstream;

    fn release(url: Option<&str>, prerelease: bool) -> upstream::UpstreamRelease {
        upstream::UpstreamRelease {
            version: "1.2.3".into(),
            name: "Release 1.2.3".into(),
            published_at: None,
            url: url.map(str::to_string),
            stale_cache: false,
            prerelease,
        }
    }

    #[test]
    fn release_notes_require_a_stable_http_or_https_url() {
        assert_eq!(
            release_notes_url(&release(Some("https://example.com/releases/1.2.3"), false)),
            Some("https://example.com/releases/1.2.3")
        );
        assert_eq!(
            release_notes_url(&release(Some("http://example.com/releases/1.2.3"), false)),
            Some("http://example.com/releases/1.2.3")
        );
        assert_eq!(release_notes_url(&release(None, false)), None);
        assert_eq!(
            release_notes_url(&release(Some("javascript:alert(1)"), false)),
            None
        );
        assert_eq!(
            release_notes_url(&release(Some("https://example.com/releases/1.2.3"), true)),
            None
        );
    }
}
