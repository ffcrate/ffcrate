#![no_std]
#![forbid(unsafe_code)]
//! In-app toast state and host-independent system notification requests.
extern crate alloc;

pub mod remote;
mod system;
mod toast;
#[doc(hidden)]
pub mod wire;

pub use system::*;
pub use toast::*;

/// Browser notification and toast runtime. Serve as an ES module.
pub const BROWSER_MODULE: &str = include_str!("../web/browser.js");
/// Append this script to the application's scoped service worker.
pub const SERVICE_WORKER: &str = include_str!("../web/service-worker.js");
