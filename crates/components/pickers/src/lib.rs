//! Shared typed results for the system file and photo pickers.
use ffcrate::{Action, ActionKind, SelectedFile, WindowCommand};
use ffcrate_files::File;

pub use ffcrate::{FileDialog, PhotoKind, PhotoPicker};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection<T = File> {
    Selected(Vec<T>),
    Cancelled,
    Failed(String),
}

pub fn documents(action: u64, request: FileDialog) -> WindowCommand {
    WindowCommand::ChooseFiles {
        action,
        dialog: request,
    }
}

pub fn photos(action: u64, request: PhotoPicker) -> WindowCommand {
    WindowCommand::ChoosePhotos {
        action,
        picker: request,
    }
}

/// Read native paths. Use [`sources`] for browser object URLs and file metadata.
pub fn selection(action: &Action, expected: u64) -> Option<Selection> {
    result(action, expected, |action| {
        if action.files.iter().any(|path| path.starts_with("blob:")) {
            Selection::Failed("Use sources() for browser object URLs".into())
        } else {
            Selection::Selected(action.files.iter().map(File::new).collect())
        }
    })
}

/// Read platform paths or browser object URLs with their original names and metadata.
pub fn sources(action: &Action, expected: u64) -> Option<Selection<SelectedFile>> {
    result(action, expected, |action| {
        Selection::Selected(action.selected_files())
    })
}

fn result<T>(
    action: &Action,
    expected: u64,
    selected: impl FnOnce(&Action) -> Selection<T>,
) -> Option<Selection<T>> {
    if action.id != expected {
        return None;
    }
    match action.kind {
        ActionKind::FilesSelected => Some(selected(action)),
        ActionKind::FilesCancelled => Some(Selection::Cancelled),
        ActionKind::TaskFailed => Some(Selection::Failed(action.value.clone())),
        _ => None,
    }
}
