//! Camera, Live Photos and host image transforms.
#![no_std]
extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};
use ffcrate_system::{Operation, Reply, Request, Status};

use ffcrate_image::{Crop, Turn};
pub use ffcrate_system::{Output, Source};

pub mod animation;
mod barcode;
pub mod calls;
pub mod codec;
pub mod containers;
pub use animation::archive::ZipArchive;
pub use barcode::{Luma, scan_luma};
pub use ffcrate_media_stream as stream;
#[cfg(feature = "webrtc")]
pub use ffcrate_webrtc as rtc;

pub use stream::Facing;

/// A camera preview that follows its scene rectangle and stays outside hit testing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Camera(pub u64);

impl Camera {
    pub fn open(self, action: u64, facing: Facing) -> Request {
        Request::new(
            action,
            Operation::Camera,
            vec!["inline".into(), facing.name().into(), self.0.to_string()],
        )
    }
    pub fn close(self, action: u64) -> Request {
        Request::new(
            action,
            Operation::Camera,
            vec!["close_inline".into(), String::new(), self.0.to_string()],
        )
    }
    pub fn scan(self, action: u64, formats: &[BarcodeFormat]) -> Request {
        let mut fields = vec![self.0.to_string()];
        fields.extend(formats.iter().map(|format| format.name().into()));
        Request::new(action, Operation::Barcodes, fields)
    }
}

macro_rules! formats {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum BarcodeFormat { $($kind,)+ }
        impl BarcodeFormat {
            pub fn name(self) -> &'static str { match self { $(Self::$kind => $name,)+ } }
            fn parse(value: &str) -> Option<Self> { match value { $($name => Some(Self::$kind),)+ _ => None } }
        }
    }
}
formats! { Qr => "qr_code", Code39 => "code_39", Code93 => "code_93", Code128 => "code_128",
Ean8 => "ean_8", Ean13 => "ean_13", UpcA => "upc_a", UpcE => "upc_e", Aztec => "aztec",
DataMatrix => "data_matrix", Pdf417 => "pdf417", Itf => "itf", Codabar => "codabar" }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Barcode {
    pub format: BarcodeFormat,
    pub value: String,
}

impl Barcode {
    pub fn from_reply(reply: &Reply) -> Option<Vec<Self>> {
        if reply.status != Status::Ready {
            return None;
        }
        let pairs = reply.fields().chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return None;
        }
        Some(
            pairs
                .filter_map(|row| {
                    Some(Self {
                        format: BarcodeFormat::parse(&row[0])?,
                        value: row[1].clone(),
                    })
                })
                .collect(),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capture {
    Photo,
    Video,
    Preview,
    Close,
}

pub fn camera(action: u64, capture: Capture, facing: Facing) -> Request {
    let capture = match capture {
        Capture::Photo => "photo",
        Capture::Video => "video",
        Capture::Preview => "preview",
        Capture::Close => "close",
    };
    Request::new(
        action,
        Operation::Camera,
        vec![capture.into(), facing.name().into()],
    )
}

pub fn live_photo(action: u64, asset_id: impl Into<String>) -> Request {
    live_photo_with(action, asset_id, false)
}

/// Allow the Photos library to download originals when the caller opts in.
pub fn live_photo_with(action: u64, asset_id: impl Into<String>, allow_network: bool) -> Request {
    Request::new(
        action,
        Operation::VideoLivePhoto,
        vec![asset_id.into(), flag(allow_network)],
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LivePhotoPair {
    pub still: String,
    pub motion: String,
}

impl LivePhotoPair {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [still, motion] = reply.fields() else {
            return None;
        };
        (reply.status == Status::Ready && !still.is_empty() && !motion.is_empty()).then(|| Self {
            still: still.clone(),
            motion: motion.clone(),
        })
    }

    pub fn preview(&self, action: u64, muted: bool) -> Request {
        Request::new(
            action,
            Operation::LivePhotoPreview,
            vec![self.still.clone(), self.motion.clone(), flag(muted)],
        )
    }

    pub fn close_preview(action: u64) -> Request {
        Request::new(action, Operation::LivePhotoClose, vec![])
    }
}

/// Crop, rotate, then flip in the output axes and fit without upscaling.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileTransform {
    pub crop: Option<Crop>,
    pub rotation: Option<Turn>,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub max_width: u32,
    pub max_height: u32,
}

impl FileTransform {
    pub fn apply(self, action: u64, source: &Source) -> Option<Request> {
        if self.max_width == 0
            || self.max_height == 0
            || self
                .crop
                .is_some_and(|crop| crop.width == 0 || crop.height == 0)
        {
            return None;
        }
        let rotation = match self.rotation {
            None => "0",
            Some(Turn::Clockwise) => "90",
            Some(Turn::Half) => "180",
            Some(Turn::CounterClockwise) => "270",
        };
        let flip = match (self.flip_horizontal, self.flip_vertical) {
            (true, true) => "xy",
            (true, false) => "x",
            (false, true) => "y",
            (false, false) => "",
        };
        let mut fields = vec![
            source.locator().into(),
            rotation.into(),
            flip.into(),
            self.max_width.min(4096).to_string(),
            self.max_height.min(4096).to_string(),
        ];
        if let Some(crop) = self.crop {
            fields.extend([crop.x, crop.y, crop.width, crop.height].map(|value| value.to_string()));
        }
        Some(Request::new(action, Operation::ImageTransform, fields))
    }
}

fn flag(value: bool) -> String {
    if value { "1" } else { "0" }.into()
}
