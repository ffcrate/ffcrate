use std::{fs, io, path::PathBuf};

use ffcrate::{Dimensions, Extent, Model, Orientation, Scene, View, ViewportSample, web::Dom};
use ffcrate_night_signal::{Lesson, NightSignal, assets::write_covers};

fn main() -> io::Result<()> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/night-signal-web"));
    write_covers(&output.join("media"))?;
    export(output)
}

fn export(output: PathBuf) -> io::Result<()> {
    // docs:html
    let scene = NightSignal::new(Lesson::Playback, "media");
    let mut model = Model::default();
    let view = View {
        window: 1,
        route: "/".into(),
    };
    model.publish_viewport(
        view.window,
        ViewportSample::new(
            Dimensions::new(Extent::new(870.0, 670.0), 1.0),
            Orientation::default(),
        ),
    );
    let document = Dom::new(&scene.view(&model, &view));
    // docs:end
    fs::write(
        output.join("index.html"),
        format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Night Signal</title><style>body{{margin:0;background:#131320;color:#fff;\
         font-family:system-ui,sans-serif}}main{{height:100svh;max-width:1000px;margin:auto}}{}</style>\
         <main>{}</main></html>",
            document.css(),
            document.html(),
        ),
    )
}
