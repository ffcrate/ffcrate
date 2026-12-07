use crate::Bitmap;
use std::path::Path;

#[cfg(target_os = "macos")]
pub(crate) fn vector(bytes: &[u8]) -> Result<Bitmap, String> {
    use crate::svg::SIDE;
    unsafe extern "C" {
        fn ffcrate_icon_render(
            input: *const u8,
            length: usize,
            output: *mut u8,
            side: usize,
        ) -> bool;
    }
    let mut bitmap = Bitmap::blank(SIDE, SIDE);
    let ok = unsafe {
        ffcrate_icon_render(
            bytes.as_ptr(),
            bytes.len(),
            bitmap.pixels.as_mut_ptr().cast(),
            SIDE,
        )
    };
    if ok && bitmap.pixels.iter().any(|rgba| rgba[3] >= 64) {
        Ok(bitmap)
    } else {
        Err("AppKit could not render the artwork".into())
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn vector(_: &[u8]) -> Result<Bitmap, String> {
    Err("using the portable SVG renderer".into())
}

#[cfg(target_os = "macos")]
pub(crate) fn bitmap(_: &Path, bytes: &[u8]) -> Result<Bitmap, String> {
    vector(bytes)
}

#[cfg(target_os = "windows")]
pub(crate) fn bitmap(path: &Path, _: &[u8]) -> Result<Bitmap, String> {
    use crate::svg::SIDE;
    use std::{
        ffi::c_void,
        os::windows::ffi::OsStrExt,
        ptr::{null, null_mut},
    };
    type Handle = *mut c_void;
    #[repr(C)]
    struct Startup {
        version: u32,
        debug: *const c_void,
        background: i32,
        codecs: i32,
    }
    #[link(name = "gdiplus")]
    unsafe extern "system" {
        fn GdiplusStartup(token: *mut usize, input: *const Startup, output: Handle) -> i32;
        fn GdiplusShutdown(token: usize);
        fn GdipLoadImageFromFile(path: *const u16, img: *mut Handle) -> i32;
        fn GdipGetImageWidth(img: Handle, out: *mut u32) -> i32;
        fn GdipGetImageHeight(img: Handle, out: *mut u32) -> i32;
        fn GdipCreateBitmapFromScan0(
            w: i32,
            h: i32,
            stride: i32,
            format: i32,
            pixels: *mut u8,
            img: *mut Handle,
        ) -> i32;
        fn GdipGetImageGraphicsContext(img: Handle, graphics: *mut Handle) -> i32;
        fn GdipSetInterpolationMode(graphics: Handle, mode: i32) -> i32;
        fn GdipDrawImageRectI(graphics: Handle, img: Handle, x: i32, y: i32, w: i32, h: i32)
        -> i32;
        fn GdipDeleteGraphics(graphics: Handle) -> i32;
        fn GdipDisposeImage(img: Handle) -> i32;
    }
    let mut image = Bitmap::blank(SIDE, SIDE);
    let filename: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut token = 0;
        if GdiplusStartup(
            &mut token,
            &Startup {
                version: 1,
                debug: null(),
                background: 0,
                codecs: 0,
            },
            null_mut(),
        ) != 0
        {
            return Err("GDI+ could not start".into());
        }
        let (mut input, mut target, mut graphics) = (null_mut(), null_mut(), null_mut());
        let (mut width, mut height) = (0, 0);
        let loaded = GdipLoadImageFromFile(filename.as_ptr(), &mut input) == 0
            && GdipGetImageWidth(input, &mut width) == 0
            && GdipGetImageHeight(input, &mut height) == 0
            && width > 0
            && height > 0
            && GdipCreateBitmapFromScan0(
                SIDE as i32,
                SIDE as i32,
                (SIDE * 4) as i32,
                0x0026_200a,
                image.pixels.as_mut_ptr().cast(),
                &mut target,
            ) == 0
            && GdipGetImageGraphicsContext(target, &mut graphics) == 0;
        let ok = if loaded {
            let scale = SIDE as f64 * 0.92 / f64::from(width.max(height));
            let (w, h) = (
                (f64::from(width) * scale).round() as i32,
                (f64::from(height) * scale).round() as i32,
            );
            GdipSetInterpolationMode(graphics, 7);
            GdipDrawImageRectI(
                graphics,
                input,
                (SIDE as i32 - w) / 2,
                (SIDE as i32 - h) / 2,
                w,
                h,
            ) == 0
        } else {
            false
        };
        if !graphics.is_null() {
            GdipDeleteGraphics(graphics);
        }
        for handle in [target, input] {
            if !handle.is_null() {
                GdipDisposeImage(handle);
            }
        }
        GdiplusShutdown(token);
        if !ok {
            return Err("GDI+ could not render the bitmap".into());
        }
    }
    for rgba in &mut image.pixels {
        rgba.swap(0, 2);
    }
    Ok(image)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn bitmap(_: &Path, _: &[u8]) -> Result<Bitmap, String> {
    Err("use SVG or BMP in the portable converter".into())
}
