use ffcrate_i18n::format_message;

pub use ffcrate_i18n::{Locale, TextDirection, system_locale};

include!(concat!(env!("OUT_DIR"), "/pack-messages.rs"));

impl Text {
    pub fn get(self, locale: Locale) -> &'static str {
        MESSAGES[self as usize][locale as usize]
    }

    pub fn render(self, locale: Locale, arguments: &[(&str, &str)]) -> String {
        let render = |arguments: &[(&str, &str)]| {
            format_message(self.get(locale), arguments)
                .expect("provide the arguments declared by the message catalog")
                .into_owned()
        };
        if locale.direction() == TextDirection::Rtl {
            let isolated: Vec<_> = arguments
                .iter()
                .map(|&(name, value)| (name, format!("\u{2068}{value}\u{2069}")))
                .collect();
            let arguments: Vec<_> = isolated
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            render(&arguments)
        } else {
            render(arguments)
        }
    }
}
