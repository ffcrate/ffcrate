use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub(super) struct Guid(u32, u16, u16, [u8; 8]);

const fn guid(value: u128) -> Guid {
    Guid(
        (value >> 96) as u32,
        (value >> 80) as u16,
        (value >> 64) as u16,
        (value as u64).to_be_bytes(),
    )
}

const UNKNOWN: Guid = guid(0x00000000_0000_0000_c000_000000000046);
const NOTIFY: Guid = guid(0xfee7c112_e776_42b5_9bbf_0048524e2bd5);
const FACTORY_CLASS: Guid = guid(0xb44392da_499b_446b_a4cb_005fead0e6d5);
const FACTORY: Guid = guid(0x4d645ace_26aa_4688_9be1_df3516990b93);
const ENGINE_EX: Guid = guid(0x83015ead_b1e6_40d0_a98a_37145ffe1ad1);
const CALLBACK: Guid = guid(0xc60381b8_83a4_41f8_a3d0_de05076849a9);
const PLAYBACK_WINDOW: Guid = guid(0xd988879b_67c9_4d92_baa7_6eadd446039d);
const MF_VERSION: u32 = 0x0002_0070;
const RPC_E_CHANGED_MODE: i32 = 0x80010106u32 as i32;

type Raw = *mut c_void;
type Call = unsafe extern "system" fn(Raw) -> i32;
type Flag = unsafe extern "system" fn(Raw, i32) -> i32;
type Number = unsafe extern "system" fn(Raw, f64) -> i32;
type ReadNumber = unsafe extern "system" fn(Raw) -> f64;
type CreateAttributes = unsafe extern "system" fn(*mut Raw, u32) -> i32;
type Shutdown = unsafe extern "system" fn() -> i32;

#[repr(C)]
struct IUnknown {
    query: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32,
    retain: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
}

// Slots follow the Windows SDK's IMFAttributes and IMFMediaEngine definitions.
#[repr(C)]
struct AttributesTable {
    base: IUnknown,
    before_u64: [usize; 19],
    set_u64: unsafe extern "system" fn(Raw, *const Guid, u64) -> i32,
    before_unknown: [usize; 4],
    set_unknown: unsafe extern "system" fn(Raw, *const Guid, Raw) -> i32,
}
#[repr(C)]
struct FactoryTable {
    base: IUnknown,
    create: unsafe extern "system" fn(Raw, u32, Raw, *mut Raw) -> i32,
}
#[repr(C)]
struct EngineTable {
    base: IUnknown,
    before_source: [usize; 3],
    set_source: unsafe extern "system" fn(Raw, Raw) -> i32,
    before_preload: [usize; 3],
    set_preload: Flag,
    get_buffered: unsafe extern "system" fn(Raw, *mut Raw) -> i32,
    load: Call,
    can_play_type: usize,
    ready_state: unsafe extern "system" fn(Raw) -> u16,
    is_seeking: usize,
    position: ReadNumber,
    seek: Number,
    start_time: usize,
    duration: ReadNumber,
    is_paused: Call,
    before_rate: [usize; 3],
    set_rate: Number,
    before_ended: [usize; 2],
    is_ended: Call,
    before_loop: [usize; 3],
    set_loop: Flag,
    play: Call,
    pause: Call,
    get_muted: usize,
    set_muted: Flag,
    get_volume: usize,
    set_volume: Number,
    before_size: [usize; 2],
    video_size: unsafe extern "system" fn(Raw, *mut u32, *mut u32) -> i32,
    aspect_ratio: usize,
    shutdown: Call,
    final_slots: [usize; 2],
}
#[repr(C)]
struct EngineExTable {
    base: EngineTable,
    before_update: [usize; 2],
    update_video:
        unsafe extern "system" fn(Raw, *const c_void, *const super::WinRect, *const u8) -> i32,
}
#[repr(C)]
struct TimeRangeTable {
    base: IUnknown,
    length: unsafe extern "system" fn(Raw) -> u32,
    start: usize,
    end: unsafe extern "system" fn(Raw, u32, *mut f64) -> i32,
}

struct Com(Raw);
impl Com {
    fn read(make: impl FnOnce(*mut Raw) -> i32) -> Result<Self, i32> {
        let mut raw = null_mut();
        let status = make(&mut raw);
        checked(status)?;
        if raw.is_null() {
            return Err(0x80004003u32 as i32);
        }
        Ok(Self(raw))
    }

    fn table<T>(&self) -> &T {
        unsafe { &**self.0.cast::<*const T>() }
    }

    fn query(&self, id: &Guid) -> Result<Self, i32> {
        Self::read(|output| unsafe { (self.table::<IUnknown>().query)(self.0, id, output) })
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { (self.table::<IUnknown>().release)(self.0) };
    }
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Raw, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: Raw,
        context: u32,
        id: *const Guid,
        result: *mut Raw,
    ) -> i32;
}
#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SysAllocStringLen(text: *const u16, len: u32) -> *mut u16;
    fn SysFreeString(text: *mut u16);
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, reserved: Raw, flags: u32) -> Raw;
    fn GetProcAddress(module: Raw, name: *const u8) -> Raw;
    fn FreeLibrary(module: Raw) -> i32;
}

pub(super) struct Foundation {
    module: Raw,
    com_initialized: bool,
    shutdown: Shutdown,
    create_attributes: CreateAttributes,
}

impl Foundation {
    pub(super) fn start() -> Option<Self> {
        unsafe {
            let module = LoadLibraryExW(super::wide("mfplat.dll").as_ptr(), null_mut(), 0x800);
            if module.is_null() {
                return None;
            }
            let start = GetProcAddress(module, c"MFStartup".as_ptr().cast());
            let shutdown = GetProcAddress(module, c"MFShutdown".as_ptr().cast());
            let create = GetProcAddress(module, c"MFCreateAttributes".as_ptr().cast());
            let mut apartment = None;
            if !start.is_null() && !shutdown.is_null() && !create.is_null() {
                let result = CoInitializeEx(null_mut(), 2);
                if result >= 0 || result == RPC_E_CHANGED_MODE {
                    apartment = Some(result >= 0);
                    let start: unsafe extern "system" fn(u32, u32) -> i32 =
                        std::mem::transmute(start);
                    if start(MF_VERSION, 0) >= 0 {
                        return Some(Self {
                            module,
                            com_initialized: result >= 0,
                            shutdown: std::mem::transmute::<Raw, Shutdown>(shutdown),
                            create_attributes: std::mem::transmute::<Raw, CreateAttributes>(create),
                        });
                    }
                }
            }
            if apartment == Some(true) {
                CoUninitialize();
            }
            FreeLibrary(module);
            None
        }
    }

    pub(super) fn engine(&self, owner: Raw, target: Option<Raw>) -> Result<Engine, i32> {
        unsafe {
            let attrs = Com::read(|out| (self.create_attributes)(out, 2))?;
            let notify = Notify::make(owner);
            let vtable = attrs.table::<AttributesTable>();
            checked((vtable.set_unknown)(attrs.0, &CALLBACK, notify.0))?;
            if let Some(window) = target {
                checked((vtable.set_u64)(
                    attrs.0,
                    &PLAYBACK_WINDOW,
                    window as usize as u64,
                ))?;
            }
            let factory =
                Com::read(|out| CoCreateInstance(&FACTORY_CLASS, null_mut(), 1, &FACTORY, out))?;
            let flags = if target.is_some() { 0 } else { 1 };
            let raw = Com::read(|out| {
                (factory.table::<FactoryTable>().create)(factory.0, flags, attrs.0, out)
            })?;
            let rendering = target.and_then(|_| raw.query(&ENGINE_EX).ok());
            Ok(Engine {
                raw,
                rendering,
                notify,
            })
        }
    }
}
impl Drop for Foundation {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            if self.com_initialized {
                CoUninitialize();
            }
            FreeLibrary(self.module);
        }
    }
}

pub(super) struct Engine {
    raw: Com,
    rendering: Option<Com>,
    notify: Com,
}
impl Engine {
    fn table(&self) -> &EngineTable {
        self.raw.table()
    }

    pub(super) fn source(&self, url: &str, looping: bool, muted: bool) -> Result<(), i32> {
        let encoded: Vec<_> = url.encode_utf16().collect();
        unsafe {
            checked((self.table().set_loop)(self.raw.0, i32::from(looping)))?;
            checked((self.table().set_muted)(self.raw.0, i32::from(muted)))?;
            checked((self.table().set_preload)(self.raw.0, 4))?; // MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC
            let value = SysAllocStringLen(encoded.as_ptr(), encoded.len() as u32);
            if value.is_null() {
                return Err(0x8007000eu32 as i32);
            }
            let result = (self.table().set_source)(self.raw.0, value.cast());
            SysFreeString(value);
            checked(result)?;
            checked((self.table().load)(self.raw.0))
        }
    }

    pub(super) fn ready(&self) -> bool {
        unsafe { (self.table().ready_state)(self.raw.0) >= 1 }
    }
    pub(super) fn paused(&self) -> bool {
        unsafe { (self.table().is_paused)(self.raw.0) != 0 }
    }
    pub(super) fn ended(&self) -> bool {
        unsafe { (self.table().is_ended)(self.raw.0) != 0 }
    }
    pub(super) fn failed(&self) -> bool {
        unsafe { &*self.notify.0.cast::<Notify>() }
            .failed
            .load(Ordering::Acquire)
    }
    pub(super) fn position(&self) -> f64 {
        unsafe { (self.table().position)(self.raw.0) }
    }
    pub(super) fn duration(&self) -> f64 {
        unsafe { (self.table().duration)(self.raw.0) }
    }
    pub(super) fn buffered(&self) -> Option<f64> {
        let range =
            Com::read(|out| unsafe { (self.table().get_buffered)(self.raw.0, out) }).ok()?;
        let vtable = range.table::<TimeRangeTable>();
        let last = unsafe { (vtable.length)(range.0) }.checked_sub(1)?;
        let mut end = 0.0;
        checked(unsafe { (vtable.end)(range.0, last, &mut end) }).ok()?;
        Some(end)
    }

    pub(super) fn play(&self, play: bool) -> Result<(), i32> {
        let table = self.table();
        let call = if play { table.play } else { table.pause };
        checked(unsafe { call(self.raw.0) })
    }

    pub(super) fn seek(&self, seconds: f64) -> Result<(), i32> {
        checked(unsafe { (self.table().seek)(self.raw.0, seconds) })
    }

    pub(super) fn set(&self, name: &str, value: &str) -> Option<Result<(), i32>> {
        let table = self.table();
        Some(checked(unsafe {
            match name {
                "loop" => (table.set_loop)(self.raw.0, i32::from(value == "1")),
                "mute" => (table.set_muted)(self.raw.0, i32::from(value == "1")),
                "volume" => (table.set_volume)(self.raw.0, bounded(value, 0.0, 1.0)?),
                "rate" => (table.set_rate)(self.raw.0, bounded(value, 0.25, 4.0)?),
                _ => return None,
            }
        }))
    }

    pub(super) fn resize(&self, width: i32, height: i32) {
        let Some(rendering) = &self.rendering else {
            return;
        };
        if width <= 0 || height <= 0 {
            return;
        }
        let mut video_width = 0;
        let mut video_height = 0;
        unsafe {
            (self.table().video_size)(self.raw.0, &mut video_width, &mut video_height);
            let frame = super::contain(width, height, video_width, video_height);
            let black = [0, 0, 0, 255];
            (rendering.table::<EngineExTable>().update_video)(
                rendering.0,
                std::ptr::null(),
                &frame,
                black.as_ptr(),
            );
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { (self.table().shutdown)(self.raw.0) };
    }
}

fn checked(result: i32) -> Result<(), i32> {
    if result < 0 { Err(result) } else { Ok(()) }
}

fn bounded(text: &str, min: f64, max: f64) -> Option<f64> {
    let number: f64 = text.parse().ok()?;
    number.is_finite().then(|| number.clamp(min, max))
}

#[repr(C)]
struct NotifyTable {
    base: IUnknown,
    event: unsafe extern "system" fn(Raw, u32, usize, u32) -> i32,
}
#[repr(C)]
struct Notify {
    table: &'static NotifyTable,
    refs: AtomicU32,
    failed: AtomicBool,
    owner: usize,
}
impl Notify {
    fn make(owner: Raw) -> Com {
        Com(Box::into_raw(Box::new(Self {
            table: &NOTIFICATION,
            refs: AtomicU32::new(1),
            failed: AtomicBool::new(false),
            owner: owner as usize,
        }))
        .cast())
    }
}
static NOTIFICATION: NotifyTable = NotifyTable {
    base: IUnknown {
        query,
        retain,
        release,
    },
    event,
};
unsafe extern "system" fn query(raw: Raw, id: *const Guid, out: *mut Raw) -> i32 {
    if out.is_null() {
        return 0x80004003u32 as i32;
    }
    unsafe {
        *out = null_mut();
    }
    if id.is_null() || unsafe { *id != UNKNOWN && *id != NOTIFY } {
        return 0x80004002u32 as i32;
    }
    unsafe {
        *out = raw;
        retain(raw);
    }
    0
}
unsafe extern "system" fn retain(raw: Raw) -> u32 {
    unsafe { &*raw.cast::<Notify>() }
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}
unsafe extern "system" fn release(raw: Raw) -> u32 {
    let remaining = unsafe { &*raw.cast::<Notify>() }
        .refs
        .fetch_sub(1, Ordering::AcqRel)
        - 1;
    if remaining == 0 {
        drop(unsafe { Box::from_raw(raw.cast::<Notify>()) });
    }
    remaining
}
unsafe extern "system" fn event(raw: Raw, event: u32, _: usize, _: u32) -> i32 {
    let notify = unsafe { &*raw.cast::<Notify>() };
    if event == 5 {
        notify.failed.store(true, Ordering::Release);
    } // MF_MEDIA_ENGINE_EVENT_ERROR
    // Error, metadata, can-play and format change may arrive on the media thread.
    if matches!(event, 5 | 10 | 14 | 1000) {
        unsafe {
            super::PostMessageW(notify.owner as Raw, super::MEDIA_CHANGED, 0, 0);
        }
    }
    0
}
