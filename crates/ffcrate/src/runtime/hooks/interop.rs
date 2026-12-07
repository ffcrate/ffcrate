use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::{
    any::{Any, TypeId},
    cell::RefCell,
};

#[cfg(not(target_has_atomic = "ptr"))]
use core::cell::Cell;
#[cfg(target_has_atomic = "ptr")]
use {
    alloc::sync::Arc,
    core::sync::atomic::{AtomicBool, Ordering},
};

#[cfg(debug_assertions)]
use super::debug_snapshot;
use super::{EffectCleanup, Mode, Scope};
use crate::{MissingService, Services};

const SERVICE_SCOPE: &str = "\0ffcrate.services";

/// A named, typed value scoped to a provider's descendants in a window.
pub struct Context<T> {
    key: &'static str,
    fallback: fn() -> T,
}

impl<T> Context<T> {
    pub const fn new(key: &'static str, fallback: fn() -> T) -> Self {
        Self { key, fallback }
    }

    pub fn key(&self) -> ContextKey
    where
        T: 'static,
    {
        ContextKey(self.key, TypeId::of::<T>())
    }
}

/// Identifies a provider by its name and value type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextKey(pub(super) &'static str, pub(super) TypeId);

/// Shared provider values captured from one logical parent in the current window.
#[derive(Clone, Default)]
pub struct ContextSnapshot {
    pub(super) window: u64,
    pub(super) entries: Vec<(&'static str, Rc<dyn Any>)>,
}

impl ContextSnapshot {
    /// Forward a selected set of providers. Use the full snapshot to include scoped services.
    pub fn only(mut self, keys: &[ContextKey]) -> Self {
        self.entries
            .retain(|(name, value)| keys.contains(&ContextKey(name, value.as_ref().type_id())));
        self
    }
}

/// A typed handle to operations a child publishes when it commits.
pub struct ImperativeRef<T>(Rc<RefCell<Option<Rc<T>>>>);

impl<T> Clone for ImperativeRef<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for ImperativeRef<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T> PartialEq for ImperativeRef<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> ImperativeRef<T> {
    pub fn current(&self) -> Option<Rc<T>> {
        self.0.borrow().clone()
    }
}

/// Coalesces notifications from a store until the next host tick.
/// This can cross threads on targets with pointer-width atomics.
#[derive(Clone, Default)]
pub struct StoreSignal(
    #[cfg(target_has_atomic = "ptr")] Arc<AtomicBool>,
    #[cfg(not(target_has_atomic = "ptr"))] Rc<Cell<bool>>,
);

impl StoreSignal {
    pub fn notify(&self) {
        #[cfg(target_has_atomic = "ptr")]
        self.0.store(true, Ordering::Release);
        #[cfg(not(target_has_atomic = "ptr"))]
        self.0.set(true);
    }

    pub(super) fn take(&self) -> bool {
        #[cfg(target_has_atomic = "ptr")]
        let dirty = self.0.swap(false, Ordering::AcqRel);
        #[cfg(not(target_has_atomic = "ptr"))]
        let dirty = self.0.replace(false);
        dirty
    }

    pub(crate) fn is_notified(&self) -> bool {
        #[cfg(target_has_atomic = "ptr")]
        let ready = self.0.load(Ordering::Acquire);
        #[cfg(not(target_has_atomic = "ptr"))]
        let ready = self.0.get();
        ready
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        #[cfg(target_has_atomic = "ptr")]
        let equal = Arc::ptr_eq(&self.0, &other.0);
        #[cfg(not(target_has_atomic = "ptr"))]
        let equal = Rc::ptr_eq(&self.0, &other.0);
        equal
    }
}

impl Scope<'_> {
    /// Capture the current lexical providers, including any scoped services.
    pub fn capture_contexts(&self) -> ContextSnapshot {
        self.model().1.capture_contexts(self.window)
    }

    /// Evaluate deferred content with its source providers. Inner providers can override them.
    pub fn with_contexts<R>(
        &mut self,
        snapshot: &ContextSnapshot,
        descendants: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let runtime = self.model().1.clone();
        runtime.with_contexts(self.window, snapshot, || descendants(self))
    }

    /// Resolve a typed binding from the nearest service scope or the application.
    pub fn use_service<T: ?Sized + 'static>(&self) -> Result<Rc<T>, MissingService> {
        self.services().require()
    }

    pub fn services(&self) -> Services {
        let model = self.model();
        model
            .1
            .context::<Services>(self.window, SERVICE_SCOPE)
            .map_or_else(|| model.services().clone(), |services| (*services).clone())
    }

    /// Evaluate descendants with local overrides. Use the same composition in dispatch.
    pub fn provide_services<R>(
        &mut self,
        configure: impl FnOnce(&mut Services),
        descendants: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let mut services = self.services().scope();
        configure(&mut services);
        let runtime = self.model().1.clone();
        runtime.provide(self.window, SERVICE_SCOPE, services, || descendants(self))
    }

    /// Evaluate a subtree under a provider. Use the same path in render and dispatch.
    pub fn provide_context<T: 'static, R>(
        &mut self,
        context: &Context<T>,
        value: T,
        descendants: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let runtime = self.model().1.clone();
        runtime.provide(self.window, context.key, value, || descendants(self))
    }

    pub fn use_context<T: 'static>(&self, context: &Context<T>) -> Rc<T> {
        let value = self
            .model()
            .1
            .context(self.window, context.key)
            .unwrap_or_else(|| Rc::new((context.fallback)()));
        #[cfg(debug_assertions)]
        self.record_value(context.key, "Context", || debug_snapshot(value.as_ref()));
        value
    }

    /// Create a typed reference to a child component's operations.
    ///
    /// Start with `let editor = use_imperative_ref::<EditorCommands>()` in
    /// `#[component]`. Use `cx.use_imperative_ref::<EditorCommands>("title-editor")`
    /// to select the slot in an ordinary helper.
    pub fn use_imperative_ref<T: 'static>(&self, name: &str) -> ImperativeRef<T> {
        let handle = self
            .reference(name, ImperativeRef::<T>::default)
            .borrow()
            .clone();
        #[cfg(debug_assertions)]
        self.record_value(name, "Imperative ref", || {
            if handle.current().is_some() {
                "Attached"
            } else {
                "Empty"
            }
            .into()
        });
        handle
    }

    /// Publish a handle after commit and clear it on unmount or dependency changes.
    ///
    /// Start with `use_imperative_handle(output, dependencies, create)` in
    /// `#[component]`. A helper can choose the effect slot with
    /// `cx.use_imperative_handle("editor-commands", output, dependencies, create)`.
    pub fn use_imperative_handle<D: PartialEq + 'static, T: 'static>(
        &self,
        name: &str,
        output: &ImperativeRef<T>,
        dependencies: D,
        create: impl FnOnce() -> T + 'static,
    ) {
        #[cfg(debug_assertions)]
        self.record_value(name, "Imperative handle", || {
            core::any::type_name::<T>().into()
        });
        let output = output.clone();
        self.effect(name, (output.clone(), dependencies), move |_| {
            let value = Rc::new(create());
            output.0.replace(Some(value.clone()));
            Some(Box::new(move || {
                let mut current = output.0.borrow_mut();
                if current
                    .as_ref()
                    .is_some_and(|mounted| Rc::ptr_eq(mounted, &value))
                {
                    *current = None;
                }
            }))
        });
    }

    /// Read an external store and subscribe after commit. `identity` changes when the
    /// store or subscription changes. The server snapshot is used for render-only SSR.
    ///
    /// Start with `let value = use_sync_external_store(identity, subscribe, snapshot, server_snapshot)`
    /// in `#[component]`. A helper can choose the slot with
    /// `cx.use_sync_external_store("orders-feed", identity, subscribe, snapshot, server_snapshot)`.
    pub fn use_sync_external_store<K: PartialEq + 'static, T: Clone + PartialEq + 'static>(
        &self,
        name: &str,
        identity: K,
        subscribe: impl FnOnce(StoreSignal) -> EffectCleanup + 'static,
        get_snapshot: impl Fn() -> T + 'static,
        get_server_snapshot: impl FnOnce() -> T,
    ) -> T {
        if matches!(self.mode, Mode::Update(_)) {
            return get_snapshot();
        }
        let Some((signal, hydrate)) = self.model().1.store_signal(self.window) else {
            let snapshot = get_server_snapshot();
            #[cfg(debug_assertions)]
            self.record_value(name, "External store", || debug_snapshot(&snapshot));
            return snapshot;
        };
        let snapshot = if hydrate {
            get_server_snapshot()
        } else {
            get_snapshot()
        };
        let observed = snapshot.clone();
        self.effect(name, identity, move |_| {
            let cleanup = subscribe(signal.clone());
            // Catch writes between render and subscribing.
            if get_snapshot() != observed {
                signal.notify();
            }
            Some(cleanup)
        });
        #[cfg(debug_assertions)]
        self.record_value(name, "External store", || debug_snapshot(&snapshot));
        snapshot
    }
}
