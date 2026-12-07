//! Native user-presence checks. Results contain a decision and never contain biometric data.
use std::{
    fmt,
    sync::mpsc::{self, Receiver, TryRecvError},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Policy {
    #[default]
    DeviceOwner,
    BiometricsOnly,
    /// Require fingerprint authentication on hosts that can enforce the specific modality.
    FingerprintOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Method {
    DeviceCredential,
    Fingerprint,
    Face,
    Optic,
    WindowsHello,
    SystemBiometrics,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Unsupported,
    NotEnrolled,
    LockedOut,
    Cancelled,
    Rejected,
    Busy,
    InvalidReason,
    Platform(i32),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => formatter.write_str("authentication policy is unavailable"),
            Self::NotEnrolled => formatter.write_str("authentication method has not been set up"),
            Self::LockedOut => formatter.write_str("authentication is locked"),
            Self::Cancelled => formatter.write_str("authentication was cancelled"),
            Self::Rejected => formatter.write_str("authentication failed"),
            Self::Busy => formatter.write_str("authentication device is busy"),
            Self::InvalidReason => {
                formatter.write_str("authentication requires a short explanation")
            }
            Self::Platform(code) => write!(formatter, "platform authentication error {code}"),
        }
    }
}

impl std::error::Error for Error {}

pub struct Request(Receiver<Result<(), Error>>);

impl Request {
    pub fn poll(&self) -> Option<Result<(), Error>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Error::Cancelled)),
        }
    }

    /// Wait for a result from a background thread. Keep the UI loop running.
    pub fn wait(self) -> Result<(), Error> {
        self.0.recv().unwrap_or(Err(Error::Cancelled))
    }
}

pub fn availability(policy: Policy) -> Result<Method, Error> {
    native::availability(policy)
}

/// Request native user authentication. On Windows call from the active UI thread.
pub fn authenticate(reason: &str, policy: Policy) -> Result<Request, Error> {
    if reason.trim().is_empty() || reason.len() > 1024 {
        return Err(Error::InvalidReason);
    }
    let (sender, receiver) = mpsc::channel();
    native::authenticate(reason, policy, sender)?;
    Ok(Request(receiver))
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "auth_apple.rs"]
mod native;
#[cfg(windows)]
#[path = "auth_windows.rs"]
mod native;
#[cfg(target_os = "android")]
#[path = "auth_android.rs"]
mod native;
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", windows)))]
mod native {
    use super::*;

    pub(super) fn availability(_: Policy) -> Result<Method, Error> {
        Err(Error::Unsupported)
    }

    pub(super) fn authenticate(
        _: &str,
        _: Policy,
        _: mpsc::Sender<Result<(), Error>>,
    ) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
}
