use alloc::{collections::VecDeque, string::String};
use core::time::Duration;

use super::{Match, Route, decode, path_segments, recognize};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target(String);

impl Target {
    pub fn parse(path_and_query: impl Into<String>) -> Option<Self> {
        let value = path_and_query.into();
        if value.len() > 8192
            || value.contains(['#', '\\', '"', '<', '>'])
            || value
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
        {
            return None;
        }
        let (path, query) = value.split_once('?').unwrap_or((&value, ""));
        path_segments(path)?;
        decode(query)?;
        Some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn path(&self) -> &str {
        self.0.split_once('?').map_or(&self.0, |(path, _)| path)
    }

    pub fn recognize<'a, T>(&self, routes: &'a [Route<T>]) -> Option<Match<'a, T>> {
        recognize(routes, self.path())
    }
}

impl From<&crate::DeepLink> for Target {
    fn from(link: &crate::DeepLink) -> Self {
        Self(String::from(link.path_and_query()))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Allow,
    Reject,
    Wait,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Delivery {
    Open(Target),
    Pending,
    Rejected,
    Duplicate,
}

/// Keeps the most recent protected destination through start-up or sign-in.
/// Callers should reuse a delivery ID when an OS callback is replayed.
pub struct Inbox {
    pending: Option<(Target, Duration)>,
    received: VecDeque<(u64, Duration)>,
    lifetime: Duration,
}

impl Inbox {
    pub fn new(lifetime: Duration) -> Self {
        Self {
            pending: None,
            received: VecDeque::new(),
            lifetime,
        }
    }

    pub fn receive(
        &mut self,
        delivery: u64,
        target: Target,
        now: Duration,
        guard: impl FnOnce(&Target) -> Decision,
    ) -> Delivery {
        self.received
            .retain(|(_, at)| now.saturating_sub(*at) < self.lifetime);
        if self.received.iter().any(|(id, _)| *id == delivery) {
            return Delivery::Duplicate;
        }
        if self.received.len() == 64 {
            self.received.pop_front();
        }
        self.received.push_back((delivery, now));
        match guard(&target) {
            Decision::Allow => Delivery::Open(target),
            Decision::Reject => Delivery::Rejected,
            Decision::Wait => {
                self.pending = Some((target, now));
                Delivery::Pending
            }
        }
    }

    /// Re-evaluate the pending destination when application state changes.
    pub fn resume(
        &mut self,
        now: Duration,
        guard: impl FnOnce(&Target) -> Decision,
    ) -> Option<Delivery> {
        let (target, received) = self.pending.take()?;
        if now.saturating_sub(received) >= self.lifetime {
            return None;
        }
        Some(match guard(&target) {
            Decision::Allow => Delivery::Open(target),
            Decision::Reject => Delivery::Rejected,
            Decision::Wait => {
                self.pending = Some((target, received));
                Delivery::Pending
            }
        })
    }

    pub fn clear(&mut self) {
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_cold_link_survives_auth_and_is_consumed_once() {
        let now = Duration::from_secs;
        let mut inbox = Inbox::new(now(60));
        let link = Target::parse("/course/42?tab=assignments").unwrap();
        assert_eq!(
            inbox.receive(2, link.clone(), now(0), |_| Decision::Wait),
            Delivery::Pending
        );
        assert_eq!(
            inbox.receive(2, link.clone(), now(1), |_| Decision::Allow),
            Delivery::Duplicate
        );
        assert_eq!(
            inbox.resume(now(2), |_| Decision::Allow),
            Some(Delivery::Open(link.clone()))
        );
        assert_eq!(inbox.resume(now(3), |_| Decision::Allow), None);
        assert_eq!(
            inbox.receive(3, link, now(4), |_| Decision::Wait),
            Delivery::Pending
        );
        assert_eq!(inbox.resume(now(64), |_| Decision::Allow), None);
        assert!(Target::parse("//external.example/").is_none());
        assert!(Target::parse("/course/%2e%2e").is_none());
    }
}
