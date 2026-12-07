//! Optional functional components built on the same Scene API as explicit view and update methods.

use crate::{
    Action, ActionKind, GlobalId, Model, Node, Scene, View, WindowCommand, WorkletCommand,
};
use alloc::{
    format,
    rc::Rc,
    string::{String, ToString},
    vec::Vec,
};
use core::cell::RefCell;

mod interop;
mod runtime;
pub use interop::{Context, ContextKey, ContextSnapshot, ImperativeRef, StoreSignal};
pub use runtime::EffectCleanup;
pub(crate) use runtime::Runtime;

/// A value that can survive a debug scene replacement in the host's model.
/// Give application-specific implementations a schema name and version.
pub trait HookValue: Sized {
    const SCHEMA: &'static str;
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    const INSPECTOR_EDITABLE: bool = false;
    fn encode(&self) -> String;
    fn decode(value: &str) -> Option<Self>;
}

macro_rules! hook_values {
    ($($type:ty),+ $(,)?) => {$(impl HookValue for $type {
        const SCHEMA: &'static str = stringify!($type);
        #[cfg(debug_assertions)]
        const INSPECTOR_EDITABLE: bool = true;
        fn encode(&self) -> String { self.to_string() }
        fn decode(value: &str) -> Option<Self> { value.parse().ok() }
    })+
        #[cfg(debug_assertions)]
        pub(crate) fn decode_debug_edit(schema: &str, value: &str) -> Option<String> {
            match schema {
                $(stringify!($type) => <$type as HookValue>::decode(value).map(|value| value.encode()),)+
                _ => None,
            }
        }

        #[cfg(debug_assertions)]
        fn debug_snapshot<T: 'static>(value: &T) -> String {
            let erased = value as &dyn core::any::Any;
            $(if let Some(value) = erased.downcast_ref::<$type>() {
                return value.encode();
            })+
            if let Some(value) = erased.downcast_ref::<&'static str>() {
                return (*value).into();
            }
            core::any::type_name::<T>().into()
        }
    };
}
hook_values!(
    bool, u8, u16, u32, u64, usize, i8, i16, i32, i64, f32, f64, String
);

pub struct State<T> {
    slot: String,
    value: T,
}

impl<T: HookValue> State<T> {
    pub fn get(&self) -> &T {
        &self.value
    }

    fn load(model: &Model, slot: &str) -> Option<T> {
        let (schema, value) = model.get(slot).split_once('\0')?;
        (schema == T::SCHEMA).then(|| T::decode(value)).flatten()
    }

    pub fn set(&self, event: &mut HookEvent<'_>, value: T) {
        event
            .model
            .set(&self.slot, format!("{}\0{}", T::SCHEMA, value.encode()));
    }

    pub fn update(&self, event: &mut HookEvent<'_>, update: impl FnOnce(&T) -> T) {
        let latest = Self::load(event.model, &self.slot);
        self.set(event, update(latest.as_ref().unwrap_or(&self.value)));
    }
}

pub struct HookEvent<'a> {
    pub action: &'a Action,
    pub model: &'a mut Model,
    pub commands: &'a mut Vec<WindowCommand>,
}

pub struct Scope<'a> {
    key: u64,
    window: u64,
    mode: Mode<'a>,
    handled: bool,
    #[cfg(debug_assertions)]
    debug: RefCell<Option<crate::devtools::Component>>,
}

enum Mode<'a> {
    View(&'a Model),
    Update(HookEvent<'a>),
}

impl Scope<'_> {
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn render<F: FnOnce(&mut Scope<'_>) -> Node>(
        model: &Model,
        view: &View,
        key: u64,
        component: F,
    ) -> Node {
        model.1.enter_scope(key);
        let mut scope = Scope {
            key,
            window: view.window,
            mode: Mode::View(model),
            handled: false,
            #[cfg(debug_assertions)]
            debug: RefCell::new(Some(crate::devtools::Component::new(
                Some(key),
                crate::devtools::type_label::<F>().unwrap_or("Component"),
            ))),
        };
        let node = component(&mut scope);
        #[cfg(debug_assertions)]
        let node = {
            let mut node = node;
            if let Some(component) = scope.debug.into_inner() {
                node.push_component(component);
            }
            node
        };
        node
    }

    /// Keep the evaluated view and its hook lifecycle across placement changes.
    /// Reads of Model are tracked. Include external props and context values in
    /// `inputs` if they can change the result. Dispatch events with the same ID.
    pub fn render_retained<D: PartialEq + 'static>(
        model: &Model,
        view: &View,
        id: GlobalId,
        inputs: D,
        component: impl FnOnce(&mut Scope<'_>) -> Node,
    ) -> Node {
        model.1.retained(model, view.window, id.key(), inputs, || {
            Self::render(model, view, id.key(), component).global_id(id)
        })
    }

    pub fn dispatch(
        model: &mut Model,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
        key: u64,
        component: impl FnOnce(&mut Scope<'_>) -> Node,
    ) -> bool {
        let mut scope = Scope {
            key,
            window: action.window,
            mode: Mode::Update(HookEvent {
                action,
                model,
                commands,
            }),
            handled: false,
            #[cfg(debug_assertions)]
            debug: RefCell::new(None),
        };
        component(&mut scope);
        scope.handled
    }

    pub fn model(&self) -> &Model {
        match &self.mode {
            Mode::View(model) => model,
            Mode::Update(event) => event.model,
        }
    }

    pub fn window(&self) -> u64 {
        self.window
    }

    /// Read safe insets of this window. Only changes to this measurement invalidate the read.
    #[cfg(feature = "safe-area")]
    pub fn use_safe_area(&self) -> Option<crate::SafeArea> {
        self.model().safe_area(self.window)
    }

    /// Read the measured dimensions of this scope's window.
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    pub fn use_dimensions(&self) -> Option<crate::Dimensions> {
        self.model().dimensions(self.window)
    }

    /// Read the physical and display orientations of this scope's window.
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    pub fn use_orientation(&self) -> Option<crate::Orientation> {
        self.model().orientation(self.window)
    }

    /// Read dimensions and orientations from the same host revision.
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    pub fn use_viewport(&self) -> Option<crate::ViewportSnapshot> {
        self.model().viewport(self.window)
    }

    /// Evaluate a child with stable slots and the current providers and event.
    pub fn child(&mut self, name: &str, component: impl FnOnce(&mut Scope<'_>) -> Node) -> Node {
        self.child_at(self.action(name), component)
    }

    /// Evaluate a child whose hook slots belong to a window-wide identity.
    pub fn global_child(
        &mut self,
        id: GlobalId,
        component: impl FnOnce(&mut Scope<'_>) -> Node,
    ) -> Node {
        self.child_at(id.key(), component).global_id(id)
    }

    fn child_at(&mut self, key: u64, component: impl FnOnce(&mut Scope<'_>) -> Node) -> Node {
        match &mut self.mode {
            Mode::View(model) => Scope::render(
                model,
                &View {
                    window: self.window,
                    route: String::new(),
                },
                key,
                component,
            ),
            Mode::Update(event) => {
                self.handled |=
                    Scope::dispatch(event.model, event.action, event.commands, key, component);
                Node::spacer()
            }
        }
    }

    /// Evaluate a child that can propagate a typed suspension to its caller.
    pub fn try_child(
        &mut self,
        name: &str,
        component: impl FnOnce(&mut Scope<'_>) -> crate::RenderResult,
    ) -> crate::RenderResult {
        let mut pending = Ok(());
        let node = self.child(name, |child| match component(child) {
            Ok(node) => node,
            Err(suspension) => {
                pending = Err(suspension);
                Node::spacer()
            }
        });
        pending.map(|()| node)
    }

    /// Read a component's state slot from the window model.
    ///
    /// In `#[component]`, start with `let count = use_state(|| 0_u32)`. To keep
    /// the slot after a rename, use `let total = cx.use_state("count", || 0_u32)`.
    pub fn use_state<T: HookValue>(&self, name: &str, init: impl FnOnce() -> T) -> State<T> {
        let slot = format!("hooks:{}:{}:{name}", self.window, self.key);
        let value = State::<T>::load(self.model(), &slot).unwrap_or_else(init);
        #[cfg(debug_assertions)]
        self.record_hook(name, "State", || {
            let value = value.encode();
            let editable = (T::INSPECTOR_EDITABLE && crate::devtools::fits_editor(&value))
                .then(|| (slot.clone(), T::SCHEMA.into()));
            (value, editable)
        });
        State { slot, value }
    }

    /// Computes a value from the current state when the component is evaluated.
    pub fn use_derived<T>(&self, compute: impl FnOnce() -> T) -> T {
        #[cfg(debug_assertions)]
        self.record_value("", "Derived", || core::any::type_name::<T>().into());
        compute()
    }

    /// Cache a value until its dependencies compare unequal, or its owner unmounts.
    ///
    /// Start with `let result = use_memo(input, compute)` in `#[component]`. For
    /// a cache slot belonging to a row, use `cx.use_memo(&format!("row-{id}"), input, compute)`.
    pub fn use_memo<D: PartialEq + 'static, T: 'static>(
        &self,
        name: &str,
        dependencies: D,
        compute: impl FnOnce() -> T,
    ) -> Rc<T> {
        let value =
            self.model()
                .1
                .memo(self.window, (self.key, name.into()), dependencies, compute);
        #[cfg(debug_assertions)]
        self.record_value(name, "Memo", || debug_snapshot(value.as_ref()));
        value
    }

    /// Mutable component-local storage. Writing through the ref schedules no view update.
    ///
    /// Start with `let attempts = use_ref(|| 0_u32)` in `#[component]`. A helper
    /// can select a slot with `cx.use_ref(&format!("attempts-{id}"), || 0_u32)`.
    pub fn use_ref<T: 'static>(&self, name: &str, initial: impl FnOnce() -> T) -> Rc<RefCell<T>> {
        let reference = self.reference(name, initial);
        #[cfg(debug_assertions)]
        self.record_value(name, "Ref", || match reference.try_borrow() {
            Ok(value) => debug_snapshot(&*value),
            Err(_) => "Borrowed".into(),
        });
        reference
    }

    fn reference<T: 'static>(&self, name: &str, initial: impl FnOnce() -> T) -> Rc<RefCell<T>> {
        self.model()
            .1
            .reference(self.window, (self.key, name.into()), initial)
    }

    /// A handle for an interactive child. Attach it with `Node::reference`.
    ///
    /// Start with `let field = use_element_ref()` in `#[component]`. For a target
    /// in a loop, use `cx.use_element_ref(&format!("field-{id}"))`.
    pub fn use_element_ref(&self, name: &str) -> ElementRef {
        let reference = ElementRef {
            window: self.window,
            key: self.action(name),
        };
        #[cfg(debug_assertions)]
        self.record_value(name, "Element ref", || format!("Widget #{}", reference.key));
        reference
    }

    /// Run once after commit and again when dependencies change. Cleanup runs before
    /// resubscribing and on unmount. Use `()` for an effect tied to a mount.
    ///
    /// Start with `use_effect(dependencies, setup)` in `#[component]`. Give each
    /// repeated call in a helper a key with `cx.use_effect(&format!("watch-{id}"), dependencies, setup)`.
    pub fn use_effect<D: PartialEq + 'static>(
        &self,
        name: &str,
        dependencies: D,
        setup: impl FnOnce(&mut Vec<WindowCommand>) -> Option<EffectCleanup> + 'static,
    ) {
        #[cfg(debug_assertions)]
        self.record_value(name, "Effect", || debug_snapshot(&dependencies));
        self.effect(name, dependencies, setup);
    }

    fn effect<D: PartialEq + 'static>(
        &self,
        name: &str,
        dependencies: D,
        setup: impl FnOnce(&mut Vec<WindowCommand>) -> Option<EffectCleanup> + 'static,
    ) {
        if let Mode::View(model) = &self.mode {
            model
                .1
                .effect(self.window, (self.key, name.into()), dependencies, setup);
        }
    }

    #[doc(hidden)]
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn component_name(&self, name: &str) {
        #[cfg(debug_assertions)]
        if let Some(debug) = self.debug.borrow_mut().as_mut() {
            debug.name = name.into();
            debug.set_source(core::panic::Location::caller());
        }
        #[cfg(not(debug_assertions))]
        let _ = name;
    }

    /// Attach a lazily formatted value to a functional component in the inspector.
    ///
    /// Start with `use_debug_value(|| status.to_string())` in `#[component]`. Add
    /// an inspector label with `cx.use_debug_value("Connection", || status.to_string())`.
    pub fn use_debug_value(&self, name: &str, format: impl FnOnce() -> String) {
        #[cfg(debug_assertions)]
        self.record_value(name, "Debug value", format);
        #[cfg(not(debug_assertions))]
        let _ = (name, format);
    }

    #[cfg(debug_assertions)]
    fn record_value(&self, name: &str, kind: &str, format: impl FnOnce() -> String) {
        self.record_hook(name, kind, || (format(), None));
    }

    #[cfg(debug_assertions)]
    fn record_hook(
        &self,
        name: &str,
        kind: &str,
        format: impl FnOnce() -> (String, Option<(String, String)>),
    ) {
        if let Some(component) = self.debug.borrow_mut().as_mut()
            && component.values.len() < 32
        {
            let (value, slot) = format();
            let mut entry = crate::devtools::Value::new(name, kind, &value);
            if slot.is_some() {
                entry.value = value;
                entry.slot = slot;
            }
            component.values.push(entry);
        }
    }

    pub fn action(&self, name: &str) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in self.key.to_le_bytes().into_iter().chain(name.bytes()) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
        hash | (1 << 63)
    }

    /// Handle one or more action kinds under a single control ID.
    ///
    /// Start with `let edit = on(ActionKind::Change, handler)` in `#[component]`.
    /// Pass an array of kinds for one handler with multiple outcomes.
    pub fn on(
        &mut self,
        name: &str,
        kinds: impl AsRef<[ActionKind]>,
        handle: impl FnOnce(&mut HookEvent<'_>),
    ) -> u64 {
        let id = self.action(name);
        self.handle(id, |action| kinds.as_ref().contains(&action.kind), handle);
        id
    }

    /// Handle a press and return the action ID.
    ///
    /// Start with `let add = on_press(handler)` in `#[component]`. Use
    /// `cx.on_press("increment", handler)` when callers already rely on that key.
    pub fn on_press(&mut self, name: &str, handle: impl FnOnce(&mut HookEvent<'_>)) -> u64 {
        self.on(name, ActionKind::Press, handle)
    }

    fn handle(
        &mut self,
        id: u64,
        filter: impl FnOnce(&Action) -> bool,
        handle: impl FnOnce(&mut HookEvent<'_>),
    ) {
        match &mut self.mode {
            Mode::View(model) => model.1.observe_handler(id),
            Mode::Update(event) if event.action.id == id && filter(event.action) => {
                handle(event);
                self.handled = true;
            }
            Mode::Update(_) => {}
        }
    }

    /// A typed handle to a named thread with a host-registered Rust handler.
    ///
    /// Start with `let worker = use_worklet(PROGRAM)` in `#[component]`.
    /// Pass a diagnostic thread name with `cx.use_worklet("Order export", PROGRAM)`.
    pub fn use_worklet(&self, name: &str, program: u64) -> Worklet {
        #[cfg(debug_assertions)]
        self.record_value(name, "Worklet", || format!("Program #{program}"));
        Worklet {
            id: self.action(name),
            program,
            name: name.into(),
        }
    }

    pub fn on_worklet(&mut self, worklet: &Worklet, handle: impl FnOnce(&mut HookEvent<'_>)) {
        self.handle(
            worklet.id,
            |action| {
                matches!(
                    action.kind,
                    ActionKind::WorkletStarted
                        | ActionKind::WorkletProgress
                        | ActionKind::WorkletSucceeded
                        | ActionKind::WorkletFailed
                        | ActionKind::WorkletCancelled
                        | ActionKind::WorkletStopped
                )
            },
            handle,
        );
    }
}

/// Stable, window-scoped access to a child without passing native pointers across hosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementRef {
    window: u64,
    key: u64,
}

impl ElementRef {
    pub fn key(self) -> u64 {
        self.key
    }

    pub fn focus(self, commands: &mut Vec<WindowCommand>) {
        commands.push(WindowCommand::FocusWidget {
            window: self.window,
            target: self.key,
            select_all: false,
        });
    }

    /// Focus an editor and select its contents.
    pub fn select_all(self, commands: &mut Vec<WindowCommand>) {
        commands.push(WindowCommand::FocusWidget {
            window: self.window,
            target: self.key,
            select_all: true,
        });
    }
}

pub struct Worklet {
    id: u64,
    program: u64,
    name: String,
}

impl Worklet {
    pub fn spawn(&self, event: &mut HookEvent<'_>) {
        event
            .commands
            .push(WindowCommand::Worklet(WorkletCommand::Spawn {
                lane: self.id,
                program: self.program,
                name: self.name.clone(),
            }));
    }

    pub fn run(&self, event: &mut HookEvent<'_>, value: impl Into<String>) {
        event
            .commands
            .push(WindowCommand::Worklet(WorkletCommand::Run {
                lane: self.id,
                input: value.into(),
            }));
    }

    pub fn cancel(&self, event: &mut HookEvent<'_>) {
        event
            .commands
            .push(WindowCommand::Worklet(WorkletCommand::Cancel(self.id)));
    }

    pub fn stop(&self, event: &mut HookEvent<'_>) {
        event
            .commands
            .push(WindowCommand::Worklet(WorkletCommand::Stop(self.id)));
    }
}

/// A Scene for an application whose main view is a functional component.
pub struct ComponentScene<F> {
    key: u64,
    component: F,
}

impl<F: Fn(&mut Scope<'_>) -> Node> ComponentScene<F> {
    pub fn new(key: u64, component: F) -> Self {
        Self { key, component }
    }
}

impl<F: Fn(&mut Scope<'_>) -> Node> Scene for ComponentScene<F> {
    fn view(&self, model: &Model, view: &View) -> Node {
        Scope::render(model, view, self.key, &self.component)
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        Scope::dispatch(model, action, commands, self.key, &self.component);
    }
}
