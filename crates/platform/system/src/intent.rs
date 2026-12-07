use crate::{Operation, Request};
use alloc::{
    string::{String, ToString},
    vec,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Settings {
    Application,
    Location,
    Network,
    Bluetooth,
    Battery,
    Notifications,
}

impl Settings {
    pub fn open(self, action: u64) -> Request {
        let page = match self {
            Self::Application => "application",
            Self::Location => "location",
            Self::Network => "network",
            Self::Bluetooth => "bluetooth",
            Self::Battery => "battery",
            Self::Notifications => "notifications",
        };
        Request::new(
            action,
            Operation::LaunchIntent,
            vec!["settings".into(), page.into()],
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Extra {
    Text(String),
    Integer(i64),
    Number(f64),
    Bool(bool),
}

/// A custom Android intent. Only the application chooses its action and target.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Intent {
    pub action: String,
    pub data: Option<String>,
    pub mime_type: Option<String>,
    pub package: Option<String>,
    pub extras: alloc::collections::BTreeMap<String, Extra>,
}

impl Intent {
    pub fn launch(&self, reply_action: u64) -> Request {
        let mut fields = vec![
            "custom".into(),
            self.action.clone(),
            self.data.clone().unwrap_or_default(),
            self.mime_type.clone().unwrap_or_default(),
            self.package.clone().unwrap_or_default(),
        ];
        for (name, value) in &self.extras {
            let (kind, value) = match value {
                Extra::Text(value) => ("text", value.clone()),
                Extra::Integer(value) => ("integer", value.to_string()),
                Extra::Number(value) => ("number", value.to_string()),
                Extra::Bool(value) => ("bool", super::flag(*value)),
            };
            fields.extend([name.clone(), kind.into(), value]);
        }
        Request::new(reply_action, Operation::LaunchIntent, fields)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Share {
    pub title: String,
    pub text: String,
    pub url: String,
    /// Host file paths or browser object URLs explicitly selected by the app.
    pub files: alloc::vec::Vec<String>,
}

impl Share {
    pub fn open(self, action: u64) -> Request {
        let mut fields = vec![self.title, self.text, self.url];
        fields.extend(self.files);
        Request::new(action, Operation::Share, fields)
    }
}
