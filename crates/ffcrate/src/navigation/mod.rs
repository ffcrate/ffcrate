pub(crate) mod deeplink;

use alloc::{format, string::String, vec, vec::Vec};
use core::fmt::Write;

use crate::{Model, Node};

/// One visit to a route. Two pushes to the same route have different keys and state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    id: u64,
    route: String,
    scope: u64,
    state: String,
}

impl Screen {
    fn new(id: u64, route: String, stack: &str, scope: u64) -> Self {
        Self {
            id,
            route,
            scope: hash(scope, id.to_le_bytes()),
            state: format!("{stack}/screen/{id}/"),
        }
    }

    pub fn route(&self) -> &str {
        &self.route
    }

    /// Derive a stable editor, scroll view, or component key from a screen-local key.
    pub fn key(&self, local: u64) -> u64 {
        hash(self.scope, local.to_le_bytes()) | (1 << 63)
    }

    pub fn get<'a>(&self, model: &'a Model, name: &str) -> &'a str {
        model.get(&format!("{}{name}", self.state))
    }

    pub fn set(&self, model: &mut Model, name: &str, value: impl Into<String>) {
        model.set(format!("{}{name}", self.state), value);
    }

    fn discard(&self, model: &mut Model) {
        model.0.retain(|key, _| !key.starts_with(&self.state));
    }
}

/// A per-window stack backed by the host Model. Load it in a Scene's view or update,
/// and pass that same Model to the navigation operations.
#[derive(Clone, Debug)]
pub struct NavigationStack {
    storage: String,
    scope: u64,
    next: u64,
    entries: Vec<Screen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NavigationFrame {
    pub(crate) stack: u64,
    pub(crate) active: u64,
    pub(crate) live: Vec<u64>,
}

impl NavigationStack {
    pub fn load(model: &Model, window: u64, name: &str, root: &str) -> Self {
        let storage = format!("navigation:{window}:{}:{name}", name.len());
        let scope = hash(0xcbf2_9ce4_8422_2325, storage.bytes());
        let (next, entries) = Self::decode(model.get(&storage), &storage, scope)
            .unwrap_or_else(|| (2, vec![Screen::new(1, root.into(), &storage, scope)]));
        Self {
            storage,
            scope,
            next,
            entries,
        }
    }

    pub fn current(&self) -> &Screen {
        self.entries.last().expect("navigation always has a screen")
    }

    /// Entries in order from the root to the active screen.
    pub fn entries(&self) -> &[Screen] {
        &self.entries
    }

    pub fn can_pop(&self) -> bool {
        self.entries.len() > 1
    }

    pub fn push(&mut self, model: &mut Model, route: impl Into<String>) -> &Screen {
        let screen = self.allocate(route.into());
        self.entries.push(screen);
        self.store(model);
        self.current()
    }

    /// Permanently remove the current screen and reveal the previous entry.
    pub fn pop(&mut self, model: &mut Model) -> bool {
        if !self.can_pop() {
            return false;
        }
        self.entries.pop().unwrap().discard(model);
        self.store(model);
        true
    }

    /// Swap the active entry with a fresh instance, at the same depth.
    pub fn replace(&mut self, model: &mut Model, route: impl Into<String>) -> &Screen {
        let screen = self.allocate(route.into());
        self.entries.pop().unwrap().discard(model);
        self.entries.push(screen);
        self.store(model);
        self.current()
    }

    pub fn pop_to_root(&mut self, model: &mut Model) {
        let retired = &self.entries[1..];
        if !retired.is_empty() {
            model
                .0
                .retain(|key, _| !retired.iter().any(|screen| key.starts_with(&screen.state)));
            self.entries.truncate(1);
            self.store(model);
        }
    }

    /// Build only the active screen. Widget state stays resident for covered entries
    /// and is released when their entries are removed.
    pub fn render(&self, render: impl FnOnce(&Screen) -> Node) -> Node {
        let mut node = render(self.current());
        let frame = NavigationFrame {
            stack: self.scope,
            active: self.current().id,
            live: self.entries.iter().map(|screen| screen.id).collect(),
        };
        if node.navigation.is_some() {
            node = Node::column().child(node.flex(1.0));
        }
        node.navigation = Some(frame);
        node
    }

    fn allocate(&mut self, route: String) -> Screen {
        let id = self.next;
        self.next = id.checked_add(1).expect("navigation screen IDs exhausted");
        Screen::new(id, route, &self.storage, self.scope)
    }

    fn store(&self, model: &mut Model) {
        let mut data = format!("1:{}:", self.next);
        for screen in &self.entries {
            write!(data, "{}:{}:", screen.id, screen.route.len()).unwrap();
            data.push_str(&screen.route);
        }
        model.set(&self.storage, data);
    }

    fn decode(mut data: &str, storage: &str, scope: u64) -> Option<(u64, Vec<Screen>)> {
        data = data.strip_prefix("1:")?;
        let (next, rest) = data.split_once(':')?;
        let next = next.parse::<u64>().ok()?;
        data = rest;
        let mut entries = Vec::new();
        let mut previous = 0;
        while !data.is_empty() {
            let (id, rest) = data.split_once(':')?;
            let id = id.parse().ok()?;
            if id <= previous || id >= next {
                return None;
            }
            let (size, rest) = rest.split_once(':')?;
            let size = size.parse().ok()?;
            let (route, rest) = rest.split_at_checked(size)?;
            entries.push(Screen::new(id, route.into(), storage, scope));
            previous = id;
            data = rest;
        }
        (!entries.is_empty()).then_some((next, entries))
    }
}

fn hash(seed: u64, bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(seed, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}
