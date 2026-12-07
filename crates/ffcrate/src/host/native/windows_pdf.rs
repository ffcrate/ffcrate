//! Windows.Data.Pdf through the system WinRT ABI.
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const fn guid(value: u128) -> Guid {
    Guid(
        (value >> 96) as u32,
        (value >> 80) as u16,
        (value >> 64) as u16,
        (value as u64).to_be_bytes(),
    )
}
const STREAM: Guid = guid(0x905a0fe1_bc53_11df_8c49_001e4fc686da);
const DOCUMENT_STATICS: Guid = guid(0x433a0b5f_c007_4788_90f2_08143d922599);
const OPTIONS: Guid = guid(0x3c98056f_b7cf_4c29_9a04_52d90267f425);
const ASYNC_INFO: Guid = guid(0x00000036_0000_0000_c000_000000000046);
const PNG_ENCODER: Guid = guid(0x27949969_876a_41d7_9447_568f6a35a4dc);

type Raw = *mut c_void;
type Result<T> = std::result::Result<T, String>;
type Obtain = unsafe extern "system" fn(Raw, *mut Raw) -> i32;
type StreamLoad = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32;
type Number = unsafe extern "system" fn(Raw, *mut u32) -> i32;
type SetNumber = unsafe extern "system" fn(Raw, u32) -> i32;

#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
    fn WindowsCreateString(text: *const u16, length: u32, output: *mut Raw) -> i32;
    fn WindowsDeleteString(text: Raw) -> i32;
    fn RoGetActivationFactory(name: Raw, id: *const Guid, output: *mut Raw) -> i32;
    fn RoActivateInstance(name: Raw, output: *mut Raw) -> i32;
}
#[link(name = "shcore")]
unsafe extern "system" {
    fn CreateRandomAccessStreamOnFile(
        path: *const u16,
        access: u32,
        id: *const Guid,
        output: *mut Raw,
    ) -> i32;
}

fn checked(code: i32) -> Result<()> {
    if code < 0 {
        Err(format!(
            "Windows PDF service returned 0x{:08x}",
            code as u32
        ))
    } else {
        Ok(())
    }
}

struct Apartment;
impl Apartment {
    fn new() -> Result<Self> {
        checked(unsafe { RoInitialize(1) })?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

struct Name(Raw);
impl Name {
    fn new(text: &str) -> Result<Self> {
        let wide: Vec<_> = text.encode_utf16().collect();
        let mut name = null_mut();
        checked(unsafe { WindowsCreateString(wide.as_ptr(), wide.len() as u32, &mut name) })?;
        Ok(Self(name))
    }
}
impl Drop for Name {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

struct Com(Raw);
impl Com {
    fn create(call: impl FnOnce(*mut Raw) -> i32) -> Result<Self> {
        let mut value = null_mut();
        checked(call(&mut value))?;
        if value.is_null() {
            return Err("Windows PDF service returned no object".into());
        }
        Ok(Self(value))
    }
    unsafe fn slot<T: Copy>(&self, slot: usize) -> T {
        // The indices used here are the published WinRT ABI. All types T
        // at the call sites are function pointers of the declared signature.
        let table = unsafe { *self.0.cast::<*const Raw>() };
        let function = unsafe { *table.add(slot) };
        unsafe { std::mem::transmute_copy(&function) }
    }
    fn query(&self, id: &Guid) -> Result<Self> {
        type Query = unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32;
        Com::create(|output| unsafe { self.slot::<Query>(0)(self.0, id, output) })
    }
    fn stream(path: &Path, write: bool) -> Result<Self> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        if path[..path.len() - 1].contains(&0) {
            return Err("Invalid PDF path".into());
        }
        Self::create(|out| unsafe {
            CreateRandomAccessStreamOnFile(path.as_ptr(), u32::from(write), &STREAM, out)
        })
    }
    fn wait(&self) -> Result<()> {
        let info = self.query(&ASYNC_INFO)?;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let mut status = 0;
            checked(unsafe { info.slot::<Number>(7)(info.0, &mut status) })?;
            if status == 1 {
                return Ok(());
            }
            if status == 2 {
                return Err("PDF operation was cancelled".into());
            }
            if status == 3 {
                let mut error = 0;
                checked(unsafe { info.slot::<Number>(8)(info.0, &mut error) })?;
                return Err(format!("Windows PDF operation failed (0x{error:08x})"));
            }
            if Instant::now() >= deadline {
                type Cancel = unsafe extern "system" fn(Raw) -> i32;
                unsafe { info.slot::<Cancel>(9)(info.0) };
                return Err("PDF operation timed out".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        type Release = unsafe extern "system" fn(Raw) -> u32;
        unsafe { self.slot::<Release>(2)(self.0) };
    }
}

pub(super) fn document(fields: &[String]) -> Result<Vec<String>> {
    let [command, locator, ..] = fields else {
        return Err("Expected a PDF".into());
    };
    let path = Path::new(locator);
    if !path.is_absolute()
        || !path.is_file()
        || path
            .metadata()
            .map_or(true, |file| file.len() > 512 * 1024 * 1024)
    {
        return Err("Expected a local PDF within the file size limit".into());
    }
    let _runtime = Apartment::new()?;
    let source = Com::stream(path, false)?;
    let name = Name::new("Windows.Data.Pdf.PdfDocument")?;
    let factory =
        Com::create(|out| unsafe { RoGetActivationFactory(name.0, &DOCUMENT_STATICS, out) })?;
    let loading =
        Com::create(|out| unsafe { factory.slot::<StreamLoad>(8)(factory.0, source.0, out) })?;
    loading.wait()?;
    let document = Com::create(|out| unsafe { loading.slot::<Obtain>(8)(loading.0, out) })?;
    let mut pages = 0;
    checked(unsafe { document.slot::<Number>(7)(document.0, &mut pages) })?;
    if command == "info" {
        return Ok(vec![pages.to_string()]);
    }
    let [_, _, index, width, height] = fields else {
        return Err("Expected a page and dimensions".into());
    };
    let index = index
        .parse::<u32>()
        .ok()
        .filter(|&value| value < pages)
        .ok_or("PDF page is out of range")?;
    let width = width.parse::<u32>().unwrap_or(1).clamp(1, 4096);
    let height = height.parse::<u32>().unwrap_or(1).clamp(1, 4096);
    type Page = unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32;
    let page = Com::create(|out| unsafe { document.slot::<Page>(6)(document.0, index, out) })?;
    type Size = unsafe extern "system" fn(Raw, *mut [f32; 2]) -> i32;
    let mut size = [0.; 2];
    checked(unsafe { page.slot::<Size>(10)(page.0, &mut size) })?;
    if size.iter().any(|value| !value.is_finite() || *value <= 0.) {
        return Err("Invalid PDF page bounds".into());
    }
    let scale = (width as f32 / size[0]).min(height as f32 / size[1]);
    let name = Name::new("Windows.Data.Pdf.PdfPageRenderOptions")?;
    let options = Com::create(|out| unsafe { RoActivateInstance(name.0, out) })?.query(&OPTIONS)?;
    type Encoder = unsafe extern "system" fn(Raw, Guid) -> i32;
    checked(unsafe {
        options.slot::<SetNumber>(9)(options.0, (size[0] * scale).round().max(1.) as u32)
    })?;
    checked(unsafe {
        options.slot::<SetNumber>(11)(options.0, (size[1] * scale).round().max(1.) as u32)
    })?;
    checked(unsafe { options.slot::<Encoder>(17)(options.0, PNG_ENCODER) })?;
    let output = super::fresh_image_path("pdf")?;
    let result = (|| {
        let target = Com::stream(&output, true)?;
        type Render = unsafe extern "system" fn(Raw, Raw, Raw, *mut Raw) -> i32;
        let render =
            Com::create(|out| unsafe { page.slot::<Render>(7)(page.0, target.0, options.0, out) })?;
        render.wait()?;
        type Done = unsafe extern "system" fn(Raw) -> i32;
        checked(unsafe { render.slot::<Done>(8)(render.0) })
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&output);
        return Err(error);
    }
    Ok(vec![
        output.to_string_lossy().into_owned(),
        "image/png".into(),
    ])
}
