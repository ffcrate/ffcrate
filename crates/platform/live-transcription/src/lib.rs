//! Live transcription and the audio captured by the same recording session.
pub use ffcrate_speech::Locale;
use ffcrate_system::{Operation, Reply, Request, Status};
mod languages;
pub use languages::{TinyAsrLanguage, tinyasr_language, tinyasr_languages};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    #[default]
    Platform,
    /// Optional local Storybook tooling, with its own code and model license.
    TinyAsr,
}

impl Engine {
    fn name(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::TinyAsr => "tinyasr",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelState {
    Available,
    Downloadable,
    Downloading { received: u64, total: Option<u64> },
    Unavailable,
}

/// Select a fixed language or ask the TinyASR development adapter to identify it from speech.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language<'a> {
    Fixed(&'a Locale),
    /// `preferred` is used when the detector cannot confidently name a supported language.
    Automatic {
        preferred: Option<&'a Locale>,
    },
    /// Identify the language again at each speech segment, including across TinyASR packs.
    Multilingual {
        preferred: Option<&'a Locale>,
    },
}

impl Language<'_> {
    fn tag(self) -> String {
        match self {
            Self::Fixed(locale) => locale.as_str().into(),
            Self::Automatic { .. } => "auto".into(),
            Self::Multilingual { .. } => "mul".into(),
        }
    }
    fn preferred(self) -> String {
        match self {
            Self::Automatic {
                preferred: Some(locale),
            }
            | Self::Multilingual {
                preferred: Some(locale),
            } => locale.as_str().into(),
            _ => String::new(),
        }
    }
}

pub fn model(action: u64, engine: Engine, locale: &Locale) -> Request {
    model_for(action, engine, Language::Fixed(locale))
}

pub fn model_for(action: u64, engine: Engine, language: Language<'_>) -> Request {
    command(
        action,
        vec!["model".into(), engine.name().into(), language.tag()],
    )
}

pub fn install(action: u64, engine: Engine, locale: &Locale) -> Request {
    install_for(action, engine, Language::Fixed(locale))
}

pub fn install_for(action: u64, engine: Engine, language: Language<'_>) -> Request {
    command(
        action,
        vec!["install".into(), engine.name().into(), language.tag()],
    )
}

#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub enum DemoSample {
    English,
    French,
    Multilingual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recording(u64);

impl Recording {
    pub fn new(id: u64) -> Option<Self> {
        (id != 0).then_some(Self(id))
    }
    pub fn id(self) -> u64 {
        self.0
    }

    pub fn start(self, action: u64, engine: Engine, locale: &Locale) -> Request {
        self.start_in(action, engine, Language::Fixed(locale))
    }

    pub fn start_in(self, action: u64, engine: Engine, language: Language<'_>) -> Request {
        self.capture(action, "record", engine, language, "")
    }

    /// Feed the developer fixture at speaking speed through the same streaming decoder.
    #[doc(hidden)]
    pub fn sample(self, action: u64, locale: &Locale) -> Request {
        self.sample_in(action, Language::Fixed(locale), DemoSample::English)
    }

    #[doc(hidden)]
    pub fn sample_in(self, action: u64, language: Language<'_>, sample: DemoSample) -> Request {
        let clip = match sample {
            DemoSample::English => "en",
            DemoSample::French => "fr",
            DemoSample::Multilingual => "mixed",
        };
        self.capture(action, "sample", Engine::TinyAsr, language, clip)
    }

    fn capture(
        self,
        action: u64,
        verb: &str,
        engine: Engine,
        language: Language<'_>,
        clip: &str,
    ) -> Request {
        command(
            action,
            vec![
                verb.into(),
                engine.name().into(),
                language.tag(),
                self.0.to_string(),
                language.preferred(),
                clip.into(),
            ],
        )
    }

    pub fn finish(self, action: u64) -> Request {
        command(action, vec!["finish".into(), self.0.to_string()])
    }

    pub fn cancel(self, action: u64) -> Request {
        command(action, vec!["cancel".into(), self.0.to_string()])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transcript {
    /// Text committed by the recognizer in this session.
    pub committed: String,
    /// The current hypothesis after `committed`. Each update replaces this field.
    pub draft: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    Model(ModelState),
    Started(Recording),
    Language {
        recording: Recording,
        locale: Locale,
        confidence_percent: Option<u8>,
    },
    Preparing {
        recording: Recording,
        received: u64,
        total: Option<u64>,
    },
    Text(Recording, Transcript),
    Saved {
        recording: Recording,
        locator: String,
        media_type: String,
    },
    Ended(Recording),
}

impl Update {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        match reply.fields() {
            [kind, phase] if kind == "model" => Some(Self::Model(match phase.as_str() {
                "available" => ModelState::Available,
                "downloadable" => ModelState::Downloadable,
                "unavailable" => ModelState::Unavailable,
                _ => return None,
            })),
            [kind, phase, received, total] if kind == "model" && phase == "downloading" => {
                let (received, total) = progress(received, total)?;
                Some(Self::Model(ModelState::Downloading { received, total }))
            }
            [kind, id] if kind == "started" => Some(Self::Started(recording(id)?)),
            [kind, id, locale, confidence] if kind == "language" => Some(Self::Language {
                recording: recording(id)?,
                locale: Locale::new(locale)?,
                confidence_percent: if confidence.is_empty() {
                    None
                } else {
                    Some(
                        confidence
                            .parse::<u8>()
                            .ok()
                            .filter(|score| *score <= 100)?,
                    )
                },
            }),
            [kind, id, received, total] if kind == "preparing" => {
                let (received, total) = progress(received, total)?;
                Some(Self::Preparing {
                    recording: recording(id)?,
                    received,
                    total,
                })
            }
            [kind, id, committed, draft] if kind == "text" => Some(Self::Text(
                recording(id)?,
                Transcript {
                    committed: committed.clone(),
                    draft: draft.clone(),
                },
            )),
            [kind, id, locator, media_type] if kind == "saved" && !locator.is_empty() => {
                Some(Self::Saved {
                    recording: recording(id)?,
                    locator: locator.clone(),
                    media_type: media_type.clone(),
                })
            }
            [kind, id] if kind == "ended" => Some(Self::Ended(recording(id)?)),
            _ => None,
        }
    }
}

fn progress(received: &str, total: &str) -> Option<(u64, Option<u64>)> {
    let received = received.parse().ok()?;
    let total = if total.is_empty() {
        None
    } else {
        Some(total.parse().ok()?)
    };
    total
        .is_none_or(|total| total >= received)
        .then_some((received, total))
}

fn recording(id: &str) -> Option<Recording> {
    Recording::new(id.parse().ok()?)
}
fn command(action: u64, fields: Vec<String>) -> Request {
    Request::new(action, Operation::LiveTranscription, fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_preserves_writing_variants_and_regional_fallbacks() {
        assert_eq!(tinyasr_language("fr-CA").unwrap().model_locale, "fr");
        assert_eq!(tinyasr_language("zh-Hant").unwrap().model_locale, "zh-Hant");
        assert_eq!(
            tinyasr_language("ar-x-levant").unwrap().model_locale,
            "ar-Levantine"
        );
        assert!(tinyasr_language("ja-JP").is_none());
        assert!(tinyasr_languages().all(|language| Locale::new(language.locale).is_some()));
    }

    #[test]
    fn live_language_updates_are_scoped_to_the_recording() {
        let reply =
            |fields: &[&str]| Reply::ready(fields.iter().map(|value| (*value).into()).collect());
        assert_eq!(
            Update::from_reply(&reply(&["language", "7", "fr-FR", "94"])),
            Some(Update::Language {
                recording: Recording::new(7).unwrap(),
                locale: Locale::new("fr-FR").unwrap(),
                confidence_percent: Some(94),
            })
        );
        assert_eq!(
            Update::from_reply(&reply(&["language", "7", "fr-FR", "101"])),
            None
        );
        assert_eq!(
            Update::from_reply(&reply(&["preparing", "7", "1024", "1000"])),
            None
        );
    }
}
