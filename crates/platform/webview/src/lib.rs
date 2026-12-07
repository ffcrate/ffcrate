#![no_std]

extern crate alloc;

#[cfg(windows)]
pub mod evergreen;

use alloc::{
    format,
    string::{String, ToString},
    sync::Arc,
    vec::Vec,
};
use core::fmt;

pub const MAX_DOCUMENT: usize = 1_048_576;
pub const MAX_MESSAGE: usize = 16_384;
pub const INLINE_POLICY: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src https: data:; media-src https:; base-uri 'none'; form-action 'none'\">";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceError {
    Url,
    DocumentTooLarge,
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Url => "Expected an HTTPS URL or a loopback HTTP URL.",
            Self::DocumentTooLarge => "The embedded document exceeds 1 MiB.",
        })
    }
}

impl core::error::Error for SourceError {}

/// Canonical origin for a navigation or a framed message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin(String);

impl Origin {
    pub fn parse(url: &str) -> Result<Self, SourceError> {
        if url.len() > 8192 || url.bytes().any(|b| b <= 0x20 || b == 0x7f || b == b'\\') {
            return Err(SourceError::Url);
        }
        let (scheme, tail) = url.split_once("://").ok_or(SourceError::Url)?;
        let authority = tail.split(['/', '?', '#']).next().ok_or(SourceError::Url)?;
        let (host, port) = if let Some(address) = authority.strip_prefix('[') {
            let (address, rest) = address.split_once(']').ok_or(SourceError::Url)?;
            if address.parse::<core::net::Ipv6Addr>().is_err() {
                return Err(SourceError::Url);
            }
            let port = rest
                .strip_prefix(':')
                .or(if rest.is_empty() { None } else { Some("") });
            (&authority[..address.len() + 2], port)
        } else {
            let (host, port) = authority
                .split_once(':')
                .map_or((authority, None), |(host, port)| (host, Some(port)));
            if host.is_empty()
                || !host.split('.').all(|label| {
                    !label.is_empty()
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return Err(SourceError::Url);
            }
            (host, port)
        };
        let host = host.to_ascii_lowercase();
        let default = match scheme {
            "https" => 443,
            "http" if matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") => 80,
            _ => return Err(SourceError::Url),
        };
        let port = match port {
            Some(port) => port
                .parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .ok_or(SourceError::Url)?,
            None => default,
        };
        Ok(Self(if port == default {
            format!("{scheme}://{host}")
        } else {
            format!("{scheme}://{host}:{port}")
        }))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebView {
    source: String,
    origin: Option<Origin>,
    navigation: Vec<Origin>,
    message_origins: Vec<Origin>,
    scripts: bool,
    document_script: Option<DocumentScript>,
    fullscreen: bool,
    message: u64,
    profile: Option<(String, String)>,
    command: Option<(u64, WebCommand)>,
}

#[derive(Clone, PartialEq, Eq)]
struct DocumentScript(Arc<str>);

impl fmt::Debug for DocumentScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DocumentScript(..)")
    }
}

/// Navigation on a mounted native WebView.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebCommand {
    Back,
    Reload,
}

impl WebView {
    pub fn url(url: impl Into<String>) -> Result<Self, SourceError> {
        let source = url.into();
        let origin = Some(Origin::parse(&source)?);
        Ok(Self::new(source, origin))
    }

    pub fn document(html: impl Into<String>) -> Result<Self, SourceError> {
        let html = html.into();
        if html.len() > MAX_DOCUMENT {
            return Err(SourceError::DocumentTooLarge);
        }
        Ok(Self::new(
            format!("<!doctype html>{INLINE_POLICY}{html}"),
            None,
        ))
    }

    fn new(source: String, origin: Option<Origin>) -> Self {
        Self {
            source,
            origin,
            navigation: Vec::new(),
            message_origins: Vec::new(),
            scripts: false,
            document_script: None,
            fullscreen: false,
            message: 0,
            profile: None,
            command: None,
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn document_html(&self) -> Option<&str> {
        self.is_document()
            .then(|| &self.source["<!doctype html>".len() + INLINE_POLICY.len()..])
    }
    pub fn origin(&self) -> Option<&Origin> {
        self.origin.as_ref()
    }
    pub fn is_document(&self) -> bool {
        self.origin.is_none()
    }
    pub fn allows_scripts(&self) -> bool {
        self.scripts
    }
    pub fn allows_fullscreen(&self) -> bool {
        self.fullscreen
    }
    pub fn message_action(&self) -> u64 {
        self.message
    }

    /// Enable scripts for a remote page. Messages require a separate action and origin check.
    pub fn scripts(mut self, enabled: bool) -> Self {
        self.scripts = enabled && !self.is_document();
        self
    }

    pub fn fullscreen(mut self, enabled: bool) -> Self {
        self.fullscreen = enabled;
        self
    }

    pub fn on_message(mut self, action: u64) -> Self {
        self.message = if self.is_document() { 0 } else { action };
        self
    }

    /// Allow messages from a trusted additional origin on Windows WebView2.
    ///
    /// Top-level navigation remains subject to its own policy. Apple and
    /// Android hosts accept messages only from the initial page origin.
    pub fn allow_message_from(mut self, origin: Origin) -> Self {
        if self.origin.is_some()
            && self.origin.as_ref() != Some(&origin)
            && !self.message_origins.contains(&origin)
        {
            self.message_origins.push(origin);
        }
        self
    }

    pub fn additional_message_origins(&self) -> &[Origin] {
        &self.message_origins
    }

    pub fn allows_message_from(&self, origin: &Origin) -> bool {
        self.origin.as_ref() == Some(origin) || self.message_origins.contains(origin)
    }

    /// Use a named persistent WebView2 profile in the application's user-data directory.
    /// Both names are case-insensitive ASCII letters, digits, hyphens or underscores,
    /// with 1 to 64 characters. Invalid names retain private storage.
    pub fn persistent_profile(mut self, application: &str, profile: &str) -> Self {
        let valid = |name: &str| {
            !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        };
        self.profile = (valid(application) && valid(profile)).then(|| {
            (
                application.to_ascii_lowercase(),
                profile.to_ascii_lowercase(),
            )
        });
        self
    }

    pub fn persistent_profile_names(&self) -> Option<(&str, &str)> {
        self.profile
            .as_ref()
            .map(|(application, profile)| (application.as_str(), profile.as_str()))
    }

    /// Register JavaScript for new top-level documents on hosts that support it.
    /// Scripts must also be enabled. Scope the code to its intended origin when allowing others.
    pub fn init_script(mut self, script: impl Into<String>) -> Self {
        if !self.is_document() {
            let script = script.into();
            self.document_script = (!script.is_empty() && !script.contains('\0'))
                .then(|| DocumentScript(Arc::from(script)));
        }
        self
    }

    pub fn document_created_script(&self) -> Option<&str> {
        self.document_script
            .as_ref()
            .map(|script| script.0.as_ref())
    }

    /// Request a command on the existing controller. Increase the revision for each request.
    pub fn command(mut self, revision: u64, command: WebCommand) -> Self {
        self.command = Some((revision, command));
        self
    }

    pub fn requested_command(&self) -> Option<(u64, WebCommand)> {
        self.command
    }

    /// Compare the options which determine the lifetime of a mounted controller.
    pub fn same_creation_options(&self, other: &Self) -> bool {
        self.source == other.source
            && self.origin == other.origin
            && self.navigation == other.navigation
            && self.message_origins == other.message_origins
            && self.scripts == other.scripts
            && self.document_script == other.document_script
            && self.fullscreen == other.fullscreen
            && self.message == other.message
            && self.profile == other.profile
    }

    /// Additional top-level origins allowed by native hosts.
    pub fn allow_navigation(mut self, origin: Origin) -> Self {
        if self.origin.as_ref() != Some(&origin) && !self.navigation.contains(&origin) {
            self.navigation.push(origin);
        }
        self
    }

    pub fn navigation_origins(&self) -> impl Iterator<Item = &Origin> {
        self.origin.iter().chain(&self.navigation)
    }

    pub fn allows_navigation(&self, url: &str) -> bool {
        Origin::parse(url)
            .is_ok_and(|origin| self.navigation_origins().any(|known| *known == origin))
    }
}

/// Resolve an HTTP(S) resource without accepting credentials, local files, or script URLs.
pub fn resolve(base: Option<&str>, reference: &str) -> Option<String> {
    let reference = reference.trim();
    if reference.is_empty() || reference.chars().any(|c| c.is_ascii_control() || c == '\\') {
        return None;
    }
    if reference.contains("://") {
        return Origin::parse(reference).ok().map(|_| reference.to_string());
    }
    if reference.split(['/', '?', '#']).next()?.contains(':') {
        return None;
    }
    let base = base?;
    let origin = Origin::parse(base).ok()?;
    if reference.starts_with("//") {
        let url = format!("{}:{reference}", origin.as_str().split_once(':')?.0);
        return Origin::parse(&url).ok().map(|_| url);
    }
    let base = base.split('#').next()?;
    if reference.starts_with('#') {
        return Some(format!("{base}{reference}"));
    }
    let base = base.split('?').next()?;
    if reference.starts_with('?') {
        return Some(format!("{base}{reference}"));
    }
    let parent_path = base
        .split_once("://")?
        .1
        .split_once('/')
        .map_or("", |(_, path)| path);
    let parent = parent_path
        .rsplit_once('/')
        .map_or("", |(parent, _)| parent);
    let joined = if reference.starts_with('/') {
        reference.to_string()
    } else {
        format!("/{parent}/{reference}")
    };
    let suffix_at = joined.find(['?', '#']).unwrap_or(joined.len());
    let (path, suffix) = joined.split_at(suffix_at);
    let mut parts = Vec::new();
    for piece in path.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            value => parts.push(value),
        }
    }
    let trailing = if path.ends_with('/') && !parts.is_empty() {
        "/"
    } else {
        ""
    };
    let url = format!(
        "{}/{parts}{trailing}{suffix}",
        origin.as_str(),
        parts = parts.join("/")
    );
    Origin::parse(&url).ok().map(|_| url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_and_relative_urls_are_checked() {
        let view = WebView::url("https://school.example/lesson")
            .unwrap()
            .scripts(true)
            .on_message(17);
        assert!(view.allows_navigation("https://SCHOOL.example:443/other"));
        assert!(!view.allows_navigation("https://school.example@other.invalid"));
        assert!(Origin::parse("http://127.0.0.1:4409").is_ok());
        assert_eq!(
            resolve(Some("https://school.example/a/b/index"), "../asset.png?x=1").as_deref(),
            Some("https://school.example/a/asset.png?x=1")
        );
        assert!(resolve(Some("https://school.example"), "javascript:alert(1)").is_none());
    }

    #[test]
    fn profile_names_are_path_tokens_with_the_webview2_length_limit() {
        let view = WebView::url("https://school.example").unwrap();
        assert_eq!(view.persistent_profile_names(), None);
        assert_eq!(
            view.clone()
                .persistent_profile("SOHO-Desktop", "Profile_2")
                .persistent_profile_names(),
            Some(("soho-desktop", "profile_2"))
        );
        for invalid in [
            "",
            "..",
            "a/b",
            "a\\b",
            "école",
            "has space",
            &"x".repeat(65),
        ] {
            assert_eq!(
                view.clone()
                    .persistent_profile(invalid, "valid")
                    .persistent_profile_names(),
                None
            );
            assert_eq!(
                view.clone()
                    .persistent_profile("valid", invalid)
                    .persistent_profile_names(),
                None
            );
        }
        assert!(
            view.persistent_profile(&"a".repeat(64), &"p".repeat(64))
                .persistent_profile_names()
                .is_some()
        );
    }

    #[test]
    fn commands_do_not_change_creation_options_and_origins_stay_separate() {
        let school = Origin::parse("https://school.example").unwrap();
        let local = Origin::parse("http://127.0.0.1:4409").unwrap();
        let other = Origin::parse("https://other.invalid").unwrap();
        let view = WebView::url("https://school.example/lesson")
            .unwrap()
            .scripts(true)
            .init_script("console.log('protected contents')");
        let commands = view.clone().command(7, WebCommand::Reload);
        assert_ne!(view, commands);
        assert!(view.same_creation_options(&commands));
        assert_eq!(commands.requested_command(), Some((7, WebCommand::Reload)));
        assert!(!format!("{view:?}").contains("protected contents"));

        let extended = view.clone().allow_message_from(local.clone());
        assert!(extended.allows_message_from(&school));
        assert!(extended.allows_message_from(&local));
        assert!(!extended.allows_message_from(&other));
        assert!(!extended.allows_navigation("http://127.0.0.1:4409/page"));
        assert!(!view.same_creation_options(&extended));
        assert!(!view.same_creation_options(&view.clone().persistent_profile("app", "account")));
        assert!(
            WebView::document("<p>ephemeral</p>")
                .unwrap()
                .allow_message_from(school)
                .additional_message_origins()
                .is_empty()
        );
    }
}
