//! User-initiated printing through a platform print dialog.
use ffcrate_system::{Operation, Request, Source};

pub fn pdf(action: u64, locator: &Source, title: &str) -> Request {
    Request::new(
        action,
        Operation::Print,
        vec![locator.locator().into(), title.chars().take(128).collect()],
    )
}
