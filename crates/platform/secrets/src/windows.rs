use super::{Error, Protection, Secrets};
use std::{ffi::c_void, ptr::null_mut, slice};

#[repr(C)]
struct Credential {
    flags: u32,
    kind: u32,
    target: *mut u16,
    comment: *mut u16,
    written: [u32; 2],
    len: u32,
    blob: *mut u8,
    persist: u32,
    attributes: u32,
    attributes_pointer: *mut c_void,
    alias: *mut u16,
    username: *mut u16,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
    fn CredReadW(
        target: *const u16,
        kind: u32,
        flags: u32,
        credential: *mut *mut Credential,
    ) -> i32;
    fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
    fn CredFree(credential: *mut c_void);
}

fn target(store: &Secrets, key: &str) -> Result<Vec<u16>, Error> {
    if store.protection != Protection::Device {
        return Err(Error::Unsupported);
    }
    // Credential Manager compares target names case-insensitively. Hex encodes
    // distinct UTF-8 bytes using an alphabet with a single spelling.
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let encode = |byte: u8| {
        [
            u16::from(HEX[usize::from(byte >> 4)]),
            u16::from(HEX[usize::from(byte & 15)]),
        ]
    };
    Ok("ffcrate:v2:"
        .encode_utf16()
        .chain(store.service.bytes().flat_map(encode))
        .chain([u16::from(b':')])
        .chain(key.bytes().flat_map(encode))
        .chain([0])
        .collect())
}

fn legacy_target(store: &Secrets, key: &str) -> Vec<u16> {
    format!("{}:{}:{key}", store.service.len(), store.service)
        .encode_utf16()
        .chain([0])
        .collect()
}

fn failure() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(1)
}

pub(super) fn set(store: &Secrets, key: &str, value: &[u8]) -> Result<(), Error> {
    let mut target = target(store, key)?;
    let mut username: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let credential = Credential {
        flags: 0,
        kind: 1,
        target: target.as_mut_ptr(),
        comment: null_mut(),
        written: [0, 0],
        len: value.len() as u32,
        blob: value.as_ptr().cast_mut(),
        persist: 2,
        attributes: 0,
        attributes_pointer: null_mut(),
        alias: null_mut(),
        username: username.as_mut_ptr(),
    };
    if unsafe { CredWriteW(&credential, 0) } == 0 {
        return Err(Error::Platform(failure()));
    }
    Ok(())
}

fn read<T>(target: &[u16], inspect: impl FnOnce(&Credential) -> T) -> Result<Option<T>, Error> {
    let mut pointer = null_mut();
    if unsafe { CredReadW(target.as_ptr(), 1, 0, &mut pointer) } == 0 {
        let error = failure();
        return if error == 1168 {
            Ok(None)
        } else {
            Err(Error::Platform(error))
        };
    }
    let credential = unsafe { &*pointer };
    // Check code units in order, stopping at the first mismatch or terminator.
    let exact = !credential.target.is_null()
        && target
            .iter()
            .enumerate()
            .all(|(index, expected)| (unsafe { credential.target.add(index).read() }) == *expected);
    let result = exact.then(|| inspect(credential));
    unsafe { CredFree(pointer.cast()) };
    Ok(result)
}

pub(super) fn get(store: &Secrets, key: &str, _: &str) -> Result<Option<Vec<u8>>, Error> {
    let target = target(store, key)?;
    let value = |credential: &Credential| {
        if credential.len == 0 {
            Vec::new()
        } else {
            unsafe { slice::from_raw_parts(credential.blob, credential.len as usize) }.to_vec()
        }
    };
    if let Some(record) = read(&target, value)? {
        return Ok(Some(record));
    }
    read(&legacy_target(store, key), value)
}

fn delete(target: &[u16]) -> Result<bool, Error> {
    if unsafe { CredDeleteW(target.as_ptr(), 1, 0) } == 0 {
        let error = failure();
        return if error == 1168 {
            Ok(false)
        } else {
            Err(Error::Platform(error))
        };
    }
    Ok(true)
}

pub(super) fn remove(store: &Secrets, key: &str) -> Result<bool, Error> {
    let target = target(store, key)?;
    let legacy = legacy_target(store, key);
    // Clear the exact legacy record first so a removed entry cannot reappear.
    let removed_legacy = read(&legacy, |_| ())?.is_some() && delete(&legacy)?;
    Ok(delete(&target)? || removed_legacy)
}
