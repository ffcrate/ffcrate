use alloc::{
    format,
    string::{String, ToString},
};

use crate::routing;

/// Configuration shared by the application and its registered URL scheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepLinks {
    scheme: String,
    authority: String,
    action: u64,
}

/// A successfully parsed application URL. Its query values are still untrusted input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepLink {
    url: String,
    path_at: usize,
}

impl DeepLinks {
    /// A blank authority uses the single-slash native callback form `scheme:/path`.
    pub fn new(scheme: &str, authority: &str, action: u64) -> Result<Self, &'static str> {
        if !custom_scheme(scheme)
            || authority.len() > 128
            || !authority
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
            || action == 0
        {
            return Err("invalid custom URL scheme, authority, or callback action");
        }
        Ok(Self {
            scheme: scheme.to_ascii_lowercase(),
            authority: authority.to_ascii_lowercase(),
            action,
        })
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }
    pub fn action(&self) -> u64 {
        self.action
    }

    pub fn url(&self, path_and_query: &str) -> Option<DeepLink> {
        if !path_and_query.starts_with('/') {
            return None;
        }
        let separator = if self.authority.is_empty() {
            ":"
        } else {
            "://"
        };
        self.parse(&format!(
            "{}{separator}{}{}",
            self.scheme, self.authority, path_and_query
        ))
    }

    pub fn parse(&self, url: &str) -> Option<DeepLink> {
        if url.len() > 8192
            || url.contains(['#', '\\', '"', '<', '>'])
            || url.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        {
            return None;
        }
        let (scheme, rest) = url.split_once(':')?;
        if !scheme.eq_ignore_ascii_case(&self.scheme) {
            return None;
        }
        let path_at = if self.authority.is_empty() {
            scheme.len() + 1
        } else {
            let rest = rest.strip_prefix("//")?;
            let slash = rest.find('/')?;
            if !rest[..slash].eq_ignore_ascii_case(&self.authority) {
                return None;
            }
            scheme.len() + 3 + slash
        };
        let path_query = &url[path_at..];
        let (path, query) = path_query.split_once('?').unwrap_or((path_query, ""));
        routing::path_segments(path)?;
        for parameter in query.split('&').filter(|part| !part.is_empty()) {
            let (name, value) = parameter.split_once('=').unwrap_or((parameter, ""));
            routing::decode(name)?;
            routing::decode(value)?;
        }
        Some(DeepLink {
            url: url.to_string(),
            path_at,
        })
    }
}

impl DeepLink {
    pub fn as_str(&self) -> &str {
        &self.url
    }

    pub fn path(&self) -> &str {
        self.path_and_query().split('?').next().unwrap_or("/")
    }

    pub fn path_and_query(&self) -> &str {
        &self.url[self.path_at..]
    }

    /// Query field with percent decoding. Reject ambiguous repeated fields.
    pub fn query(&self, field: &str) -> Option<String> {
        let (_, query) = self.url[self.path_at..].split_once('?')?;
        let mut selected = None;
        for parameter in query.split('&') {
            let (name, value) = parameter.split_once('=').unwrap_or((parameter, ""));
            if routing::decode(&name.replace('+', " "))?.as_str() == field {
                if selected.is_some() {
                    return None;
                }
                selected = routing::decode(&value.replace('+', " "));
            }
        }
        selected
    }
}

pub(crate) fn custom_scheme(scheme: &str) -> bool {
    !scheme.is_empty()
        && scheme.len() <= 64
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
        && !matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http"
                | "https"
                | "file"
                | "data"
                | "javascript"
                | "vbscript"
                | "blob"
                | "about"
                | "mailto"
                | "ftp"
                | "shell"
                | "ms-settings"
                | "chrome"
                | "resource"
        )
}

pub(crate) fn browser_url(url: &str) -> bool {
    if url.len() > 8192
        || url.contains(['\\', '"', '<', '>'])
        || url.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return false;
    }
    let Some((scheme, remainder)) = url.split_once("://") else {
        return false;
    };
    let authority = remainder.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    if scheme == "https" {
        return true;
    }
    scheme == "http"
        && ["127.0.0.1", "localhost", "[::1]"].iter().any(|host| {
            authority == *host
                || authority
                    .strip_prefix(*host)
                    .and_then(|suffix| suffix.strip_prefix(':'))
                    .is_some_and(|port| port.parse::<u16>().is_ok())
        })
}
