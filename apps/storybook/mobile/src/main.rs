#[cfg(target_os = "ios")]
fn main() -> Result<(), String> {
    ffcrate_mobile_storybook::run_ios()
}

#[cfg(not(target_os = "ios"))]
fn main() {}
