//! First-party semantic HTML and keyed DOM patches for Scene.

pub use ffcrate_notifications::{
    BROWSER_MODULE as NOTIFICATIONS_BROWSER, SERVICE_WORKER as NOTIFICATIONS_SERVICE_WORKER,
};
/// Browser scroll edge effects. Serve this as an ES module beside your DOM runtime.
pub const SCROLL_EDGES_BROWSER: &str = include_str!("scroll-edges.js");
pub const EDITORS_BROWSER: &str = include_str!("editors.js");
/// DOM drag sensors, previews and autoscroll for `dnd::Sortable`.
pub const DND_BROWSER: &str = include_str!("sortable.js");
/// Shared element flights for keyed DOM patches. Serve this as an ES module.
pub const HERO_BROWSER: &str = include_str!("hero.js");

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

use crate::{
    Action, ActionKind, Align, Animate, Basis, Color, ColorRole, Direction, Distribution, Easing,
    FileDialog, FlexWrap, ImageFit, Layout, Model, Node, NodeKind, Scene, Semantic, Theme, Track,
    View, When, WindowCommand, style::Style,
};

#[derive(Debug, PartialEq)]
struct Element {
    id: String,
    tag: &'static str,
    attrs: BTreeMap<&'static str, String>,
    text: String,
    children: Vec<Element>,
}

mod css;
mod element;
mod input;
mod projection;
mod session;
mod utility_rules;
use css::{CONTROL_MOTION, color, declarations, easing, style_properties};
use projection::project;
pub use session::{Session, dispatch};
/// Mount the context-menu adapter on a DOM root and dispatch menu selections to Scene.
/// Custom menu requests pass a fourth callback argument with the pointer relative to the root.
pub const CONTEXT_MENU_BROWSER: &str = include_str!("context-menu.js");
mod layers;
mod motion;
mod reveal;
mod scroll_edges;
use input::Inputs;

/// A semantic tree that can emit server HTML, a hydration snapshot, or a patch batch.
#[derive(Debug, PartialEq)]
pub struct Dom {
    root: Element,
    css: String,
}

struct FilePicker {
    action: u64,
    dialog: FileDialog,
    limit: Option<u32>,
}

impl Dom {
    pub fn new(node: &Node) -> Self {
        Self::project(node, &BTreeMap::new())
    }

    fn project(node: &Node, scroll: &BTreeMap<u64, (f32, f32)>) -> Self {
        let mut css = String::from(CONTROL_MOTION);
        css.push_str(include_str!("disclosure.css"));
        css.push_str(reveal::CSS);
        css.push_str(motion::CSS);
        css.push_str(scroll_edges::CSS);
        let root = layers::project_frame(node, scroll, &mut css);
        Self { root, css }
    }

    pub fn html(&self) -> String {
        let mut html = String::new();
        self.root.html(&mut html);
        html
    }

    pub fn css(&self) -> &str {
        &self.css
    }

    /// JSON for the first browser frame. Identifiers use text to carry all 64 key bits.
    pub fn snapshot(&self) -> String {
        let mut out = String::from(r#"{"tree":"#);
        self.root.json(&mut out);
        out.push_str(r#","css":"#);
        json_string(&mut out, &self.css);
        out.push('}');
        out
    }

    /// JSON operations calculated in Rust. An empty patch preserves mounted DOM nodes.
    pub fn patches(&self, previous: &Self) -> String {
        let mut out = String::from(r#"{"patches":["#);
        if self.root != previous.root {
            let mut mounted = BTreeMap::new();
            previous.root.index(&mut mounted);
            self.root.diff(&mounted, &mut out);
        }
        if out.ends_with(',') {
            out.pop();
        }
        out.push(']');
        if self.css != previous.css {
            out.push_str(r#","css":"#);
            json_string(&mut out, &self.css);
        }
        out.push('}');
        out
    }
}

/// Escape a value for HTML text or an attribute enclosed in quotes.
pub fn escape_html(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\0' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
}

/// Write a JSON string. Escape HTML-significant characters for embedding as inert JSON.
pub fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' | '\0'..='\u{1f}' => {
                write!(out, "\\u{:04x}", u32::from(ch)).unwrap();
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
}
