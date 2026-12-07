#![no_std]
//! Separate readings for the device's pose and the display's interface rotation.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum DeviceOrientation {
    #[default]
    Unknown,
    PortraitUp,
    PortraitDown,
    LandscapeLeft,
    LandscapeRight,
    FaceUp,
    FaceDown,
}

impl DeviceOrientation {
    pub const fn landscape(self) -> Option<bool> {
        match self {
            Self::PortraitUp | Self::PortraitDown => Some(false),
            Self::LandscapeLeft | Self::LandscapeRight => Some(true),
            _ => None,
        }
    }

    pub const fn from_code(value: u8) -> Self {
        match value {
            1 => Self::PortraitUp,
            2 => Self::PortraitDown,
            3 => Self::LandscapeLeft,
            4 => Self::LandscapeRight,
            5 => Self::FaceUp,
            6 => Self::FaceDown,
            _ => Self::Unknown,
        }
    }

    /// Derive a pose from gravity in the device's natural coordinates.
    /// Positive Y points to the bottom of a portrait device and positive Z out of its back.
    /// Supply the last reading for hysteresis when the device is close to a diagonal.
    pub fn from_gravity(x: f32, y: f32, z: f32, previous: Self) -> Self {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Self::Unknown;
        }
        let side = x.abs().max(y.abs());
        if side.max(z.abs()) <= f32::EPSILON {
            return Self::Unknown;
        }
        if z.abs() > side * 1.55 {
            return if z > 0.0 {
                Self::FaceUp
            } else {
                Self::FaceDown
            };
        }
        let horizontal = match previous.landscape() {
            Some(true) => x.abs() * 1.16 >= y.abs(),
            Some(false) => x.abs() >= y.abs() * 1.16,
            None => x.abs() > y.abs(),
        };
        match (horizontal, if horizontal { x > 0.0 } else { y > 0.0 }) {
            (true, true) => Self::LandscapeLeft,
            (true, false) => Self::LandscapeRight,
            (false, true) => Self::PortraitUp,
            (false, false) => Self::PortraitDown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ScreenOrientation {
    #[default]
    Unknown,
    Portrait,
    Landscape,
}

impl ScreenOrientation {
    pub const fn from_code(value: u8) -> Self {
        match value {
            1 => Self::Portrait,
            2 => Self::Landscape,
            _ => Self::Unknown,
        }
    }

    pub const fn from_landscape(value: Option<bool>) -> Self {
        match value {
            Some(true) => Self::Landscape,
            Some(false) => Self::Portrait,
            None => Self::Unknown,
        }
    }

    pub const fn landscape(self) -> Option<bool> {
        match self {
            Self::Landscape => Some(true),
            Self::Portrait => Some(false),
            Self::Unknown => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Rotation {
    Zero,
    Right,
    Inverted,
    Left,
}

impl Rotation {
    pub const fn from_degrees(angle: i32) -> Option<Self> {
        match angle.rem_euclid(360) {
            0 => Some(Self::Zero),
            90 => Some(Self::Right),
            180 => Some(Self::Inverted),
            270 => Some(Self::Left),
            _ => None,
        }
    }

    pub const fn degrees(self) -> u16 {
        self as u16 * 90
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation {
    pub device: DeviceOrientation,
    pub screen: ScreenOrientation,
    pub rotation: Option<Rotation>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_physical_turn_does_not_modify_the_interface_orientation() {
        let orientation = Orientation {
            device: DeviceOrientation::from_gravity(0.97, 0.18, 0.0, DeviceOrientation::PortraitUp),
            screen: ScreenOrientation::Portrait,
            rotation: Some(Rotation::Zero),
        };
        assert_eq!(orientation.device, DeviceOrientation::LandscapeLeft);
        assert_eq!(orientation.screen, ScreenOrientation::Portrait);
        assert_eq!(
            DeviceOrientation::from_gravity(0.0, 0.0, 0.9, orientation.device),
            DeviceOrientation::FaceUp
        );
    }
}
