#![no_std]

extern crate alloc;

mod dom;
mod entities;
mod math;
mod render;
mod restore;
mod styles;

pub use dom::{Document, Element, HtmlNode, ParseError};
pub use render::{RenderContext, Renderer, Resource, ResourceKind, rich_clipboard};
pub use restore::{InlineMarks, TextRun};
pub use styles::Display;
