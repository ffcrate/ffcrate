use std::path::Path;

#[path = "../../../scripts/windows-icon.rs"]
mod windows_icon;

fn main() {
    windows_icon::link(
        Path::new("../../../assets/brand/ffcrate.ico"),
        "ffcrate-gallery",
    );
}
