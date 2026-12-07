//! Portable, uncompressed ZIP output for a Windows directory or executable.
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};

struct Entry {
    name: String,
    file: PathBuf,
    size: u32,
    checksum: u32,
    offset: u32,
}

pub fn portable(app: &Path, dest: &Path, webview2_loader: bool) -> io::Result<()> {
    let mut entries = Vec::new();
    if app.is_dir() {
        scan(app, app, &mut entries)?;
    } else {
        let folder = app.parent().unwrap_or(Path::new("."));
        entries.push(entry(folder, app)?);
        if webview2_loader {
            entries.push(entry(folder, &folder.join("WebView2Loader.dll"))?);
        }
    }
    if entries.is_empty() || entries.len() > u16::MAX as usize {
        return Err(io::Error::other("ZIP needs one to 65535 files"));
    }
    entries.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let mut out = File::create_new(dest)?;
    let result = write_zip(&mut out, &mut entries);
    drop(out);
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}
fn scan(base: &Path, folder: &Path, output: &mut Vec<Entry>) -> io::Result<()> {
    for item in fs::read_dir(folder)? {
        let item = item?;
        let kind = item.file_type()?;
        if kind.is_dir() {
            scan(base, &item.path(), output)?;
        } else if kind.is_file() {
            output.push(entry(base, &item.path())?);
        } else {
            return Err(io::Error::other("portable folder contains a special file"));
        }
    }
    Ok(())
}
fn entry(base: &Path, file: &Path) -> io::Result<Entry> {
    let name = file
        .strip_prefix(base)
        .map_err(io::Error::other)?
        .components()
        .map(|part| {
            part.as_os_str()
                .to_str()
                .ok_or_else(|| io::Error::other("ZIP paths must be Unicode"))
        })
        .collect::<Result<Vec<_>, _>>()?
        .join("/");
    if name.len() > u16::MAX as usize {
        return Err(io::Error::other("path is too long for ZIP"));
    }
    let mut data = File::open(file)?;
    let size = data
        .metadata()?
        .len()
        .try_into()
        .map_err(|_| io::Error::other("file needs ZIP64"))?;
    let checksum = crc32(&mut data)?;
    Ok(Entry {
        name,
        file: file.to_owned(),
        size,
        checksum,
        offset: 0,
    })
}
fn crc32(data: &mut File) -> io::Result<u32> {
    let table: [u32; 256] = std::array::from_fn(|i| {
        (0..8).fold(i as u32, |crc, _| {
            (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 }
        })
    });
    let mut crc = u32::MAX;
    let mut buffer = [0; 32768];
    loop {
        let size = data.read(&mut buffer)?;
        if size == 0 {
            return Ok(!crc);
        }
        for &byte in &buffer[..size] {
            crc = (crc >> 8) ^ table[((crc ^ u32::from(byte)) & 0xff) as usize];
        }
    }
}
fn short(out: &mut File, value: u16) -> io::Result<()> {
    out.write_all(&value.to_le_bytes())
}
fn long(out: &mut File, value: u32) -> io::Result<()> {
    out.write_all(&value.to_le_bytes())
}
fn offset(out: &mut File) -> io::Result<u32> {
    out.stream_position()?
        .try_into()
        .map_err(|_| io::Error::other("archive needs ZIP64"))
}
fn fields(out: &mut File, file: &Entry) -> io::Result<()> {
    for val in [20, 0x800, 0, 0, 33] {
        short(out, val)?;
    }
    for val in [file.checksum, file.size, file.size] {
        long(out, val)?;
    }
    short(out, file.name.len() as u16)?;
    short(out, 0)
}
fn write_zip(out: &mut File, entries: &mut [Entry]) -> io::Result<()> {
    for file in &mut *entries {
        file.offset = offset(out)?;
        long(out, 0x0403_4b50)?;
        fields(out, file)?;
        out.write_all(file.name.as_bytes())?;
        let mut input = File::open(&file.file)?;
        if io::copy(&mut input, out)? != u64::from(file.size) {
            return Err(io::Error::other("file size changed during packaging"));
        }
    }
    let start = offset(out)?;
    for file in &*entries {
        long(out, 0x0201_4b50)?;
        short(out, 20)?;
        fields(out, file)?;
        for _ in 0..3 {
            short(out, 0)?;
        }
        long(out, 0)?;
        long(out, file.offset)?;
        out.write_all(file.name.as_bytes())?;
    }
    let end = offset(out)?;
    long(out, 0x0605_4b50)?;
    for val in [0, 0, entries.len() as u16, entries.len() as u16] {
        short(out, val)?;
    }
    long(out, end - start)?;
    long(out, start)?;
    short(out, 0)
}
