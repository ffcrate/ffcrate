use super::*;
use crate::system::{Reply, Status};

const UNICODE: u32 = 13;

struct OpenClipboardGuard;
impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

fn failure(message: &str) -> Reply {
    Reply::error(Status::Failed, message)
}

pub(in super::super) fn request(window: u64, fields: &[String]) -> Reply {
    if unsafe { OpenClipboard(handle(window)) } == 0 {
        return failure("Could not open the Windows clipboard");
    }
    let _clipboard = OpenClipboardGuard;
    let html = unsafe { RegisterClipboardFormatW(wide("HTML Format").as_ptr()) };
    let text_bytes = |text: &str| {
        wide(text)
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    match fields {
        [verb] if verb == "read" => read(html),
        [verb, kind, value] if verb == "write" && kind == "text" => {
            write(&[(UNICODE, text_bytes(value))])
        }
        [verb, kind, markup, text] if verb == "write" && kind == "html" && html != 0 => {
            write(&[(UNICODE, text_bytes(text)), (html, html_packet(markup))])
        }
        [verb, kind, _, mime, source] if verb == "write" && kind == "image" => {
            if mime != "image/png" {
                return Reply::error(
                    Status::Unsupported,
                    "Windows clipboard image writes accept PNG",
                );
            }
            let path = Path::new(source);
            let Some(bytes) = std::fs::metadata(path)
                .ok()
                .filter(|file| file.is_file() && file.len() <= 64 * 1024 * 1024)
                .and_then(|_| std::fs::read(path).ok())
                .filter(|data| data.starts_with(b"\x89PNG\r\n\x1a\n"))
            else {
                return failure("The clipboard source is not a readable PNG");
            };
            let format = unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) };
            if format == 0 {
                return failure("Could not register the PNG clipboard format");
            }
            write(&[(format, bytes)])
        }
        _ => failure("Unknown clipboard request"),
    }
}

fn read(html: u32) -> Reply {
    let text = clipboard_bytes(UNICODE).map(|data| {
        String::from_utf16_lossy(
            &data
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .take_while(|unit| *unit != 0)
                .collect::<Vec<_>>(),
        )
    });
    if let Some(fragment) =
        clipboard_bytes(html).and_then(|bytes| html_fragment(&bytes).map(str::to_owned))
    {
        return Reply::ready(vec!["html".into(), fragment, text.unwrap_or_default()]);
    }
    if let Some((format, bytes)) = clipboard_picture() {
        static ASSETS: std::sync::LazyLock<std::sync::Mutex<super::super::ClipboardAssets>> =
            std::sync::LazyLock::new(|| {
                std::sync::Mutex::new(super::super::ClipboardAssets::default())
            });
        if let Some(path) = ASSETS
            .lock()
            .ok()
            .and_then(|mut assets| assets.store(&bytes, format))
        {
            let (name, mime) = if format == 1 {
                ("clipboard.png", "image/png")
            } else {
                ("clipboard.bmp", "image/bmp")
            };
            return Reply::ready(vec!["image".into(), name.into(), mime.into(), path]);
        }
        return failure("Could not store the clipboard image");
    }
    Reply::ready(text.map_or_else(Vec::new, |text| vec!["text".into(), text]))
}

struct ClipboardMemory(Handle);
impl ClipboardMemory {
    fn new(bytes: &[u8]) -> Option<Self> {
        let value = Self(unsafe { GlobalAlloc(2, bytes.len()) });
        if value.0.is_null() {
            return None;
        }
        let pointer = unsafe { GlobalLock(value.0).cast::<u8>() };
        if pointer.is_null() {
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
            GlobalUnlock(value.0);
        }
        Some(value)
    }
}
impl Drop for ClipboardMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GlobalFree(self.0) };
        }
    }
}

fn write(values: &[(u32, Vec<u8>)]) -> Reply {
    let failed = || failure("Windows could not publish the clipboard content");
    let Some(prepared) = values
        .iter()
        .map(|(format, bytes)| ClipboardMemory::new(bytes).map(|value| (*format, value)))
        .collect::<Option<Vec<_>>>()
    else {
        return failed();
    };
    if unsafe { EmptyClipboard() } == 0 {
        return failed();
    }
    for (format, mut memory) in prepared {
        if unsafe { SetClipboardData(format, memory.0) }.is_null() {
            return failed();
        }
        memory.0 = null_mut();
    }
    Reply::ready(Vec::new())
}

fn html_fragment(bytes: &[u8]) -> Option<&str> {
    let read = |key: &str| {
        bytes
            .split(|byte| *byte == b'\n')
            .take(12)
            .find_map(|line| {
                std::str::from_utf8(line)
                    .ok()?
                    .strip_prefix(key)?
                    .trim()
                    .parse::<usize>()
                    .ok()
            })
    };
    std::str::from_utf8(bytes.get(read("StartFragment:")?..read("EndFragment:")?)?).ok()
}

fn html_packet(fragment: &str) -> Vec<u8> {
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let header = |start, end, fragment_start, fragment_end| {
        format!(
            "Version:1.0\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\nStartFragment:{fragment_start:010}\r\nEndFragment:{fragment_end:010}\r\n"
        )
    };
    let start = header(0, 0, 0, 0).len();
    let fragment_start = start + prefix.len();
    let fragment_end = fragment_start + fragment.len();
    format!(
        "{}{prefix}{fragment}{suffix}\0",
        header(
            start,
            fragment_end + suffix.len(),
            fragment_start,
            fragment_end
        )
    )
    .into_bytes()
}
