use std::time::Duration;

use ffcrate::{WindowSpec, desktop::Application};
use ffcrate_night_signal::{Lesson, NightSignal, POLL_PLAYHEAD, assets::LocalAssets};

fn main() -> Result<(), String> {
    let lesson = match std::env::args().nth(1) {
        Some(slug) => {
            Lesson::from_slug(&slug).ok_or_else(|| format!("Unknown checkpoint: {slug}"))?
        }
        None => Lesson::Playback,
    };
    let assets = LocalAssets::new().map_err(|error| error.to_string())?;
    start(lesson, &assets.path().to_string_lossy())
}

// docs:run-window
fn start(lesson: Lesson, path: &str) -> Result<(), String> {
    let scene = NightSignal::new(lesson, path).poll_on_native();
    Application::new(scene)
        .task(POLL_PLAYHEAD, || {
            std::thread::sleep(Duration::from_millis(330));
            Ok(String::new())
        })
        .run(WindowSpec::new("Night Signal", "/", 870, 670))
}
// docs:end
