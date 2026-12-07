use std::{fs::File, os::fd::AsRawFd};

unsafe extern "C" {
    fn ff_ota_sha256(file: i32, output: *mut u8) -> bool;
    fn ff_ota_verify(
        key: *const u8,
        key_len: usize,
        message: *const u8,
        len: usize,
        signature: *const u8,
        signature_len: usize,
    ) -> bool;
}

pub(crate) fn sha256(file: File) -> Result<[u8; 32], String> {
    let mut digest = [0; 32];
    unsafe { ff_ota_sha256(file.as_raw_fd(), digest.as_mut_ptr()) }
        .then_some(digest)
        .ok_or_else(|| "could not hash the update package".into())
}

pub(crate) fn verify(modulus: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if signature.len() != modulus.len() {
        return false;
    }
    // PKCS#1 RSAPublicKey, exponent 65537. The leading zero keeps the integer positive.
    let mut key = vec![0x30, 0x82];
    key.extend_from_slice(&((modulus.len() + 10) as u16).to_be_bytes());
    key.extend_from_slice(&[0x02, 0x82]);
    key.extend_from_slice(&((modulus.len() + 1) as u16).to_be_bytes());
    key.push(0);
    key.extend_from_slice(modulus);
    key.extend_from_slice(&[0x02, 0x03, 0x01, 0x00, 0x01]);
    unsafe {
        ff_ota_verify(
            key.as_ptr(),
            key.len(),
            message.as_ptr(),
            message.len(),
            signature.as_ptr(),
            signature.len(),
        )
    }
}
