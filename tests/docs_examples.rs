//! Type-check the standalone Rust examples used by the documentation site.

#![allow(dead_code)]

#[path = "../apps/docs-site/examples/hooks.rs"]
mod hooks;

#[path = "../apps/docs-site/examples/migration.rs"]
mod migration;

#[path = "../apps/docs-site/examples/tutorial_ports.rs"]
mod tutorial_ports;

#[path = "../apps/docs-site/examples/comparison_ports.rs"]
mod comparison_ports;
