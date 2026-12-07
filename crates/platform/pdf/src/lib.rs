//! Inspect a PDF and render an individual page with the native PDF engine.
pub use ffcrate_system::Output;
use ffcrate_system::{Operation, Reply, Request, Source, Status};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Document(Source);

impl Document {
    pub fn open(locator: impl Into<String>) -> Option<Self> {
        Source::new(locator).map(Self)
    }

    pub fn inspect(&self, action: u64) -> Request {
        Request::new(
            action,
            Operation::Pdf,
            vec!["info".into(), self.0.locator().into()],
        )
    }

    /// Render at most one page into a bounded PNG. The index is zero-based.
    pub fn render(&self, action: u64, page: u32, max_width: u32, max_height: u32) -> Request {
        Request::new(
            action,
            Operation::Pdf,
            vec![
                "render".into(),
                self.0.locator().into(),
                page.to_string(),
                max_width.clamp(1, 4096).to_string(),
                max_height.clamp(1, 4096).to_string(),
            ],
        )
    }

    pub fn pages(reply: &Reply) -> Option<u32> {
        let [pages] = reply.fields() else { return None };
        (reply.status == Status::Ready).then_some(())?;
        pages.parse().ok()
    }
}
