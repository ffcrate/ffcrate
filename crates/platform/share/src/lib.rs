//! Owned incoming shares with explicit acknowledgement.
use ffcrate_system::{Operation, Reply, Request, Status};

#[cfg(not(target_arch = "wasm32"))]
mod inbox;
#[cfg(not(target_arch = "wasm32"))]
pub use inbox::Inbox;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attachment {
    pub name: String,
    pub media_type: String,
    pub source: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Incoming {
    pub id: String,
    pub title: String,
    pub text: String,
    pub url: String,
    pub attachments: Vec<Attachment>,
}

impl Incoming {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [id, title, text, url, files @ ..] = reply.fields() else {
            return None;
        };
        if id.len() != 32
            || !id.bytes().all(|byte| byte.is_ascii_hexdigit())
            || files.len() % 3 != 0
        {
            return None;
        }
        Some(Self {
            id: id.clone(),
            title: title.clone(),
            text: text.clone(),
            url: url.clone(),
            attachments: files
                .chunks_exact(3)
                .map(|file| Attachment {
                    name: file[0].clone(),
                    media_type: file[1].clone(),
                    source: file[2].clone(),
                })
                .collect(),
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fields(&self) -> Vec<String> {
        let mut fields = vec![
            self.id.clone(),
            self.title.clone(),
            self.text.clone(),
            self.url.clone(),
        ];
        for file in &self.attachments {
            fields.extend([
                file.name.clone(),
                file.media_type.clone(),
                file.source.clone(),
            ]);
        }
        fields
    }
}

pub struct ShareTarget(String);
impl ShareTarget {
    pub fn new(application: impl Into<String>) -> Option<Self> {
        let id = application.into();
        (!id.is_empty()
            && id.len() <= 100
            && !id.starts_with('.')
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte)))
        .then_some(Self(id))
    }
    pub fn read(&self, action: u64) -> Request {
        self.request(action, "read", &[])
    }
    pub fn acknowledge(&self, action: u64, id: &str) -> Request {
        self.request(action, "ack", &[id])
    }
    /// Remove an acknowledged share and its inbox-owned copies.
    pub fn release(&self, action: u64, id: &str) -> Request {
        self.request(action, "release", &[id])
    }
    /// Import a file supplied by the application's file picker.
    pub fn import(&self, action: u64, file: &Attachment) -> Request {
        self.request(
            action,
            "import",
            &[&file.name, &file.media_type, &file.source],
        )
    }

    fn request(&self, action: u64, verb: &str, values: &[&str]) -> Request {
        let mut fields = vec![self.0.clone(), verb.into()];
        fields.extend(values.iter().map(|value| (*value).to_owned()));
        Request::new(action, Operation::ShareInbox, fields)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clipboard {
    Text(String),
    Html { html: String, text: String },
    Image(Attachment),
}

impl Clipboard {
    pub fn read(action: u64) -> Request {
        Request::new(action, Operation::Clipboard, vec!["read".into()])
    }
    pub fn write(&self, action: u64) -> Request {
        let mut fields = vec!["write".into()];
        fields.extend(match self {
            Self::Text(text) => vec!["text".into(), text.clone()],
            Self::Html { html, text } => vec!["html".into(), html.clone(), text.clone()],
            Self::Image(image) => vec![
                "image".into(),
                image.name.clone(),
                image.media_type.clone(),
                image.source.clone(),
            ],
        });
        Request::new(action, Operation::Clipboard, fields)
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        match reply.fields() {
            [kind, text] if kind == "text" => Some(Self::Text(text.clone())),
            [kind, html, text] if kind == "html" => Some(Self::Html {
                html: html.clone(),
                text: text.clone(),
            }),
            [kind, name, mime, source] if kind == "image" => Some(Self::Image(Attachment {
                name: name.clone(),
                media_type: mime.clone(),
                source: source.clone(),
            })),
            _ => None,
        }
    }
}
