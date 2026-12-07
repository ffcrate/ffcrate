use ffcrate_android_bridge as bridge;

use super::{Error, Secrets};

fn request(operation: u8, vault: &Secrets, key: &str) -> Vec<u8> {
    let mut request = bridge::request(operation);
    request.push(vault.protection as u8);
    bridge::string(&mut request, &vault.service);
    bridge::string(&mut request, key);
    request
}

fn call(request: &[u8]) -> Result<Vec<u8>, Error> {
    let response = bridge::call(5, request).map_err(|_| Error::Platform(-1))?;
    match response.get(1) {
        Some(0) => Ok(response),
        Some(1) => Err(Error::Unsupported),
        Some(2) => Err(Error::Cancelled),
        Some(code) => Err(Error::Platform(i32::from(*code))),
        None => Err(Error::Platform(-1)),
    }
}

pub(super) fn set(vault: &Secrets, key: &str, value: &[u8]) -> Result<(), Error> {
    let mut request = request(0, vault, key);
    bridge::bytes(&mut request, value);
    call(&request).map(|_| ())
}

pub(super) fn get(vault: &Secrets, key: &str, reason: &str) -> Result<Option<Vec<u8>>, Error> {
    let mut request = request(1, vault, key);
    bridge::string(&mut request, reason);
    let response = call(&request)?;
    let mut reader = bridge::Reader::new(&response);
    reader.flag().map_err(|_| Error::Platform(-1))?;
    let present = reader.flag().map_err(|_| Error::Platform(-1))?;
    if present == 0 {
        return Ok(None);
    }
    reader
        .bytes()
        .map(|value| Some(value.to_vec()))
        .map_err(|_| Error::Platform(-1))
}

pub(super) fn remove(vault: &Secrets, key: &str) -> Result<bool, Error> {
    let response = call(&request(2, vault, key))?;
    Ok(response.get(2) == Some(&1))
}
