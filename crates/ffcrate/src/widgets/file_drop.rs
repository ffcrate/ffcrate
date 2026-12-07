use alloc::{boxed::Box, format, string::String, vec::Vec};

use crate::{
    Action, ActionKind, Align, BuiltinIcon, Button, ButtonSize, ButtonVariant, ColorRole,
    Distribution, FileDialog, IconSize, ImageFit, Node, Semantic, WindowCommand, classes,
};

/// An OS path on desktop or a browser object URL. Browser selections include MIME and size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedFile {
    pub name: String,
    pub source: String,
    pub media_type: Option<String>,
    pub size: Option<u64>,
}

impl SelectedFile {
    pub fn local(path: impl Into<String>) -> Self {
        let source = path.into();
        let name = source.rsplit(['/', '\\']).next().unwrap_or_default().into();
        Self {
            name,
            source,
            media_type: None,
            size: None,
        }
    }

    pub fn extension(&self) -> Option<&str> {
        self.name.rsplit_once('.').and_then(|(stem, extension)| {
            (!stem.is_empty() && !extension.is_empty()).then_some(extension)
        })
    }

    pub fn is_photo(&self) -> bool {
        if let Some(kind) = &self.media_type {
            return kind.starts_with("image/") && kind != "image/svg+xml";
        }
        self.extension().is_some_and(|ext| {
            [
                "png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "tif", "avif", "heic", "heif",
            ]
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
    }

    /// Browser selections keep their object URLs until this command is delivered.
    pub fn release(&self) -> Option<WindowCommand> {
        browser_url(&self.source).then(|| WindowCommand::ReleaseFile(self.source.clone()))
    }
}

impl Action {
    pub fn selected_files(&self) -> Vec<SelectedFile> {
        if self.kind != ActionKind::FilesSelected {
            return Vec::new();
        }
        if !self.value.is_empty() {
            let files = browser_files(&self.value);
            if files.len() == self.files.len()
                && files
                    .iter()
                    .zip(&self.files)
                    .all(|(file, source)| &file.source == source)
            {
                return files;
            }
        }
        self.files
            .iter()
            .cloned()
            .map(SelectedFile::local)
            .collect()
    }
}

pub(crate) const MAX_DROPPED_FILES: usize = 128;

pub(crate) fn accepts(dialog: &FileDialog, file: &SelectedFile) -> bool {
    dialog.extensions.is_empty()
        || file.extension().is_some_and(|ext| {
            dialog
                .extensions
                .iter()
                .any(|rule| rule.eq_ignore_ascii_case(ext))
        })
}

pub(crate) fn browser_url(source: &str) -> bool {
    source.strip_prefix("blob:").is_some_and(|rest| {
        (rest.starts_with("https://") || rest.starts_with("http://") || rest.starts_with("null/"))
            && !rest.chars().any(char::is_whitespace)
    })
}

pub(crate) fn browser_files(payload: &str) -> Vec<SelectedFile> {
    let mut fields = payload.split('\0');
    let mut files = Vec::new();
    for _ in 0..MAX_DROPPED_FILES {
        let (Some(name), Some(source), Some(kind), Some(size)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            break;
        };
        if name.is_empty() || !browser_url(source) {
            continue;
        }
        files.push(SelectedFile {
            name: name.into(),
            source: source.into(),
            media_type: (!kind.is_empty()).then(|| kind.into()),
            size: size.parse().ok(),
        });
    }
    files
}

/// Click to use the platform's file picker or drop local files onto this view.
/// Both paths emit `FilesSelected` on the supplied action.
pub struct FileDropZone {
    key: u64,
    action: u64,
    label: String,
    description: String,
    dialog: FileDialog,
    enabled: bool,
}

impl FileDropZone {
    pub fn new(key: u64, action: u64, label: impl Into<String>) -> Self {
        assert_ne!(key, 0, "FileDropZone requires a stable nonzero key");
        let label = label.into();
        Self {
            key,
            action,
            dialog: FileDialog::open(label.clone(), &[]),
            label,
            description: String::new(),
            enabled: true,
        }
    }

    /// Accept a list of extensions, for example `["png", "jpg"]`.
    pub fn extensions(mut self, extensions: &[&str]) -> Self {
        self.dialog.extensions = extensions
            .iter()
            .filter_map(|value| {
                let ext = value.trim_start_matches('.');
                (!ext.is_empty() && ext.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                    .then(|| ext.to_ascii_lowercase())
            })
            .collect();
        self
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.dialog.multiple = multiple;
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<FileDropZone> for Node {
    fn from(zone: FileDropZone) -> Self {
        let mut text = Self::column().semantic(Semantic::Inline).gap(4.0).child(
            Self::label()
                .text(zone.label)
                .font_size(15.0)
                .bold(true)
                .color_role(ColorRole::Text)
                .wrap(true),
        );
        if !zone.description.is_empty() {
            text = text.child(
                Self::label()
                    .text(zone.description)
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary)
                    .wrap(true),
            );
        }
        let mut node = Self::pressable()
            .key(zone.key)
            .action(zone.action)
            .enabled(zone.enabled)
            .padding(14.0)
            .radius(10.0)
            .gap(10.0)
            .border_role(ColorRole::Border)
            .classes(classes!("bg-field hover:bg-control ripple"))
            .children([
                BuiltinIcon::Upload
                    .render(IconSize::M)
                    .color_role(ColorRole::Accent),
                text.flex_grow(1.0).flex_shrink(1.0),
            ]);
        node.file_drop = Some(Box::new(zone.dialog));
        node
    }
}

/// Shows a photo thumbnail or a document icon with the name, type and known size.
pub struct FilePreview {
    file: SelectedFile,
    thumbnail: Option<String>,
    remove: Option<(u64, u64, String)>,
}

impl FilePreview {
    pub fn new(file: SelectedFile) -> Self {
        let thumbnail = file.is_photo().then(|| file.source.clone());
        Self {
            file,
            thumbnail,
            remove: None,
        }
    }

    /// Supply an application-generated image for another file type.
    pub fn thumbnail(mut self, source: impl Into<String>) -> Self {
        self.thumbnail = Some(source.into());
        self
    }

    pub fn remove(mut self, key: u64, action: u64, name: impl Into<String>) -> Self {
        self.remove = Some((key, action, name.into()));
        self
    }
}

impl From<FilePreview> for Node {
    fn from(preview: FilePreview) -> Self {
        let kind = preview
            .file
            .extension()
            .map_or_else(|| String::from("File"), |ext| ext.to_ascii_uppercase());
        let detail = preview.file.size.map_or(kind.clone(), |size| {
            format!("{kind} · {}", size_label(size))
        });
        let mut thumbnail = Self::row()
            .align(Align::Center)
            .justify_content(Distribution::Center)
            .width(48.0)
            .height(48.0)
            .radius(7.0)
            .background_role(ColorRole::Field)
            .child(if let Some(source) = preview.thumbnail {
                Self::picture()
                    .semantic(Semantic::FileImage)
                    .src(source)
                    .fit(ImageFit::Cover)
                    .width(48.0)
                    .height(48.0)
            } else {
                BuiltinIcon::File
                    .render(IconSize::L)
                    .color_role(ColorRole::Secondary)
            });
        thumbnail.clip_contents = true;
        let mut card = Self::row()
            .padding(8.0)
            .gap(10.0)
            .align(Align::Center)
            .radius(10.0)
            .background_role(ColorRole::Surface)
            .border_role(ColorRole::Border)
            .child(thumbnail)
            .child(
                Self::column()
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .gap(4.0)
                    .children([
                        Self::label()
                            .text(preview.file.name)
                            .font_size(13.0)
                            .bold(true)
                            .wrap(true)
                            .color_role(ColorRole::Text),
                        Self::label()
                            .text(detail)
                            .font_size(12.0)
                            .wrap(true)
                            .color_role(ColorRole::Secondary),
                    ]),
            );
        if let Some((key, action, name)) = preview.remove {
            card = card.child(
                Button::icon(key, action, name, BuiltinIcon::Close)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::S),
            );
        }
        card
    }
}

fn size_label(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
