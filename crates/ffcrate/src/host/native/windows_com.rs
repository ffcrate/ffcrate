//! Small ownership helpers for the Windows system ABI.
use std::{
    ffi::c_void,
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};

pub(super) type Raw = *mut c_void;
pub(super) type Result<T> = std::result::Result<T, i32>;
pub(super) type Get = unsafe extern "system" fn(Raw, *mut Raw) -> i32;
pub(super) type Call = unsafe extern "system" fn(Raw) -> i32;
pub(super) type Set = unsafe extern "system" fn(Raw, Raw) -> i32;

pub(super) const FAIL: i32 = 0x80004005_u32 as i32;
pub(super) const NO_INTERFACE: i32 = 0x80004002_u32 as i32;
pub(super) const IUNKNOWN: Guid = guid(0x00000000_0000_0000_c000_000000000046);
pub(super) const AGILE: Guid = guid(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

#[repr(C)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Guid(u32, u16, u16, [u8; 8]);

pub(super) const fn guid(value: u128) -> Guid {
    Guid(
        (value >> 96) as u32,
        (value >> 80) as u16,
        (value >> 64) as u16,
        (value as u64).to_be_bytes(),
    )
}

pub(super) fn check(code: i32) -> Result<()> {
    if code < 0 { Err(code) } else { Ok(()) }
}

pub(super) fn message(code: i32) -> String {
    format!("Windows system service returned 0x{:08x}", code as u32)
}

#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
    fn RoGetActivationFactory(name: Raw, iid: *const Guid, output: *mut Raw) -> i32;
    fn RoActivateInstance(name: Raw, output: *mut Raw) -> i32;
    fn WindowsCreateString(text: *const u16, length: u32, output: *mut Raw) -> i32;
    fn WindowsDeleteString(text: Raw) -> i32;
    fn WindowsGetStringRawBuffer(text: Raw, length: *mut u32) -> *const u16;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, reserved: Raw, flags: u32) -> Raw;
    fn GetProcAddress(module: Raw, name: *const u8) -> Raw;
    fn FreeLibrary(module: Raw) -> i32;
}

pub(super) struct SystemLibrary(Raw);
impl SystemLibrary {
    pub(super) fn open(name: &str) -> Result<Self> {
        let name: Vec<_> = name.encode_utf16().chain([0]).collect();
        let raw = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), 0x800) }; // LOAD_LIBRARY_SEARCH_SYSTEM32
        if raw.is_null() {
            Err(0x8007007e_u32 as i32)
        } else {
            Ok(Self(raw))
        }
    }

    pub(super) unsafe fn symbol<T: Copy>(&self, name: &std::ffi::CStr) -> Result<T> {
        let raw = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) };
        if raw.is_null() {
            Err(0x8007007f_u32 as i32)
        } else {
            Ok(unsafe { std::mem::transmute_copy(&raw) })
        }
    }
}
impl Drop for SystemLibrary {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0) };
    }
}

pub(super) struct Apartment;
impl Apartment {
    pub(super) fn new(mta: bool) -> Result<Self> {
        check(unsafe { RoInitialize(u32::from(mta)) })?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

pub(super) struct HString(pub(super) Raw);
impl HString {
    pub(super) fn new(text: &str) -> Result<Self> {
        let wide: Vec<_> = text.encode_utf16().collect();
        Self::read(|out| unsafe { WindowsCreateString(wide.as_ptr(), wide.len() as u32, out) })
    }

    pub(super) fn read(get: impl FnOnce(*mut Raw) -> i32) -> Result<Self> {
        let mut raw = null_mut();
        check(get(&mut raw))?;
        Ok(Self(raw))
    }

    pub(super) fn text(&self) -> String {
        let mut len = 0;
        let text = unsafe { WindowsGetStringRawBuffer(self.0, &mut len) };
        if len == 0 {
            String::new()
        } else {
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len as usize) })
        }
    }
}
impl Drop for HString {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

/// Each index and signature must match the interface negotiated at the call site.
pub(super) unsafe fn slot<T: Copy>(raw: Raw, index: usize) -> T {
    let table = unsafe { *raw.cast::<*const Raw>() };
    let function = unsafe { *table.add(index) };
    unsafe { std::mem::transmute_copy(&function) }
}

pub(super) struct Com(pub(super) Raw);
impl Com {
    pub(super) fn optional(call: impl FnOnce(*mut Raw) -> i32) -> Result<Option<Self>> {
        let mut raw = null_mut();
        check(call(&mut raw))?;
        Ok((!raw.is_null()).then(|| Self(raw)))
    }

    pub(super) fn new(call: impl FnOnce(*mut Raw) -> i32) -> Result<Self> {
        Self::optional(call)?.ok_or(FAIL)
    }

    pub(super) unsafe fn slot<T: Copy>(&self, index: usize) -> T {
        unsafe { slot(self.0, index) }
    }

    pub(super) fn factory(class: &str, iid: &Guid) -> Result<Self> {
        let class = HString::new(class)?;
        Self::new(|out| unsafe { RoGetActivationFactory(class.0, iid, out) })
    }

    pub(super) fn activate(class: &str, iid: &Guid) -> Result<Self> {
        let class = HString::new(class)?;
        Self::new(|out| unsafe { RoActivateInstance(class.0, out) })?.query(iid)
    }

    pub(super) fn query(&self, iid: &Guid) -> Result<Self> {
        type Query = unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32;
        Self::new(|out| unsafe { self.slot::<Query>(0)(self.0, iid, out) })
    }

    pub(super) unsafe fn get(&self, index: usize) -> Result<Self> {
        Self::new(|out| unsafe { self.slot::<Get>(index)(self.0, out) })
    }

    pub(super) unsafe fn string(&self, index: usize) -> Result<String> {
        HString::read(|out| unsafe { self.slot::<Get>(index)(self.0, out) })
            .map(|value| value.text())
    }

    pub(super) unsafe fn call(&self, index: usize) -> Result<()> {
        check(unsafe { self.slot::<Call>(index)(self.0) })
    }

    /// WinRT async results are waited for on an MTA, away from a running UI loop.
    pub(super) fn ready(&self) -> Result<()> {
        const ASYNC_INFO: Guid = guid(0x00000036_0000_0000_c000_000000000046);
        type GetNumber = unsafe extern "system" fn(Raw, *mut i32) -> i32;
        let info = self.query(&ASYNC_INFO)?;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let mut status = 0;
            check(unsafe { info.slot::<GetNumber>(7)(info.0, &mut status) })?;
            match status {
                1 => return Ok(()),
                2 => return Err(0x800704c7_u32 as i32),
                3 => {
                    let mut error = FAIL;
                    check(unsafe { info.slot::<GetNumber>(8)(info.0, &mut error) })?;
                    return Err(error);
                }
                _ if Instant::now() >= deadline => {
                    let _ = unsafe { info.call(9) };
                    return Err(0x800705b4_u32 as i32);
                }
                _ => thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    pub(super) fn result(&self) -> Result<Self> {
        self.ready()?;
        unsafe { self.get(8) }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        type Release = unsafe extern "system" fn(Raw) -> u32;
        unsafe { self.slot::<Release>(2)(self.0) };
    }
}
