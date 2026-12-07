//! System speech services with explicit on-device recognition.
use ffcrate_system::{Operation, Reply, Request, Source, Status};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Locale(String);

impl Locale {
    pub fn new(tag: impl Into<String>) -> Option<Self> {
        let tag = tag.into();
        let valid = !tag.is_empty()
            && tag.len() <= 64
            && tag.split('-').all(|part| {
                !part.is_empty()
                    && part.len() <= 8
                    && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
            });
        valid.then_some(Self(tag))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelState {
    Available,
    Downloadable,
    Downloading,
    Unavailable,
}

impl ModelState {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [state] = ready(reply)? else { return None };
        Some(match state.as_str() {
            "available" => Self::Available,
            "downloadable" => Self::Downloadable,
            "downloading" => Self::Downloading,
            "unavailable" => Self::Unavailable,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub locale: String,
}

impl Voice {
    pub fn from_reply(reply: &Reply) -> Option<Vec<Self>> {
        let fields = ready(reply)?;
        fields.len().is_multiple_of(3).then(|| {
            fields
                .chunks_exact(3)
                .map(|voice| Self {
                    id: voice[0].clone(),
                    name: voice[1].clone(),
                    locale: voice[2].clone(),
                })
                .collect()
        })
    }
}

pub struct Synthesis<'a> {
    pub text: &'a str,
    pub locale: &'a Locale,
    pub voice: Option<&'a str>,
    pub rate: f32,
    pub pitch: f32,
}

impl Synthesis<'_> {
    pub fn speak(&self, action: u64) -> Option<Request> {
        if self.text.is_empty()
            || self.text.len() > 8192
            || self.text.contains('\0')
            || !(0.25..=2.0).contains(&self.rate)
            || !(0.5..=2.0).contains(&self.pitch)
            || self
                .voice
                .is_some_and(|voice| voice.len() > 512 || voice.chars().any(char::is_control))
        {
            return None;
        }
        Some(command(
            action,
            "speak",
            &[
                self.text.into(),
                self.locale.0.clone(),
                self.voice.unwrap_or_default().into(),
                self.rate.to_string(),
                self.pitch.to_string(),
            ],
        ))
    }
}

pub fn voices(action: u64) -> Request {
    command(action, "voices", &[])
}
pub fn stop_speaking(action: u64) -> Request {
    command(action, "silent", &[])
}
pub fn check_model(action: u64, locale: &Locale) -> Request {
    command(action, "model", &[locale.0.clone()])
}
pub fn install_model(action: u64, locale: &Locale) -> Request {
    command(action, "install", &[locale.0.clone()])
}
pub fn listen(action: u64, locale: &Locale) -> Request {
    command(action, "listen", &[locale.0.clone()])
}
pub fn transcribe(action: u64, locale: &Locale, source: &Source) -> Request {
    command(action, "file", &[locale.0.clone(), source.locator().into()])
}
pub fn finish_listening(action: u64) -> Request {
    command(action, "finish", &[])
}
pub fn cancel_listening(action: u64) -> Request {
    command(action, "cancel", &[])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Recognition {
    Listening,
    Transcript {
        text: String,
        final_result: bool,
        confidence: Option<f32>,
    },
    Ended,
}

impl Recognition {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        match ready(reply)? {
            [state] if state == "listening" => Some(Self::Listening),
            [state] if state == "ended" => Some(Self::Ended),
            [state, text, confidence] if state == "partial" || state == "final" => {
                Some(Self::Transcript {
                    text: text.clone(),
                    final_result: state == "final",
                    confidence: confidence
                        .parse::<f32>()
                        .ok()
                        .filter(|value| (0.0..=1.0).contains(value)),
                })
            }
            _ => None,
        }
    }
}

fn ready(reply: &Reply) -> Option<&[String]> {
    (reply.status == Status::Ready).then_some(reply.fields())
}
fn command(action: u64, name: &str, values: &[String]) -> Request {
    let mut fields = vec![name.into()];
    fields.extend_from_slice(values);
    Request::new(action, Operation::Speech, fields)
}
