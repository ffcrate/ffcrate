//! Receive a packaged Win32 share activation through the operating system's AppInstance.
use super::windows_com::{
    Apartment, Com, Get, HString, NO_INTERFACE, Raw, Set, check, guid, message,
};
use ffcrate_files::TemporaryFile;
use ffcrate_share::{Attachment, Inbox};
use std::{
    io::{Read, Write},
    path::Path,
    ptr::null_mut,
};

const MAX_FILES: u32 = 16;
const MAX_BYTES: u64 = 128 * 1024 * 1024;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentPackageFullName(size: *mut u32, name: *mut u16) -> i32;
}

pub(in super::super) fn receive(namespace: &str) -> Result<bool, String> {
    if unsafe { GetCurrentPackageFullName(&mut 0, null_mut()) } != 122 {
        return Ok(false);
    }
    let _apartment = Apartment::new(true).map_err(message)?;
    let app = Com::factory(
        "Windows.ApplicationModel.AppInstance",
        &guid(0x9d11e77f_9ea6_47af_a6ec_46784c5ba254),
    )
    .map_err(message)?;
    let args = Com::optional(|out| unsafe { app.slot::<Get>(7)(app.0, out) }).map_err(message)?;
    let Some(args) = args else {
        return Ok(false);
    };
    let activation = match args.query(&guid(0x4bdaf9c8_cdb2_4acb_bfc3_6648563378ec)) {
        Ok(activation) => activation,
        Err(NO_INTERFACE) => return Ok(false),
        Err(error) => return Err(message(error)),
    };
    let share = unsafe { activation.get(6) }.map_err(message)?;
    let result = receive_data(namespace, &share);
    if let Err(error) = &result {
        if let Ok(error) = HString::new(error) {
            let _ = unsafe { share.slot::<Set>(14)(share.0, error.0) };
        }
    }
    result.map(|()| true)
}

fn receive_data(namespace: &str, share: &Com) -> Result<(), String> {
    unsafe { share.call(9) }.map_err(message)?; // ReportStarted
    let data = unsafe { share.get(6) }.map_err(message)?;
    let properties = unsafe { data.get(6) }.map_err(message)?;
    let title = unsafe { properties.string(6) }.map_err(message)?;
    let text = if contains(&data, "Text").map_err(message)? {
        let task = unsafe { data.get(12) }.map_err(message)?;
        task.ready().map_err(message)?;
        unsafe { task.string(8) }.map_err(message)?
    } else {
        String::new()
    };
    let url = if contains(&data, "WebLink").map_err(message)? {
        let links = data
            .query(&guid(0x40ecba95_2450_4c1d_b6b4_ed45463dee9c))
            .map_err(message)?;
        let uri = unsafe { links.get(7) }
            .and_then(|task| task.result())
            .map_err(message)?;
        unsafe { uri.string(6) }.map_err(message)?
    } else if contains(&data, "Uri").map_err(message)? {
        let uri = unsafe { data.get(14) }
            .and_then(|task| task.result())
            .map_err(message)?;
        unsafe { uri.string(6) }.map_err(message)?
    } else {
        String::new()
    };

    let paths = ffcrate_files::Paths::desktop(namespace).map_err(|error| error.to_string())?;
    let mut temporary = Vec::new();
    let mut files = Vec::new();
    if contains(&data, "StorageItems").map_err(message)? {
        std::fs::create_dir_all(paths.cache.path()).map_err(|error| error.to_string())?;
        type Number = unsafe extern "system" fn(Raw, *mut u32) -> i32;
        type At = unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32;
        let items = unsafe { data.get(19) }
            .and_then(|task| task.result())
            .map_err(message)?;
        let mut count = 0;
        check(unsafe { items.slot::<Number>(7)(items.0, &mut count) }).map_err(message)?;
        if count > MAX_FILES {
            return Err("Too many shared attachments".into());
        }
        let mut remaining = MAX_BYTES;
        for index in 0..count {
            let item = Com::new(|out| unsafe { items.slot::<At>(6)(items.0, index, out) })
                .map_err(message)?;
            let name = unsafe { item.string(11) }.map_err(message)?; // IStorageItem.Name
            let file = item
                .query(&guid(0xfa3f6186_4214_428c_a64c_14c9ac7315ea))
                .map_err(message)?;
            let media_type = unsafe { file.string(7) }.map_err(message)?;
            let (staged, size) = stage(&file, paths.cache.path(), remaining)?;
            remaining -= size;
            files.push(Attachment {
                name,
                media_type,
                source: staged.path().to_string_lossy().into_owned(),
            });
            temporary.push(staged);
        }
    }
    Inbox::open(paths.data.path().join("ffcrate-incoming"))
        .and_then(|inbox| inbox.receive(&title, &text, &url, &files))
        .map_err(|error| error.to_string())?;
    // The durable inbox owns the data even if the share sheet disappears at this point.
    let _ = unsafe { share.call(10) }; // ReportDataRetrieved
    let _ = unsafe { share.call(13) }; // ReportCompleted
    Ok(())
}

fn contains(data: &Com, format: &str) -> super::windows_com::Result<bool> {
    type Contains = unsafe extern "system" fn(Raw, Raw, *mut bool) -> i32;
    let format = HString::new(format)?;
    let mut yes = false;
    check(unsafe { data.slot::<Contains>(10)(data.0, format.0, &mut yes) })?;
    Ok(yes)
}

fn stage(file: &Com, root: &Path, limit: u64) -> Result<(TemporaryFile, u64), String> {
    use super::windows_com::Guid;
    const I_STREAM: Guid = guid(0x0000000c_0000_0000_c000_000000000046);
    const RANDOM_ACCESS: Guid = guid(0x905a0fe1_bc53_11df_8c49_001e4fc686da);
    const STREAM_REFERENCE: Guid = guid(0x33ee3134_1dd6_4e3a_8067_d1c162e8642b);
    #[link(name = "shcore")]
    unsafe extern "system" {
        fn CreateStreamOverRandomAccessStream(
            stream: Raw,
            iid: *const Guid,
            output: *mut Raw,
        ) -> i32;
    }
    let reference = file.query(&STREAM_REFERENCE).map_err(message)?;
    let random = unsafe { reference.get(6) }
        .and_then(|task| task.result())
        .and_then(|stream| stream.query(&RANDOM_ACCESS))
        .map_err(message)?;
    let stream =
        Com::new(|out| unsafe { CreateStreamOverRandomAccessStream(random.0, &I_STREAM, out) })
            .map_err(message)?;
    let (temporary, mut output) =
        TemporaryFile::create_in(root).map_err(|error| error.to_string())?;

    struct Stream(Com);
    impl Read for Stream {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            type ReadBytes = unsafe extern "system" fn(Raw, *mut u8, u32, *mut u32) -> i32;
            let length = buffer.len().min(u32::MAX as usize) as u32;
            let mut count = 0;
            check(unsafe {
                self.0.slot::<ReadBytes>(3)(self.0.0, buffer.as_mut_ptr(), length, &mut count)
            })
            .map_err(|code| std::io::Error::other(message(code)))?;
            if count > length {
                return Err(std::io::Error::other("Invalid shared stream length"));
            }
            Ok(count as usize)
        }
    }
    let size = std::io::copy(&mut Stream(stream).take(limit + 1), &mut output)
        .map_err(|error| error.to_string())?;
    if size > limit {
        return Err("Shared attachments exceed the size limit".into());
    }
    output.flush().map_err(|error| error.to_string())?;
    Ok((temporary, size))
}
