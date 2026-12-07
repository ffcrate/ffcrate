//! Media Foundation source reader and a single outstanding async frame request.
use super::super::windows_com::{
    self as com, AGILE, Apartment, Com, FAIL, Guid, HString, IUNKNOWN, NO_INTERFACE, Raw,
    SystemLibrary, check, guid, slot,
};
use std::{
    ptr::{null, null_mut},
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
};

const SOURCE_TYPE: Guid = guid(0xc60ac5fe_252a_478f_a0ef_bc8fa5f7cad3);
const VIDEO_DEVICE: Guid = guid(0x8ac3587a_4ae7_42d8_99e0_0a6013eef90f);
const DEVICE_LINK: Guid = guid(0x58f0aad8_22bf_4f8a_bb3d_d2c4978c6e2f);
const SOURCE: Guid = guid(0x279a808d_aec7_40c8_9c6b_a6b492c78a66);
const VIDEO_PROCESSING: Guid = guid(0xfb394f3d_ccf1_42ee_bbb3_f9b845d5681d);
const ASYNC_CALLBACK: Guid = guid(0x1e3dbeac_bb43_4c35_b507_cd644464c965);
const CALLBACK: Guid = guid(0xdeec8d99_fa1d_4d82_84c2_2c8969944867);
const MAJOR_TYPE: Guid = guid(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
const SUBTYPE: Guid = guid(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const VIDEO: Guid = guid(0x73646976_0000_0010_8000_00aa00389b71);
const RGB32: Guid = guid(0x00000016_0000_0010_8000_00aa00389b71);
const FRAME_SIZE: Guid = guid(0x1652c33d_d6b2_4012_b834_72030849a37d);
const STRIDE: Guid = guid(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const BUFFER_2D: Guid = guid(0x33ae5ea6_4316_436f_8ddd_d73d22f829ec);
const DEVICE_INFO: Guid = guid(0xc17f100e_3a46_4a78_8013_769dc9b97390);
const FIRST_VIDEO: u32 = (-4_i32) as u32;

type GetNumber = unsafe extern "system" fn(Raw, *const Guid, *mut u32) -> i32;
type GetWideNumber = unsafe extern "system" fn(Raw, *const Guid, *mut u64) -> i32;
type SetNumber = unsafe extern "system" fn(Raw, *const Guid, u32) -> i32;
type SetGuid = unsafe extern "system" fn(Raw, *const Guid, *const Guid) -> i32;
type SetObject = unsafe extern "system" fn(Raw, *const Guid, Raw) -> i32;
type CreateAttributes = unsafe extern "system" fn(*mut Raw, u32) -> i32;
type Shutdown = unsafe extern "system" fn() -> i32;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: Raw);
}

struct Foundation {
    attributes: CreateAttributes,
    shutdown: Shutdown,
    platform: SystemLibrary,
}
impl Foundation {
    fn start() -> com::Result<Self> {
        type Start = unsafe extern "system" fn(u32, u32) -> i32;
        let platform = SystemLibrary::open("mfplat.dll")?;
        let (start, shutdown, attributes) = unsafe {
            (
                platform.symbol::<Start>(c"MFStartup")?,
                platform.symbol(c"MFShutdown")?,
                platform.symbol(c"MFCreateAttributes")?,
            )
        };
        check(unsafe { start(0x0002_0070, 0) })?;
        Ok(Self {
            attributes,
            shutdown,
            platform,
        })
    }
}
impl Drop for Foundation {
    fn drop(&mut self) {
        unsafe { (self.shutdown)() };
    }
}

struct Source(Com);
impl Drop for Source {
    fn drop(&mut self) {
        let _ = unsafe { self.0.call(12) };
    }
}

pub(super) struct Reader {
    object: Com,
    callback: Arc<Callback>,
    pub(super) frames: Receiver<com::Result<Option<Frame>>>,
    _source: Source,
    _library: SystemLibrary,
    _capture: SystemLibrary,
    _foundation: Foundation,
    _apartment: Apartment,
}

impl Reader {
    pub(super) fn open(front: bool) -> com::Result<Self> {
        type Open = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32;
        type MakeType = unsafe extern "system" fn(*mut Raw) -> i32;
        type SetType = unsafe extern "system" fn(Raw, u32, *const u32, Raw) -> i32;
        let apartment = Apartment::new(true)?;
        let foundation = Foundation::start()?;
        let capture = SystemLibrary::open("mf.dll")?;
        let library = SystemLibrary::open("mfreadwrite.dll")?;
        let source = find_source(&foundation, &capture, front)?;
        let (sender, frames) = mpsc::sync_channel(1);
        let callback = Arc::new(Callback {
            vtable: &TABLE,
            sender,
            format: std::sync::OnceLock::new(),
        });
        let settings = Com::new(|out| unsafe { (foundation.attributes)(out, 2) })?;
        let raw = Arc::into_raw(Arc::clone(&callback));
        let status = unsafe {
            settings.slot::<SetObject>(27)(settings.0, &ASYNC_CALLBACK, raw.cast_mut().cast())
        };
        drop(unsafe { Arc::from_raw(raw) });
        check(status)?;
        check(unsafe { settings.slot::<SetNumber>(21)(settings.0, &VIDEO_PROCESSING, 1) })?;
        let open = unsafe { library.symbol::<Open>(c"MFCreateSourceReaderFromMediaSource") }?;
        let object = Com::new(|out| unsafe { open(source.0.0, settings.0, out) })?;
        let create = unsafe { foundation.platform.symbol::<MakeType>(c"MFCreateMediaType") }?;
        let output = Com::new(|out| unsafe { create(out) })?;
        for (key, value) in [(&MAJOR_TYPE, &VIDEO), (&SUBTYPE, &RGB32)] {
            check(unsafe { output.slot::<SetGuid>(24)(output.0, key, value) })?;
        }
        check(unsafe { object.slot::<SetType>(7)(object.0, FIRST_VIDEO, null(), output.0) })?;
        let result = Self {
            object,
            callback,
            frames,
            _source: source,
            _library: library,
            _capture: capture,
            _foundation: foundation,
            _apartment: apartment,
        };
        result
            .callback
            .format
            .set(result.format()?)
            .map_err(|_| FAIL)?;
        Ok(result)
    }

    fn format(&self) -> com::Result<Format> {
        type MediaType = unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32;
        let media = Com::new(|out| unsafe {
            self.object.slot::<MediaType>(6)(self.object.0, FIRST_VIDEO, out)
        })?;
        let mut size = 0;
        check(unsafe { media.slot::<GetWideNumber>(8)(media.0, &FRAME_SIZE, &mut size) })?;
        let width = (size >> 32) as usize;
        let height = size as u32 as usize;
        if width < 24 || height < 24 || width > 4096 || height > 4096 || width * height > 4_194_304
        {
            return Err(FAIL);
        }
        let mut stride = 0;
        let stride = if unsafe { media.slot::<GetNumber>(7)(media.0, &STRIDE, &mut stride) } >= 0 {
            stride as i32
        } else {
            type DefaultStride = unsafe extern "system" fn(u32, u32, *mut i32) -> i32;
            let function = unsafe {
                self._foundation
                    .platform
                    .symbol::<DefaultStride>(c"MFGetStrideForBitmapInfoHeader")
            }?;
            let mut stride = 0;
            check(unsafe { function(22, width as u32, &mut stride) })?;
            stride
        };
        if (stride.unsigned_abs() as usize) < width * 4 {
            return Err(FAIL);
        }
        Ok(Format {
            width,
            height,
            stride,
        })
    }

    pub(super) fn request(&self) -> com::Result<()> {
        type Sample =
            unsafe extern "system" fn(Raw, u32, u32, *mut u32, *mut u32, *mut i64, *mut Raw) -> i32;
        check(unsafe {
            self.object.slot::<Sample>(9)(
                self.object.0,
                FIRST_VIDEO,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        })
    }
}

fn find_source(
    foundation: &Foundation,
    capture: &SystemLibrary,
    front: bool,
) -> com::Result<Source> {
    type Enumerate = unsafe extern "system" fn(Raw, *mut *mut Raw, *mut u32) -> i32;
    type Activate = unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32;
    let attrs = Com::new(|out| unsafe { (foundation.attributes)(out, 1) })?;
    check(unsafe { attrs.slot::<SetGuid>(24)(attrs.0, &SOURCE_TYPE, &VIDEO_DEVICE) })?;
    let enumerate = unsafe { capture.symbol::<Enumerate>(c"MFEnumDeviceSources") }?;
    let mut buffer = null_mut();
    let mut count = 0;
    check(unsafe { enumerate(attrs.0, &mut buffer, &mut count) })?;
    let devices: Vec<_> = (0..count as usize)
        .map(|index| Com(unsafe { *buffer.add(index) }))
        .collect();
    unsafe { CoTaskMemFree(buffer.cast()) };
    let requested = if front { 1 } else { 2 };
    let mut fallback = None;
    let mut selected = None;
    for device in &devices {
        match facing(device) {
            Some(panel) if panel == requested => {
                selected = Some(device);
                break;
            }
            None | Some(0) if fallback.is_none() => fallback = Some(device),
            _ => {}
        }
    }
    let device = selected
        .or(fallback)
        .or(devices.first())
        .ok_or(0x80070490_u32 as i32)?;
    Com::new(|out| unsafe { device.slot::<Activate>(33)(device.0, &SOURCE, out) }).map(Source)
}

fn facing(device: &Com) -> Option<i32> {
    type SymbolicLink = unsafe extern "system" fn(Raw, *const Guid, *mut *mut u16, *mut u32) -> i32;
    type Open = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32;
    type Panel = unsafe extern "system" fn(Raw, *mut i32) -> i32;
    let (mut link, mut length) = (null_mut(), 0);
    check(unsafe {
        device.slot::<SymbolicLink>(13)(device.0, &DEVICE_LINK, &mut link, &mut length)
    })
    .ok()?;
    let identifier = if length == 0 {
        String::new()
    } else {
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(link, length as usize) })
    };
    unsafe { CoTaskMemFree(link.cast()) };
    let identifier = HString::new(&identifier).ok()?;
    let factory = Com::factory(
        "Windows.Devices.Enumeration.DeviceInformation",
        &DEVICE_INFO,
    )
    .ok()?;
    let task =
        Com::new(|out| unsafe { factory.slot::<Open>(6)(factory.0, identifier.0, out) }).ok()?;
    let info = task.result().ok()?;
    let enclosure = unsafe { info.get(10) }.ok()?;
    let mut panel = 0;
    check(unsafe { enclosure.slot::<Panel>(8)(enclosure.0, &mut panel) }).ok()?;
    Some(panel)
}

#[derive(Clone, Copy)]
struct Format {
    width: usize,
    height: usize,
    stride: i32,
}
pub(super) struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Format {
    fn copy(self, sample: Raw) -> com::Result<Frame> {
        type Lock = unsafe extern "system" fn(Raw, *mut *mut u8, *mut u32, *mut u32) -> i32;
        type Lock2D = unsafe extern "system" fn(
            Raw,
            i32,
            *mut *mut u8,
            *mut i32,
            *mut *mut u8,
            *mut u32,
        ) -> i32;
        let buffer = Com::new(|out| unsafe { slot::<com::Get>(sample, 41)(sample, out) })?;
        let mut address = null_mut();
        let mut length = 0;
        if let Ok(two_dimensional) = buffer.query(&BUFFER_2D) {
            let mut top = null_mut();
            let mut stride = 0;
            check(unsafe {
                two_dimensional.slot::<Lock2D>(10)(
                    two_dimensional.0,
                    1,
                    &mut top,
                    &mut stride,
                    &mut address,
                    &mut length,
                )
            })?;
            let frame = self.rows(address, length as usize, top as usize, stride);
            let _ = unsafe { two_dimensional.call(4) };
            return frame;
        }
        check(unsafe { buffer.slot::<Lock>(3)(buffer.0, &mut address, null_mut(), &mut length) })?;
        let start = if self.stride < 0 {
            (self.height - 1) * self.stride.unsigned_abs() as usize
        } else {
            0
        };
        let frame = self.rows(
            address,
            length as usize,
            (address as usize).saturating_add(start),
            self.stride,
        );
        let _ = unsafe { buffer.call(4) };
        frame
    }

    fn rows(self, buffer: *const u8, length: usize, top: usize, stride: i32) -> com::Result<Frame> {
        let count = self.width * 4;
        if buffer.is_null() || (stride.unsigned_abs() as usize) < count {
            return Err(FAIL);
        }
        let top = top.checked_sub(buffer as usize).ok_or(FAIL)?;
        let mut pixels = Vec::with_capacity(count * self.height);
        for y in 0..self.height {
            let offset = top
                .checked_add_signed(y as isize * stride as isize)
                .ok_or(FAIL)?;
            if offset.checked_add(count).is_none_or(|end| end > length) {
                return Err(FAIL);
            }
            pixels.extend_from_slice(unsafe {
                std::slice::from_raw_parts(buffer.add(offset), count)
            });
        }
        Ok(Frame {
            width: self.width,
            height: self.height,
            pixels,
        })
    }
}

#[repr(C)]
struct Callback {
    vtable: &'static Table,
    sender: SyncSender<com::Result<Option<Frame>>>,
    format: std::sync::OnceLock<Format>,
}
#[repr(C)]
struct Table {
    query: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32,
    add_ref: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
    sample: unsafe extern "system" fn(Raw, i32, u32, u32, i64, Raw) -> i32,
    flush: unsafe extern "system" fn(Raw, u32) -> i32,
    event: unsafe extern "system" fn(Raw, u32, Raw) -> i32,
}
static TABLE: Table = Table {
    query,
    add_ref,
    release,
    sample,
    flush,
    event,
};

unsafe extern "system" fn query(raw: Raw, iid: *const Guid, out: *mut Raw) -> i32 {
    unsafe { *out = null_mut() };
    if ![CALLBACK, IUNKNOWN, AGILE].contains(unsafe { &*iid }) {
        return NO_INTERFACE;
    }
    unsafe {
        add_ref(raw);
        *out = raw;
    }
    0
}
unsafe extern "system" fn add_ref(raw: Raw) -> u32 {
    unsafe { Arc::increment_strong_count(raw.cast::<Callback>()) };
    2
}
unsafe extern "system" fn release(raw: Raw) -> u32 {
    unsafe { Arc::decrement_strong_count(raw.cast::<Callback>()) };
    1
}
unsafe extern "system" fn sample(
    raw: Raw,
    status: i32,
    _: u32,
    flags: u32,
    _: i64,
    sample: Raw,
) -> i32 {
    let receiver = unsafe { &*raw.cast::<Callback>() };
    let frame = if status < 0 {
        Err(status)
    } else if flags & (1 | 2 | 32) != 0 {
        Err(FAIL)
    } else if sample.is_null() {
        Ok(None)
    } else {
        receiver
            .format
            .get()
            .ok_or(FAIL)
            .and_then(|format| format.copy(sample))
            .map(Some)
    };
    let _ = receiver.sender.try_send(frame);
    0
}
unsafe extern "system" fn flush(_: Raw, _: u32) -> i32 {
    0
}
unsafe extern "system" fn event(_: Raw, _: u32, _: Raw) -> i32 {
    0
}
