//! System Photos read and add permissions, albums, assets and export.
use super::{Kind, Page, Query};
use ffcrate_files::{File, TemporaryFile};
use std::{
    ffi::c_void,
    io,
    os::unix::ffi::OsStrExt,
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Bytes {
    ptr: *const u8,
    len: usize,
}

impl Bytes {
    fn new(bytes: &[u8]) -> Self {
        Self {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }

    unsafe fn string(self) -> String {
        if self.len == 0 {
            return String::new();
        }
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(self.ptr, self.len) })
            .into_owned()
    }
}

#[repr(C)]
struct Photo {
    id: Bytes,
    name: Bytes,
    kind: u8,
    width: usize,
    height: usize,
    duration: f64,
    created: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    Undetermined,
    Restricted,
    Denied,
    Authorized,
    Limited,
}

impl Permission {
    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Restricted,
            2 => Self::Denied,
            3 => Self::Authorized,
            4 => Self::Limited,
            _ => Self::Undetermined,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    ReadWrite,
    AddOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoAsset {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub width: usize,
    pub height: usize,
    pub duration_seconds: f64,
    pub created_unix_seconds: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhotoAlbum {
    pub id: String,
    pub name: String,
    pub items: Option<usize>,
}

unsafe extern "C" {
    fn ff_photos_permission(add_only: bool) -> u8;
    fn ff_photos_authorize(
        add_only: bool,
        context: *mut c_void,
        result: extern "C" fn(*mut c_void, u8),
    );
    fn ff_photos_list(
        album: Bytes,
        kind: u8,
        offset: usize,
        limit: usize,
        context: *mut c_void,
        visit: extern "C" fn(*mut c_void, Photo),
        more: *mut bool,
    ) -> i32;
    fn ff_photos_albums(
        context: *mut c_void,
        visit: extern "C" fn(*mut c_void, Bytes, Bytes, usize),
    ) -> i32;
    fn ff_photos_add(
        path: Bytes,
        kind: u8,
        context: *mut c_void,
        result: extern "C" fn(*mut c_void, i32, Bytes),
    );
    fn ff_photos_export(id: Bytes, path: Bytes, limit: u64, network: bool) -> i32;
}

pub fn permission(access: Access) -> Permission {
    Permission::from_code(unsafe { ff_photos_permission(access == Access::AddOnly) })
}

pub fn request_permission(access: Access) -> Receiver<Permission> {
    let (sender, receiver) = mpsc::channel();
    let context = Box::into_raw(Box::new(sender)).cast();
    unsafe { ff_photos_authorize(access == Access::AddOnly, context, authorization) };
    receiver
}

extern "C" fn authorization(context: *mut c_void, value: u8) {
    let sender = unsafe { Box::from_raw(context.cast::<Sender<Permission>>()) };
    let _ = sender.send(Permission::from_code(value));
}

pub fn list(album: Option<&str>, query: Query) -> io::Result<Page<PhotoAsset>> {
    let mut result = Vec::new();
    let mut more = false;
    let limit = query.limit.clamp(1, 500);
    let kind = query.kind.map_or(0, media_type);
    let context = (&raw mut result).cast();
    status(unsafe {
        ff_photos_list(
            Bytes::new(album.unwrap_or("").as_bytes()),
            kind,
            query.offset,
            limit,
            context,
            append_photo,
            &mut more,
        )
    })?;
    Ok(Page {
        entries: result,
        next_offset: more.then(|| query.offset.saturating_add(limit)),
    })
}

extern "C" fn append_photo(context: *mut c_void, photo: Photo) {
    let output = unsafe { &mut *context.cast::<Vec<PhotoAsset>>() };
    let (id, name) = unsafe { (photo.id.string(), photo.name.string()) };
    output.push(PhotoAsset {
        id,
        name,
        kind: if photo.kind == 2 {
            Kind::Video
        } else {
            Kind::Image
        },
        width: photo.width,
        height: photo.height,
        duration_seconds: photo.duration,
        created_unix_seconds: photo.created.is_finite().then_some(photo.created),
    });
}

pub fn albums() -> io::Result<Vec<PhotoAlbum>> {
    let mut result = Vec::new();
    status(unsafe { ff_photos_albums((&raw mut result).cast(), append_album) })?;
    Ok(result)
}

extern "C" fn append_album(context: *mut c_void, id: Bytes, name: Bytes, items: usize) {
    let output = unsafe { &mut *context.cast::<Vec<PhotoAlbum>>() };
    let (id, name) = unsafe { (id.string(), name.string()) };
    output.push(PhotoAlbum {
        id,
        name,
        items: (items != usize::MAX).then_some(items),
    });
}

/// Save an existing local file to Photos. The file must remain available until completion.
pub fn save(file: &File, kind: Kind) -> Receiver<io::Result<String>> {
    let (sender, receiver) = mpsc::channel();
    let context = Box::into_raw(Box::new(sender)).cast();
    unsafe {
        ff_photos_add(
            Bytes::new(file.path().as_os_str().as_bytes()),
            media_type(kind),
            context,
            saved,
        )
    };
    receiver
}

extern "C" fn saved(context: *mut c_void, code: i32, id: Bytes) {
    let sender = unsafe { Box::from_raw(context.cast::<Sender<io::Result<String>>>()) };
    let _ = sender.send(status(code).map(|_| unsafe { id.string() }));
}

/// Export the original resource on a worker. iCloud networking is explicit.
pub fn export(id: &str, destination: &File, max_bytes: u64, network: bool) -> io::Result<()> {
    let parent = destination
        .path()
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (pending, handle) = TemporaryFile::create_in(parent)?;
    drop(handle);
    status(unsafe {
        ff_photos_export(
            Bytes::new(id.as_bytes()),
            Bytes::new(pending.path().as_os_str().as_bytes()),
            max_bytes,
            network,
        )
    })?;
    pending.persist(destination.path())
}

fn media_type(kind: Kind) -> u8 {
    match kind {
        Kind::Image => 1,
        Kind::Video => 2,
    }
}

fn status(code: i32) -> io::Result<()> {
    match code {
        0 => Ok(()),
        -1 => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Photos access is required",
        )),
        -2 => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Photos asset or album is unavailable",
        )),
        -3 => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "photo exceeds the size limit",
        )),
        code => Err(io::Error::other(format!("Photos error {code}"))),
    }
}
