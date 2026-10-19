//! Metadata-only inventory. Never enumerate profiles, open a cookie database,
//! query a key provider, or call rookie's effectful profile-discovery API.
use super::Source;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

/// Match pinned rookie's registry semantics: ignore empty overrides, allow
/// relative overrides, and permit XDG/Chrome roots even if HOME is absent.
pub(super) struct Locations {
    home: Option<PathBuf>,
    xdg: Option<PathBuf>,
    chrome: Option<PathBuf>,
    applications: Vec<PathBuf>,
}
impl Locations {
    pub(super) fn new(
        home: Option<PathBuf>,
        xdg: Option<PathBuf>,
        chrome: Option<PathBuf>,
    ) -> Self {
        let home = home.filter(|p| !p.as_os_str().is_empty());
        let xdg = xdg
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| home.as_ref().map(|h| h.join(".config")));
        let chrome = chrome
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| xdg.clone());
        let mut applications = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
        ];
        if let Some(home) = &home {
            applications.push(home.join("Applications"));
        }
        Self {
            home,
            xdg,
            chrome,
            applications,
        }
    }
    pub(super) fn environment() -> Self {
        let path = |name| std::env::var_os(name).map(PathBuf::from);
        Self::new(
            path("HOME"),
            path("XDG_CONFIG_HOME"),
            path("CHROME_CONFIG_HOME"),
        )
    }
    pub(super) fn comet_root(&self, platform: &str) -> Option<PathBuf> {
        match platform {
            "macos" => self
                .home
                .as_ref()
                .map(|h| h.join("Library/Application Support/Comet")),
            "linux" => self.xdg.as_ref().map(|h| h.join("comet")),
            _ => None,
        }
    }
    #[cfg(test)]
    pub(super) fn with_application_dirs(mut self, directories: Vec<PathBuf>) -> Self {
        self.applications = directories;
        self
    }
}

pub fn detected_sources() -> Vec<Source> {
    detect_at(std::env::consts::OS, &Locations::environment())
}

#[cfg(test)]
pub(super) fn detect(platform: &str, home: &Path, xdg: &Path, chrome: &Path) -> Vec<Source> {
    detect_at(
        platform,
        &Locations::new(Some(home.into()), Some(xdg.into()), Some(chrome.into()))
            .with_application_dirs(vec![home.join("Applications")]),
    )
}

pub(super) fn detect_at(platform: &str, locations: &Locations) -> Vec<Source> {
    let mut sources = vec![Source::Environment];
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    for source in Source::candidates(platform)
        .into_iter()
        .filter(|s| *s != Source::Environment)
    {
        let present = if platform == "macos" {
            macos_app_present(source, &locations.applications)
        } else {
            roots(source, platform, locations)
                .iter()
                .any(|p| p.is_dir())
        };
        if present {
            sources.push(source);
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = (platform, locations);
    sources
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn macos_app_present(source: Source, directories: &[PathBuf]) -> bool {
    // Data folders often survive uninstall (or exist without an installation).
    // Inspect only public bundle metadata, not private browser/profile data.
    // Standard system/user app folders and symlinked bundles are supported;
    // renamed/nonstandard installations can use the Environment alternative.
    let names: &[&str] = match source {
        Source::Environment => &[],
        Source::Chrome => &[
            "Google Chrome.app",
            "Google Chrome Beta.app",
            "Google Chrome Dev.app",
            "Google Chrome Canary.app",
        ],
        Source::Chromium => &["Chromium.app"],
        Source::Comet => &["Comet.app"],
        Source::Brave => &[
            "Brave Browser.app",
            "Brave Browser Beta.app",
            "Brave Browser Dev.app",
            "Brave Browser Nightly.app",
        ],
        Source::Edge => &[
            "Microsoft Edge.app",
            "Microsoft Edge Beta.app",
            "Microsoft Edge Dev.app",
            "Microsoft Edge Canary.app",
        ],
        Source::Vivaldi => &["Vivaldi.app"],
        Source::Arc => &["Arc.app"],
        Source::Opera => &["Opera.app", "Opera Next.app", "Opera Developer.app"],
        Source::Safari => &["Safari.app"],
    };
    directories.iter().any(|directory| {
        names.iter().any(|name| {
            let contents = directory.join(name).join("Contents");
            contents.join("Info.plist").is_file() && contents.join("MacOS").is_dir()
        })
    })
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(deprecated)]
fn roots(source: Source, platform: &str, locations: &Locations) -> Vec<PathBuf> {
    if source == Source::Comet {
        return locations.comet_root(platform).into_iter().collect();
    }
    // Reuse the pinned library's immutable embedded registry projection:
    // all channels, Snap/Flatpak roots, no second path database or discovery.
    let Some(browser) = rookie_cookies::config::CONFIG
        .platforms
        .get(platform)
        .and_then(|p| p.get(source.id()))
    else {
        return vec![];
    };
    browser
        .paths
        .iter()
        .filter_map(|template| {
            let root = template.strip_suffix("/Default/Network/Cookies")?;
            [
                ("~/", locations.home.as_deref()),
                ("$XDG_CONFIG_HOME/", locations.xdg.as_deref()),
                ("$CHROME_CONFIG_HOME/", locations.chrome.as_deref()),
            ]
            .into_iter()
            .find_map(|(prefix, base)| {
                root.strip_prefix(prefix)
                    .and_then(|p| base.map(|base| base.join(p)))
            })
        })
        .collect()
}
