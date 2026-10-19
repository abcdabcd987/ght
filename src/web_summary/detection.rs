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
        Self { home, xdg, chrome }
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
}

pub fn detected_sources() -> Vec<Source> {
    detect_at(std::env::consts::OS, &Locations::environment())
}

#[cfg(test)]
pub(super) fn detect(platform: &str, home: &Path, xdg: &Path, chrome: &Path) -> Vec<Source> {
    detect_at(
        platform,
        &Locations::new(Some(home.into()), Some(xdg.into()), Some(chrome.into())),
    )
}

pub(super) fn detect_at(platform: &str, locations: &Locations) -> Vec<Source> {
    let mut sources = vec![Source::Environment];
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    for source in Source::candidates(platform)
        .into_iter()
        .filter(|s| *s != Source::Environment)
    {
        if roots(source, platform, locations)
            .iter()
            .any(|p| p.is_dir())
        {
            sources.push(source);
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = (platform, locations);
    sources
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(deprecated)]
fn roots(source: Source, platform: &str, locations: &Locations) -> Vec<PathBuf> {
    if source == Source::Comet {
        return locations.comet_root(platform).into_iter().collect();
    }
    if source == Source::Safari {
        // Public application bundles, never TCC-protected Safari data.
        return if platform == "macos" {
            [
                Some(PathBuf::from("/Applications/Safari.app")),
                Some(PathBuf::from("/System/Applications/Safari.app")),
                locations
                    .home
                    .as_ref()
                    .map(|h| h.join("Applications/Safari.app")),
            ]
            .into_iter()
            .flatten()
            .collect()
        } else {
            vec![]
        };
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
