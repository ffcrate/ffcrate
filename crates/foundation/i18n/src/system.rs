use crate::Locale;
use std::env;

/// Use an explicit FFCrate override, then the OS interface language.
pub fn system_locale() -> Locale {
    env::var("FFCRATE_LANG")
        .ok()
        .as_deref()
        .and_then(Locale::from_tag)
        .or_else(platform)
        .or_else(|| {
            ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .find_map(|name| env::var(name).ok()?.split(':').find_map(Locale::from_tag))
        })
        .unwrap_or_default()
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn platform() -> Option<Locale> {
    use core::ffi::{c_char, c_void};
    use std::ffi::CStr;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFStringGetCString(
            value: *const c_void,
            buffer: *mut c_char,
            length: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(value: *const c_void);
    }

    // SAFETY: The copied array owns its CFString elements until CFRelease.
    // Core Foundation writes a NUL terminator on successful conversion.
    unsafe {
        let languages = CFLocaleCopyPreferredLanguages();
        if languages.is_null() {
            return None;
        }
        let locale = (0..CFArrayGetCount(languages)).find_map(|index| {
            let value = CFArrayGetValueAtIndex(languages, index);
            let mut buffer = [0 as c_char; 256];
            let utf8 = 0x0800_0100;
            (CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as isize, utf8) != 0)
                .then(|| {
                    CStr::from_ptr(buffer.as_ptr())
                        .to_str()
                        .ok()
                        .and_then(Locale::from_tag)
                })?
        });
        CFRelease(languages);
        locale
    }
}

#[cfg(target_os = "windows")]
fn platform() -> Option<Locale> {
    use alloc::{string::String, vec};
    use core::ptr;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(
            flags: u32,
            count: *mut u32,
            buffer: *mut u16,
            length: *mut u32,
        ) -> i32;
    }

    let (mut count, mut length) = (0, 0);
    let language_name = 8;
    // SAFETY: The first call queries the size; the second uses a buffer of that size.
    if unsafe {
        GetUserPreferredUILanguages(language_name, &mut count, ptr::null_mut(), &mut length)
    } == 0
        || !(1..=32_768).contains(&length)
    {
        return None;
    }
    let mut buffer = vec![0; length as usize];
    if unsafe {
        GetUserPreferredUILanguages(language_name, &mut count, buffer.as_mut_ptr(), &mut length)
    } == 0
    {
        return None;
    }
    buffer
        .split(|unit| *unit == 0)
        .take(count as usize)
        .find_map(|units| Locale::from_tag(&String::from_utf16(units).ok()?))
}

#[cfg(target_os = "android")]
fn platform() -> Option<Locale> {
    use ffcrate_android_bridge as bridge;

    let response = bridge::call(9, &[]).ok()?;
    bridge::Reader::new(&response)
        .string()
        .ok()?
        .lines()
        .find_map(Locale::from_tag)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "android"
)))]
fn platform() -> Option<Locale> {
    None
}
