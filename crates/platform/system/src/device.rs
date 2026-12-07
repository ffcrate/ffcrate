use crate::{Operation, Reply, Request, Status};
use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatteryState {
    Unknown,
    Discharging,
    Charging,
    Full,
    NoBattery,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub charge: Option<f32>,
    pub state: BatteryState,
    pub low_power: Option<bool>,
}

impl Battery {
    pub fn read(action: u64) -> Request {
        Request::new(action, Operation::Battery, Vec::new())
    }

    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [level, state, saving] = ready(reply)? else {
            return None;
        };
        let state = match state.as_str() {
            "unknown" => BatteryState::Unknown,
            "discharging" => BatteryState::Discharging,
            "charging" => BatteryState::Charging,
            "full" => BatteryState::Full,
            "none" => BatteryState::NoBattery,
            _ => return None,
        };
        Some(Self {
            charge: level
                .parse::<f32>()
                .ok()
                .filter(|level| (0.0..=1.0).contains(level)),
            state,
            low_power: match saving.as_str() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            },
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub platform: String,
    pub system_version: String,
    pub manufacturer: String,
    pub model: String,
    pub architecture: String,
    pub processors: Option<u32>,
    pub memory_bytes: Option<u64>,
}

impl Device {
    pub fn read(action: u64) -> Request {
        Request::new(action, Operation::Device, Vec::new())
    }

    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [
            platform,
            system_version,
            manufacturer,
            model,
            architecture,
            processors,
            memory,
        ] = ready(reply)?
        else {
            return None;
        };
        Some(Self {
            platform: platform.clone(),
            system_version: system_version.clone(),
            manufacturer: manufacturer.clone(),
            model: model.clone(),
            architecture: architecture.clone(),
            processors: processors.parse::<u32>().ok().filter(|value| *value > 0),
            memory_bytes: memory.parse::<u64>().ok().filter(|value| *value > 0),
        })
    }
}

/// Reusing an owner is idempotent. Sleeping is enabled again when the last owner releases the display.
pub fn keep_awake(action: u64, owner: u64, awake: bool) -> Request {
    let operation = if awake {
        Operation::AcquireDisplay
    } else {
        Operation::ReleaseDisplay
    };
    Request::new(action, operation, vec![owner.to_string()])
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Appearance {
    #[default]
    Automatic,
    LightContent,
    DarkContent,
}

impl Appearance {
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::LightContent => "light",
            Self::DarkContent => "dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SystemBars {
    pub status_hidden: bool,
    pub navigation_hidden: bool,
    pub home_indicator_hidden: bool,
    pub appearance: Appearance,
}

impl SystemBars {
    pub fn apply(self, action: u64) -> Request {
        Request::new(
            action,
            Operation::SystemBars,
            vec![
                flag(self.status_hidden),
                flag(self.navigation_hidden),
                flag(self.home_indicator_hidden),
                self.appearance.name().into(),
            ],
        )
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OrientationLock {
    #[default]
    System,
    Portrait,
    Landscape,
    PortraitReverse,
    LandscapeReverse,
    Any,
}

impl OrientationLock {
    pub fn apply(self, action: u64) -> Request {
        let value = match self {
            Self::System => "system",
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
            Self::PortraitReverse => "portrait-reverse",
            Self::LandscapeReverse => "landscape-reverse",
            Self::Any => "any",
        };
        Request::new(action, Operation::Orientation, vec![value.into()])
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sensor {
    Accelerometer,
    Gyroscope,
    Magnetometer,
    Light,
    Pressure,
    Hinge,
    StepCounter,
}

impl Sensor {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Accelerometer => "accelerometer",
            Self::Gyroscope => "gyroscope",
            Self::Magnetometer => "magnetometer",
            Self::Light => "light",
            Self::Pressure => "pressure",
            Self::Hinge => "hinge",
            Self::StepCounter => "steps",
        }
    }

    /// Starts sampling. The host chooses the actual cadence for the available hardware.
    pub fn start(self, action: u64, interval_ms: u32) -> Request {
        Request::new(
            action,
            Operation::SensorStart,
            vec![
                self.name().into(),
                interval_ms.clamp(16, 10_000).to_string(),
            ],
        )
    }

    pub fn read(self, action: u64) -> Request {
        Request::new(action, Operation::SensorRead, vec![self.name().into()])
    }

    pub fn stop(self, action: u64) -> Request {
        Request::new(action, Operation::SensorStop, vec![self.name().into()])
    }
}

/// Acceleration is m/s², rotation rad/s, magnetic field µT, light lx,
/// pressure hPa, hinge angle in degrees, and the step counter a cumulative count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SensorSample {
    pub time_ms: f64,
    pub values: [f64; 3],
}

impl SensorSample {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [time, x, y, z] = ready(reply)? else {
            return None;
        };
        Some(Self {
            time_ms: finite(time)?,
            values: [finite(x)?, finite(y)?, finite(z)?],
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocationOptions {
    pub high_accuracy: bool,
    pub timeout_ms: u32,
    pub maximum_age_ms: u32,
}

impl Default for LocationOptions {
    fn default() -> Self {
        Self {
            high_accuracy: false,
            timeout_ms: 15_000,
            maximum_age_ms: 0,
        }
    }
}

impl LocationOptions {
    pub fn locate(self, action: u64) -> Request {
        Request::new(
            action,
            Operation::Location,
            vec![
                flag(self.high_accuracy),
                self.timeout_ms.clamp(1_000, 120_000).to_string(),
                self.maximum_age_ms.to_string(),
            ],
        )
    }

    /// Start foreground location updates. The host can deliver several fixes to `action`.
    pub fn watch(self, action: u64, interval_ms: u32) -> Request {
        Request::new(
            action,
            Operation::LocationWatch,
            vec![
                flag(self.high_accuracy),
                self.timeout_ms.clamp(1_000, 120_000).to_string(),
                self.maximum_age_ms.to_string(),
                interval_ms.clamp(250, 60_000).to_string(),
            ],
        )
    }
}

pub fn stop_location(action: u64) -> Request {
    Request::new(action, Operation::LocationStop, Vec::new())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy_m: f64,
    pub altitude_m: Option<f64>,
    pub speed_mps: Option<f64>,
    pub heading_deg: Option<f64>,
    pub timestamp_ms: f64,
}

impl Location {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [
            latitude,
            longitude,
            accuracy,
            altitude,
            speed,
            heading,
            time,
        ] = ready(reply)?
        else {
            return None;
        };
        let latitude = finite(latitude)?;
        let longitude = finite(longitude)?;
        let accuracy_m = finite(accuracy)?;
        if !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
            || accuracy_m < 0.0
        {
            return None;
        }
        Some(Self {
            latitude,
            longitude,
            accuracy_m,
            altitude_m: finite(altitude),
            speed_mps: finite(speed).filter(|speed| *speed >= 0.0),
            heading_deg: finite(heading).filter(|heading| (0.0..360.0).contains(heading)),
            timestamp_ms: finite(time)?,
        })
    }
}

pub fn splash(action: u64, visible: bool) -> Request {
    Request::new(action, Operation::Splash, vec![flag(visible)])
}

pub fn vibrate(action: u64, milliseconds: u32) -> Request {
    Request::new(
        action,
        Operation::Vibration,
        vec![milliseconds.min(1_000).to_string()],
    )
}

pub(crate) fn ready(reply: &Reply) -> Option<&[String]> {
    (reply.status == Status::Ready).then_some(reply.fields())
}

pub(crate) fn flag(value: bool) -> String {
    if value { "1" } else { "0" }.into()
}

fn finite(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}
