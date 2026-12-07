use std::{fs::File, io, ptr::NonNull, slice};

pub(crate) struct Mapping {
    address: NonNull<u8>,
    len: usize,
}

// The owning Store locks the file and only provides mutable access through an exclusive borrow.
unsafe impl Send for Mapping {}

impl Mapping {
    pub(crate) fn new(file: &File, len: usize) -> io::Result<Self> {
        if len == 0 || len > isize::MAX as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid mapping size",
            ));
        }
        platform::map(file, len).map(|address| Self { address, len })
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.address.as_ptr(), self.len) }
    }

    pub(crate) fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { slice::from_raw_parts_mut(self.address.as_ptr(), self.len) }
    }

    pub(crate) fn sync(&self, used: usize) -> io::Result<()> {
        platform::sync(self.address, used)
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        platform::unmap(self.address, self.len);
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::{ffi::c_void, os::fd::AsRawFd, ptr::null_mut};

    unsafe extern "C" {
        fn mmap(
            address: *mut c_void,
            length: usize,
            protection: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(address: *mut c_void, length: usize) -> i32;
        fn msync(address: *mut c_void, length: usize, flags: i32) -> i32;
    }

    pub(super) fn map(file: &File, len: usize) -> io::Result<NonNull<u8>> {
        let address = unsafe { mmap(null_mut(), len, 3, 1, file.as_raw_fd(), 0) };
        if address as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        NonNull::new(address.cast()).ok_or_else(|| io::Error::other("null mapping"))
    }

    pub(super) fn unmap(address: NonNull<u8>, len: usize) {
        unsafe { munmap(address.as_ptr().cast(), len) };
    }

    pub(super) fn sync(address: NonNull<u8>, len: usize) -> io::Result<()> {
        let synchronous = if cfg!(target_vendor = "apple") {
            0x10
        } else {
            4
        };
        if unsafe { msync(address.as_ptr().cast(), len, synchronous) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

#[cfg(windows)]
pub(crate) use platform::replace_mapped_file;

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ffi::c_void, os::windows::io::AsRawHandle, ptr::null};
    use std::{
        os::windows::ffi::OsStrExt, os::windows::fs::OpenOptionsExt, path::Path, ptr::null_mut,
    };

    #[repr(C)]
    struct RenameInfo {
        flags: u32,
        root: *mut c_void,
        name_bytes: u32,
        name: [u16; 1],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileMappingW(
            file: *mut c_void,
            security: *const c_void,
            protection: u32,
            high: u32,
            low: u32,
            name: *const u16,
        ) -> *mut c_void;
        fn MapViewOfFile(
            mapping: *mut c_void,
            access: u32,
            high: u32,
            low: u32,
            bytes: usize,
        ) -> *mut c_void;
        fn UnmapViewOfFile(address: *const c_void) -> i32;
        fn FlushViewOfFile(address: *const c_void, bytes: usize) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn SetFileInformationByHandle(
            file: *mut c_void,
            class: i32,
            buffer: *const c_void,
            size: u32,
        ) -> i32;
    }

    pub(super) fn map(file: &File, len: usize) -> io::Result<NonNull<u8>> {
        unsafe {
            let size = len as u64;
            let object = CreateFileMappingW(
                file.as_raw_handle().cast(),
                null(),
                4,
                (size >> 32) as u32,
                size as u32,
                null(),
            );
            if object.is_null() {
                return Err(io::Error::last_os_error());
            }
            let pointer = MapViewOfFile(object, 2 | 4, 0, 0, len);
            let result = NonNull::new(pointer.cast()).ok_or_else(io::Error::last_os_error);
            CloseHandle(object);
            result
        }
    }

    pub(super) fn unmap(address: NonNull<u8>, _: usize) {
        unsafe { UnmapViewOfFile(address.as_ptr().cast()) };
    }

    pub(super) fn sync(address: NonNull<u8>, len: usize) -> io::Result<()> {
        if unsafe { FlushViewOfFile(address.as_ptr().cast(), len) } != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(crate) fn replace_mapped_file(source: &Path, destination: &Path) -> io::Result<()> {
        let file = std::fs::OpenOptions::new()
            .access_mode(0x10000)
            .open(source)?;
        let destination = std::path::absolute(destination)?;
        let name: Vec<_> = destination.as_os_str().encode_wide().collect();
        let name_bytes = u32::try_from(name.len() * 2)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "file name is too long"))?;
        let size = std::mem::offset_of!(RenameInfo, name) + name_bytes as usize + 2;
        let mut buffer = vec![0_u64; size.div_ceil(8)];
        // POSIX replacement keeps the old mapping valid until the new snapshot is installed.
        let header = buffer.as_mut_ptr().cast::<RenameInfo>();
        unsafe {
            (*header).flags = 1 | 2;
            (*header).root = null_mut();
            (*header).name_bytes = name_bytes;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                (&raw mut (*header).name).cast(),
                name.len(),
            );
            if SetFileInformationByHandle(
                file.as_raw_handle().cast(),
                22,
                header.cast(),
                size as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(not(any(unix, windows)))]
mod platform {
    use super::*;

    pub(super) fn map(_: &File, _: usize) -> io::Result<NonNull<u8>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "native memory mapping is unavailable",
        ))
    }

    pub(super) fn unmap(_: NonNull<u8>, _: usize) {}

    pub(super) fn sync(_: NonNull<u8>, _: usize) -> io::Result<()> {
        unreachable!("no mapping can be created")
    }
}
