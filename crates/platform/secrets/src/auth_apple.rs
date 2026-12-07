use super::{Error, Method, Policy, mpsc::Sender};
use std::ffi::c_void;

unsafe extern "C" {
    fn ff_auth_available(policy: u8, method: *mut i32) -> i32;
    fn ff_auth_prompt(
        bytes: *const u8,
        len: usize,
        policy: u8,
        context: *mut c_void,
        result: extern "C" fn(*mut c_void, i32),
    );
}

type Completion = Sender<Result<(), Error>>;

pub(super) fn availability(policy: Policy) -> Result<Method, Error> {
    let mut method = 0;
    status(unsafe { ff_auth_available(policy as u8, &mut method) })?;
    Ok(match method {
        1 => Method::Fingerprint,
        2 => Method::Face,
        4 => Method::Optic,
        _ => Method::DeviceCredential,
    })
}

pub(super) fn authenticate(
    reason: &str,
    policy: Policy,
    completion: Completion,
) -> Result<(), Error> {
    let callback = Box::into_raw(Box::new(completion)).cast();
    unsafe {
        ff_auth_prompt(
            reason.as_ptr(),
            reason.len(),
            policy as u8,
            callback,
            finish,
        )
    };
    Ok(())
}

extern "C" fn finish(context: *mut c_void, code: i32) {
    let completion = unsafe { Box::from_raw(context.cast::<Completion>()) };
    let _ = completion.send(status(code));
}

fn status(code: i32) -> Result<(), Error> {
    match code {
        0 => Ok(()),
        -1 => Err(Error::Rejected),
        -2 | -3 | -4 | -9 => Err(Error::Cancelled),
        -5 | -7 => Err(Error::NotEnrolled),
        -6 => Err(Error::Unsupported),
        -8 => Err(Error::LockedOut),
        code => Err(Error::Platform(code)),
    }
}
