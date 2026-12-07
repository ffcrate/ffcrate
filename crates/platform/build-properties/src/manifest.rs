use std::str::FromStr;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    Camera,
    Microphone,
    Speech,
    Contacts,
    Calendar,
    ScreenshotObservation,
    AppleSignIn,
    ShareTarget,
    Widgets,
    PictureInPicture,
    BackgroundAudio,
    SystemCalls,
    VoipPush,
    UnifiedPush,
    BackgroundUploads,
    ScreenCapture,
}

impl FromStr for Capability {
    type Err = &'static str;
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "camera" => Self::Camera,
            "microphone" => Self::Microphone,
            "speech" => Self::Speech,
            "contacts" => Self::Contacts,
            "calendar" => Self::Calendar,
            "screenshot-observation" => Self::ScreenshotObservation,
            "screen-capture" => Self::ScreenCapture,
            "apple-sign-in" => Self::AppleSignIn,
            "share-target" => Self::ShareTarget,
            "widgets" => Self::Widgets,
            "picture-in-picture" => Self::PictureInPicture,
            "background-audio" => Self::BackgroundAudio,
            "system-calls" => Self::SystemCalls,
            "voip-push" => Self::VoipPush,
            "unified-push" => Self::UnifiedPush,
            "background-uploads" => Self::BackgroundUploads,
            _ => return Err("unknown application capability"),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Host {
    Ios,
    Macos,
    Android,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Requirement {
    Usage(&'static str),
    Permission(&'static str),
    Entitlement(&'static str),
    ShareFilter(&'static str),
    Configuration(&'static str),
}

impl Requirement {
    pub fn fields(self) -> (&'static str, &'static str) {
        match self {
            Self::Usage(key) => ("usage", key),
            Self::Permission(key) => ("permission", key),
            Self::Entitlement(key) => ("entitlement", key),
            Self::ShareFilter(key) => ("filter", key),
            Self::Configuration(key) => ("configuration", key),
        }
    }
}

pub fn requirements(host: Host, capabilities: &[Capability]) -> Vec<Requirement> {
    use Capability as C;
    use Requirement::{Configuration, Entitlement, Permission, ShareFilter, Usage};
    let mut keys = Vec::new();
    for capability in capabilities {
        let wanted = match (host, capability) {
            (Host::Android, C::Camera) => &[Permission("android.permission.CAMERA")][..],
            (Host::Android, C::Microphone | C::Speech) => {
                &[Permission("android.permission.RECORD_AUDIO")]
            }
            (Host::Android, C::Contacts) => &[Permission("android.permission.READ_CONTACTS")],
            (Host::Android, C::Calendar) => &[Permission("android.permission.READ_CALENDAR")],
            (Host::Android, C::ScreenshotObservation) => {
                &[Permission("android.permission.DETECT_SCREEN_CAPTURE")]
            }
            (Host::Android, C::ScreenCapture) => &[
                Permission("android.permission.FOREGROUND_SERVICE"),
                Permission("android.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION"),
                Configuration("mediaProjection:dev.ffcrate.ScreenCaptureService"),
                Configuration("activity:dev.ffcrate.ScreenCaptureConsent"),
            ],
            (Host::Android, C::ShareTarget) => &[
                ShareFilter("android.intent.action.SEND"),
                ShareFilter("android.intent.action.SEND_MULTIPLE"),
            ],
            (Host::Android, C::PictureInPicture) => {
                &[Configuration("android:supportsPictureInPicture")]
            }
            (Host::Android, C::Widgets) => &[Configuration("android.appwidget.provider")],
            (Host::Android, C::SystemCalls | C::VoipPush) => &[
                Permission("android.permission.MANAGE_OWN_CALLS"),
                Configuration("service:dev.ffcrate.CallService"),
            ],
            (Host::Android, C::UnifiedPush) => &[
                Permission("android.permission.POST_NOTIFICATIONS"),
                Configuration("receiver:dev.ffcrate.RemotePush"),
                Configuration("service:dev.ffcrate.RemotePush$Raise"),
            ],
            (Host::Android, C::BackgroundUploads) => &[
                Permission("android.permission.INTERNET"),
                Permission("android.permission.RECEIVE_BOOT_COMPLETED"),
                Configuration("service:dev.ffcrate.TusUploads"),
            ],
            (Host::Ios, C::VoipPush) => &[
                Configuration("UIBackgroundModes:voip"),
                Entitlement("aps-environment"),
            ],
            (Host::Ios, C::BackgroundAudio) => &[Configuration("UIBackgroundModes:audio")],
            (_, C::Camera) => &[Usage("NSCameraUsageDescription")],
            (_, C::Microphone) => &[Usage("NSMicrophoneUsageDescription")],
            (_, C::Speech) => &[
                Usage("NSSpeechRecognitionUsageDescription"),
                Usage("NSMicrophoneUsageDescription"),
            ],
            (_, C::Contacts) => &[Usage("NSContactsUsageDescription")],
            (_, C::Calendar) => &[
                Usage("NSCalendarsUsageDescription"),
                Usage("NSCalendarsFullAccessUsageDescription"),
            ],
            (_, C::AppleSignIn) => &[Entitlement("com.apple.developer.applesignin")],
            (_, C::ShareTarget) => &[
                Usage("FFCrateShareAppGroup"),
                Entitlement("com.apple.security.application-groups"),
            ],
            (_, C::Widgets) => &[
                Usage("FFCrateWidgetAppGroup"),
                Entitlement("com.apple.security.application-groups"),
            ],
            (_, C::ScreenshotObservation | C::ScreenCapture) => &[],
            (
                _,
                C::PictureInPicture
                | C::BackgroundAudio
                | C::SystemCalls
                | C::VoipPush
                | C::UnifiedPush
                | C::BackgroundUploads,
            ) => &[],
        };
        for &requirement in wanted {
            if !keys.contains(&requirement) {
                keys.push(requirement);
            }
        }
    }
    keys
}

pub fn missing(
    host: Host,
    capabilities: &[Capability],
    present: impl Fn(Requirement) -> bool,
) -> Vec<Requirement> {
    requirements(host, capabilities)
        .into_iter()
        .filter(|&key| !present(key))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requiring_speech_adds_distinct_consent_descriptions() {
        let features = [Capability::Speech, Capability::Microphone];
        assert_eq!(requirements(Host::Ios, &features).len(), 2);
        assert_eq!(
            missing(Host::Ios, &features, |item| item
                == Requirement::Usage("NSMicrophoneUsageDescription")),
            [Requirement::Usage("NSSpeechRecognitionUsageDescription")]
        );
        assert_eq!(
            requirements(Host::Android, &features),
            [Requirement::Permission("android.permission.RECORD_AUDIO")]
        );
    }
}
