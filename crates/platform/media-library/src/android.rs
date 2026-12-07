//! Android MediaStore over the first-party Activity bridge.
use super::{Kind, Page, Query};
use ffcrate_android_bridge::{self as bridge, Reader};
use ffcrate_files::{File, TemporaryFile};
use std::{
    io,
    path::Path,
    sync::mpsc::{self, Receiver},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Permission {
    pub images: bool,
    pub videos: bool,
    pub selected_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaAsset {
    pub uri: String,
    pub name: String,
    pub album_id: String,
    pub kind: Kind,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub duration_millis: u64,
    pub created_unix_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaAlbum {
    pub id: String,
    pub name: String,
    pub items: u64,
    pub bytes: u64,
}

pub fn permission() -> io::Result<Permission> {
    read_permission(&[0])
}

pub fn request_permission(kind: Option<Kind>) -> io::Result<Receiver<io::Result<Permission>>> {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("ffcrate-media-permission".into())
        .spawn(move || {
            let _ = send.send(read_permission(&[1, code(kind)]));
        })?;
    Ok(receive)
}

fn read_permission(request: &[u8]) -> io::Result<Permission> {
    let response = bridge::call(8, request).map_err(io::Error::other)?;
    let mask = Reader::new(&response).flag().map_err(io::Error::other)?;
    Ok(Permission {
        images: mask & 1 != 0,
        videos: mask & 2 != 0,
        selected_only: mask & 4 != 0,
    })
}

pub fn list(album: Option<&str>, query: Query) -> io::Result<Page<MediaAsset>> {
    let mut request = vec![2, code(query.kind)];
    let limit = query.limit.clamp(1, 500) as u32;
    request.extend_from_slice(&(query.offset.min(i32::MAX as usize) as u32).to_be_bytes());
    request.extend_from_slice(&limit.to_be_bytes());
    bridge::string(&mut request, album.unwrap_or(""));
    let response = bridge::call(8, &request).map_err(io::Error::other)?;
    let mut reader = Reader::new(&response);
    let more = reader.flag().map_err(io::Error::other)? != 0;
    let count = reader.u32().map_err(io::Error::other)?;
    if count > limit {
        return Err(io::Error::other("invalid MediaStore result"));
    }
    let entries = (0..count)
        .map(|_| parse_asset(&mut reader))
        .collect::<Result<_, _>>()
        .map_err(io::Error::other)?;
    Ok(Page {
        entries,
        next_offset: more.then(|| query.offset.saturating_add(limit as usize)),
    })
}

fn parse_asset(reader: &mut Reader<'_>) -> Result<MediaAsset, String> {
    Ok(MediaAsset {
        uri: reader.string()?,
        name: reader.string()?,
        album_id: reader.string()?,
        kind: if reader.flag()? == 2 {
            Kind::Video
        } else {
            Kind::Image
        },
        bytes: reader.i64()?.max(0) as u64,
        width: reader.u32()?,
        height: reader.u32()?,
        duration_millis: reader.i64()?.max(0) as u64,
        created_unix_seconds: reader.i64()?.max(0) as u64,
    })
}

pub fn albums() -> io::Result<Vec<MediaAlbum>> {
    let response = bridge::call(8, &[3]).map_err(io::Error::other)?;
    let mut reader = Reader::new(&response);
    let count = reader.u32().map_err(io::Error::other)?;
    let assets = (0..count)
        .map(|_| {
            Ok::<_, String>(MediaAlbum {
                id: reader.string()?,
                name: reader.string()?,
                items: reader.i64()?.max(0) as u64,
                bytes: reader.i64()?.max(0) as u64,
            })
        })
        .collect::<Result<_, _>>()
        .map_err(io::Error::other)?;
    Ok(assets)
}

/// Publish app-owned media through MediaStore. Available on Android 10 and later.
pub fn save(source: &File, kind: Kind, album: Option<&str>) -> io::Result<String> {
    let mut request = vec![4, code(Some(kind))];
    bridge::string(&mut request, &source.path().to_string_lossy());
    bridge::string(&mut request, album.unwrap_or("FFCrate"));
    let response = bridge::call(8, &request).map_err(io::Error::other)?;
    Reader::new(&response).string().map_err(io::Error::other)
}

pub fn export(uri: &str, destination: &File, limit: u64) -> io::Result<()> {
    let parent = destination
        .path()
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (pending, file) = TemporaryFile::create_in(parent)?;
    drop(file);
    let mut request = vec![5];
    bridge::string(&mut request, uri);
    bridge::string(&mut request, &pending.path().to_string_lossy());
    request.extend_from_slice(&limit.min(i64::MAX as u64).to_be_bytes());
    bridge::call(8, &request).map_err(io::Error::other)?;
    pending.persist(destination.path())
}

fn code(kind: Option<Kind>) -> u8 {
    match kind {
        Some(Kind::Image) => 1,
        Some(Kind::Video) => 2,
        None => 0,
    }
}
