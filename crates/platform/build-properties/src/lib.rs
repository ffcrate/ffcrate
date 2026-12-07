//! Validated, host-neutral native build settings.
use std::{fmt, str::FromStr};
mod manifest;
pub use manifest::{Capability, Host, Requirement, missing, requirements};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppleVersion(pub u16, pub u16, pub u16);

impl fmt::Display for AppleVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl FromStr for AppleVersion {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut parts = value.split('.');
        let parse = |part: Option<&str>| {
            part.unwrap_or("0")
                .parse()
                .map_err(|_| "invalid Apple version")
        };
        let version = Self(
            parse(parts.next())?,
            parse(parts.next())?,
            parse(parts.next())?,
        );
        if version.0 == 0 || parts.next().is_some() {
            return Err("invalid Apple version");
        }
        Ok(version)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuildProperties {
    pub ios_minimum: AppleVersion,
    pub android_minimum: u16,
    pub android_target: u16,
    pub android_compile: u16,
}

impl Default for BuildProperties {
    fn default() -> Self {
        Self {
            ios_minimum: AppleVersion(15, 0, 0),
            android_minimum: 26,
            android_target: 36,
            android_compile: 36,
        }
    }
}

impl BuildProperties {
    pub fn validate(self) -> Result<Self, &'static str> {
        if self.ios_minimum.0 < 15 {
            return Err("FFCrate requires iOS 15 or newer");
        }
        if self.android_minimum < 26 {
            return Err("FFCrate requires Android API 26 or newer");
        }
        if self.android_minimum > self.android_target
            || self.android_target > self.android_compile
            || self.android_compile > 999
        {
            return Err("expected minimum <= target <= compile Android SDK");
        }
        Ok(self)
    }

    pub fn from_env() -> Result<Self, &'static str> {
        let mut settings = Self::default();
        let number = |name| {
            std::env::var(name)
                .ok()
                .map(|value| value.parse::<u16>().map_err(|_| "invalid Android SDK"))
                .transpose()
        };
        if let Ok(value) = std::env::var("FFCRATE_IOS_MINIMUM") {
            settings.ios_minimum = value.parse()?;
        }
        settings.android_minimum =
            number("FFCRATE_ANDROID_MINIMUM")?.unwrap_or(settings.android_minimum);
        settings.android_target =
            number("FFCRATE_ANDROID_TARGET_SDK")?.unwrap_or(settings.android_target);
        settings.android_compile =
            number("FFCRATE_ANDROID_COMPILE_SDK")?.unwrap_or(settings.android_compile);
        settings.validate()
    }
}
