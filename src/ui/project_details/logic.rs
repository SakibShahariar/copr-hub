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

/// Count packages whose COPR version is older than the matched upstream
/// release. Returns 0 when there is no homepage/release context, when the
/// release is a prerelease, or when no package versions can be compared.
pub(crate) fn newer_matched_package_count(
    packages: &[copr::MonitoredPackage],
    homepage: Option<&str>,
    release: Option<&upstream::UpstreamRelease>,
) -> usize {
    let (Some(release), Some(homepage)) = (release, homepage) else {
        return 0;
    };
    if release.prerelease {
        return 0;
    }
    packages
        .iter()
        .filter(|package| {
            package.chroots.values().any(|build| {
                build.pkg_version.as_deref().is_some_and(|version| {
                    upstream::compare_package_version(
                        homepage,
                        &release.version,
                        &package.name,
                        version,
                    ) == Some(std::cmp::Ordering::Greater)
                })
            })
        })
        .count()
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
