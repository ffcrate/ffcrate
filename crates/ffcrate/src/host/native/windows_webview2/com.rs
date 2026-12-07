//! Minimal COM ownership and callbacks for the interfaces in Microsoft's WebView2 SDK.

use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::{NonNull, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};

pub(super) type Raw = *mut c_void;
pub(super) type HResult = i32;
pub(super) const OK: HResult = 0;
pub(super) const FAIL: HResult = 0x8000_4005_u32 as i32;
type Query = unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> HResult;
type Reference = unsafe extern "system" fn(Raw) -> u32;

#[derive(PartialEq, Eq)]
#[repr(C)]
pub(super) struct Guid(u32, u16, u16, [u8; 8]);

impl Guid {
    pub(super) const fn new(value: u128) -> Self {
        Self(
            (value >> 96) as u32,
            (value >> 80) as u16,
            (value >> 64) as u16,
            (value as u64).to_be_bytes(),
        )
    }
}

const UNKNOWN: Guid = Guid::new(0x00000000_0000_0000_c000_000000000046);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: Raw);
}

pub(super) struct Com(NonNull<c_void>);

impl Com {
    /// Take ownership of an out-parameter COM reference.
    pub(super) unsafe fn owned(raw: Raw) -> Option<Self> {
        NonNull::new(raw).map(Self)
    }

    /// Retain an interface supplied by a COM callback for the duration of the call.
    pub(super) unsafe fn retain(raw: Raw) -> Option<Self> {
        let value = unsafe { Self::owned(raw)? };
        unsafe { value.method::<Reference>(1)(value.raw()) };
        Some(value)
    }

    pub(super) fn raw(&self) -> Raw {
        self.0.as_ptr()
    }

    /// The caller supplies the slot and signature for this exact SDK interface.
    pub(super) unsafe fn method<F: Copy>(&self, slot: usize) -> F {
        let vtable = unsafe { *self.raw().cast::<*const Raw>() };
        unsafe { std::mem::transmute_copy(&vtable.add(slot).read()) }
    }

    pub(super) fn query(&self, id: &Guid) -> Option<Self> {
        let mut result = null_mut();
        let status = unsafe { self.method::<Query>(0)(self.raw(), id, &mut result) };
        (status >= 0)
            .then(|| unsafe { Self::owned(result) })
            .flatten()
    }

    pub(super) unsafe fn interface(&self, slot: usize) -> Option<Self> {
        type Get = unsafe extern "system" fn(Raw, *mut Raw) -> HResult;
        let mut result = null_mut();
        let status = unsafe { self.method::<Get>(slot)(self.raw(), &mut result) };
        (status >= 0)
            .then(|| unsafe { Self::owned(result) })
            .flatten()
    }

    pub(super) unsafe fn boolean(&self, slot: usize) -> bool {
        type Get = unsafe extern "system" fn(Raw, *mut i32) -> HResult;
        let mut result = 0;
        (unsafe { self.method::<Get>(slot)(self.raw(), &mut result) } >= 0) && result != 0
    }

    pub(super) unsafe fn number(&self, slot: usize, value: i32) -> HResult {
        type Set = unsafe extern "system" fn(Raw, i32) -> HResult;
        unsafe { self.method::<Set>(slot)(self.raw(), value) }
    }

    pub(super) unsafe fn call(&self, slot: usize) -> HResult {
        type Call = unsafe extern "system" fn(Raw) -> HResult;
        unsafe { self.method::<Call>(slot)(self.raw()) }
    }

    pub(super) unsafe fn string(&self, slot: usize, limit: usize) -> Option<String> {
        type Get = unsafe extern "system" fn(Raw, *mut *mut u16) -> HResult;
        let mut value = null_mut();
        let status = unsafe { self.method::<Get>(slot)(self.raw(), &mut value) };
        if value.is_null() {
            return None;
        }
        let result = (status >= 0)
            .then(|| {
                let len = (0..=limit).find(|&at| unsafe { *value.add(at) } == 0)?;
                String::from_utf16(unsafe { std::slice::from_raw_parts(value, len) }).ok()
            })
            .flatten();
        unsafe { CoTaskMemFree(value.cast()) };
        result.filter(|text| text.len() <= limit)
    }

    pub(super) unsafe fn set_string(&self, slot: usize, value: &str) -> HResult {
        type Set = unsafe extern "system" fn(Raw, *const u16) -> HResult;
        let value = super::super::wide(value);
        unsafe { self.method::<Set>(slot)(self.raw(), value.as_ptr()) }
    }

    pub(super) unsafe fn subscribe(&self, slot: usize, callback: Com) -> bool {
        type Subscribe = unsafe extern "system" fn(Raw, Raw, *mut i64) -> HResult;
        // WebView2 releases all registered handlers when its controller closes.
        unsafe { self.method::<Subscribe>(slot)(self.raw(), callback.raw(), &mut 0) >= 0 }
    }
}

impl Clone for Com {
    fn clone(&self) -> Self {
        unsafe { Self::retain(self.raw()) }.unwrap()
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { self.method::<Reference>(2)(self.raw()) };
    }
}

// The first argument of Invoke is an HRESULT for async completions and an
// interface pointer for events. They need separate vtable signatures on Win32.
#[repr(C)]
struct Handler<A: 'static> {
    table: &'static HandlerTable<A>,
    references: AtomicU32,
    iid: Guid,
    invoke: Box<dyn Fn(A, Raw)>,
}

#[repr(C)]
struct HandlerTable<A: 'static> {
    query: unsafe extern "system" fn(*mut Handler<A>, *const Guid, *mut Raw) -> HResult,
    add_ref: unsafe extern "system" fn(*mut Handler<A>) -> u32,
    release: unsafe extern "system" fn(*mut Handler<A>) -> u32,
    invoke: unsafe extern "system" fn(*mut Handler<A>, A, Raw) -> HResult,
}

impl<A: 'static> Handler<A> {
    const TABLE: HandlerTable<A> = HandlerTable {
        query: Self::query,
        add_ref: Self::add_ref,
        release: Self::release,
        invoke: Self::run,
    };

    unsafe extern "system" fn query(this: *mut Self, id: *const Guid, out: *mut Raw) -> HResult {
        if out.is_null() || id.is_null() {
            return 0x8000_4003_u32 as i32; // E_POINTER
        }
        unsafe { out.write(null_mut()) };
        if unsafe { *id == UNKNOWN || *id == (*this).iid } {
            unsafe {
                Self::add_ref(this);
                out.write(this.cast());
            }
            return OK;
        }
        0x8000_4002_u32 as i32 // E_NOINTERFACE
    }

    unsafe extern "system" fn add_ref(this: *mut Self) -> u32 {
        unsafe { (*this).references.fetch_add(1, Ordering::Relaxed) + 1 }
    }

    unsafe extern "system" fn release(this: *mut Self) -> u32 {
        let count = unsafe { (*this).references.fetch_sub(1, Ordering::AcqRel) - 1 };
        if count == 0 {
            drop(unsafe { Box::from_raw(this) });
        }
        count
    }

    unsafe extern "system" fn run(this: *mut Self, result_or_sender: A, value: Raw) -> HResult {
        // An event can lead to closing the view and releasing the registered handler.
        unsafe { Self::add_ref(this) };
        let result = catch_unwind(AssertUnwindSafe(|| unsafe {
            ((*this).invoke)(result_or_sender, value);
        }));
        unsafe { Self::release(this) };
        if result.is_ok() { OK } else { FAIL }
    }
}

pub(super) fn handler<A: 'static>(iid: Guid, invoke: impl Fn(A, Raw) + 'static) -> Com {
    let handler = Box::new(Handler {
        table: &Handler::<A>::TABLE,
        references: AtomicU32::new(1),
        iid,
        invoke: Box::new(invoke),
    });
    unsafe { Com::owned(Box::into_raw(handler).cast()).unwrap() }
}
