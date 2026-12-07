use alloc::{
    boxed::Box,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    string::String,
    vec::Vec,
};
use core::{any::Any, cell::RefCell};

use super::{ContextSnapshot, StoreSignal};
use crate::{Model, Node, RenderResult, Suspension, WindowCommand};

/// Return a cleanup from an effect to release subscriptions and other resources.
pub type EffectCleanup = Box<dyn FnOnce()>;
type Setup = Box<dyn FnOnce(&mut Vec<WindowCommand>) -> Option<EffectCleanup>>;
pub(super) type Slot = (u64, String);

struct Memo {
    dependencies: Box<dyn Any>,
    value: Rc<dyn Any>,
}

struct RunningEffect {
    dependencies: Box<dyn Any>,
    cleanup: Option<EffectCleanup>,
}

struct PendingEffect {
    slot: Slot,
    dependencies: Box<dyn Any>,
    setup: Setup,
}

#[derive(Default)]
struct Frame {
    touched_memos: BTreeSet<Slot>,
    touched_refs: BTreeSet<Slot>,
    touched_effects: BTreeSet<Slot>,
    effects: Vec<PendingEffect>,
    retained_scopes: BTreeSet<u64>,
    retained_keys: BTreeSet<u64>,
    suspensions: Vec<Suspension>,
    server_snapshot: bool,
}

impl Frame {
    fn merge(&mut self, branch: Self) {
        self.effects.extend(
            branch
                .effects
                .into_iter()
                .filter(|effect| !self.touched_effects.contains(&effect.slot)),
        );
        self.touched_effects.extend(branch.touched_effects);
        self.touched_memos.extend(branch.touched_memos);
        self.touched_refs.extend(branch.touched_refs);
        self.retained_scopes.extend(branch.retained_scopes);
        self.retained_keys.extend(branch.retained_keys);
        add_suspensions(&mut self.suspensions, branch.suspensions);
    }
}

#[derive(Default)]
struct Window {
    memos: BTreeMap<Slot, Memo>,
    refs: BTreeMap<Slot, Rc<dyn Any>>,
    effects: BTreeMap<Slot, RunningEffect>,
    frame: Option<Frame>,
    invalidation: StoreSignal,
    store_revision: u64,
    retained: BTreeMap<u64, Rc<Retained>>,
    suspensions: Vec<Suspension>,
}

#[derive(Default)]
pub(crate) struct Runtime {
    windows: RefCell<BTreeMap<u64, Window>>,
    contexts: RefCell<Vec<ProvidedContext>>,
    captures: RefCell<Vec<Reads>>,
}

type ProvidedContext = (u64, &'static str, Rc<dyn Any>);

#[derive(Default)]
struct Reads {
    scopes: BTreeSet<u64>,
    model: BTreeMap<String, String>,
    #[cfg(feature = "safe-area")]
    measurements: Vec<crate::runtime::safe_area::MeasurementRead>,
    retained: BTreeSet<u64>,
    handlers: BTreeSet<u64>,
    suspensions: Vec<Suspension>,
}

fn add_suspensions(target: &mut Vec<Suspension>, values: impl IntoIterator<Item = Suspension>) {
    for value in values {
        if !target.iter().any(|existing| existing.same(&value)) {
            target.push(value);
        }
    }
}

struct Retained {
    inputs: Box<dyn Any>,
    reads: Reads,
    node: Node,
    store_revision: u64,
    server_snapshot: bool,
}

struct Capture<'a> {
    stack: &'a RefCell<Vec<Reads>>,
    completed: bool,
}

impl Capture<'_> {
    fn finish(mut self) -> Reads {
        self.completed = true;
        self.stack.borrow_mut().pop().unwrap_or_default()
    }
}

impl Drop for Capture<'_> {
    fn drop(&mut self) {
        if !self.completed {
            self.stack.borrow_mut().pop();
        }
    }
}

struct ContextGuard<'a>(&'a Runtime, usize);

impl Drop for ContextGuard<'_> {
    fn drop(&mut self) {
        self.0.contexts.borrow_mut().truncate(self.1);
    }
}

struct Branch<'a> {
    runtime: &'a Runtime,
    window: u64,
    outer: Option<Frame>,
}

impl Branch<'_> {
    fn finish(&mut self, commit: bool) {
        let Some(mut outer) = self.outer.take() else {
            return;
        };
        let mut windows = self.runtime.windows.borrow_mut();
        let Some(state) = windows.get_mut(&self.window) else {
            return;
        };
        let abandoned = state.frame.take();
        if commit {
            if let Some(frame) = abandoned {
                outer.merge(frame);
            }
            state.frame = Some(outer);
        } else {
            state.frame = Some(outer);
            drop(windows);
            drop(abandoned);
        }
    }
}

impl Drop for Branch<'_> {
    fn drop(&mut self) {
        self.finish(false);
    }
}

impl Runtime {
    pub(crate) fn begin(&self, window: u64, server_snapshot: bool) {
        self.windows.borrow_mut().entry(window).or_default().frame = Some(Frame {
            server_snapshot,
            ..Frame::default()
        });
    }

    pub(super) fn store_signal(&self, window: u64) -> Option<(StoreSignal, bool)> {
        let windows = self.windows.borrow();
        let state = windows.get(&window)?;
        let frame = state.frame.as_ref()?;
        Some((state.invalidation.clone(), frame.server_snapshot))
    }

    pub(crate) fn take_invalidation(&self, window: u64) -> bool {
        let mut windows = self.windows.borrow_mut();
        let Some(state) = windows.get_mut(&window) else {
            return false;
        };
        let pending = state.suspensions.len();
        state
            .suspensions
            .retain(|suspension| !suspension.is_ready());
        let dirty = state.invalidation.take() || pending != state.suspensions.len();
        if dirty {
            state.store_revision = state.store_revision.wrapping_add(1);
        }
        dirty
    }

    pub(crate) fn suspense(
        &self,
        window: u64,
        content: impl FnOnce() -> RenderResult,
    ) -> Option<Node> {
        match self.try_branch(window, content) {
            Ok(node) => Some(node),
            Err(pending) => {
                if let Some(frame) = self
                    .windows
                    .borrow_mut()
                    .get_mut(&window)
                    .and_then(|state| state.frame.as_mut())
                {
                    add_suspensions(&mut frame.suspensions, [pending.clone()]);
                }
                if let Some(parent) = self.captures.borrow_mut().last_mut() {
                    add_suspensions(&mut parent.suspensions, [pending]);
                }
                None
            }
        }
    }

    fn try_branch(&self, window: u64, content: impl FnOnce() -> RenderResult) -> RenderResult {
        let outer = self
            .windows
            .borrow_mut()
            .get_mut(&window)
            .and_then(|state| {
                let snapshot = state.frame.as_ref()?.server_snapshot;
                state.frame.replace(Frame {
                    server_snapshot: snapshot,
                    ..Frame::default()
                })
            });
        if outer.is_none() {
            return content();
        }
        let mut branch = Branch {
            runtime: self,
            window,
            outer,
        };
        self.captures.borrow_mut().push(Reads::default());
        let capture = Capture {
            stack: &self.captures,
            completed: false,
        };
        let result = content();
        let reads = capture.finish();
        if let Some(parent) = self.captures.borrow_mut().last_mut() {
            parent.model.extend(reads.model);
            #[cfg(feature = "safe-area")]
            parent.measurements.extend(reads.measurements);
            if result.is_ok() {
                parent.scopes.extend(reads.scopes);
                parent.retained.extend(reads.retained);
                parent.handlers.extend(reads.handlers);
                add_suspensions(&mut parent.suspensions, reads.suspensions);
            }
        }
        branch.finish(result.is_ok());
        result
    }

    pub(crate) fn observe_model(&self, key: &str, value: &str) {
        if let Some(reads) = self.captures.borrow_mut().last_mut() {
            reads.model.insert(key.into(), value.into());
        }
    }

    #[cfg(feature = "safe-area")]
    pub(crate) fn observe_measurement(&self, value: crate::runtime::safe_area::MeasurementRead) {
        if let Some(reads) = self.captures.borrow_mut().last_mut()
            && !reads.measurements.contains(&value)
        {
            reads.measurements.push(value);
        }
    }

    pub(super) fn enter_scope(&self, key: u64) {
        if let Some(reads) = self.captures.borrow_mut().last_mut() {
            reads.scopes.insert(key);
        }
    }

    pub(super) fn observe_handler(&self, id: u64) {
        if let Some(reads) = self.captures.borrow_mut().last_mut() {
            reads.handlers.insert(id);
        }
    }

    pub(crate) fn retained_handles(&self, window: u64, key: u64, action: u64) -> bool {
        self.windows
            .borrow()
            .get(&window)
            .and_then(|state| state.retained.get(&key))
            .is_none_or(|entry| entry.reads.handlers.contains(&action))
    }

    pub(super) fn retained<D: PartialEq + 'static>(
        &self,
        model: &Model,
        window: u64,
        key: u64,
        inputs: D,
        build: impl FnOnce() -> Node,
    ) -> Node {
        let snapshot = {
            let windows = self.windows.borrow();
            windows.get(&window).and_then(|state| {
                state.frame.as_ref().map(|frame| {
                    (
                        state.retained.get(&key).cloned(),
                        state.store_revision,
                        frame.server_snapshot,
                    )
                })
            })
        };
        let Some((cached, store_revision, server_snapshot)) = snapshot else {
            return build();
        };
        let previous =
            cached.filter(|entry| {
                #[cfg(feature = "safe-area")]
                if entry
                    .reads
                    .measurements
                    .iter()
                    .any(|value| !value.matches(model))
                {
                    return false;
                }
                entry.inputs.downcast_ref::<D>() == Some(&inputs)
                    && entry.store_revision == store_revision
                    && entry.server_snapshot == server_snapshot
                    && !entry.reads.suspensions.iter().any(Suspension::is_ready)
                    && entry.reads.model.iter().all(|(key, original)| {
                        model.0.get(key).map_or("", String::as_str) == original
                    })
            });
        let reused = previous.is_some();
        let entry = if let Some(entry) = previous {
            entry
        } else {
            self.captures.borrow_mut().push(Reads::default());
            let capture = Capture {
                stack: &self.captures,
                completed: false,
            };
            let node = build();
            let mut reads = capture.finish();
            reads.retained.insert(key);
            let entry = Rc::new(Retained {
                inputs: Box::new(inputs),
                reads,
                node,
                store_revision,
                server_snapshot,
            });
            if let Some(state) = self.windows.borrow_mut().get_mut(&window) {
                state.retained.insert(key, entry.clone());
            }
            entry
        };
        if let Some(frame) = self
            .windows
            .borrow_mut()
            .get_mut(&window)
            .and_then(|state| state.frame.as_mut())
        {
            frame
                .retained_keys
                .extend(entry.reads.retained.iter().copied());
            add_suspensions(
                &mut frame.suspensions,
                entry.reads.suspensions.iter().cloned(),
            );
            if reused {
                frame
                    .retained_scopes
                    .extend(entry.reads.scopes.iter().copied());
            }
        }
        if let Some(parent) = self.captures.borrow_mut().last_mut() {
            parent.scopes.extend(entry.reads.scopes.iter().copied());
            parent.model.extend(entry.reads.model.clone());
            #[cfg(feature = "safe-area")]
            parent
                .measurements
                .extend(entry.reads.measurements.iter().copied());
            parent.retained.extend(entry.reads.retained.iter().copied());
            parent.handlers.extend(entry.reads.handlers.iter().copied());
            add_suspensions(
                &mut parent.suspensions,
                entry.reads.suspensions.iter().cloned(),
            );
        }
        #[cfg(debug_assertions)]
        if reused {
            let mut node = entry.node.clone();
            crate::devtools::reuse_components(&mut node);
            return node;
        }
        entry.node.clone()
    }

    pub(super) fn provide<T: 'static, R>(
        &self,
        window: u64,
        key: &'static str,
        value: T,
        descendants: impl FnOnce() -> R,
    ) -> R {
        let mut contexts = self.contexts.borrow_mut();
        let _guard = ContextGuard(self, contexts.len());
        contexts.push((window, key, Rc::new(value)));
        drop(contexts);
        descendants()
    }

    pub(super) fn capture_contexts(&self, window: u64) -> ContextSnapshot {
        let mut seen = BTreeSet::new();
        let entries = self
            .contexts
            .borrow()
            .iter()
            .rev()
            .filter(|(owner, _, _)| *owner == window)
            .filter(|(_, key, value)| seen.insert((*key, value.as_ref().type_id())))
            .map(|(_, key, value)| (*key, value.clone()))
            .collect();
        ContextSnapshot { window, entries }
    }

    pub(super) fn with_contexts<R>(
        &self,
        window: u64,
        snapshot: &ContextSnapshot,
        descendants: impl FnOnce() -> R,
    ) -> R {
        let mut contexts = self.contexts.borrow_mut();
        let _guard = ContextGuard(self, contexts.len());
        if snapshot.window == window {
            contexts.extend(
                snapshot
                    .entries
                    .iter()
                    .map(|(key, value)| (window, *key, value.clone())),
            );
        }
        drop(contexts);
        descendants()
    }

    pub(super) fn context<T: 'static>(&self, window: u64, key: &str) -> Option<Rc<T>> {
        self.contexts
            .borrow()
            .iter()
            .rev()
            .filter(|(owner, name, _)| *owner == window && *name == key)
            .find_map(|(_, _, value)| value.clone().downcast().ok())
    }

    pub(super) fn memo<D: PartialEq + 'static, T: 'static>(
        &self,
        window: u64,
        slot: Slot,
        dependencies: D,
        compute: impl FnOnce() -> T,
    ) -> Rc<T> {
        {
            let mut windows = self.windows.borrow_mut();
            let state = windows.entry(window).or_default();
            if let Some(frame) = &mut state.frame {
                frame.touched_memos.insert(slot.clone());
            }
            if let Some(cached) = state.memos.get(&slot)
                && cached.dependencies.downcast_ref::<D>() == Some(&dependencies)
                && let Ok(value) = cached.value.clone().downcast()
            {
                return value;
            }
        }
        let value = Rc::new(compute());
        self.windows
            .borrow_mut()
            .entry(window)
            .or_default()
            .memos
            .insert(
                slot,
                Memo {
                    dependencies: Box::new(dependencies),
                    value: value.clone(),
                },
            );
        value
    }

    pub(super) fn reference<T: 'static>(
        &self,
        window: u64,
        slot: Slot,
        initial: impl FnOnce() -> T,
    ) -> Rc<RefCell<T>> {
        {
            let mut windows = self.windows.borrow_mut();
            let state = windows.entry(window).or_default();
            if let Some(frame) = &mut state.frame {
                frame.touched_refs.insert(slot.clone());
            }
            if let Some(value) = state.refs.get(&slot)
                && let Ok(reference) = value.clone().downcast()
            {
                return reference;
            }
        }
        let reference = Rc::new(RefCell::new(initial()));
        self.windows
            .borrow_mut()
            .entry(window)
            .or_default()
            .refs
            .insert(slot, reference.clone());
        reference
    }

    pub(super) fn effect<D: PartialEq + 'static>(
        &self,
        window: u64,
        slot: Slot,
        dependencies: D,
        setup: impl FnOnce(&mut Vec<WindowCommand>) -> Option<EffectCleanup> + 'static,
    ) {
        let mut windows = self.windows.borrow_mut();
        let Some(state) = windows.get_mut(&window) else {
            return;
        };
        let Some(frame) = &mut state.frame else {
            return;
        };
        if !frame.touched_effects.insert(slot.clone()) {
            return;
        }
        if state
            .effects
            .get(&slot)
            .and_then(|effect| effect.dependencies.downcast_ref::<D>())
            == Some(&dependencies)
        {
            return;
        }
        frame.effects.push(PendingEffect {
            slot,
            dependencies: Box::new(dependencies),
            setup: Box::new(setup),
        });
    }

    pub(crate) fn commit(&self, window: u64, commands: &mut Vec<WindowCommand>) {
        let (frame, removed) = {
            let mut windows = self.windows.borrow_mut();
            let Some(state) = windows.get_mut(&window) else {
                return;
            };
            let Some(mut frame) = state.frame.take() else {
                return;
            };
            state.suspensions = core::mem::take(&mut frame.suspensions);
            state.memos.retain(|key, _| {
                frame.touched_memos.contains(key) || frame.retained_scopes.contains(&key.0)
            });
            state.refs.retain(|key, _| {
                frame.touched_refs.contains(key) || frame.retained_scopes.contains(&key.0)
            });
            state
                .retained
                .retain(|key, _| frame.retained_keys.contains(key));
            let mut removed = Vec::new();
            state.effects.retain(|key, effect| {
                if frame.touched_effects.contains(key) || frame.retained_scopes.contains(&key.0) {
                    return true;
                }
                removed.extend(effect.cleanup.take());
                false
            });
            (frame, removed)
        };
        for cleanup in removed {
            cleanup();
        }
        for PendingEffect {
            slot,
            dependencies,
            setup,
        } in frame.effects
        {
            let previous = self
                .windows
                .borrow_mut()
                .get_mut(&window)
                .and_then(|state| state.effects.remove(&slot));
            if let Some(cleanup) = previous.and_then(|old| old.cleanup) {
                cleanup();
            }
            let cleanup = setup(commands);
            self.windows
                .borrow_mut()
                .entry(window)
                .or_default()
                .effects
                .insert(
                    slot,
                    RunningEffect {
                        dependencies,
                        cleanup,
                    },
                );
        }
    }

    pub(crate) fn unmount(&self, window: u64) {
        let removed = self.windows.borrow_mut().remove(&window);
        if let Some(state) = removed {
            clear(state);
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        for state in core::mem::take(self.windows.get_mut()).into_values() {
            clear(state);
        }
    }
}

fn clear(state: Window) {
    for cleanup in state
        .effects
        .into_values()
        .filter_map(|effect| effect.cleanup)
    {
        cleanup();
    }
}
