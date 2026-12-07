//! UI Automation fragment for the Canvas HWND. Providers hold a copy of the
//! semantic tree because UIA may query it on a COM thread.
use super::{GetClientRect, Handle, PostMessageW, WinPoint, WinRect};
use crate::{AccessibleNode, AccessibleRole as Role, CheckState};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::c_void,
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

pub(super) const MESSAGE: u32 = 0x8055;
const UNAVAILABLE: i32 = 0x8004_0201_u32 as i32;
const NO_INTERFACE: i32 = 0x8000_4002_u32 as i32;
const INVALID: i32 = 0x8007_0057_u32 as i32;

struct Operation(u64, u32, String);
#[derive(Default)]
struct State {
    nodes: Vec<AccessibleNode>,
    actions: VecDeque<Operation>,
    scale: f32,
    closed: bool,
}
static WINDOWS: Mutex<BTreeMap<usize, Arc<Mutex<State>>>> = Mutex::new(BTreeMap::new());

fn state(hwnd: Handle) -> Arc<Mutex<State>> {
    WINDOWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(hwnd as usize)
        .or_insert_with(|| Arc::new(Mutex::new(State::default())))
        .clone()
}

pub(super) fn publish(hwnd: Handle, scale: f32, nodes: &[AccessibleNode]) {
    let shared = state(hwnd);
    let (structure, focus, values) = {
        let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
        let changed = state.nodes.len() != nodes.len()
            || state.nodes.iter().zip(nodes).any(|(before, after)| {
                before.id != after.id || before.parent != after.parent || before.role != after.role
            });
        let old_focus = state
            .nodes
            .iter()
            .find(|node| node.focused)
            .map(|node| node.id);
        let new_focus = nodes.iter().find(|node| node.focused).map(|node| node.id);
        let values = !changed
            && state.nodes.iter().zip(nodes).any(|(a, b)| {
                a.value != b.value
                    || a.name != b.name
                    || a.checked != b.checked
                    || a.enabled != b.enabled
            });
        state.scale = scale;
        if state.nodes != nodes {
            state.nodes = nodes.to_vec();
        }
        (
            changed,
            new_focus.filter(|key| Some(*key) != old_focus),
            values,
        )
    };
    if unsafe { UiaClientsAreListening() } == 0 {
        return;
    }
    if structure || values {
        raise(hwnd, &shared, 0, 20008);
    }
    if let Some(key) = focus {
        raise(hwnd, &shared, key, 20005);
    }
}

fn raise(hwnd: Handle, shared: &Arc<Mutex<State>>, key: u64, event: i32) {
    let root = Provider::create(hwnd, shared.clone(), key, Part::Simple);
    unsafe {
        UiaRaiseAutomationEvent(root, event);
        release(root);
    }
}

pub(super) fn close(hwnd: Handle) {
    let previous = WINDOWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(hwnd as usize));
    if let Some(shared) = previous {
        shared.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        unsafe {
            UiaReturnRawElementProvider(hwnd, 0, 0, null_mut());
        }
    }
}

pub(super) fn get_object(hwnd: Handle, wparam: usize, lparam: isize) -> isize {
    if lparam as i32 != -25 {
        return 0;
    }
    let root = Provider::create(hwnd, state(hwnd), 0, Part::Simple);
    unsafe {
        let result = UiaReturnRawElementProvider(hwnd, wparam, lparam, root);
        release(root);
        result
    }
}

pub(super) fn deliver(context: *mut c_void, window: u64, hwnd: Handle) {
    let operations = {
        let shared = state(hwnd);
        std::mem::take(&mut shared.lock().unwrap_or_else(|e| e.into_inner()).actions)
    };
    for Operation(key, action, value) in operations {
        super::super::accessibility::perform(context, window, key, action, &value);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const fn guid(value: u128) -> Guid {
    Guid(
        (value >> 96) as u32,
        (value >> 80) as u16,
        (value >> 64) as u16,
        (value as u64).to_be_bytes(),
    )
}
const UNKNOWN: Guid = guid(0x00000000_0000_0000_c000_000000000046);
const SIMPLE: Guid = guid(0xd6dd68d1_86fd_4332_8666_9abedea2d24c);
const FRAGMENT: Guid = guid(0xf7063da8_8359_439c_9297_bbc5299a7d87);
const ROOT: Guid = guid(0x620ce2a5_ab8f_40a9_86cb_de3c75599b58);
const INVOKE: Guid = guid(0x54fcb24b_e18e_47a2_b4d3_eccbe77599a2);
const VALUE: Guid = guid(0xc7935180_6fb3_4201_b174_7df73adbf64a);
const TOGGLE: Guid = guid(0x56d00bd0_c4f4_433c_a836_1a52a57e0892);

#[repr(C)]
struct Variant {
    tag: u16,
    reserved: [u16; 3],
    value: [usize; 2],
}
impl Variant {
    fn set(&mut self, tag: u16, data: usize) {
        *self = Self {
            tag,
            reserved: [0; 3],
            value: [data, 0],
        };
    }
    fn boolean(&mut self, value: bool) {
        self.set(11, if value { 0xffff } else { 0 });
    }
    fn integer(&mut self, value: i32) {
        self.set(3, value as u32 as usize);
    }
    fn text(&mut self, value: &str) {
        self.set(8, bstr(value) as usize);
    }
}
fn bstr(value: &str) -> *mut u16 {
    let wide: Vec<u16> = value.encode_utf16().collect();
    unsafe { SysAllocStringLen(wide.as_ptr(), wide.len() as u32) }
}
#[repr(C)]
#[derive(Default)]
struct UiaRect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

#[link(name = "uiautomationcore")]
unsafe extern "system" {
    fn UiaReturnRawElementProvider(
        hwnd: Handle,
        wparam: usize,
        lparam: isize,
        provider: *mut Interface,
    ) -> isize;
    fn UiaHostProviderFromHwnd(hwnd: Handle, provider: *mut *mut Interface) -> i32;
    fn UiaClientsAreListening() -> i32;
    fn UiaRaiseAutomationEvent(provider: *mut Interface, event: i32) -> i32;
}
#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SysAllocStringLen(data: *const u16, length: u32) -> *mut u16;
    fn SafeArrayCreateVector(kind: u16, lower: i32, count: u32) -> *mut c_void;
    fn SafeArrayPutElement(array: *mut c_void, index: *const i32, element: *const c_void) -> i32;
    fn SafeArrayDestroy(array: *mut c_void) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn ClientToScreen(hwnd: Handle, point: *mut WinPoint) -> i32;
}

#[repr(usize)]
#[derive(Clone, Copy)]
enum Part {
    Simple,
    Fragment,
    Root,
    Invoke,
    Value,
    Toggle,
}
#[repr(C)]
struct Interface {
    vtable: *const c_void,
    owner: *mut c_void,
}
struct Provider {
    refs: AtomicU32,
    hwnd: usize,
    state: Arc<Mutex<State>>,
    key: u64,
    parts: [Interface; 6],
}

impl Provider {
    fn create(hwnd: Handle, shared: Arc<Mutex<State>>, key: u64, part: Part) -> *mut Interface {
        let tables = [
            (&SIMPLE_TABLE as *const SimpleTable).cast(),
            (&FRAGMENT_TABLE as *const FragmentTable).cast(),
            (&ROOT_TABLE as *const RootTable).cast(),
            (&INVOKE_TABLE as *const InvokeTable).cast(),
            (&VALUE_TABLE as *const ValueTable).cast(),
            (&TOGGLE_TABLE as *const ToggleTable).cast(),
        ];
        let mut provider = Box::new(Self {
            refs: AtomicU32::new(1),
            hwnd: hwnd as usize,
            state: shared,
            key,
            parts: tables.map(|vtable| Interface {
                vtable,
                owner: null_mut(),
            }),
        });
        let address: *mut Self = &mut *provider;
        for item in &mut provider.parts {
            item.owner = address.cast();
        }
        let provider = Box::into_raw(provider);
        unsafe { &raw mut (*provider).parts[part as usize] }
    }
    fn make(&self, key: u64, part: Part) -> *mut Interface {
        Self::create(self.hwnd as Handle, self.state.clone(), key, part)
    }
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn node(&self) -> Option<AccessibleNode> {
        self.state()
            .nodes
            .iter()
            .find(|node| node.id == self.key)
            .cloned()
    }
    fn queue(&self, operation: u32, value: String) -> i32 {
        let mut state = self.state();
        if state.closed
            || !state
                .nodes
                .iter()
                .any(|node| node.id == self.key && node.enabled)
        {
            return UNAVAILABLE;
        }
        if state.actions.len() >= 128 {
            return INVALID;
        }
        state
            .actions
            .push_back(Operation(self.key, operation, value));
        if unsafe { PostMessageW(self.hwnd as Handle, MESSAGE, 0, 0) } == 0 {
            state.actions.pop_back();
            return UNAVAILABLE;
        }
        0
    }
}

fn owner<'a>(interface: *mut Interface) -> &'a Provider {
    unsafe { &*(*interface).owner.cast::<Provider>() }
}
fn out<T>(output: *mut T, value: T) -> i32 {
    if output.is_null() {
        return INVALID;
    }
    unsafe { output.write(value) };
    0
}

extern "system" fn query(
    interface: *mut Interface,
    id: *const Guid,
    output: *mut *mut Interface,
) -> i32 {
    if out(output, null_mut()) != 0 || id.is_null() {
        return INVALID;
    }
    let provider = owner(interface);
    let part = match unsafe { *id } {
        UNKNOWN | SIMPLE => Part::Simple,
        FRAGMENT => Part::Fragment,
        ROOT if provider.key == 0 => Part::Root,
        INVOKE if provider.node().is_some_and(|n| n.activatable) => Part::Invoke,
        VALUE
            if provider.node().is_some_and(|n| {
                matches!(n.role, Role::TextField | Role::TextArea | Role::Password)
            }) =>
        {
            Part::Value
        }
        TOGGLE if provider.node().is_some_and(|n| n.checked.is_some()) => Part::Toggle,
        _ => return NO_INTERFACE,
    };
    add_ref(interface);
    unsafe {
        out(
            output,
            &raw mut (*(*interface).owner.cast::<Provider>()).parts[part as usize],
        )
    }
}
extern "system" fn add_ref(interface: *mut Interface) -> u32 {
    owner(interface).refs.fetch_add(1, Ordering::Relaxed) + 1
}
extern "system" fn release(interface: *mut Interface) -> u32 {
    let count = owner(interface).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if count == 0 {
        unsafe {
            drop(Box::from_raw((*interface).owner.cast::<Provider>()));
        }
    }
    count
}

extern "system" fn options(_: *mut Interface, output: *mut i32) -> i32 {
    out(output, 0x02 | 0x10)
}
extern "system" fn pattern(
    interface: *mut Interface,
    pattern: i32,
    output: *mut *mut Interface,
) -> i32 {
    let id = match pattern {
        10000 => &INVOKE,
        10002 => &VALUE,
        10015 => &TOGGLE,
        _ => return out(output, null_mut()),
    };
    let result = query(interface, id, output);
    if result == NO_INTERFACE { 0 } else { result }
}
extern "system" fn host_provider(interface: *mut Interface, output: *mut *mut Interface) -> i32 {
    let provider = owner(interface);
    if provider.key == 0 && !provider.state().closed {
        unsafe { UiaHostProviderFromHwnd(provider.hwnd as Handle, output) }
    } else {
        out(output, null_mut())
    }
}
extern "system" fn property(interface: *mut Interface, id: i32, output: *mut Variant) -> i32 {
    if out(
        output,
        Variant {
            tag: 0,
            reserved: [0; 3],
            value: [0; 2],
        },
    ) != 0
    {
        return INVALID;
    }
    let variant = unsafe { &mut *output };
    let provider = owner(interface);
    if provider.key == 0 {
        if id == 30003 {
            variant.integer(50033);
        }
        return 0;
    }
    let Some(node) = provider.node() else {
        return UNAVAILABLE;
    };
    match id {
        30003 => variant.integer(match node.role {
            Role::Button => 50000,
            Role::CheckBox | Role::Switch => 50002,
            Role::ComboBox => 50003,
            Role::TextField | Role::TextArea | Role::Password => 50004,
            Role::Link => 50005,
            Role::Image => 50006,
            Role::ListItem => 50007,
            Role::List => 50008,
            Role::Progress => 50012,
            Role::Radio => 50013,
            Role::Tab => 50019,
            Role::Text | Role::Heading => 50020,
            Role::Table => 50036,
            Role::Row => 50029,
            Role::ColumnHeader => 50035,
            Role::Cell => 50029,
            Role::Dialog => 50032,
            _ => 50026,
        }),
        30005 => variant.text(&node.name),
        30008 => variant.boolean(node.focused),
        30009 => variant.boolean(node.focusable),
        30010 => variant.boolean(node.enabled),
        30011 => variant.text(&node.id.to_string()),
        30016 | 30017 => variant.boolean(true),
        30019 => variant.boolean(node.role == Role::Password),
        30022 => variant.boolean(!node.frame.visible()),
        30045 => variant.text(&node.value),
        30046 => variant.boolean(!node.editable),
        _ => {}
    }
    0
}

extern "system" fn navigate(
    interface: *mut Interface,
    direction: i32,
    output: *mut *mut Interface,
) -> i32 {
    let provider = owner(interface);
    let state = provider.state();
    if state.closed {
        return UNAVAILABLE;
    }
    let node = state.nodes.iter().find(|n| n.id == provider.key);
    let destination = match direction {
        0 => node.map(|n| n.parent),
        1 | 2 => node.and_then(|node| {
            let mut siblings = state.nodes.iter().filter(|n| n.parent == node.parent);
            if direction == 1 {
                siblings.find(|n| n.id == node.id)?;
                siblings.next().map(|n| n.id)
            } else {
                siblings
                    .take_while(|n| n.id != node.id)
                    .last()
                    .map(|n| n.id)
            }
        }),
        3 => state
            .nodes
            .iter()
            .find(|n| n.parent == provider.key)
            .map(|n| n.id),
        4 => state
            .nodes
            .iter()
            .rfind(|n| n.parent == provider.key)
            .map(|n| n.id),
        _ => None,
    };
    out(
        output,
        destination.map_or(null_mut(), |key| provider.make(key, Part::Fragment)),
    )
}
extern "system" fn runtime_id(interface: *mut Interface, output: *mut *mut c_void) -> i32 {
    if out(output, null_mut()) != 0 {
        return INVALID;
    }
    let key = owner(interface).key;
    if key == 0 {
        return 0;
    }
    let array = unsafe { SafeArrayCreateVector(3, 0, 3) };
    if array.is_null() {
        return 0x8007_000e_u32 as i32;
    }
    for (index, word) in [3_i32, key as i32, (key >> 32) as i32].iter().enumerate() {
        let status =
            unsafe { SafeArrayPutElement(array, &(index as i32), (word as *const i32).cast()) };
        if status != 0 {
            unsafe {
                SafeArrayDestroy(array);
            }
            return status;
        }
    }
    out(output, array)
}
extern "system" fn bounds(interface: *mut Interface, output: *mut UiaRect) -> i32 {
    let provider = owner(interface);
    let state = provider.state();
    let hwnd = provider.hwnd as Handle;
    if state.closed {
        return UNAVAILABLE;
    }
    let mut origin = WinPoint { x: 0, y: 0 };
    if unsafe { ClientToScreen(hwnd, &mut origin) } == 0 {
        return UNAVAILABLE;
    }
    let mut rect = UiaRect {
        left: f64::from(origin.x),
        top: f64::from(origin.y),
        ..UiaRect::default()
    };
    if provider.key == 0 {
        let mut native = WinRect {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(hwnd, &mut native) } == 0 {
            return UNAVAILABLE;
        }
        rect.width = f64::from(native.right - native.left);
        rect.height = f64::from(native.bottom - native.top);
    } else if let Some(node) = state.nodes.iter().find(|n| n.id == provider.key) {
        let scale = state.scale.max(0.01);
        rect.left += f64::from(node.frame.x * scale);
        rect.top += f64::from(node.frame.y * scale);
        rect.width = f64::from(node.frame.width * scale);
        rect.height = f64::from(node.frame.height * scale);
    } else {
        return UNAVAILABLE;
    }
    out(output, rect)
}
extern "system" fn embedded(_: *mut Interface, output: *mut *mut c_void) -> i32 {
    out(output, null_mut())
}
extern "system" fn set_focus(interface: *mut Interface) -> i32 {
    owner(interface).queue(1, String::new())
}
extern "system" fn root(interface: *mut Interface, output: *mut *mut Interface) -> i32 {
    out(output, owner(interface).make(0, Part::Root))
}
extern "system" fn from_point(
    interface: *mut Interface,
    x: f64,
    y: f64,
    output: *mut *mut Interface,
) -> i32 {
    let provider = owner(interface);
    let state = provider.state();
    let mut origin = WinPoint { x: 0, y: 0 };
    if state.closed || unsafe { ClientToScreen(provider.hwnd as Handle, &mut origin) } == 0 {
        return UNAVAILABLE;
    }
    let point = crate::Point::new(
        (x - f64::from(origin.x)) as f32 / state.scale.max(0.01),
        (y - f64::from(origin.y)) as f32 / state.scale.max(0.01),
    );
    let key = state
        .nodes
        .iter()
        .rfind(|node| node.frame.contains(point))
        .map_or(0, |n| n.id);
    out(output, provider.make(key, Part::Fragment))
}
extern "system" fn focus(interface: *mut Interface, output: *mut *mut Interface) -> i32 {
    let provider = owner(interface);
    let key = provider
        .state()
        .nodes
        .iter()
        .find(|node| node.focused)
        .map(|node| node.id);
    out(
        output,
        key.map_or(null_mut(), |key| provider.make(key, Part::Fragment)),
    )
}
extern "system" fn invoke(interface: *mut Interface) -> i32 {
    owner(interface).queue(2, String::new())
}
extern "system" fn value(interface: *mut Interface, output: *mut *mut u16) -> i32 {
    match owner(interface).node() {
        Some(node) => out(output, bstr(&node.value)),
        None => UNAVAILABLE,
    }
}
extern "system" fn readonly(interface: *mut Interface, output: *mut i32) -> i32 {
    match owner(interface).node() {
        Some(node) => out(output, i32::from(!node.editable)),
        None => UNAVAILABLE,
    }
}
extern "system" fn set_value(interface: *mut Interface, input: *const u16) -> i32 {
    if input.is_null() {
        return INVALID;
    }
    let Some(node) = owner(interface).node() else {
        return UNAVAILABLE;
    };
    if !node.editable {
        return INVALID;
    }
    let mut length = 0;
    while length < 16384 && unsafe { input.add(length).read() } != 0 {
        length += 1;
    }
    if length == 16384 {
        return INVALID;
    }
    let text = unsafe { std::slice::from_raw_parts(input, length) };
    owner(interface).queue(3, String::from_utf16_lossy(text))
}
extern "system" fn toggle_state(interface: *mut Interface, output: *mut i32) -> i32 {
    let Some(node) = owner(interface).node() else {
        return UNAVAILABLE;
    };
    out(
        output,
        match node.checked {
            Some(CheckState::Checked) => 1,
            Some(CheckState::Mixed) => 2,
            _ => 0,
        },
    )
}

type This = *mut Interface;
type Query = extern "system" fn(This, *const Guid, *mut *mut Interface) -> i32;
type Ref = extern "system" fn(This) -> u32;
type ProviderOut = extern "system" fn(This, *mut *mut Interface) -> i32;
type RawOut = extern "system" fn(This, *mut *mut c_void) -> i32;
type IntOut = extern "system" fn(This, *mut i32) -> i32;
type Activate = extern "system" fn(This) -> i32;
#[repr(C)]
struct UnknownTable(Query, Ref, Ref);
const BASE: UnknownTable = UnknownTable(query, add_ref, release);
#[repr(C)]
struct SimpleTable(
    UnknownTable,
    IntOut,
    extern "system" fn(This, i32, *mut *mut Interface) -> i32,
    extern "system" fn(This, i32, *mut Variant) -> i32,
    ProviderOut,
);
static SIMPLE_TABLE: SimpleTable = SimpleTable(BASE, options, pattern, property, host_provider);
#[repr(C)]
struct FragmentTable(
    UnknownTable,
    extern "system" fn(This, i32, *mut *mut Interface) -> i32,
    RawOut,
    extern "system" fn(This, *mut UiaRect) -> i32,
    RawOut,
    Activate,
    ProviderOut,
);
static FRAGMENT_TABLE: FragmentTable = FragmentTable(
    BASE, navigate, runtime_id, bounds, embedded, set_focus, root,
);
#[repr(C)]
struct RootTable(
    UnknownTable,
    extern "system" fn(This, f64, f64, *mut *mut Interface) -> i32,
    ProviderOut,
);
static ROOT_TABLE: RootTable = RootTable(BASE, from_point, focus);
#[repr(C)]
struct InvokeTable(UnknownTable, Activate);
static INVOKE_TABLE: InvokeTable = InvokeTable(BASE, invoke);
#[repr(C)]
struct ValueTable(
    UnknownTable,
    extern "system" fn(This, *const u16) -> i32,
    extern "system" fn(This, *mut *mut u16) -> i32,
    IntOut,
);
static VALUE_TABLE: ValueTable = ValueTable(BASE, set_value, value, readonly);
#[repr(C)]
struct ToggleTable(UnknownTable, Activate, IntOut);
static TOGGLE_TABLE: ToggleTable = ToggleTable(BASE, invoke, toggle_state);
