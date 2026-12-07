//! Streaming SHA-256, HMAC-SHA-256 and randomness provided by the operating system.
#![cfg_attr(not(feature = "std"), no_std)]

mod sha256;
pub use sha256::{Sha256, sha256};

/// Authenticate a message with HMAC-SHA-256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    hmac_parts(key, &[message])
}

fn hmac_parts(key: &[u8], message: &[&[u8]]) -> [u8; 32] {
    let mut block = [0; 64];
    if key.len() > block.len() {
        block[..32].copy_from_slice(&sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(&block.map(|byte| byte ^ 0x36));
    for part in message {
        inner.update(part);
    }
    let mut outer = Sha256::new();
    outer.update(&block.map(|byte| byte ^ 0x5c));
    outer.update(&inner.finish());
    outer.finish()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputTooLong;

/// Extract and expand key material with HKDF-SHA-256 (RFC 5869).
/// Use different `info` values for keys with different purposes.
pub fn hkdf_sha256(
    salt: &[u8],
    material: &[u8],
    info: &[u8],
    output: &mut [u8],
) -> Result<(), OutputTooLong> {
    if output.len() > 255 * 32 {
        return Err(OutputTooLong);
    }
    let key = hmac_sha256(salt, material);
    let mut previous = [0; 32];
    for (index, chunk) in output.chunks_mut(32).enumerate() {
        let prefix: &[u8] = if index == 0 { &[] } else { &previous };
        previous = hmac_parts(&key, &[prefix, info, &[(index + 1) as u8]]);
        chunk.copy_from_slice(&previous[..chunk.len()]);
    }
    Ok(())
}

/// Compare fixed-size tags without returning early at the first differing byte.
pub fn verify_hmac_sha256(key: &[u8], message: &[u8], tag: &[u8; 32]) -> bool {
    let expected = hmac_sha256(key, message);
    let mut differences = 0;
    for (a, b) in expected.iter().zip(tag) {
        differences = core::hint::black_box(differences | (a ^ b));
    }
    differences == 0
}

#[cfg(feature = "std")]
pub fn secure_random(output: &mut [u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom")?.read_exact(output)
    }
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(
                algorithm: *mut core::ffi::c_void,
                buffer: *mut u8,
                size: u32,
                flags: u32,
            ) -> i32;
        }
        for chunk in output.chunks_mut(64 * 1024) {
            let code = unsafe {
                BCryptGenRandom(
                    core::ptr::null_mut(),
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    2,
                )
            };
            if code < 0 {
                return Err(std::io::Error::other(format!(
                    "BCryptGenRandom status {code:#x}"
                )));
            }
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = output;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "use the host's secure random provider",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_rfc_4231_and_rejects_modified_messages() {
        let key = [0x0b; 20];
        let tag = hmac_sha256(&key, b"Hi There");
        assert_eq!(
            tag,
            [
                0xb0, 0x34, 0x4c, 0x61, 0xd8, 0xdb, 0x38, 0x53, 0x5c, 0xa8, 0xaf, 0xce, 0xaf, 0x0b,
                0xf1, 0x2b, 0x88, 0x1d, 0xc2, 0x00, 0xc9, 0x83, 0x3d, 0xa7, 0x26, 0xe9, 0x37, 0x6c,
                0x2e, 0x32, 0xcf, 0xf7,
            ]
        );
        assert!(verify_hmac_sha256(&key, b"Hi There", &tag));
        assert!(!verify_hmac_sha256(&key, b"hi There", &tag));
    }

    #[test]
    fn hkdf_matches_rfc_5869_case_one() {
        let mut output = [0; 42];
        hkdf_sha256(
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            &[0x0b; 22],
            &[0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9],
            &mut output,
        )
        .unwrap();
        assert_eq!(
            output,
            [
                0x3c, 0xb2, 0x5f, 0x25, 0xfa, 0xac, 0xd5, 0x7a, 0x90, 0x43, 0x4f, 0x64, 0xd0, 0x36,
                0x2f, 0x2a, 0x2d, 0x2d, 0x0a, 0x90, 0xcf, 0x1a, 0x5a, 0x4c, 0x5d, 0xb0, 0x2d, 0x56,
                0xec, 0xc4, 0xc5, 0xbf, 0x34, 0x00, 0x72, 0x08, 0xd5, 0xb8, 0x87, 0x18, 0x58, 0x65,
            ]
        );
        assert_eq!(
            hkdf_sha256(&[], &[], &[], &mut [0; 8_161]),
            Err(OutputTooLong)
        );
    }
}
