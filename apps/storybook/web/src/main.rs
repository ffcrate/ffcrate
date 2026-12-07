use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

use ffcrate_web_storybook::{html, inline_html, prerendered, route_exists, valid_base};

#[cfg(debug_assertions)]
mod development;

enum Preview {
    Export(PathBuf),
    #[cfg(debug_assertions)]
    Development(std::sync::Arc<development::Development>),
}

const NOTIFICATIONS: &[u8] = ffcrate::web::NOTIFICATIONS_BROWSER.as_bytes();
const SCRIPT: &[u8] = include_bytes!("../assets/storybook.js");
const IMAGE_CACHE: &[u8] = include_bytes!("../../../../tools/preview/image-cache.mjs");
const LAYERS: &[u8] = include_bytes!("../assets/layers.js");
const STICKY_SIDEBAR: &[u8] = include_bytes!("../assets/sticky-sidebar.js");
const VIEWPORT: &[u8] = include_bytes!("../assets/viewport.js");
const REVEAL: &[u8] = include_bytes!("../assets/reveal.js");
const MOTION: &[u8] = include_bytes!("../assets/motion.js");
const WORKLETS: &[u8] = include_bytes!("../assets/worklets.js");
const WORKLET: &[u8] = include_bytes!("../assets/worklet.js");
const CSS: &[u8] = include_bytes!("../assets/storybook.css");
const WORKER: &str = include_str!("../assets/sw.js");
const NOTICE_WORKER: &str = ffcrate::web::NOTIFICATIONS_SERVICE_WORKER;
const MARK: &[u8] = include_bytes!("../../../../assets/brand/ffcrate.svg");
const SMALL: &[u8] = include_bytes!("../../../../assets/brand/ffcrate-192.png");
const LARGE: &[u8] = include_bytes!("../../../../assets/brand/ffcrate-512.png");
const IMAGE: &[u8] = include_bytes!("../../assets/press.png");
const FONT: &[u8] = include_bytes!("../../assets/ffcrate-display.ttf");
const NAV_FONT: &[u8] = include_bytes!("../../assets/ffcrate-nav.ttf");
const CONTROL_FONT: &[u8] = include_bytes!("../../assets/ffcrate-controls.ttf");

const STATIC_ASSETS: &[(&str, &[u8], &str)] = &[
    ("storybook.js", SCRIPT, "application/javascript"),
    (
        "workbench.js",
        include_bytes!("../assets/workbench.js"),
        "application/javascript",
    ),
    (
        "story-controls.js",
        include_bytes!("../assets/story-controls.js"),
        "application/javascript",
    ),
    (
        "device-preview.mjs",
        include_bytes!("../../../../tools/preview/browser.mjs"),
        "application/javascript",
    ),
    ("notifications.js", NOTIFICATIONS, "application/javascript"),
    (
        "system.js",
        ffcrate::system::BROWSER_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "transfer.js",
        ffcrate::system::BROWSER_TRANSFER_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "share.js",
        ffcrate::system::BROWSER_SHARE_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "speech.js",
        ffcrate::system::BROWSER_SPEECH_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "live-transcription.js",
        ffcrate::system::BROWSER_LIVE_TRANSCRIPTION_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "live-pcm.js",
        ffcrate::system::BROWSER_LIVE_PCM_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "websocket.js",
        ffcrate::system::BROWSER_WEBSOCKET_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "media-stream.js",
        ffcrate::system::BROWSER_MEDIA_STREAM_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "media-pcm.js",
        ffcrate::system::BROWSER_MEDIA_PCM_MODULE.as_bytes(),
        "application/javascript",
    ),
    #[cfg(feature = "webrtc")]
    (
        "peer-connection.js",
        ffcrate::webrtc::BROWSER_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "upload.js",
        ffcrate::system::BROWSER_UPLOAD_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "codec.js",
        ffcrate::system::BROWSER_CODEC_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "records.js",
        ffcrate::system::BROWSER_RECORDS_MODULE.as_bytes(),
        "application/javascript",
    ),
    (
        "gl.js",
        ffcrate::system::BROWSER_GL_MODULE.as_bytes(),
        "application/javascript",
    ),
    ("image-cache.mjs", IMAGE_CACHE, "application/javascript"),
    ("layers.js", LAYERS, "application/javascript"),
    (
        "context-menu.js",
        ffcrate::web::CONTEXT_MENU_BROWSER.as_bytes(),
        "application/javascript",
    ),
    (
        "sticky-sidebar.js",
        STICKY_SIDEBAR,
        "application/javascript",
    ),
    ("viewport.js", VIEWPORT, "application/javascript"),
    (
        "editors.js",
        ffcrate::web::EDITORS_BROWSER.as_bytes(),
        "application/javascript",
    ),
    ("reveal.js", REVEAL, "application/javascript"),
    (
        "sortable.js",
        ffcrate::web::DND_BROWSER.as_bytes(),
        "application/javascript",
    ),
    (
        "scroll-edges.js",
        ffcrate::web::SCROLL_EDGES_BROWSER.as_bytes(),
        "application/javascript",
    ),
    ("motion.js", MOTION, "application/javascript"),
    (
        "hero.js",
        ffcrate::web::HERO_BROWSER.as_bytes(),
        "application/javascript",
    ),
    ("worklets.js", WORKLETS, "application/javascript"),
    ("worklet.js", WORKLET, "application/javascript"),
    #[cfg(debug_assertions)]
    (
        "diagnostics-bootstrap.js",
        include_bytes!("../assets/diagnostics-bootstrap.js"),
        "application/javascript",
    ),
    #[cfg(debug_assertions)]
    (
        "diagnostics.js",
        include_bytes!("../assets/diagnostics.js"),
        "application/javascript",
    ),
    #[cfg(debug_assertions)]
    (
        "diagnostic-watchdog.js",
        include_bytes!("../assets/diagnostic-watchdog.js"),
        "application/javascript",
    ),
    ("storybook.css", CSS, "text/css"),
    ("mark.svg", MARK, "image/svg+xml"),
    ("icon-192.png", SMALL, "image/png"),
    ("icon-512.png", LARGE, "image/png"),
    ("press.png", IMAGE, "image/png"),
    (
        "sample-motion.mp4",
        include_bytes!("../../assets/sample-motion.mp4"),
        "video/mp4",
    ),
    (
        "sample-report.pdf",
        include_bytes!("../../assets/sample-report.pdf"),
        "application/pdf",
    ),
    (
        "sample-tone.wav",
        include_bytes!("../../assets/sample-tone.wav"),
        "audio/wav",
    ),
    ("display.ttf", FONT, "font/ttf"),
    ("navigation.ttf", NAV_FONT, "font/ttf"),
    ("controls.ttf", CONTROL_FONT, "font/ttf"),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    match arguments.as_slice() {
        [mode, directory, wasm, base] if mode == "export" => {
            export(Path::new(directory), Path::new(wasm), base)?;
        }
        [mode, directory, address] if mode == "serve" => {
            let listener = TcpListener::bind(address.parse::<SocketAddr>()?)?;
            serve(listener, Preview::Export(PathBuf::from(directory)))?;
        }
        #[cfg(debug_assertions)]
        [mode, address] if mode == "dev" => {
            let listener = TcpListener::bind(address.parse::<SocketAddr>()?)?;
            let development = development::Development::start(env::current_dir()?)?;
            serve(listener, Preview::Development(development))?;
        }
        _ => {
            return Err(
                "Usage: ffcrate-web-storybook export DIRECTORY WASM BASE | serve DIRECTORY ADDRESS | dev ADDRESS (debug)"
                    .into(),
            );
        }
    }
    Ok(())
}

fn export(directory: &Path, wasm: &Path, base: &str) -> io::Result<()> {
    if !valid_base(base) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a base such as / or /storybook/",
        ));
    }
    let preview = match fs::read(wasm.with_file_name("ffcrate_preview.wasm")) {
        Ok(bytes) if bytes.starts_with(b"\0asm") => bytes,
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid canvas preview module",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    let wasm = fs::read(wasm)?;
    if !wasm.starts_with(b"\0asm") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a WebAssembly module",
        ));
    }
    let assets = [("app.wasm", wasm.as_slice())]
        .into_iter()
        .chain(
            STATIC_ASSETS
                .iter()
                .map(|&(name, contents, _)| (name, contents)),
        )
        .collect::<Vec<_>>();
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for bytes in assets.iter().map(|(_, payload)| *payload).chain([
        WORKER.as_bytes(),
        NOTICE_WORKER.as_bytes(),
        base.as_bytes(),
        preview.as_slice(),
    ]) {
        hash = bytes.iter().fold(hash, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
        });
    }
    // Include the server shell and public routes in the same release identity.
    let routes = prerendered();
    for route in &routes {
        for byte in html(base, "VERSION", route, true)
            .bytes()
            .chain(inline_html(base, "VERSION", route).bytes())
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    let version = format!("{hash:016x}");
    let asset_path = format!("assets/{version}/");
    let assets_folder = directory.join(&asset_path);
    fs::create_dir_all(&assets_folder)?;
    for &(name, contents) in &assets {
        fs::write(assets_folder.join(name), contents)?;
    }
    if !preview.is_empty() {
        fs::write(assets_folder.join("device-preview.wasm"), preview)?;
    }
    let mut pages = Vec::new();
    for (index, route) in routes.iter().enumerate() {
        let folder = directory.join(route.trim_matches('/'));
        fs::create_dir_all(&folder)?;
        let page = html(base, &version, route, true);
        let name = format!("snapshot-{index}.html");
        fs::write(folder.join("index.html"), &page)?;
        fs::write(assets_folder.join(&name), page)?;
        pages.push([
            route.trim_start_matches('/').into(),
            format!("{asset_path}{name}"),
        ]);
        let inline = format!("embed/{path}", path = route.trim_start_matches('/'));
        let inline_folder = directory.join(&inline);
        fs::create_dir_all(&inline_folder)?;
        let inline_page = inline_html(base, &version, route);
        let snapshot = format!("embed-snapshot-{index}.html");
        fs::write(inline_folder.join("index.html"), &inline_page)?;
        fs::write(assets_folder.join(&snapshot), inline_page)?;
        pages.push([inline, format!("{asset_path}{snapshot}")]);
    }
    let shell = html(base, &version, "/", false);
    fs::write(directory.join("spa.html"), &shell)?;
    fs::write(assets_folder.join("snapshot-spa.html"), shell)?;
    pages.push(["spa.html".into(), format!("{asset_path}snapshot-spa.html")]);
    fs::write(directory.join("health.json"), "{}")?;
    fs::write(directory.join("story-catalogue.json"), story_catalogue())?;
    fs::write(
        directory.join("manifest.webmanifest"),
        format!(
            r##"{{
  "name":"FFCrate Web Storybook","short_name":"FFCrate",
  "id":"{base}","start_url":"{base}","scope":"{base}","display":"standalone",
  "share_target":{{"action":"{base}receive-share/","method":"POST","enctype":"multipart/form-data",
    "params":{{"title":"title","text":"text","url":"url",
      "files":[{{"name":"files","accept":["application/pdf",".pdf","image/*"]}}]}}}},
  "theme_color":"{background}","background_color":"{background}",
  "icons":[
    {{"src":"{asset_path}icon-192.png","sizes":"192x192","type":"image/png","purpose":"any"}},
    {{"src":"{asset_path}icon-512.png","sizes":"512x512","type":"image/png","purpose":"any"}}
  ]
}}"##,
            background = ffcrate_web_storybook::css_hex(ffcrate::Palette::LIGHT.background),
        ),
    )?;
    let paths: Vec<_> = assets
        .iter()
        .map(|(name, _)| format!("{asset_path}{name}"))
        .chain(["manifest.webmanifest".into()])
        .collect();
    fs::write(
        directory.join("sw.js"),
        format!(
            "const BUILD={version:?}, ASSETS={paths:?}, ROUTES={pages:?};\n{share}\n{WORKER}\n{NOTICE_WORKER}",
            share = ffcrate::system::BROWSER_SHARE_MODULE.replace("export ", "")
        ),
    )?;
    fs::write(directory.join("build.info"), format!("{base}\n{version}\n"))?;
    println!("Web artifacts in {} ({version})", directory.display());
    Ok(())
}

fn serve(listener: TcpListener, preview: Preview) -> io::Result<()> {
    let base = match &preview {
        Preview::Export(directory) => read_build(directory)?.0,
        #[cfg(debug_assertions)]
        Preview::Development(_) => "/".to_owned(),
    };
    println!(
        "FFCrate Web Storybook at http://{}{base}",
        listener.local_addr()?
    );
    // The local preview serves bounded public requests. Deploy the static
    // export or put an SSR adapter behind the production HTTP server.
    let (send, receive) = std::sync::mpsc::sync_channel::<TcpStream>(16);
    let receive = std::sync::Arc::new(std::sync::Mutex::new(receive));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let receive = receive.clone();
            let preview = &preview;
            scope.spawn(move || {
                loop {
                    let incoming = receive.lock().expect("preview queue poisoned").recv();
                    let Ok(mut stream) = incoming else {
                        break;
                    };
                    let _ = request(&mut stream, preview);
                }
            });
        }
        let result = loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = send.try_send(stream);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => break Err(error),
            }
        };
        drop(send);
        result
    })
}

fn request(stream: &mut TcpStream, preview: &Preview) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut line = String::new();
    let mut range = None;
    let mut validator = None;
    {
        let mut reader = BufReader::new(&mut *stream).take(8192);
        reader.read_line(&mut line)?;
        let mut header = String::new();
        loop {
            header.clear();
            if reader.read_line(&mut header)? == 0 || header == "\r\n" || header == "\n" {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                if name.eq_ignore_ascii_case("range") {
                    range = Some(value.trim().to_owned());
                }
                if name.eq_ignore_ascii_case("if-range") {
                    validator = Some(value.trim().to_owned());
                }
            }
        }
    }
    let mut request = line.split_ascii_whitespace();
    let Some(method) = request.next() else {
        return Ok(());
    };
    if !matches!(method, "GET" | "HEAD") {
        return response(
            stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            "no-store",
            b"Expected GET or HEAD",
            method == "HEAD",
        );
    }
    let Some(target) = request.next() else {
        return Ok(());
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let head = method == "HEAD";
    #[cfg(debug_assertions)]
    let publication;
    let directory = match preview {
        Preview::Export(directory) => directory,
        #[cfg(debug_assertions)]
        Preview::Development(development) => {
            if path == development::STATE {
                return response(
                    stream,
                    "200 OK",
                    "text/plain; charset=utf-8",
                    "no-store",
                    development.state().as_bytes(),
                    head,
                );
            }
            if path == development::SCRIPT {
                return response(
                    stream,
                    "200 OK",
                    "application/javascript",
                    "no-store",
                    development::RELOAD,
                    head,
                );
            }
            publication = development.publication(path);
            let Some(site) = &publication else {
                return response(
                    stream,
                    "503 Service Unavailable",
                    "text/html; charset=utf-8",
                    "no-store",
                    development::waiting_page().as_bytes(),
                    head,
                );
            };
            if let Some(page) = site.page(path, query)? {
                if path.starts_with("/embed/") {
                    return embed_response(stream, "no-store", page.as_bytes(), head);
                }
                return response(
                    stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    "no-store",
                    page.as_bytes(),
                    head,
                );
            }
            &site.directory
        }
    };
    let (base, version) = read_build(directory)?;
    if let Some(relative) = path.strip_prefix(&base) {
        #[cfg(debug_assertions)]
        if let Some(asset) = relative.strip_prefix(&format!("assets/{version}/tinyasr-demo/"))
            && stream.peer_addr()?.ip().is_loopback()
            && let Some(root) = env::var_os("FFCRATE_TINYASR_DEMO_DIR")
            && let Some((bytes, content_type)) = development_model_asset(Path::new(&root), asset)?
        {
            return response(stream, "200 OK", content_type, "no-store", &bytes, head);
        }
        if matches!(preview, Preview::Export(_)) {
            if let Some(story) = relative.strip_prefix("embed/") {
                let story = format!("/{story}");
                if route_exists(&story) {
                    return embed_response(
                        stream,
                        "no-cache",
                        inline_html(&base, &version, &story).as_bytes(),
                        head,
                    );
                }
            }
            let route = format!("/{relative}");
            if route_exists(&route) || relative == "spa.html" {
                let ssr = relative != "spa.html"
                    && !query.split('&').any(|parameter| parameter == "render=spa");
                return response(
                    stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    "no-cache",
                    html(&base, &version, &route, ssr).as_bytes(),
                    head,
                );
            }
        }
        let content_type = match relative {
            "sw.js" => Some("application/javascript"),
            "health.json" | "story-catalogue.json" => Some("application/json"),
            "manifest.webmanifest" => Some("application/manifest+json"),
            _ => asset_type(relative),
        };
        if let Some(content_type) = content_type
            && let Ok(bytes) = fs::read(directory.join(relative))
        {
            let cache = if relative.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            if content_type.starts_with("audio/")
                || content_type.starts_with("video/")
                || content_type == "application/pdf"
            {
                let etag = format!("\"ffcrate-{version}\"");
                let header = format!("Accept-Ranges: bytes\r\nETag: {etag}\r\n");
                let requested = range
                    .as_deref()
                    .filter(|_| validator.as_deref().is_none_or(|value| value == etag));
                if let Some(requested) = requested {
                    match byte_range(requested, bytes.len()) {
                        Some(Ok((start, end))) => {
                            return response_with(
                                stream,
                                "206 Partial Content",
                                content_type,
                                cache,
                                &bytes[start..=end],
                                head,
                                &format!(
                                    "{header}Content-Range: bytes {start}-{end}/{}\r\n",
                                    bytes.len()
                                ),
                            );
                        }
                        Some(Err(())) => {
                            return response_with(
                                stream,
                                "416 Range Not Satisfiable",
                                content_type,
                                cache,
                                &[],
                                head,
                                &format!("{header}Content-Range: bytes */{}\r\n", bytes.len()),
                            );
                        }
                        None => {}
                    }
                }
                return response_with(stream, "200 OK", content_type, cache, &bytes, head, &header);
            }
            if content_type.starts_with("text/html")
                && relative
                    .rsplit('/')
                    .next()
                    .is_some_and(|filename| filename.starts_with("embed-snapshot-"))
            {
                return embed_response(stream, cache, &bytes, head);
            }
            return response(stream, "200 OK", content_type, cache, &bytes, head);
        }
    }
    response(
        stream,
        "404 Not Found",
        "text/plain; charset=utf-8",
        "no-store",
        b"Storybook route not found",
        head,
    )
}

#[cfg(debug_assertions)]
fn development_model_asset(
    root: &Path,
    asset: &str,
) -> io::Result<Option<(Vec<u8>, &'static str)>> {
    const CATALOG: &str =
        include_str!("../../../../crates/platform/live-transcription/dev/catalog.tsv");
    let static_asset: Option<(&[u8], &str)> = match asset {
        "worker.js" => Some((
            include_bytes!("../../../../crates/platform/live-transcription/dev/worker.js"),
            "application/javascript",
        )),
        "catalog.tsv" => Some((CATALOG.as_bytes(), "text/plain; charset=utf-8")),
        "languages.tsv" => Some((
            include_bytes!("../../../../crates/platform/live-transcription/src/languages.tsv"),
            "text/plain; charset=utf-8",
        )),
        _ => None,
    };
    if let Some((bytes, content_type)) = static_asset {
        return Ok(Some((bytes.to_vec(), content_type)));
    }
    let is_weight = CATALOG.lines().any(|entry| {
        entry
            .split_once('\t')
            .is_some_and(|(name, _)| name == asset)
    });
    let content_type = match asset {
        "tinyasr.wasm" | "tinylid.wasm" => "application/wasm",
        "LICENSE" => "text/plain; charset=utf-8",
        "sample-en.pcm" | "sample-fr.pcm" | "sample-mixed.pcm" => "application/octet-stream",
        _ if is_weight => "application/octet-stream",
        _ => return Ok(None),
    };
    let path = if is_weight && asset.ends_with(".gz") {
        let decoder = root.join("runner/target/release/ffcrate-tinyasr-demo");
        let result = std::process::Command::new(decoder)
            .arg("asset")
            .arg(root)
            .arg(asset)
            .output()?;
        if !result.status.success() {
            return Ok(None);
        }
        let path = PathBuf::from(
            String::from_utf8(result.stdout)
                .map_err(io::Error::other)?
                .trim_end(),
        );
        if !path.starts_with(root.join("cache")) {
            return Err(io::Error::other("Invalid local model path"));
        }
        path
    } else {
        root.join("web").join(asset)
    };
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    let limit = 64 * 1024 * 1024;
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Oversized development speech asset",
        ));
    }
    Ok(Some((bytes, content_type)))
}

fn read_build(directory: &Path) -> io::Result<(String, String)> {
    let data = fs::read_to_string(directory.join("build.info"))?;
    let Some((base, version)) = data.trim_end().split_once('\n') else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid web build metadata",
        ));
    };
    if valid_base(base) && valid_version(version) {
        return Ok((base.into(), version.into()));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid web build metadata",
    ))
}

fn valid_version(version: &str) -> bool {
    version.len() == 16 && version.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn story_catalogue() -> String {
    use ffcrate::web::json_string;
    use ffcrate::{ColorRole, Theme};
    use ffcrate_gallery_scene::{
        catalog::{self, Availability, FILE_ROUTES, Section},
        components,
    };
    use std::fmt::Write as _;
    let mut out = String::from("{\"schema\":1,\"version\":");
    json_string(&mut out, ffcrate::SDK_VERSION);
    out.push_str(",\"tokens\":[");
    for (index, role) in ColorRole::ALL.into_iter().enumerate() {
        if index != 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        json_string(&mut out, role.name());
        write!(out, ",\"rust\":\"ColorRole::{role:?}\"").unwrap();
        for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
            let color = role.resolve(theme);
            let (hue, step) = role.shade(theme);
            write!(
                out,
                ",\"{name}\":{{\"rgba\":[{},{},{},{}],\"hue\":\"{}\",\"step\":{step}}}",
                color.r,
                color.g,
                color.b,
                color.a,
                hue.name()
            )
            .unwrap();
        }
        out.push('}');
    }
    out.push_str("],\"stories\":[");
    let mut routes: Vec<_> = catalog::all().filter(|route| route.page.listed).collect();
    routes.sort_by_key(|route| route.page.order);
    for (index, route) in routes.into_iter().enumerate() {
        let page = &route.page;
        if index != 0 {
            out.push(',');
        }
        out.push_str("{\"route\":");
        json_string(&mut out, route.pattern);
        out.push_str(",\"title\":");
        json_string(&mut out, page.title);
        out.push_str(",\"summary\":");
        json_string(&mut out, page.summary);
        let section = Section::of(route.pattern);
        out.push_str(",\"category\":");
        json_string(&mut out, section.id());
        out.push_str(",\"categoryLabel\":");
        json_string(&mut out, section.label());
        out.push_str(",\"libraries\":[");
        for (index, package) in catalog::used_libraries(route.pattern).iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            json_string(&mut out, package);
        }
        out.push(']');
        if let Some(component) = components::from_path(route.pattern) {
            out.push_str(",\"group\":");
            json_string(&mut out, component.group);
            out.push_str(",\"componentDoc\":");
            json_string(&mut out, component.doc);
        }
        if let Some(slug) = components::control_slug(route.pattern) {
            out.push_str(",\"controls\":");
            write_controls(&mut out, slug);
        }
        if !matches!(page.availability, Availability::Native)
            && page.available(ffcrate_gallery_scene::catalog::Platform::Web)
        {
            out.push_str(",\"embed\":");
            json_string(&mut out, &format!("embed{}", route.pattern));
        }
        let platforms = match page.availability {
            Availability::Shared | Availability::Debug => {
                "[\"macos\",\"windows\",\"ios\",\"android\",\"web\"]"
            }
            Availability::Native => "[\"macos\",\"windows\",\"ios\",\"android\"]",
            Availability::Browser => "[\"web\"]",
        };
        write!(
            out,
            ",\"platforms\":{platforms},\"debugOnly\":{},\"examples\":[",
            matches!(page.availability, Availability::Debug)
        )
        .unwrap();
        let nested = FILE_ROUTES
            .iter()
            .filter(|detail| !detail.page.listed && detail.pattern.starts_with(route.pattern));
        for (index, path) in nested
            .flat_map(|detail| detail.page.prerender.iter())
            .enumerate()
        {
            if route.pattern == "/" {
                break;
            }
            if index != 0 {
                out.push(',');
            }
            json_string(&mut out, path);
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    out
}

fn write_controls(out: &mut String, slug: &str) {
    use ffcrate::web::json_string;
    use ffcrate_gallery_scene::components::parameters::{Kind, fields, presets};
    use std::fmt::Write as _;
    out.push_str("{\"fields\":[");
    for (index, field) in fields(slug).enumerate() {
        if index != 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        json_string(out, field.id);
        out.push_str(",\"label\":");
        json_string(out, field.label);
        out.push_str(",\"default\":");
        json_string(out, field.default);
        let kind = match field.kind {
            Kind::Toggle => "toggle",
            Kind::Choice(_) => "choice",
            Kind::Text => "text",
            Kind::Number { .. } => "number",
            Kind::Color => "color",
        };
        out.push_str(",\"kind\":");
        json_string(out, kind);
        match field.kind {
            Kind::Choice(choices) => {
                out.push_str(",\"choices\":[");
                for (index, (id, label)) in choices.iter().enumerate() {
                    if index != 0 {
                        out.push(',');
                    }
                    out.push('[');
                    json_string(out, id);
                    out.push(',');
                    json_string(out, label);
                    out.push(']');
                }
                out.push(']');
            }
            Kind::Number { min, max } => write!(out, ",\"min\":{min},\"max\":{max}").unwrap(),
            _ => {}
        }
        out.push('}');
    }
    out.push_str("],\"presets\":[");
    for (index, preset) in presets(slug).iter().enumerate() {
        if index != 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        json_string(out, preset.name);
        out.push_str(",\"args\":{");
        for (index, (id, value)) in preset.args.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            json_string(out, id);
            out.push(':');
            json_string(out, value);
        }
        out.push_str("}}");
    }
    out.push_str("]}");
}

fn asset_type(path: &str) -> Option<&'static str> {
    let (version, asset) = path.strip_prefix("assets/")?.split_once('/')?;
    if !valid_version(version) {
        return None;
    }
    Some(match asset {
        "app.wasm" | "device-preview.wasm" => "application/wasm",
        "snapshot-spa.html" => "text/html; charset=utf-8",
        name if name
            .strip_prefix("embed-")
            .unwrap_or(name)
            .strip_prefix("snapshot-")
            .and_then(|rest| rest.strip_suffix(".html"))
            .and_then(|number| number.parse::<usize>().ok())
            .is_some_and(|index| {
                index < prerendered().len()
                    && name.strip_prefix("embed-").unwrap_or(name)
                        == format!("snapshot-{index}.html")
            }) =>
        {
            "text/html; charset=utf-8"
        }
        name => STATIC_ASSETS
            .iter()
            .find_map(|&(asset, _, mime)| (name == asset).then_some(mime))?,
    })
}

fn response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    cache: &str,
    bytes: &[u8],
    head: bool,
) -> io::Result<()> {
    response_with(stream, status, content_type, cache, bytes, head, "")
}

fn byte_range(requested: &str, length: usize) -> Option<Result<(usize, usize), ()>> {
    let (left, right) = requested.strip_prefix("bytes=")?.split_once('-')?;
    if left.is_empty() {
        let suffix = right.parse::<usize>().ok()?;
        return Some(
            (suffix > 0 && length > 0)
                .then(|| (length.saturating_sub(suffix), length - 1))
                .ok_or(()),
        );
    }
    let start = left.parse::<usize>().ok()?;
    let last = if right.is_empty() {
        length.saturating_sub(1)
    } else {
        right.parse::<usize>().ok()?
    };
    Some(
        (start < length && start <= last)
            .then(|| (start, last.min(length - 1)))
            .ok_or(()),
    )
}

fn response_with(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    cache: &str,
    bytes: &[u8],
    head: bool,
    extra: &str,
) -> io::Result<()> {
    write_response(
        stream,
        status,
        content_type,
        cache,
        bytes,
        head,
        extra,
        "'none'",
    )
}

fn embed_response(stream: &mut TcpStream, cache: &str, bytes: &[u8], head: bool) -> io::Result<()> {
    write_response(
        stream,
        "200 OK",
        "text/html; charset=utf-8",
        cache,
        bytes,
        head,
        "",
        "'self'",
    )
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    cache: &str,
    bytes: &[u8],
    head: bool,
    extra: &str,
    frame_ancestors: &str,
) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
        Cache-Control: {cache}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\
        Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
        style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; media-src 'self' blob:; object-src 'none'; \
        base-uri 'none'; frame-ancestors {frame_ancestors}; form-action 'self'\r\n{extra}\r\n",
        bytes.len()
    )?;
    if !head {
        stream.write_all(bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::byte_range;

    #[test]
    fn serves_single_ranges_and_distinguishes_invalid_from_unsatisfiable_requests() {
        assert_eq!(byte_range("bytes=128-255", 655), Some(Ok((128, 255))));
        assert_eq!(byte_range("bytes=640-767", 655), Some(Ok((640, 654))));
        assert_eq!(byte_range("bytes=-128", 655), Some(Ok((527, 654))));
        assert_eq!(byte_range("bytes=655-", 655), Some(Err(())));
        assert_eq!(byte_range("bytes=-0", 655), Some(Err(())));
        assert_eq!(byte_range("bytes=0-8,20-30", 655), None);
    }
}
