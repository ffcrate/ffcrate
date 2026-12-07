//! Small secrets in Keychain or Windows Credential Manager.
use std::fmt;

#[cfg(feature = "local-auth")]
pub mod auth;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Protection {
    #[default]
    Device,
    UserPresence,
    BiometryCurrentSet,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Unsupported,
    InvalidName,
    TooLarge,
    Cancelled,
    Platform(i32),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => formatter.write_str("this secret protection is unavailable"),
            Self::InvalidName => formatter.write_str("invalid secret service or key"),
            Self::TooLarge => formatter.write_str("secret exceeds the platform size limit"),
            Self::Cancelled => formatter.write_str("secret operation was cancelled"),
            Self::Platform(status) => write!(formatter, "platform credential error {status}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone)]
pub struct Secrets {
    service: String,
    protection: Protection,
}

impl Secrets {
    pub fn new(service: impl Into<String>) -> Result<Self, Error> {
        Self::protected(service, Protection::Device)
    }

    pub fn protected(service: impl Into<String>, protection: Protection) -> Result<Self, Error> {
        let service = service.into();
        validate(&service)?;
        Ok(Self {
            service: format!("ffcrate:{}:{service}", protection as u8),
            protection,
        })
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    pub fn protection(&self) -> Protection {
        self.protection
    }

    pub fn set(&self, key: &str, value: &[u8]) -> Result<(), Error> {
        validate(key)?;
        if value.len() > 2560 {
            return Err(Error::TooLarge);
        }
        native::set(self, key, value)
    }

    /// Protected entries can present a system prompt. Call from a worker.
    pub fn get(&self, key: &str, reason: &str) -> Result<Option<Vec<u8>>, Error> {
        validate(key)?;
        native::get(self, key, reason)
    }

    pub fn remove(&self, key: &str) -> Result<bool, Error> {
        validate(key)?;
        native::remove(self, key)
    }
}

fn validate(value: &str) -> Result<(), Error> {
    if value.is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        Err(Error::InvalidName)
    } else {
        Ok(())
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "apple.rs"]
mod native;
#[cfg(windows)]
#[path = "windows.rs"]
mod native;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod native;
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", windows)))]
mod native {
    use super::*;

    pub(super) fn set(_: &Secrets, _: &str, _: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    pub(super) fn get(_: &Secrets, _: &str, _: &str) -> Result<Option<Vec<u8>>, Error> {
        Err(Error::Unsupported)
    }

    pub(super) fn remove(_: &Secrets, _: &str) -> Result<bool, Error> {
        Err(Error::Unsupported)
    }
}
