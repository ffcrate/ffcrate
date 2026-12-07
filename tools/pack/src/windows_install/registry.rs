use std::{ffi::c_void, io, ptr::null_mut};

type Key = *mut c_void;
const USER: Key = 0x80000001u32 as i32 as isize as Key;
const REG_SZ: u32 = 1;
const READ_STRING_64: u32 = 0x0001_0002;
const KEY_SET_VALUE_64: u32 = 0x0102;
const MISSING: i32 = 2;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: Key,
        subkey: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn RegCreateKeyExW(
        key: Key,
        subkey: *const u16,
        reserved: u32,
        class: *mut u16,
        options: u32,
        access: u32,
        security: *mut c_void,
        result: *mut Key,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Key,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegDeleteValueW(key: Key, name: *const u16) -> i32;
    fn RegCloseKey(key: Key) -> i32;
    fn RegDeleteTreeW(key: Key, subkey: *const u16) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn checked(code: i32) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code).to_string())
    }
}

pub(super) fn read(key: &str, name: &str) -> Result<Option<String>, String> {
    let key = wide(key);
    let name = wide(name);
    let mut size = 0;
    let status = unsafe {
        RegGetValueW(
            USER,
            key.as_ptr(),
            name.as_ptr(),
            READ_STRING_64,
            null_mut(),
            null_mut(),
            &mut size,
        )
    };
    if status == MISSING {
        return Ok(None);
    }
    checked(status)?;
    if size > 65536 || size % 2 != 0 {
        return Err("The Windows install registration is invalid.".into());
    }
    let mut value = vec![0_u16; size as usize / 2];
    checked(unsafe {
        RegGetValueW(
            USER,
            key.as_ptr(),
            name.as_ptr(),
            READ_STRING_64,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    })?;
    let end = value.iter().position(|&ch| ch == 0).unwrap_or(value.len());
    String::from_utf16(&value[..end])
        .map(Some)
        .map_err(|error| error.to_string())
}

struct OpenKey(Key);
impl Drop for OpenKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}
impl OpenKey {
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let value = wide(value);
        checked(unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        })
    }
}

pub(super) fn write(key: &str, values: &[(&str, String)]) -> Result<(), String> {
    let previous: Vec<_> = values
        .iter()
        .map(|(name, _)| read(key, name))
        .collect::<Result<_, _>>()?;
    let mut raw = null_mut();
    let mut disposition = 0;
    checked(unsafe {
        RegCreateKeyExW(
            USER,
            wide(key).as_ptr(),
            0,
            null_mut(),
            0,
            KEY_SET_VALUE_64,
            null_mut(),
            &mut raw,
            &mut disposition,
        )
    })?;
    let entry = OpenKey(raw);
    for (index, (name, value)) in values.iter().enumerate() {
        if let Err(error) = entry.set(name, value) {
            if disposition == 1 {
                drop(entry);
                remove(key)?;
            } else {
                for ((name, _), previous) in values[..index].iter().zip(&previous) {
                    if let Some(value) = previous {
                        entry.set(name, value)?;
                    } else {
                        checked(unsafe { RegDeleteValueW(entry.0, wide(name).as_ptr()) })?;
                    }
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

pub(super) fn remove(key: &str) -> Result<(), String> {
    let status = unsafe { RegDeleteTreeW(USER, wide(key).as_ptr()) };
    if status == MISSING {
        Ok(())
    } else {
        checked(status)
    }
}
