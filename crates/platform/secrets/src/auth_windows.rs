use super::{Error, Method, Policy, mpsc::Sender};
use std::{
    ffi::c_void,
    ptr::{NonNull, null_mut},
    thread,
    time::{Duration, Instant},
};

type Raw = *mut c_void;
type Output = *mut Raw;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const STATICS: Guid = Guid(
    0xaf4f3f91,
    0x564c,
    0x4ddc,
    [0xb8, 0xb5, 0x97, 0x34, 0x47, 0x62, 0x7c, 0x65],
);
const INTEROP: Guid = Guid(
    0x39e050c3,
    0x4e74,
    0x441a,
    [0x8d, 0xc0, 0xb8, 0x11, 0x04, 0xdf, 0x94, 0x9c],
);
const ASYNC_INFO: Guid = Guid(0x36, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
// IAsyncOperation<UserConsentVerificationResult>, parameterized WinRT IID.
const VERIFICATION: Guid = Guid(
    0xfd596ffd,
    0x2318,
    0x558f,
    [0x9d, 0xbe, 0xd2, 0x1d, 0xf4, 0x37, 0x64, 0xa5],
);

#[link(name = "combase")]
unsafe extern "system" {
    fn RoInitialize(mode: u32) -> i32;
    fn RoUninitialize();
    fn RoGetActivationFactory(class: Raw, interface: *const Guid, result: Output) -> i32;
    fn WindowsCreateString(text: *const u16, len: u32, result: Output) -> i32;
    fn WindowsDeleteString(value: Raw) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetActiveWindow() -> Raw;
}

pub(super) fn availability(policy: Policy) -> Result<Method, Error> {
    supports(policy)?;
    // Run in MTA independently of the UI thread's apartment.
    thread::spawn(|| {
        let _apartment = Apartment::start()?;
        let factory = factory(&STATICS)?;
        let mut operation = null_mut();
        let check: unsafe extern "system" fn(Raw, Output) -> i32 = unsafe { factory.slot(6) };
        status(unsafe { check(factory.raw(), &mut operation) })?;
        match wait(Object::new(operation)?)? {
            0 => Ok(Method::WindowsHello),
            2 => Err(Error::NotEnrolled),
            4 => Err(Error::Busy),
            _ => Err(Error::Unsupported),
        }
    })
    .join()
    .unwrap_or(Err(Error::Cancelled))
}

pub(super) fn authenticate(
    reason: &str,
    policy: Policy,
    sender: Sender<Result<(), Error>>,
) -> Result<(), Error> {
    supports(policy)?;
    let window = unsafe { GetActiveWindow() } as usize;
    if window == 0 {
        return Err(Error::Unsupported);
    }
    let reason = reason.to_owned();
    thread::Builder::new()
        .name("ffcrate-windows-hello".into())
        .spawn(move || {
            let result = verify(window, &reason);
            let _ = sender.send(result);
        })
        .map_err(|_| Error::Busy)?;
    Ok(())
}

fn supports(policy: Policy) -> Result<(), Error> {
    if policy != Policy::DeviceOwner {
        Err(Error::Unsupported)
    } else {
        Ok(())
    }
}

fn verify(window: usize, reason: &str) -> Result<(), Error> {
    let _apartment = Apartment::start()?;
    let factory = factory(&INTEROP)?;
    let reason = HString::new(reason)?;
    let request: unsafe extern "system" fn(Raw, Raw, Raw, *const Guid, Output) -> i32 =
        unsafe { factory.slot(6) };
    let mut operation = null_mut();
    status(unsafe {
        request(
            factory.raw(),
            window as Raw,
            reason.0,
            &VERIFICATION,
            &mut operation,
        )
    })?;
    match wait(Object::new(operation)?)? {
        0 => Ok(()),
        2 => Err(Error::NotEnrolled),
        4 => Err(Error::Busy),
        5 => Err(Error::LockedOut),
        6 => Err(Error::Cancelled),
        _ => Err(Error::Unsupported),
    }
}

fn wait(operation: Object) -> Result<i32, Error> {
    let info = operation.query(&ASYNC_INFO)?;
    let get_status: unsafe extern "system" fn(Raw, *mut i32) -> i32 = unsafe { info.slot(7) };
    let started = Instant::now();
    loop {
        let mut state = 0;
        status(unsafe { get_status(info.raw(), &mut state) })?;
        if state == 2 {
            return Err(Error::Cancelled);
        }
        if state != 0 {
            let result: unsafe extern "system" fn(Raw, *mut i32) -> i32 =
                unsafe { operation.slot(8) };
            let mut value = 0;
            status(unsafe { result(operation.raw(), &mut value) })?;
            return Ok(value);
        }
        if started.elapsed() >= Duration::from_secs(180) {
            let cancel: unsafe extern "system" fn(Raw) -> i32 = unsafe { info.slot(9) };
            unsafe { cancel(info.raw()) };
            return Err(Error::Cancelled);
        }
        thread::sleep(Duration::from_millis(30));
    }
}

fn status(code: i32) -> Result<(), Error> {
    match code as u32 {
        0x8000_4002 | 0x8004_0154 | 0x8000_000f => Err(Error::Unsupported),
        _ if code < 0 => Err(Error::Platform(code)),
        _ => Ok(()),
    }
}

fn factory(interface: &Guid) -> Result<Object, Error> {
    let name = HString::new("Windows.Security.Credentials.UI.UserConsentVerifier")?;
    let mut pointer = null_mut();
    status(unsafe { RoGetActivationFactory(name.0, interface, &mut pointer) })?;
    Object::new(pointer)
}

struct Apartment;

impl Apartment {
    fn start() -> Result<Self, Error> {
        status(unsafe { RoInitialize(1) })?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

struct HString(Raw);

impl HString {
    fn new(value: &str) -> Result<Self, Error> {
        let text: Vec<_> = value.encode_utf16().collect();
        let mut result = null_mut();
        status(unsafe { WindowsCreateString(text.as_ptr(), text.len() as u32, &mut result) })?;
        Ok(Self(result))
    }
}

impl Drop for HString {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

struct Object(NonNull<c_void>);

impl Object {
    fn new(raw: Raw) -> Result<Self, Error> {
        NonNull::new(raw).map(Self).ok_or(Error::Unsupported)
    }

    fn raw(&self) -> Raw {
        self.0.as_ptr()
    }

    fn query(&self, iid: &Guid) -> Result<Self, Error> {
        let call: unsafe extern "system" fn(Raw, *const Guid, Output) -> i32 =
            unsafe { self.slot(0) };
        let mut output = null_mut();
        status(unsafe { call(self.raw(), iid, &mut output) })?;
        Self::new(output)
    }

    // Each caller names the Windows ABI of the interface obtained from its exact IID.
    unsafe fn slot<T: Copy>(&self, index: usize) -> T {
        let table = unsafe { *self.raw().cast::<*const Raw>() };
        let address = unsafe { *table.add(index) };
        unsafe { std::mem::transmute_copy(&address) }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        let release: unsafe extern "system" fn(Raw) -> u32 = unsafe { self.slot(2) };
        unsafe { release(self.raw()) };
    }
}
