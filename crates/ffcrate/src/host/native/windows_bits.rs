//! Background Intelligent Transfer Service through the Windows COM ABI.
use super::windows_com::{self as com, Apartment, Com, Guid, Raw, check, guid};
use ffcrate_transfer::{
    BackgroundCommand as Command, BackgroundDownload, BackgroundStatus as Status,
    upload::{
        BackgroundCommand as UploadCommand, BackgroundStatus as UploadStatus, BackgroundUpload,
    },
};
use std::{io, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};

const MANAGER_CLASS: Guid = guid(0x4991d34b_80a1_4291_83b6_3328366b9097);
const MANAGER: Guid = guid(0x5ce34c0d_0dc9_4c1f_897c_daa1b78cee7c);
const HTTP_OPTIONS: Guid = guid(0xf1bd1079_9f01_4bdc_8036_f09b70095066);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoCreateInstance(
        class: *const Guid,
        outer: Raw,
        context: u32,
        iid: *const Guid,
        output: *mut Raw,
    ) -> i32;
    fn CoTaskMemFree(memory: Raw);
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn lstrcmpW(left: *const u16, right: *const u16) -> i32;
}

#[repr(C)]
#[derive(Default)]
struct JobProgress {
    total: u64,
    received: u64,
    files: u32,
    files_transferred: u32,
}

fn manager() -> io::Result<Com> {
    Com::new(|out| unsafe { CoCreateInstance(&MANAGER_CLASS, null_mut(), 4, &MANAGER, out) })
        .map_err(error)
}

fn snapshot(job: &Com) -> io::Result<(u32, JobProgress)> {
    let mut progress = JobProgress::default();
    type Progress = unsafe extern "system" fn(Raw, *mut JobProgress) -> i32;
    check(unsafe { job.slot::<Progress>(12)(job.0, &mut progress) }).map_err(error)?;
    let mut state = 0;
    type GetState = unsafe extern "system" fn(Raw, *mut u32) -> i32;
    check(unsafe { job.slot::<GetState>(14)(job.0, &mut state) }).map_err(error)?;
    Ok((state, progress))
}

pub(in super::super) fn apply(
    download: &BackgroundDownload<'_>,
    command: Command,
) -> io::Result<Status> {
    let staging = &download.staging;
    if staging.is_file() && command != Command::Cancel {
        return Ok(Status::Downloaded(staging.clone()));
    }
    let _apartment = Apartment::new(true).map_err(error)?;
    let manager = manager()?;
    let label = super::wide(&format!("FFCrate download {}", download.token));
    let previous = find(&manager, &label).map_err(error)?;
    if command == Command::Cancel {
        if let Some(job) = previous {
            unsafe { job.call(8) }.map_err(error)?;
        }
        match std::fs::remove_file(staging) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        return Ok(pending());
    }
    let job = match previous {
        Some(job) => job,
        None if command == Command::Pause => return Ok(pending()),
        None => create(&manager, &label, 0).map_err(error)?,
    };
    let (state, progress) = snapshot(&job)?;
    let total = (progress.total != u64::MAX).then_some(progress.total);
    if progress.received > download.limit || total.is_some_and(|size| size > download.limit) {
        unsafe { job.call(8) }.map_err(error)?;
        return Ok(Status::Failed(
            "Background download exceeds its limit".into(),
        ));
    }
    match (command, state) {
        (_, 6) => {
            unsafe { job.call(9) }.map_err(error)?;
            return Ok(Status::Downloaded(staging.clone()));
        }
        (_, 4) => return Ok(Status::Failed(failure(&job))),
        (Command::Pause, 0 | 1 | 2 | 5) => unsafe { job.call(6) }.map_err(error)?,
        (Command::Ensure, 3) => {
            if progress.files == 0
                && let Err(code) = configure(&job, download.source, &download.staging)
            {
                let _ = unsafe { job.call(8) };
                return Ok(Status::Failed(com::message(code)));
            }
            unsafe { job.call(7) }.map_err(error)?;
        }
        _ => {}
    }
    Ok(Status::Pending {
        received: progress.received,
        total: (progress.files != 0).then_some(total).flatten(),
    })
}

pub(in super::super) fn upload(
    upload: &BackgroundUpload<'_>,
    command: UploadCommand,
) -> io::Result<UploadStatus> {
    let _apartment = Apartment::new(true).map_err(error)?;
    let manager = manager()?;
    let label = super::wide(&format!("FFCrate upload {}", upload.token));
    let job = match find(&manager, &label).map_err(error)? {
        Some(job) => job,
        None if command == UploadCommand::Ensure => {
            if upload.confirmed != 0 {
                return Ok(UploadStatus::Failed(
                    upload.confirmed,
                    "Windows lost the background upload job".into(),
                ));
            }
            create(&manager, &label, 1).map_err(error)?
        }
        None => return Ok(UploadStatus::Missing),
    };
    if command == UploadCommand::Cancel {
        unsafe { job.call(8) }.map_err(error)?;
        return Ok(UploadStatus::Missing);
    }
    let (state, progress) = snapshot(&job)?;
    let sent = progress.received;
    if sent > upload.total
        || (progress.files != 0 && progress.total != u64::MAX && progress.total != upload.total)
    {
        unsafe { job.call(8) }.map_err(error)?;
        return Ok(UploadStatus::Failed(
            upload.confirmed,
            "Invalid Windows upload size".into(),
        ));
    }
    match (command, state) {
        (_, 6) => return Ok(UploadStatus::Complete),
        (_, 4 | 7 | 8) => return Ok(UploadStatus::Failed(sent, failure(&job))),
        (UploadCommand::Pause, 0 | 1 | 2 | 5) => unsafe { job.call(6) }.map_err(error)?,
        (UploadCommand::Ensure, 3) => {
            if progress.files == 0
                && let Err(code) = configure(&job, upload.url, &upload.stage)
            {
                let _ = unsafe { job.call(8) };
                return Ok(UploadStatus::Failed(sent, com::message(code)));
            }
            unsafe { job.call(7) }.map_err(error)?;
        }
        _ => {}
    }
    Ok(UploadStatus::Pending(sent))
}

pub(in super::super) fn acknowledge_upload(upload: &BackgroundUpload<'_>) -> io::Result<()> {
    let _apartment = Apartment::new(true).map_err(error)?;
    let label = super::wide(&format!("FFCrate upload {}", upload.token));
    if let Some(job) = find(&manager()?, &label).map_err(error)? {
        unsafe { job.call(9) }.map_err(error)?;
    }
    Ok(())
}

fn pending() -> Status {
    Status::Pending {
        received: 0,
        total: None,
    }
}
fn error(code: i32) -> io::Error {
    io::Error::other(com::message(code))
}

fn find(manager: &Com, label: &[u16]) -> com::Result<Option<Com>> {
    type Enumerate = unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32;
    type Next = unsafe extern "system" fn(Raw, u32, *mut Raw, *mut u32) -> i32;
    type Name = unsafe extern "system" fn(Raw, *mut *mut u16) -> i32;
    let jobs = Com::new(|out| unsafe { manager.slot::<Enumerate>(5)(manager.0, 0, out) })?;
    loop {
        let Some(job) =
            Com::optional(|out| unsafe { jobs.slot::<Next>(3)(jobs.0, 1, out, null_mut()) })?
        else {
            return Ok(None);
        };
        let mut name = null_mut();
        check(unsafe { job.slot::<Name>(18)(job.0, &mut name) })?;
        let matches = !name.is_null() && unsafe { lstrcmpW(name, label.as_ptr()) } == 0;
        unsafe { CoTaskMemFree(name.cast()) };
        if matches {
            return Ok(Some(job));
        }
    }
}

fn create(manager: &Com, label: &[u16], kind: u32) -> com::Result<Com> {
    type Create = unsafe extern "system" fn(Raw, *const u16, u32, *mut Guid, *mut Raw) -> i32;
    let mut id = guid(0);
    Com::new(|out| unsafe {
        manager.slot::<Create>(3)(manager.0, label.as_ptr(), kind, &mut id, out)
    })
}

fn configure(job: &Com, source: &str, staging: &Path) -> com::Result<()> {
    type Flags = unsafe extern "system" fn(Raw, u32) -> i32;
    type Add = unsafe extern "system" fn(Raw, *const u16, *const u16) -> i32;
    let options = job.query(&HTTP_OPTIONS)?;
    check(unsafe { options.slot::<Flags>(9)(options.0, 1) })?; // Check certificate revocation, with default HTTPS redirect policy.
    let path: Vec<u16> = staging.as_os_str().encode_wide().chain([0]).collect();
    let url = super::wide(source);
    check(unsafe { job.slot::<Add>(4)(job.0, url.as_ptr(), path.as_ptr()) })
}

fn failure(job: &Com) -> String {
    type Error = unsafe extern "system" fn(Raw, *mut u32, *mut i32) -> i32;
    let mut context = 0;
    let mut code = com::FAIL;
    if let Ok(error) = unsafe { job.get(15) } {
        unsafe { error.slot::<Error>(3)(error.0, &mut context, &mut code) };
    }
    format!("Windows background transfer failed (0x{:08x})", code as u32)
}
