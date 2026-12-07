//! Internal transport between the Rust modules and the Android framework host.
use std::sync::OnceLock;

type Driver = fn(i32, &[u8]) -> Result<Vec<u8>, String>;
static DRIVER: OnceLock<Driver> = OnceLock::new();

pub fn register(driver: Driver) {
    let _ = DRIVER.set(driver);
}

pub fn call(service: i32, request: &[u8]) -> Result<Vec<u8>, String> {
    let driver = DRIVER
        .get()
        .ok_or("the Android service host is unavailable")?;
    let result = driver(service, request)?;
    match result.split_first() {
        Some((0, _)) => Ok(result),
        Some((1, error)) => Err(String::from_utf8_lossy(error).into_owned()),
        _ => Err("invalid Android service response".into()),
    }
}

pub fn request(operation: u8) -> Vec<u8> {
    vec![operation]
}

pub fn bytes(target: &mut Vec<u8>, value: &[u8]) {
    target.extend_from_slice(&(value.len() as u32).to_be_bytes());
    target.extend_from_slice(value);
}

pub fn string(target: &mut Vec<u8>, value: &str) {
    bytes(target, value.as_bytes());
}

pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(response: &'a [u8]) -> Self {
        Self(response.get(1..).unwrap_or_default())
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let (value, tail) = self
            .0
            .split_at_checked(count)
            .ok_or("truncated Android service response")?;
        self.0 = tail;
        Ok(value)
    }
    pub fn flag(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn bytes(&mut self) -> Result<&'a [u8], String> {
        let length = self.u32()? as usize;
        self.take(length)
    }
    pub fn string(&mut self) -> Result<String, String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|error| error.to_string())
    }
}
