//! Microsoft Evergreen Runtime discovery through the Windows registry.

use core::{ffi::c_void, ptr::null_mut};

type Key = *mut c_void;

const CURRENT_USER: Key = 0x8000_0001_u32 as i32 as isize as Key;
const LOCAL_MACHINE: Key = 0x8000_0002_u32 as i32 as isize as Key;
const REG_SZ: u32 = 2;
const VIEW_32: u32 = 0x0002_0000;
const CLIENT: &str =
    "SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

pub const BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: Key,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

/// Whether a real Evergreen Runtime is registered for this user or machine.
/// This check does not load a browser or count an Edge preview channel.
pub fn installed() -> bool {
    let path: alloc::vec::Vec<_> = CLIENT.encode_utf16().chain([0]).collect();
    [
        (CURRENT_USER, 0),
        (LOCAL_MACHINE, VIEW_32),
        (LOCAL_MACHINE, 0),
    ]
    .into_iter()
    .any(|(key, view)| {
        let mut version = [0_u16; 64];
        let mut bytes = core::mem::size_of_val(&version) as u32;
        let status = unsafe {
            RegGetValueW(
                key,
                path.as_ptr(),
                [112, 118, 0_u16].as_ptr(),
                REG_SZ | view,
                null_mut(),
                version.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        status == 0 && version_registered(&version)
    })
}

fn version_registered(version: &[u16]) -> bool {
    let len = version
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(version.len());
    let Ok(value) = alloc::string::String::from_utf16(&version[..len]) else {
        return false;
    };
    let mut major = value.split('.');
    major
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .is_some_and(|part| part > 0)
        && major.clone().count() == 3
        && major.all(|part| part.parse::<u32>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::version_registered;

    #[test]
    fn ignore_missing_and_zero_version_registration() {
        for (value, installed) in [("", false), ("0.0.0.0", false), ("151.0.4001.20", true)] {
            let value: alloc::vec::Vec<_> = value.encode_utf16().chain([0]).collect();
            assert_eq!(version_registered(&value), installed);
        }
    }
}
