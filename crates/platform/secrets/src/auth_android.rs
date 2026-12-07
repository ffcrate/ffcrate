use ffcrate_android_bridge as bridge;

use super::{Error, Method, Policy, mpsc};

fn status(status: u8) -> Result<(), Error> {
    match status {
        0 => Ok(()),
        1 => Err(Error::Unsupported),
        2 => Err(Error::NotEnrolled),
        3 => Err(Error::LockedOut),
        4 => Err(Error::Cancelled),
        5 => Err(Error::Rejected),
        6 => Err(Error::Busy),
        code => Err(Error::Platform(i32::from(code))),
    }
}

pub(super) fn availability(policy: Policy) -> Result<Method, Error> {
    if policy == Policy::FingerprintOnly {
        return Err(Error::Unsupported);
    }
    let response = bridge::call(6, &[0, policy as u8]).map_err(|_| Error::Unsupported)?;
    status(*response.get(1).ok_or(Error::Platform(-1))?)?;
    Ok(if response.get(2) == Some(&1) {
        Method::SystemBiometrics
    } else {
        Method::DeviceCredential
    })
}

pub(super) fn authenticate(
    reason: &str,
    policy: Policy,
    sender: mpsc::Sender<Result<(), Error>>,
) -> Result<(), Error> {
    if policy == Policy::FingerprintOnly {
        return Err(Error::Unsupported);
    }
    let mut request = vec![1, policy as u8];
    bridge::string(&mut request, reason);
    std::thread::Builder::new()
        .name("ffcrate-auth".into())
        .spawn(move || {
            let result = bridge::call(6, &request)
                .map_err(|_| Error::Platform(-1))
                .and_then(|response| status(*response.get(1).ok_or(Error::Platform(-1))?));
            let _ = sender.send(result);
        })
        .map(|_| ())
        .map_err(|_| Error::Platform(-1))
}
