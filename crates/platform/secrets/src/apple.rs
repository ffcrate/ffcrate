use super::{Error, Secrets};

#[repr(C)]
#[derive(Clone, Copy)]
struct Bytes {
    ptr: *const u8,
    len: usize,
}

impl From<&[u8]> for Bytes {
    fn from(bytes: &[u8]) -> Self {
        Self {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }
}

unsafe extern "C" {
    fn ff_secret_set(service: Bytes, key: Bytes, protection: u8, data: Bytes) -> i32;
    fn ff_secret_get(
        service: Bytes,
        key: Bytes,
        protection: u8,
        reason: Bytes,
        output: *mut u8,
        len: *mut usize,
    ) -> i32;
    fn ff_secret_remove(service: Bytes, key: Bytes, protection: u8) -> i32;
}

fn status(value: i32) -> Result<(), Error> {
    match value {
        0 => Ok(()),
        -128 => Err(Error::Cancelled),
        -34018 | -4 => Err(Error::Unsupported),
        -25302 => Err(Error::TooLarge),
        status => Err(Error::Platform(status)),
    }
}

pub(super) fn set(store: &Secrets, key: &str, value: &[u8]) -> Result<(), Error> {
    status(unsafe {
        ff_secret_set(
            store.service.as_bytes().into(),
            key.as_bytes().into(),
            store.protection as u8,
            value.into(),
        )
    })
}

pub(super) fn get(store: &Secrets, key: &str, reason: &str) -> Result<Option<Vec<u8>>, Error> {
    let mut output = Vec::<u8>::with_capacity(2560);
    let mut length = output.capacity();
    let code = unsafe {
        ff_secret_get(
            store.service.as_bytes().into(),
            key.as_bytes().into(),
            store.protection as u8,
            reason.as_bytes().into(),
            output.as_mut_ptr(),
            &mut length,
        )
    };
    if code == -25300 {
        return Ok(None);
    }
    status(code)?;
    if length > output.capacity() {
        return Err(Error::TooLarge);
    }
    unsafe { output.set_len(length) };
    Ok(Some(output))
}

pub(super) fn remove(store: &Secrets, key: &str) -> Result<bool, Error> {
    let code = unsafe {
        ff_secret_remove(
            store.service.as_bytes().into(),
            key.as_bytes().into(),
            store.protection as u8,
        )
    };
    if code == -25300 {
        return Ok(false);
    }
    status(code)?;
    Ok(true)
}
