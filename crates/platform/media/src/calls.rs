//! Incoming and outgoing system call UI. An application connects its signalling
//! and media session in response to the operating system's call actions.
use alloc::{
    string::{String, ToString},
    vec,
};
use ffcrate_system::{Operation, Reply, Request, Status};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallId(String);

impl CallId {
    pub fn parse(id: &str) -> Option<Self> {
        (id.len() == 36
            && id.bytes().enumerate().all(|(index, byte)| match index {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            }))
        .then(|| Self(id.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Incoming,
    Outgoing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioRoute {
    System,
    Speaker,
    Earpiece,
    Bluetooth,
    Wired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CallAction {
    Accept,
    Decline,
    End,
    Connected,
    Hold(bool),
    Mute(bool),
    Route(AudioRoute),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CallEvent {
    Registered,
    VoipToken(String),
    VoipTokenInvalidated,
    Incoming(CallId),
    Started(CallId),
    Answer(CallId),
    End(CallId),
    Hold { id: CallId, held: bool },
    Mute { id: CallId, muted: bool },
    AudioActive(bool),
    Route { id: CallId, route: AudioRoute },
    Failed(CallId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Delivery {
    /// Acknowledge after handling to remove a durable action from the inbox.
    pub receipt: Option<String>,
    pub event: CallEvent,
}

impl Delivery {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let fields = reply.fields();
        let [kind, receipt, args @ ..] = fields else {
            return None;
        };
        let id = || CallId::parse(args.first()?);
        let flag = |index: usize| {
            Some(match args.get(index)?.as_str() {
                "1" => true,
                "0" => false,
                _ => return None,
            })
        };
        let event = match kind.as_str() {
            "registered" => CallEvent::Registered,
            "voip_token" => CallEvent::VoipToken(args.first()?.clone()),
            "voip_invalidated" => CallEvent::VoipTokenInvalidated,
            "incoming" => CallEvent::Incoming(id()?),
            "start" => CallEvent::Started(id()?),
            "answer" => CallEvent::Answer(id()?),
            "end" => CallEvent::End(id()?),
            "hold" => CallEvent::Hold {
                id: id()?,
                held: flag(1)?,
            },
            "mute" => CallEvent::Mute {
                id: id()?,
                muted: flag(1)?,
            },
            "audio" => CallEvent::AudioActive(flag(0)?),
            "route" => CallEvent::Route {
                id: id()?,
                route: match args.get(1)?.as_str() {
                    "speaker" => AudioRoute::Speaker,
                    "earpiece" => AudioRoute::Earpiece,
                    "bluetooth" => AudioRoute::Bluetooth,
                    "wired" => AudioRoute::Wired,
                    _ => AudioRoute::System,
                },
            },
            "failed" => CallEvent::Failed(id()?),
            _ => return None,
        };
        Some(Self {
            receipt: (!receipt.is_empty()).then(|| receipt.clone()),
            event,
        })
    }
}

pub struct SystemCalls;
impl SystemCalls {
    pub fn watch(action: u64) -> Request {
        command(action, "watch", [])
    }
    pub fn stop(action: u64) -> Request {
        command(action, "stop", [])
    }
    pub fn register(action: u64) -> Request {
        command(action, "register", [])
    }
    pub fn voip_push(action: u64, enable: bool) -> Request {
        command(action, "voip", [on(enable)])
    }
    pub fn acknowledge(action: u64, receipt: &str) -> Option<Request> {
        CallId::parse(receipt).map(|id| command(action, "ack", [id.0]))
    }

    pub fn call(
        action: u64,
        id: &CallId,
        direction: Direction,
        name: &str,
        video: bool,
    ) -> Option<Request> {
        if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return None;
        }
        let verb = match direction {
            Direction::Incoming => "incoming",
            Direction::Outgoing => "outgoing",
        };
        Some(command(
            action,
            verb,
            [id.0.clone(), name.to_string(), on(video)],
        ))
    }

    pub fn control(action: u64, id: &CallId, control: CallAction) -> Request {
        let (verb, value) = match control {
            CallAction::Accept => ("accept", ""),
            CallAction::Decline => ("decline", ""),
            CallAction::End => ("end", ""),
            CallAction::Connected => ("connected", ""),
            CallAction::Hold(held) => ("hold", if held { "1" } else { "0" }),
            CallAction::Mute(muted) => ("mute", if muted { "1" } else { "0" }),
            CallAction::Route(route) => (
                "route",
                match route {
                    AudioRoute::System => "system",
                    AudioRoute::Earpiece => "earpiece",
                    AudioRoute::Speaker => "speaker",
                    AudioRoute::Bluetooth => "bluetooth",
                    AudioRoute::Wired => "wired",
                },
            ),
        };
        command(action, verb, [id.0.clone(), value.into()])
    }
}
fn command<const N: usize>(action: u64, verb: &str, args: [String; N]) -> Request {
    let mut fields = vec![verb.into()];
    fields.extend(args);
    Request::new(action, Operation::CallIntegration, fields)
}
fn on(value: bool) -> String {
    if value { "1" } else { "0" }.into()
}
