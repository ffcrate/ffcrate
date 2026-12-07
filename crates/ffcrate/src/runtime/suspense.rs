use alloc::rc::Rc;
use core::{cell::RefCell, fmt};

use crate::{
    Model, Node, View,
    hooks::{Scope, StoreSignal},
};

/// A render result that can ask the nearest Suspense boundary to retry.
pub type RenderResult<T = Node> = Result<T, Suspension>;

/// A typed pending value. Any render helper can return it with `?`.
#[derive(Clone)]
pub struct Suspension(StoreSignal);

impl fmt::Debug for Suspension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Suspension")
            .field("ready", &self.is_ready())
            .finish()
    }
}

/// The producer's one-shot handle. It can cross threads with pointer atomics.
pub struct Resume(StoreSignal);

impl Suspension {
    pub fn pending() -> (Self, Resume) {
        let signal = StoreSignal::default();
        (Self(signal.clone()), Resume(signal))
    }

    pub fn is_ready(&self) -> bool {
        self.0.is_notified()
    }

    pub fn check(&self) -> RenderResult<()> {
        if self.is_ready() {
            Ok(())
        } else {
            Err(self.clone())
        }
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        self.0.same(&other.0)
    }
}

impl Resume {
    pub fn resume(self) {
        self.0.notify();
    }
}

/// A result owned by the UI thread. Use `Resource<Result<T, E>>` for fallible jobs.
pub struct Resource<T> {
    value: Rc<RefCell<Option<Rc<T>>>>,
    pending: Suspension,
}

impl<T> Clone for Resource<T> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            pending: self.pending.clone(),
        }
    }
}

pub struct Resolve<T> {
    value: Rc<RefCell<Option<Rc<T>>>>,
    resume: Resume,
}

impl<T> Resource<T> {
    pub fn pending() -> (Self, Resolve<T>) {
        let (pending, resume) = Suspension::pending();
        let value = Rc::default();
        let producer = Resolve {
            value: Rc::clone(&value),
            resume,
        };
        (Self { value, pending }, producer)
    }

    pub fn read(&self) -> RenderResult<Rc<T>> {
        self.value
            .borrow()
            .clone()
            .ok_or_else(|| self.pending.clone())
    }
}

impl<T> Resolve<T> {
    pub fn complete(self, value: T) {
        self.value.replace(Some(Rc::new(value)));
        self.resume.resume();
    }
}

/// Render a fallback while a resource is pending, then retry on the next host tick.
///
/// In `view!`, use `<Suspense fallback={...}>` inside a `#[component]`.
/// Read the resource inside the child so `resource.read()?` reaches the boundary.
pub struct Suspense;

impl Suspense {
    pub fn render(
        model: &Model,
        view: &View,
        fallback: impl FnOnce() -> Node,
        content: impl FnOnce() -> RenderResult,
    ) -> Node {
        model
            .1
            .suspense(view.window, content)
            .unwrap_or_else(fallback)
    }
}

impl Scope<'_> {
    /// A boundary for a functional subtree. Both closures are evaluated in this scope.
    pub fn suspense(
        &mut self,
        fallback: impl FnOnce(&mut Self) -> Node,
        content: impl FnOnce(&mut Self) -> RenderResult,
    ) -> Node {
        let runtime = self.model().1.clone();
        let window = self.window();
        runtime
            .suspense(window, || content(self))
            .unwrap_or_else(|| fallback(self))
    }
}
