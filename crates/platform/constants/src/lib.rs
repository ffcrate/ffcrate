//! Build identity captured at the application crate's call site.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Constants {
    pub package: &'static str,
    pub version: &'static str,
    pub application_id: Option<&'static str>,
    pub build: Option<&'static str>,
    pub channel: Option<&'static str>,
    pub debug: bool,
}

pub use ffcrate_application::Application;

#[macro_export]
macro_rules! constants {
    () => {
        $crate::Constants {
            package: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            application_id: option_env!("FFCRATE_APPLICATION_ID"),
            build: option_env!("FFCRATE_BUILD_NUMBER"),
            channel: option_env!("FFCRATE_CHANNEL"),
            debug: cfg!(debug_assertions),
        }
    };
}
