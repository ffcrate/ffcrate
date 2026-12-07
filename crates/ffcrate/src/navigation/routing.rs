//! Shared path matching for native navigation, browser URLs and app links.

use crate::{Action, GlobalId, Model, Node, View, WindowCommand, hooks::Scope};
use alloc::{string::String, vec::Vec};

#[path = "handoff.rs"]
mod handoff;
pub use handoff::{Decision, Delivery, Inbox, Target};

/// A stable place for the active route inside a shared layout.
///
/// The layout receives an empty container to position and style. Insert it once
/// and reserve this ID for the slot. Change `inputs` when a layout prop changes.
/// Route contents are mounted separately from the cached layout and its hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(GlobalId);

impl Slot {
    pub const fn new(id: GlobalId) -> Self {
        Self(id)
    }

    pub fn render<D: PartialEq + 'static>(
        self,
        model: &Model,
        view: &View,
        inputs: D,
        page: impl Into<Node>,
        layout: impl FnOnce(&mut Scope<'_>, Node) -> Node,
    ) -> Node {
        let mut shell = Scope::render_retained(model, view, self.0, inputs, |cx| {
            layout(cx, self.placeholder())
        });
        let slot =
            find_slot(&mut shell, self.outlet_key()).expect("Slot layout requires its outlet");
        slot.children.push(page.into());
        shell
    }

    /// Dispatch actions owned by the layout to its hook scope.
    pub fn dispatch(
        self,
        model: &mut Model,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
        layout: impl FnOnce(&mut Scope<'_>, Node) -> Node,
    ) -> bool {
        Scope::dispatch(model, action, commands, self.0.key(), |cx| {
            layout(cx, self.placeholder())
        })
    }

    fn placeholder(self) -> Node {
        Node::column().key(self.outlet_key())
    }

    fn outlet_key(self) -> u64 {
        let key = self.0.key() ^ 0x7db6_1bd2_e693_a748;
        if key == 0 { u64::MAX } else { key }
    }
}

fn find_slot(node: &mut Node, key: u64) -> Option<&mut Node> {
    if node.key == key {
        Some(node)
    } else {
        node.children
            .iter_mut()
            .find_map(|child| find_slot(child, key))
    }
}

#[derive(Clone, Debug)]
pub struct Route<T> {
    pub pattern: &'static str,
    priority: &'static str,
    pub page: T,
    layouts: &'static [RouteLayout],
}

impl<T> Route<T> {
    #[doc(hidden)]
    pub const fn new(pattern: &'static str, priority: &'static str, page: T) -> Self {
        Self {
            pattern,
            priority,
            page,
            layouts: &[],
        }
    }

    #[doc(hidden)]
    pub const fn with_layouts(mut self, layouts: &'static [RouteLayout]) -> Self {
        self.layouts = layouts;
        self
    }

    /// The layout files on this route, in root-to-leaf order.
    pub fn layouts(&self) -> &[RouteLayout] {
        self.layouts
    }
}

/// The layout declared by a directory's `_layout.rs` file.
#[derive(Clone, Copy, Debug)]
pub struct RouteLayout {
    pub pattern: &'static str,
    identity: &'static str,
    view: fn(&mut Scope<'_>, LayoutMatch<'_>, Node) -> Node,
}

impl RouteLayout {
    #[doc(hidden)]
    pub const fn new(
        pattern: &'static str,
        identity: &'static str,
        view: fn(&mut Scope<'_>, LayoutMatch<'_>, Node) -> Node,
    ) -> Self {
        Self {
            pattern,
            identity,
            view,
        }
    }

    fn bind<'a>(&self, params: &'a [(&'static str, String)]) -> (Slot, LayoutMatch<'a>) {
        let captures = self
            .pattern
            .split('/')
            .filter(|segment| segment.starts_with([':', '*']))
            .count();
        let params = &params[..captures];
        let mut key = 0xcbf2_9ce4_8422_2325_u64;
        let values = params
            .iter()
            .flat_map(|(_, value)| value.bytes().chain([0]));
        for byte in self.identity.bytes().chain([0]).chain(values) {
            key = (key ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
        (
            Slot::new(GlobalId::new(key.max(1))),
            LayoutMatch {
                pattern: self.pattern,
                params,
            },
        )
    }
}

/// The directory's own route parameters, independent of its active child page.
#[derive(Clone, Copy, Debug)]
pub struct LayoutMatch<'a> {
    pub pattern: &'static str,
    params: &'a [(&'static str, String)],
}

impl LayoutMatch<'_> {
    pub fn param(&self, name: &str) -> Option<&str> {
        parameter(self.params, name)
    }
}

pub struct Match<'a, T> {
    pub route: &'a Route<T>,
    pub params: Vec<(&'static str, String)>,
}

impl<T> Match<'_, T> {
    pub fn param(&self, name: &str) -> Option<&str> {
        parameter(&self.params, name)
    }

    /// Nest the matched page into the Slots of its ancestor layout files.
    pub fn render_layouts(&self, model: &Model, view: &View, page: impl Into<Node>) -> Node {
        self.route
            .layouts
            .iter()
            .rev()
            .fold(page.into(), |page, layout| {
                let (slot, matched) = layout.bind(&self.params);
                slot.render(model, view, (), page, |cx, outlet| {
                    (layout.view)(cx, matched, outlet)
                })
            })
    }

    /// Deliver an event to the active layouts, starting with the innermost one.
    pub fn dispatch_layouts(
        &self,
        model: &mut Model,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
    ) -> bool {
        self.route.layouts.iter().rev().any(|layout| {
            let (slot, matched) = layout.bind(&self.params);
            model
                .1
                .retained_handles(action.window, slot.0.key(), action.id)
                && slot.dispatch(model, action, commands, |cx, outlet| {
                    (layout.view)(cx, matched, outlet)
                })
        })
    }
}

fn parameter<'a>(params: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

/// Accept static routes before parameter routes, and parameter routes before catch-alls.
/// Values are decoded once, and encoded slashes stay outside the segment grammar.
pub fn recognize<'a, T>(routes: &'a [Route<T>], path: &str) -> Option<Match<'a, T>> {
    let segments = path_segments(path)?;
    routes
        .iter()
        .filter_map(|route| {
            let mut params = Vec::new();
            let mut cursor = 0;
            for pattern in route
                .pattern
                .trim_matches('/')
                .split('/')
                .filter(|part| !part.is_empty())
            {
                if let Some(name) = pattern.strip_prefix('*') {
                    if cursor == segments.len() {
                        return None;
                    }
                    params.push((name, segments[cursor..].join("/")));
                    cursor = segments.len();
                    break;
                }
                let value = segments.get(cursor)?;
                if let Some(name) = pattern.strip_prefix(':') {
                    params.push((name, value.clone()));
                } else if pattern != value {
                    return None;
                }
                cursor += 1;
            }
            (cursor == segments.len()).then_some(Match { route, params })
        })
        .max_by_key(|matched| matched.route.priority)
}

pub(crate) fn path_segments(path: &str) -> Option<Vec<String>> {
    if path.len() > 8192
        || !path.starts_with('/')
        || path.contains("//")
        || path.contains(['?', '#'])
    {
        return None;
    }
    path.trim_matches('/')
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let decoded = decode(part)?;
            (!matches!(decoded.as_str(), "." | "..") && !decoded.contains(['/', '\\']))
                .then_some(decoded)
        })
        .collect()
}

pub(crate) fn decode(input: &str) -> Option<String> {
    let mut bytes = input.bytes();
    let mut decoded = Vec::with_capacity(input.len());
    while let Some(byte) = bytes.next() {
        let byte = if byte == b'%' {
            let hi = char::from(bytes.next()?).to_digit(16)?;
            let lo = char::from(bytes.next()?).to_digit(16)?;
            (hi * 16 + lo) as u8
        } else {
            byte
        };
        if byte.is_ascii_control() {
            return None;
        }
        decoded.push(byte);
    }
    String::from_utf8(decoded).ok()
}
