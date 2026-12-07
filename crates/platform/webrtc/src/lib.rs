//! Peer connections backed by the host WebRTC implementation. The application transports
//! SDP and ICE candidates over its own signaling channel.

#![no_std]
extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};
pub use ffcrate_media_stream::Stream;
use ffcrate_system::{Operation, Reply, Request, Status, wire};

/// Serve this module and pass its lazy importer to the browser system host.
pub const BROWSER_MODULE: &str = include_str!("../web/peer-connection.js");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Peer(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Description {
    Offer,
    Answer,
}

impl Description {
    fn name(self) -> &'static str {
        match self {
            Self::Offer => "offer",
            Self::Answer => "answer",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct IceServer<'a> {
    pub url: &'a str,
    pub username: &'a str,
    pub password: &'a str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IcePolicy {
    #[default]
    All,
    Relay,
}

impl IcePolicy {
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Relay => "relay",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IceCandidate {
    pub value: String,
    pub media_id: Option<String>,
    pub line: Option<u16>,
}

impl Peer {
    pub fn open(self, action: u64, remote: Stream, servers: &[IceServer<'_>]) -> Option<Request> {
        self.open_with_policy(action, remote, servers, IcePolicy::All)
    }

    pub fn open_with_policy(
        self,
        action: u64,
        remote: Stream,
        servers: &[IceServer<'_>],
        policy: IcePolicy,
    ) -> Option<Request> {
        if self.0 == 0 || remote.0 == 0 {
            return None;
        }
        let fields = server_fields(vec![remote.0.to_string(), policy.name().into()], servers)?;
        Some(self.request(action, "open", fields))
    }

    /// Change ICE servers, then negotiate a fresh offer with restart_ice enabled.
    pub fn configure(
        self,
        action: u64,
        servers: &[IceServer<'_>],
        policy: IcePolicy,
    ) -> Option<Request> {
        let fields = server_fields(vec![policy.name().into()], servers)?;
        Some(self.request(action, "configure", fields))
    }

    pub fn route(self, action: u64) -> Request {
        self.request(action, "route", vec![])
    }
    pub fn attach(self, action: u64, stream: Stream) -> Request {
        self.request(action, "attach", vec![stream.0.to_string()])
    }
    pub fn replace(self, action: u64, stream: Stream) -> Request {
        self.request(action, "replace", vec![stream.0.to_string()])
    }
    pub fn offer(self, action: u64, restart_ice: bool) -> Request {
        self.request(action, "offer", vec![u8::from(restart_ice).to_string()])
    }
    pub fn local_description(self, action: u64) -> Request {
        self.request(action, "local", vec![])
    }

    pub fn answer(self, action: u64) -> Request {
        self.request(action, "answer", vec![])
    }
    pub fn remote(self, action: u64, kind: Description, sdp: &str) -> Option<Request> {
        (sdp.len() <= 96 * 1024 && !sdp.is_empty())
            .then(|| self.request(action, "remote", vec![kind.name().into(), sdp.into()]))
    }
    pub fn candidate(self, action: u64, candidate: &IceCandidate) -> Option<Request> {
        (candidate.value.len() <= 4096
            && candidate.media_id.as_ref().is_none_or(|id| id.len() <= 256))
        .then(|| {
            self.request(
                action,
                "ice",
                vec![
                    candidate.value.clone(),
                    candidate.media_id.clone().unwrap_or_default(),
                    candidate
                        .line
                        .map(|line| line.to_string())
                        .unwrap_or_default(),
                ],
            )
        })
    }
    pub fn channel(self, action: u64, label: &str) -> Option<Request> {
        (!label.is_empty() && label.len() <= 128)
            .then(|| self.request(action, "channel", vec![label.into()]))
    }
    pub fn send(self, action: u64, label: &str, bytes: &[u8]) -> Option<Request> {
        (label.len() <= 128 && bytes.len() <= 48 * 1024)
            .then(|| self.request(action, "send", vec![label.into(), wire::hex(bytes)]))
    }
    pub fn close(self, action: u64) -> Request {
        self.request(action, "close", vec![])
    }
    fn request(self, action: u64, verb: &str, values: Vec<String>) -> Request {
        let mut fields = vec![verb.into(), self.0.to_string()];
        fields.extend(values);
        Request::new(action, Operation::PeerConnection, fields)
    }
}

fn server_fields(mut fields: Vec<String>, servers: &[IceServer<'_>]) -> Option<Vec<String>> {
    if servers.len() > 12
        || servers.iter().any(|server| {
            let good_scheme = server.url.split_once(':').is_some_and(|(scheme, address)| {
                matches!(scheme, "stun" | "stuns" | "turn" | "turns") && !address.is_empty()
            });
            !good_scheme
                || server.url.len() > 512
                || server.url.contains(['@', '#', '\\'])
                || server
                    .url
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace())
                || server.username.len() > 256
                || server.password.len() > 256
        })
    {
        return None;
    }
    for server in servers {
        fields.extend([
            server.url.into(),
            server.username.into(),
            server.password.into(),
        ]);
    }
    Some(fields)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    Description(Peer, Description, String),
    Candidate(Peer, IceCandidate),
    State(Peer, String),
    NegotiationNeeded(Peer),
    IceGathered(Peer),
    IceState(Peer, String),
    Stream(Peer, Stream),
    Route(Peer, IceRoute),
    Channel(Peer, String, bool),
    Data(Peer, String, Vec<u8>),
}

impl Event {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [kind, peer, data @ ..] = reply.fields() else {
            return None;
        };
        let peer = Peer(peer.parse().ok()?);
        match (kind.as_str(), data) {
            ("description", [kind, sdp]) => {
                let kind = match kind.as_str() {
                    "offer" => Description::Offer,
                    "answer" => Description::Answer,
                    _ => return None,
                };
                Some(Self::Description(peer, kind, sdp.clone()))
            }
            ("ice", [value, mid, line]) => Some(Self::Candidate(
                peer,
                IceCandidate {
                    value: value.clone(),
                    media_id: (!mid.is_empty()).then(|| mid.clone()),
                    line: if line.is_empty() {
                        None
                    } else {
                        Some(line.parse().ok()?)
                    },
                },
            )),
            ("negotiation", []) => Some(Self::NegotiationNeeded(peer)),
            ("ice_complete", []) => Some(Self::IceGathered(peer)),
            ("ice_state", [state]) => Some(Self::IceState(peer, state.clone())),
            ("state", [state]) => Some(Self::State(peer, state.clone())),
            ("route", [local, remote, protocol]) => Some(Self::Route(
                peer,
                IceRoute {
                    local: CandidateType::parse(local)?,
                    remote: CandidateType::parse(remote)?,
                    protocol: protocol.clone(),
                },
            )),
            ("stream", [id]) => Some(Self::Stream(peer, Stream(id.parse().ok()?))),
            ("channel", [label, state]) if matches!(state.as_str(), "open" | "closed") => {
                Some(Self::Channel(peer, label.clone(), state == "open"))
            }
            ("data", [label, bytes]) if bytes.len() <= 96 * 1024 => {
                Some(Self::Data(peer, label.clone(), wire::unhex(bytes)?))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateType {
    Host,
    ServerReflexive,
    PeerReflexive,
    Relay,
}

impl CandidateType {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "host" => Some(Self::Host),
            "srflx" => Some(Self::ServerReflexive),
            "prflx" => Some(Self::PeerReflexive),
            "relay" => Some(Self::Relay),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IceRoute {
    pub local: CandidateType,
    pub remote: CandidateType,
    pub protocol: String,
}
