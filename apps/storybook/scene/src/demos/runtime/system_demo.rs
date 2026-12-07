use ffcrate::{
    Action, ActionKind, Color, Drawing, FlexWrap, Graphic, Model, Node, Point, Rect, Semantic,
    Size, Stroke, WindowCommand,
    audio::{self, Recording},
    image::Turn,
    media::{self, Barcode, BarcodeFormat, Camera, Capture, Facing, FileTransform, Output},
    system::{
        self, Battery, BrowserFile, Device, Location, LocationOptions, Operation, OrientationLock,
        Reply, Request, Sensor, SensorSample, Settings, Share, Status, SystemBars,
    },
    video::{
        Control, MediaMetadata, PlaybackOptions, Player, PlayerStatus, Source, ThumbnailOptions,
    },
};
use ffcrate_maps::{Coordinate, Viewport};

use crate::{button, caption, card, catalog::StoryView};

const START: u64 = 285_000;
const CHECK: u64 = START;
const BATTERY: u64 = START + 1;
const DEVICE: u64 = START + 2;
const RNG: u64 = START + 3;
const WRITE: u64 = START + 4;
const READ: u64 = START + 5;
const DELETE: u64 = START + 6;
const AUDIO: u64 = START + 7;
const VIDEO: u64 = START + 8;
const STATUS: u64 = START + 9;
const SEEK: u64 = START + 10;
const CLOSE: u64 = START + 11;
const THUMB: u64 = START + 12;
const IMAGE: u64 = START + 13;
const PHOTO: u64 = START + 14;
const MIC_START: u64 = START + 15;
const MIC_STOP: u64 = START + 16;
const MIC_CANCEL: u64 = START + 17;
const LOCATE: u64 = START + 18;
const GYRO_START: u64 = START + 19;
const GYRO_READ: u64 = START + 20;
const GYRO_STOP: u64 = START + 21;
const WAKE: u64 = START + 22;
const SLEEP: u64 = START + 23;
const BARS_HIDE: u64 = START + 24;
const BARS_RESET: u64 = START + 25;
const LANDSCAPE: u64 = START + 26;
const ORIENTATION_RESET: u64 = START + 27;
const SETTINGS: u64 = START + 28;
const SHARE: u64 = START + 29;
const VIBRATE: u64 = START + 30;
const ZOOM_IN: u64 = START + 31;
const ZOOM_OUT: u64 = START + 32;
const PAN_EAST: u64 = START + 33;
const MAP_RESET: u64 = START + 34;
const LOCATION_WATCH: u64 = START + 35;
const LOCATION_STOP: u64 = START + 36;
const NETWORK: u64 = START + 37;
const NETWORK_WATCH: u64 = START + 38;
const NETWORK_STOP: u64 = START + 39;
const APPLICATION: u64 = START + 40;
const HAPTIC: u64 = START + 41;
const FULLSCREEN: u64 = START + 42;
const PLAY_PAUSE: u64 = START + 43;
const SNAPSHOT: u64 = START + 44;
const PDF_INFO: u64 = START + 45;
const PDF_RENDER: u64 = START + 46;
const PRINT: u64 = START + 47;
const VIDEO_RESUME: u64 = START + 48;
const SNAPSHOT_TARGET: u64 = START + 49;
const OPEN_CAMERA: u64 = START + 50;
const CLOSE_CAMERA: u64 = START + 51;
const SCAN: u64 = START + 52;
const MEDIA_SESSION: u64 = START + 53;
const CLEAR_SESSION: u64 = START + 54;
const SAMPLE: &[u8] = "FFCrate ✓\nPrivate origin storage".as_bytes();
const PLAYER: Player = Player::new(285_001);
const CAMERA: Camera = Camera(285_002);
const MAP_SIZE: Size = Size::new(440.0, 196.0);

fn key(window: u64, name: &str) -> String {
    format!("system-demo:{window}:{name}")
}

fn controls(items: &[(&str, u64)]) -> Node {
    Node::row().gap(7.0).flex_wrap(FlexWrap::Wrap).children(
        items
            .iter()
            .enumerate()
            .map(|(index, (name, action))| button(name, *action, index == 0)),
    )
}

fn result_card(id: u64) -> &'static str {
    match id {
        WRITE..=DELETE => "files",
        AUDIO..=MIC_CANCEL => "media",
        LOCATE..=GYRO_STOP | LOCATION_WATCH | LOCATION_STOP => "sensors",
        WAKE..=VIBRATE => "controls",
        NETWORK..=NETWORK_STOP => "network",
        FULLSCREEN | PLAY_PAUSE | VIDEO_RESUME | MEDIA_SESSION | CLEAR_SESSION => "media",
        OPEN_CAMERA..=SCAN => "camera",
        SNAPSHOT | HAPTIC => "snapshot",
        PDF_INFO..=PRINT => "pdf",
        _ => "device",
    }
}

fn status(cx: &StoryView<'_>, name: &str) -> Option<Node> {
    let value = cx.model.get(&key(cx.view.window, name));
    (!value.is_empty()).then(|| caption(value).semantic(Semantic::Status))
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let artwork = cx.model.get(&key(cx.view.window, "image"));
    let mut media = Node::column()
        .gap(8.0)
        .child(
            Node::video_surface(PLAYER)
                .height(160.0)
                .background_role(ffcrate::ColorRole::Control),
        )
        .child(controls(&[
            ("Play sample audio", AUDIO),
            ("Play sample video", VIDEO),
            ("Seek to 1 s", SEEK),
            ("Playback status", STATUS),
            ("Close player", CLOSE),
            ("Pause", PLAY_PAUSE),
            ("Resume", VIDEO_RESUME),
            ("Fullscreen", FULLSCREEN),
        ]))
        .child(controls(&[
            ("Generate thumbnail", THUMB),
            ("Rotate sample image", IMAGE),
            ("Take photo", PHOTO),
        ]))
        .child(controls(&[
            ("Publish media session", MEDIA_SESSION),
            ("Clear media session", CLEAR_SESSION),
        ]))
        .child(controls(&[
            ("Record audio", MIC_START),
            ("Finish recording", MIC_STOP),
            ("Cancel recording", MIC_CANCEL),
        ]))
        .children(status(cx, "media"));
    if !artwork.is_empty() {
        media = media.child(
            Node::picture()
                .src(artwork)
                .semantic(Semantic::FileImage)
                .accessible_name("Generated media result")
                .height(136.0),
        );
    }

    let mut cards = vec![
        card(
            "Device and availability",
            "Check this host, read power status and request bytes from its secure random generator.",
            Node::column()
                .gap(9.0)
                .child(controls(&[
                    ("Check capabilities", CHECK),
                    ("Read battery", BATTERY),
                    ("Read device", DEVICE),
                    ("Application metadata", APPLICATION),
                    ("Generate random bytes", RNG),
                ]))
                .children(status(cx, "device")),
        ),
        card(
            "Network",
            "Watch the system connection separately from endpoint health.",
            Node::column()
                .gap(8.0)
                .child(controls(&[
                    ("Read", NETWORK),
                    ("Subscribe", NETWORK_WATCH),
                    ("Unsubscribe", NETWORK_STOP),
                ]))
                .children(status(cx, "network")),
        ),
        card(
            "Snapshot and haptics",
            "Capture the visible card or request a semantic haptic effect.",
            Node::column()
                .gap(8.0)
                .child(
                    Node::view()
                        .key(SNAPSHOT_TARGET)
                        .padding(10.0)
                        .background_role(ffcrate::ColorRole::Control)
                        .child(Node::label().text("FFCrate component snapshot")),
                )
                .child(controls(&[
                    ("Capture card", SNAPSHOT),
                    ("Success feedback", HAPTIC),
                ]))
                .children(status(cx, "snapshot"))
                .children(
                    (!cx.model
                        .get(&key(cx.view.window, "snapshot-output"))
                        .is_empty())
                    .then(|| {
                        Node::picture()
                            .src(cx.model.get(&key(cx.view.window, "snapshot-output")))
                            .semantic(Semantic::FileImage)
                            .accessible_name("Captured component")
                            .height(60.0)
                    }),
                ),
        ),
        card(
            "PDF and print",
            "Inspect or render the bundled PDF and send it to the native print dialog.",
            Node::column()
                .gap(8.0)
                .child(controls(&[
                    ("Read page count", PDF_INFO),
                    ("Preview PDF", PDF_RENDER),
                    ("Print PDF", PRINT),
                ]))
                .children(status(cx, "pdf"))
                .children(
                    (!cx.model.get(&key(cx.view.window, "pdf-output")).is_empty()).then(|| {
                        Node::picture()
                            .src(cx.model.get(&key(cx.view.window, "pdf-output")))
                            .semantic(Semantic::FileImage)
                            .accessible_name("PDF page")
                            .height(126.0)
                    }),
                ),
        ),
        card(
            "Media",
            "The four-second clip and tone ship with Storybook. The camera and microphone ask for permission.",
            media,
        ),
        super::media_stream_demo::story(cx),
        card(
            "Inline camera",
            "Open the preview, hold a QR code or retail barcode in view and scan the current frame.",
            Node::column()
                .gap(8.0)
                .child(controls(&[
                    ("Open camera", OPEN_CAMERA),
                    ("Scan barcode", SCAN),
                    ("Close camera", CLOSE_CAMERA),
                ]))
                .children(
                    (cx.model.get(&key(cx.view.window, "camera-open")) == "yes").then(|| {
                        Node::camera_surface(CAMERA)
                            .height(190.0)
                            .background_role(ffcrate::ColorRole::Control)
                    }),
                )
                .children(status(cx, "camera")),
        ),
        card(
            "Location and motion",
            "Location stays in this window. Start the gyroscope, move the device, then read a sample.",
            Node::column()
                .gap(8.0)
                .child(controls(&[
                    ("Get location", LOCATE),
                    ("Watch location", LOCATION_WATCH),
                    ("Stop location", LOCATION_STOP),
                ]))
                .child(controls(&[
                    ("Start gyroscope", GYRO_START),
                    ("Read gyroscope", GYRO_READ),
                    ("Stop gyroscope", GYRO_STOP),
                ]))
                .children(status(cx, "sensors")),
        ),
        card(
            "Map projection",
            "Pan and zoom a coordinate grid with markers. This example works offline.",
            Node::column()
                .gap(9.0)
                .child(map(cx.model, cx.view.window))
                .child(controls(&[
                    ("Zoom in", ZOOM_IN),
                    ("Zoom out", ZOOM_OUT),
                    ("Pan east", PAN_EAST),
                    ("Reset map", MAP_RESET),
                ])),
        ),
        card(
            "System controls",
            "Available actions depend on the host and the operating system's policy.",
            Node::column()
                .gap(8.0)
                .child(controls(&[
                    ("Keep screen awake", WAKE),
                    ("Release display", SLEEP),
                    ("Hide bars", BARS_HIDE),
                    ("Restore bars", BARS_RESET),
                ]))
                .child(controls(&[
                    ("Lock landscape", LANDSCAPE),
                    ("Restore rotation", ORIENTATION_RESET),
                    ("App settings", SETTINGS),
                    ("Share text", SHARE),
                    ("Vibrate", VIBRATE),
                ]))
                .children(status(cx, "controls")),
        ),
    ];
    if matches!(cx.platform, crate::catalog::Platform::Web) {
        cards.push(card(
            "Private files",
            "Write, read and delete a binary file in this browser's origin-private storage.",
            Node::column()
                .gap(8.0)
                .child(controls(&[
                    ("Write sample file", WRITE),
                    ("Read sample file", READ),
                    ("Delete sample file", DELETE),
                ]))
                .children(status(cx, "files")),
        ));
    }
    cards
}

fn map_view(model: &Model, window: u64) -> Viewport {
    let longitude = model.get(&key(window, "longitude")).parse().unwrap_or(29.5);
    let latitude = model.get(&key(window, "latitude")).parse().unwrap_or(56.8);
    let zoom = model.get(&key(window, "zoom")).parse().unwrap_or(4.0);
    Viewport::new(
        Coordinate::new(latitude, longitude).unwrap(),
        zoom,
        MAP_SIZE,
    )
    .unwrap()
}

fn map(model: &Model, window: u64) -> Node {
    let viewport = map_view(model, window);
    let mut graphics = vec![Graphic::Rect {
        bounds: Rect::new(0.0, 0.0, MAP_SIZE.width, MAP_SIZE.height),
        radius: 8.0,
        fill: Color::hex(0x192b3a),
    }];
    let grid = Stroke::new(Color::hex(0x446178), 1.0);
    for longitude in (-180..180).step_by(5) {
        let x = viewport
            .point(Coordinate::new(0.0, f64::from(longitude)).unwrap())
            .x;
        if (0.0..MAP_SIZE.width).contains(&x) {
            graphics.push(Graphic::line(
                [Point::new(x, 0.0), Point::new(x, MAP_SIZE.height)],
                grid,
            ));
        }
    }
    for latitude in (-80..=80).step_by(5) {
        let y = viewport
            .point(Coordinate::new(f64::from(latitude), 0.0).unwrap())
            .y;
        if (0.0..MAP_SIZE.height).contains(&y) {
            graphics.push(Graphic::line(
                [Point::new(0.0, y), Point::new(MAP_SIZE.width, y)],
                grid,
            ));
        }
    }
    for (name, latitude, longitude) in [
        ("Tallinn", 59.44, 24.75),
        ("Helsinki", 60.17, 24.94),
        ("St Petersburg", 59.93, 30.31),
        ("Pskov", 57.81, 28.33),
    ] {
        let point = viewport.point(Coordinate::new(latitude, longitude).unwrap());
        if (5.0..MAP_SIZE.width - 7.0).contains(&point.x)
            && (7.0..MAP_SIZE.height - 7.0).contains(&point.y)
        {
            graphics.push(Graphic::Ellipse {
                bounds: Rect::new(point.x - 3.5, point.y - 3.5, 7.0, 7.0),
                fill: Color::hex(0xffbd63),
            });
            if name != "Tallinn" || viewport.zoom() >= 5.0 {
                graphics.push(Graphic::Text {
                    at: Point::new(point.x + 7.0, point.y),
                    content: name.into(),
                    size: 12.0,
                    fill: Color::hex(0xe4eff7),
                    anchor: ffcrate::TextAnchor::Start,
                    bold: true,
                });
            }
        }
    }
    Node::drawing(Drawing::new(MAP_SIZE, graphics))
        .height(MAP_SIZE.height)
        .accessible_name("Offline geographic grid and city markers")
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if super::media_stream_demo::update(model, action, commands) {
        return true;
    }
    if !(START..=CLEAR_SESSION).contains(&action.id) || action.id == SNAPSHOT_TARGET {
        return false;
    }
    let id = action.id;
    let window = action.window;
    if let Some(reply) = action.system_reply() {
        response(model, window, id, &reply, commands);
        return true;
    }
    if action.kind != ActionKind::Press {
        return false;
    }
    if (ZOOM_IN..=MAP_RESET).contains(&id) {
        if id == MAP_RESET {
            for name in ["longitude", "latitude", "zoom"] {
                model.set(key(window, name), "");
            }
        } else {
            let current = map_view(model, window);
            let center = Point::new(MAP_SIZE.width / 2.0, MAP_SIZE.height / 2.0);
            let next = match id {
                ZOOM_IN => current.zoom_at(current.zoom() + 1.0, center),
                ZOOM_OUT => current.zoom_at(current.zoom() - 1.0, center),
                _ => current.pan(Point::new(-56.0, 0.0)),
            };
            model.set(
                key(window, "longitude"),
                next.center().longitude().to_string(),
            );
            model.set(
                key(window, "latitude"),
                next.center().latitude().to_string(),
            );
            model.set(key(window, "zoom"), next.zoom().to_string());
        }
        return true;
    }
    if let Some(request) = command(model, id) {
        if id == OPEN_CAMERA {
            model.set(key(window, "camera-open"), "yes");
        }
        if id == CLOSE_CAMERA {
            model.set(key(window, "camera-open"), "");
        }
        model.set(key(window, result_card(id)), "Waiting for the system…");
        commands.push(request.into());
    }
    true
}

fn command(model: &Model, id: u64) -> Option<Request> {
    Some(match id {
        CHECK => Request::capabilities(id),
        BATTERY => Battery::read(id),
        DEVICE => Device::read(id),
        APPLICATION => ffcrate::application::Application::read(id),
        NETWORK => ffcrate::network::Snapshot::read(id),
        NETWORK_WATCH => ffcrate::network::subscribe(id),
        NETWORK_STOP => ffcrate::network::unsubscribe(id),
        HAPTIC => system::Haptic::Success.play(id),
        FULLSCREEN => PLAYER.fullscreen(id, true),
        PLAY_PAUSE => PLAYER.control(id, Control::Pause),
        VIDEO_RESUME => PLAYER.control(id, Control::Play),
        OPEN_CAMERA => CAMERA.open(id, Facing::Back),
        CLOSE_CAMERA => CAMERA.close(id),
        SCAN => CAMERA.scan(
            id,
            &[
                BarcodeFormat::Qr,
                BarcodeFormat::Ean8,
                BarcodeFormat::Ean13,
                BarcodeFormat::UpcA,
            ],
        ),
        MEDIA_SESSION => PLAYER.media_session(
            id,
            Some(&MediaMetadata {
                title: "Storybook sample".into(),
                artist: "FFCrate".into(),
                album: "System services".into(),
            }),
        ),
        CLEAR_SESSION => PLAYER.media_session(id, None),
        SNAPSHOT => ffcrate::snapshot::capture(id, SNAPSHOT_TARGET),
        PDF_INFO => ffcrate::pdf::Document::open(model.get("sample-pdf"))?.inspect(id),
        PDF_RENDER => {
            ffcrate::pdf::Document::open(model.get("sample-pdf"))?.render(id, 0, 480, 250)
        }
        PRINT => ffcrate::print::pdf(id, &Source::new(model.get("sample-pdf"))?, "FFCrate report"),
        RNG => system::random(id, 24)?,
        WRITE => BrowserFile::new("ffcrate-demo.bin")?.write(id, SAMPLE)?,
        READ => BrowserFile::new("ffcrate-demo.bin")?.read(id),
        DELETE => BrowserFile::new("ffcrate-demo.bin")?.delete(id),
        AUDIO | VIDEO => {
            let path = if id == AUDIO {
                "sample-audio"
            } else {
                "sample-video"
            };
            let source = Source::new(model.get(path))?;
            let options = PlaybackOptions {
                autoplay: true,
                ..Default::default()
            };
            if id == AUDIO {
                audio::Player::new(PLAYER.id()).open(id, &source, options)
            } else {
                PLAYER.open_inline(id, &source, options)
            }
        }
        STATUS => PLAYER.status(id),
        SEEK => PLAYER.control(id, Control::SeekMillis(1_000)),
        CLOSE => PLAYER.close(id),
        THUMB => ThumbnailOptions {
            time_ms: 1_000,
            max_width: 256,
            max_height: 144,
        }
        .generate(id, &Source::new(model.get("sample-video"))?),
        IMAGE => FileTransform {
            crop: None,
            rotation: Some(Turn::Clockwise),
            flip_horizontal: false,
            flip_vertical: false,
            max_width: 320,
            max_height: 240,
        }
        .apply(id, &Source::new(model.get("image"))?)?,
        PHOTO => media::camera(id, Capture::Photo, Facing::Back),
        MIC_START => audio::record(id, START, Recording::Start),
        MIC_STOP => audio::record(id, START, Recording::Stop),
        MIC_CANCEL => audio::record(id, START, Recording::Cancel),
        LOCATE => LocationOptions {
            timeout_ms: 12_000,
            maximum_age_ms: 6_000,
            high_accuracy: false,
        }
        .locate(id),
        LOCATION_WATCH => LocationOptions::default().watch(id, 1_000),
        LOCATION_STOP => system::stop_location(id),
        GYRO_START => Sensor::Gyroscope.start(id, 40),
        GYRO_READ => Sensor::Gyroscope.read(id),
        GYRO_STOP => Sensor::Gyroscope.stop(id),
        WAKE => system::keep_awake(id, START, true),
        SLEEP => system::keep_awake(id, START, false),
        BARS_HIDE => SystemBars {
            status_hidden: true,
            navigation_hidden: true,
            home_indicator_hidden: true,
            ..Default::default()
        }
        .apply(id),
        BARS_RESET => SystemBars::default().apply(id),
        LANDSCAPE => OrientationLock::Landscape.apply(id),
        ORIENTATION_RESET => OrientationLock::System.apply(id),
        SETTINGS => Settings::Application.open(id),
        SHARE => Share {
            title: "FFCrate Storybook".into(),
            text: "Shared from the system services demo.".into(),
            ..Default::default()
        }
        .open(id),
        VIBRATE => system::vibrate(id, 100),
        _ => return None,
    })
}

fn response(
    model: &mut Model,
    window: u64,
    id: u64,
    reply: &Reply,
    commands: &mut Vec<WindowCommand>,
) {
    if id == OPEN_CAMERA && reply.status != Status::Ready {
        model.set(key(window, "camera-open"), "");
    }
    let message = if reply.status != Status::Ready {
        format!(
            "{} · {}",
            reply.status.name(),
            reply.message().unwrap_or("System request failed")
        )
    } else {
        match id {
            OPEN_CAMERA => "Camera preview active".into(),
            CLOSE_CAMERA => "Camera closed".into(),
            SCAN => Barcode::from_reply(reply)
                .filter(|codes| !codes.is_empty())
                .map_or_else(
                    || "No barcode in the frame".into(),
                    |codes| {
                        codes
                            .into_iter()
                            .map(|code| format!("{} · {}", code.format.name(), code.value))
                            .collect::<Vec<_>>()
                            .join("\n")
                    },
                ),
            MEDIA_SESSION => "Media session published".into(),
            CLEAR_SESSION => "Media session cleared".into(),
            CHECK => {
                let available: Vec<_> = [
                    Operation::Battery,
                    Operation::Device,
                    Operation::Location,
                    Operation::SensorStart,
                    Operation::PlayerOpen,
                    Operation::Camera,
                    Operation::Record,
                    Operation::Thumbnail,
                    Operation::ImageTransform,
                    Operation::VideoLivePhoto,
                    Operation::LivePhotoPreview,
                    Operation::LocationWatch,
                    Operation::Share,
                    Operation::BrowserFile,
                    Operation::Orientation,
                    Operation::SystemBars,
                ]
                .into_iter()
                .filter(|operation| reply.supports(*operation))
                .map(Operation::name)
                .collect();
                format!("Available · {}", available.join(", ").replace('_', " "))
            }
            BATTERY => Battery::from_reply(reply).map_or_else(
                || "No battery data".into(),
                |battery| {
                    format!(
                        "Battery · {} · {:?}",
                        battery.charge.map_or_else(
                            || "unknown charge".into(),
                            |level| format!("{:.0}%", level * 100.0)
                        ),
                        battery.state
                    )
                },
            ),
            DEVICE => Device::from_reply(reply).map_or_else(
                || "No device data".into(),
                |device| {
                    format!(
                        "Device · {} {} · {}",
                        device.platform, device.system_version, device.model
                    )
                },
            ),
            APPLICATION => ffcrate::application::Application::from_reply(reply).map_or_else(
                || "Application metadata unavailable".into(),
                |app| {
                    format!(
                        "{} · {} · {} · {}",
                        app.name, app.id, app.version, app.build
                    )
                },
            ),
            NETWORK | NETWORK_WATCH => ffcrate::network::Snapshot::from_reply(reply).map_or_else(
                || "Network snapshot unavailable".into(),
                |state| {
                    format!(
                        "{:?} · connected {:?} · internet {:?}",
                        state.interface, state.connected, state.internet
                    )
                },
            ),
            NETWORK_STOP => "Network subscription stopped".into(),
            PDF_INFO => ffcrate::pdf::Document::pages(reply).map_or_else(
                || "No page count".into(),
                |count| format!("Pages · {count}"),
            ),
            PDF_RENDER => match Output::from_reply(reply) {
                Some(image) => {
                    let output = key(window, "pdf-output");
                    if !model.get(&output).is_empty() {
                        commands.push(WindowCommand::ReleaseFile(model.get(&output).into()));
                    }
                    model.set(output, image.locator);
                    "PDF page rendered".into()
                }
                None => "No PDF page returned".into(),
            },
            SNAPSHOT => match ffcrate::snapshot::Image::from_reply(reply) {
                Some(image) => {
                    let output = key(window, "snapshot-output");
                    if model.get(&output).starts_with("blob:") {
                        commands.push(WindowCommand::ReleaseFile(model.get(&output).into()));
                    }
                    model.set(output, image.locator);
                    format!("Snapshot · {} × {}", image.width, image.height)
                }
                None => "Capture returned no image".into(),
            },
            RNG => system::random_from_reply(reply).map_or_else(
                || "No randomness returned".into(),
                |bytes| format!("Received {} secure random bytes", bytes.len()),
            ),
            WRITE => "Sample file written".into(),
            READ => BrowserFile::read_from_reply(reply).map_or_else(
                || "Could not decode the file".into(),
                |bytes| {
                    if bytes == SAMPLE {
                        format!("Verified {} bytes in private storage", bytes.len())
                    } else {
                        format!("Read {} bytes", bytes.len())
                    }
                },
            ),
            DELETE => "Sample file deleted".into(),
            THUMB | IMAGE | PHOTO => {
                if let Some(output) = Output::from_reply(reply) {
                    let old = key(window, "image");
                    if model.get(&old).starts_with("blob:") {
                        commands.push(WindowCommand::ReleaseFile(model.get(&old).into()));
                    }
                    model.set(old, output.locator);
                    format!("Image ready · {}", output.mime_type)
                } else {
                    "No image returned".into()
                }
            }
            MIC_STOP => {
                if let Some(output) = Output::from_reply(reply)
                    && let Some(source) = Source::new(output.locator)
                {
                    commands.push(
                        audio::Player::new(PLAYER.id())
                            .open(AUDIO, &source, PlaybackOptions::default())
                            .into(),
                    );
                    "Recording ready".into()
                } else {
                    "No audio returned".into()
                }
            }
            STATUS => PlayerStatus::from_reply(reply).map_or_else(
                || "Playback status unavailable".into(),
                |player| {
                    format!(
                        "{:?} · {:.2} s",
                        player.playback,
                        player.position_ms as f64 / 1_000.0
                    )
                },
            ),
            LOCATE | LOCATION_WATCH => Location::from_reply(reply).map_or_else(
                || "Waiting for a location fix…".into(),
                |position| {
                    format!(
                        "{:.4}°, {:.4}° · ±{:.0} m",
                        position.latitude, position.longitude, position.accuracy_m
                    )
                },
            ),
            GYRO_READ => SensorSample::from_reply(reply).map_or_else(
                || "No motion sample".into(),
                |sample| {
                    let [x, y, z] = sample.values;
                    format!("Rotation · x {x:.2}, y {y:.2}, z {z:.2} rad/s")
                },
            ),
            GYRO_START => "Gyroscope sampling started".into(),
            GYRO_STOP => "Gyroscope sampling stopped".into(),
            LOCATION_STOP => "Location updates stopped".into(),
            _ => "System request completed".into(),
        }
    };
    model.set(key(window, result_card(id)), message);
}
