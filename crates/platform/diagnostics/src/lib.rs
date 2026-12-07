//! Opt-in release diagnostics. Breadcrumbs contain numeric events and build metadata.
#![cfg_attr(target_arch = "wasm32", no_std)]

extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};
use ffcrate_system::{Operation, Reply, Request, Status};

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{Journal, Recorder};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Build {
    pub application: String,
    pub version: String,
    pub number: String,
    /// Identifier used to archive this build's dSYM, PDB or native symbols.
    pub symbols: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Action(u64),
    OpenWindow(u64),
    CloseWindow(u64),
    TaskFailed(u64),
    Marker(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breadcrumb {
    pub at_ms: u64,
    pub event: Event,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InterruptedSession {
    pub id: u64,
    pub build: Build,
    pub started_at_ms: u64,
    pub breadcrumbs: Vec<Breadcrumb>,
}

/// Retrieve the OS's own process-exit reports when the host exposes them.
pub fn system_reports(action: u64, limit: u8) -> Request {
    Request::new(
        action,
        Operation::ExitDiagnostics,
        vec![limit.clamp(1, 16).to_string()],
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemReport {
    Android {
        at_ms: u64,
        reason: i32,
        status: i32,
    },
    Apple {
        from_ms: u64,
        to_ms: u64,
        json_path: String,
    },
}

pub fn reports_from_reply(reply: &Reply) -> Option<Vec<SystemReport>> {
    if reply.status != Status::Ready {
        return None;
    }
    let rows = reply.fields().chunks_exact(4);
    if !rows.remainder().is_empty() {
        return None;
    }
    rows.map(|row| match row[0].as_str() {
        "android" => Some(SystemReport::Android {
            at_ms: row[1].parse().ok()?,
            reason: row[2].parse().ok()?,
            status: row[3].parse().ok()?,
        }),
        "apple" => Some(SystemReport::Apple {
            from_ms: row[1].parse().ok()?,
            to_ms: row[2].parse().ok()?,
            json_path: row[3].clone(),
        }),
        _ => None,
    })
    .collect()
}
