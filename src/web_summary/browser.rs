//! Credentials have one private owner, no Serialize/Debug, and no disk cache.
use super::{ENV, Source};
use anyhow::{Result, ensure};
use zeroize::Zeroizing;

pub struct Environment(Option<Zeroizing<String>>);
impl Environment {
    pub fn absent() -> Self {
        Self(None)
    }
    pub fn available(&self) -> bool {
        self.0.is_some()
    }
    pub(super) fn credential(&self) -> Result<Zeroizing<String>> {
        self.0.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "{ENV} was not supplied. Set it before launching ght, or choose a browser."
            )
        })
    }
}
/// Call once at native startup, BEFORE any threads. Remove the ambient value so
/// no library/subprocess (including browser key providers) inherits the cookie.
///
/// # Safety
/// No other thread may be accessing the process environment.
pub unsafe fn take_environment() -> Environment {
    let value = std::env::var(ENV).ok().map(Zeroizing::new);
    // SAFETY: the caller guarantees single-threaded native startup.
    unsafe { std::env::remove_var(ENV) };
    Environment(value)
}

pub(super) fn validate(value: Zeroizing<String>) -> Result<Zeroizing<String>> {
    // RFC cookie-octet; reject complete Cookie headers and header injection.
    ensure!(
        !value.is_empty()
            && value.len() <= 8192
            && value
                .bytes()
                .all(|b| matches!(b, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e)),
        "Invalid user_session value. Supply only the raw cookie value, without quotes or whitespace."
    );
    ensure!(
        !value.starts_with("user_session="),
        "Supply only the cookie value, not user_session=..."
    );
    Ok(value)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn select(mut cookies: Vec<rookie_cookies::enums::Cookie>) -> Result<Zeroizing<String>> {
    use zeroize::Zeroize;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let mut found: Option<Zeroizing<String>> = None;
    let mut ambiguous = false;
    for cookie in &mut cookies {
        if cookie.name == "user_session"
            && matches!(cookie.domain.as_str(), "github.com" | ".github.com")
            && cookie.path == "/"
            && cookie.secure
            && cookie
                .expires
                .is_none_or(|expiry| expiry == 0 || expiry > now)
        {
            if found.as_ref().is_some_and(|old| **old != cookie.value) {
                ambiguous = true;
            } else {
                found = Some(Zeroizing::new(std::mem::take(&mut cookie.value)));
            }
        }
        cookie.value.zeroize();
    }
    ensure!(
        !ambiguous,
        "Multiple GitHub sessions found; choose one browser profile or use the environment variable."
    );
    validate(found.ok_or_else(|| anyhow::anyhow!(
        "No readable, unexpired GitHub user_session in that profile. Sign in to github.com there, or use {ENV}. Keychain/keyring access may have been denied."
    ))?)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn import(source: Source, profile: &str) -> Result<Zeroizing<String>> {
    use std::{path::PathBuf, time::Duration};
    ensure!(
        source != Source::Environment,
        "Environment import is handled separately"
    );
    // A profile is one path component, never an arbitrary filesystem path.
    ensure!(
        !profile.is_empty()
            && profile.len() <= 100
            && profile != "."
            && profile != ".."
            && !profile.contains(['/', '\\'])
            && !profile.chars().any(char::is_control),
        "Use a profile directory name such as Default or Profile 1, not a path."
    );
    let id = match source {
        Source::Chrome => "chrome",
        Source::Chromium => "chromium",
        Source::Brave => "brave",
        Source::Edge => "edge",
        Source::Vivaldi => "vivaldi",
        Source::Arc => "arc",
        Source::Opera => "opera",
        Source::Safari => "safari",
        Source::Comet => "comet",
        Source::Environment => unreachable!(),
    };
    // Comet is not registered in the pinned library. Use its explicit legacy
    // adapter with ONE known key identity; never probe other browser keys.
    let result = if source == Source::Safari {
        ensure!(
            cfg!(target_os = "macos"),
            "Safari is available only on macOS"
        );
        let home = PathBuf::from(
            std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("HOME is unavailable"))?,
        );
        let path = [
            home.join("Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies"),
            home.join("Library/Cookies/Cookies.binarycookies"),
        ].into_iter().find(|p| p.is_file()).ok_or_else(|| anyhow::anyhow!(
            "Safari default cookie store is inaccessible. Full Disk Access may be needed; for named profiles or other locations use {ENV}."
        ))?;
        // Explicit file path avoids the library's SafariTabs.db discovery.
        rookie_cookies::direct_path::extract_from_path(
            rookie_cookies::direct_path::PathExtractRequest::sniff(path)
                .domains(Some(vec!["github.com".into()]))
                .timeout(Duration::from_secs(30)),
        )
        .map_err(|_| ())
    } else if source == Source::Comet {
        let home =
            std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("HOME is unavailable"))?;
        let root = if cfg!(target_os = "macos") {
            PathBuf::from(home).join("Library/Application Support/Comet")
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(home).join(".config"))
                .join("comet")
        };
        let dir = root.join(profile);
        let path = [dir.join("Network/Cookies"), dir.join("Cookies")].into_iter()
            .find(|p| p.is_file()).ok_or_else(|| anyhow::anyhow!(
                "Comet cookie database not found in that profile. Use {ENV} if this browser stores it elsewhere."
            ))?;
        #[allow(deprecated)]
        let config = rookie_cookies::config::Browser {
            paths: vec![],
            channels: None,
            unix_crypt_name: Some("comet".into()),
            osx_key_service: Some("Comet Safe Storage".into()),
            osx_key_user: Some("Comet".into()),
        };
        #[allow(deprecated)]
        rookie_cookies::chromium_based(&config, path, Some(vec!["github.com".into()]), false)
            .map_err(|_| ())
    } else {
        let mut request = rookie_cookies::ExtractRequest::browser(id)
            .domains(Some(vec!["github.com".into()]))
            .timeout(Duration::from_secs(30));
        if source.has_profile() {
            request = request.profile(profile);
        }
        rookie_cookies::extract(request).map_err(|_| ())
    };
    // Library errors never cross into UI/logs: they can carry paths/provider output.
    let cookies = result.map_err(|_| anyhow::anyhow!(
        "{} import failed. Check the profile and OS permission prompt. macOS uses Keychain; Linux needs an unlocked Secret Service/KWallet. Safari may require Full Disk Access. Or use {ENV}.",
        source.label()
    ))?;
    select(cookies)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn import(_: Source, _: &str) -> Result<Zeroizing<String>> {
    anyhow::bail!("Browser import is supported on macOS and Linux; use {ENV} here.")
}
