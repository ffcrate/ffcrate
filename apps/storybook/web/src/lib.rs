use std::fmt::Write;

use ffcrate::{
    Action, Color, ColorRole, Model, Node, Scene, Semantic, Theme, View, WindowCommand,
    web::{Dom, escape_html},
};
use ffcrate_gallery_scene::{
    Gallery,
    catalog::{self, Platform, StoryView},
    theme_action, themed,
};

#[cfg(target_arch = "wasm32")]
mod browser;
mod workbench;

pub const WINDOW: u64 = 1;
pub use catalog::prerendered;

pub fn route_exists(route: &str) -> bool {
    catalog::find(route, Platform::Web).is_some()
}

pub struct Storybook {
    base: String,
    assets: String,
}

impl Storybook {
    pub fn new(base: &str, version: &str) -> Self {
        Self {
            base: base.into(),
            assets: format!("{base}assets/{version}/"),
        }
    }

    pub fn model(&self) -> Model {
        let mut model = Model::default();
        model.set("appearance", "light");
        model.set("storybook:base", self.base.as_str());
        model.set("brand", format!("{}mark.svg", self.assets));
        model.set("image", format!("{}press.png", self.assets));
        model.set("sample-video", format!("{}sample-motion.mp4", self.assets));
        model.set("sample-pdf", format!("{}sample-report.pdf", self.assets));
        model.set("sample-audio", format!("{}sample-tone.wav", self.assets));
        model.set("custom_font", "FFCrate Display");
        model
    }
}

impl Scene for Storybook {
    fn view(&self, model: &Model, view: &View) -> Node {
        let Some(found) = catalog::find(&view.route, Platform::Web) else {
            return Node::label().text("Story not found");
        };
        let page = &found.route.page;
        let example = catalog::render(
            &found,
            &StoryView {
                model,
                view,
                base: &self.base,
                path: &view.route,
                platform: Platform::Web,
            },
        );
        let canvas = Node::column()
            .component_type::<Self>()
            .semantic(Semantic::Main)
            .gap(16.0)
            .padding(22.0)
            .background_role(ColorRole::Background)
            .child(
                Node::heading(1)
                    .text(page.title)
                    .font_size(34.0)
                    .bold(true)
                    .color_role(ColorRole::Text),
            )
            .child(
                Node::label()
                    .semantic(Semantic::Paragraph)
                    .text(page.summary)
                    .color_role(ColorRole::Secondary)
                    .font_size(15.0),
            )
            .children(library_labels(&view.route))
            .children(example)
            .child(ffcrate_gallery_scene::toast_viewport(model, view.window));
        themed(canvas, model)
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        Gallery.update(model, action, commands);
    }
}

fn library_labels(route: &str) -> Option<Node> {
    let packages = catalog::used_libraries(route);
    if packages.is_empty() {
        return None;
    }
    Some(
        Node::row()
            .gap(6.0)
            .flex_wrap(ffcrate::FlexWrap::Wrap)
            .align(ffcrate::Align::Center)
            .child(
                Node::label()
                    .text("Libraries used")
                    .color_role(ColorRole::Muted)
                    .font_size(12.0),
            )
            .children(packages.iter().map(|name| {
                Node::label()
                    .text(*name)
                    .padding_xy(6.0, 3.0)
                    .radius(5.0)
                    .background_role(ColorRole::Control)
                    .color_role(ColorRole::Secondary)
                    .font_size(12.0)
            })),
    )
}

pub fn view_for(route: &str) -> View {
    View {
        window: WINDOW,
        route: route.into(),
    }
}

pub fn css_hex(color: Color) -> String {
    let Color { r, g, b, a } = color;
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn shell_palette() -> String {
    let mut css = String::new();
    for (selector, theme, scheme) in [
        (":root, [data-ff-theme=light]", Theme::Light, "light"),
        ("[data-ff-theme=dark]", Theme::Dark, "dark"),
    ] {
        write!(css, "{selector}{{color-scheme:{scheme};").unwrap();
        for role in ColorRole::ALL {
            write!(
                css,
                "--ff-{}:{};",
                role.name(),
                css_hex(role.resolve(theme))
            )
            .unwrap();
        }
        css.push('}');
    }
    css
}

pub fn html(base: &str, version: &str, route: &str, ssr: bool) -> String {
    page(base, version, route, ssr, false)
}

pub fn inline_html(base: &str, version: &str, route: &str) -> String {
    page(base, version, route, true, true)
}

fn page(base: &str, version: &str, route: &str, ssr: bool, inline: bool) -> String {
    let scene = Storybook::new(base, version);
    let route = if route_exists(route) { route } else { "/" };
    let (mut content, mut css) = (String::new(), String::new());
    if ssr {
        let dom = Dom::new(&scene.view(&scene.model(), &view_for(route)));
        content = dom.html();
        css = dom.css().into();
    }
    let mut route_html = String::new();
    escape_html(&mut route_html, route);
    #[cfg(debug_assertions)]
    let diagnostics = format!(
        r#"<button id="ff-devtools" data-ff-action="{}" aria-controls="ff-developer" aria-expanded="false">Dev menu</button>"#,
        ffcrate::devtools::TOGGLE_DEV_MENU,
    );
    #[cfg(not(debug_assertions))]
    let diagnostics = "";
    #[cfg(debug_assertions)]
    let inspector = concat!(
        r#"<style id="ff-dev-rules"></style><aside id="ff-inspector" aria-label="FFCrate DevTools" hidden></aside><style id="ff-perf-rules"></style><aside id="ff-performance" aria-label="FFCrate performance" hidden></aside><div id="ff-inspect-highlight" aria-hidden="true" hidden><span></span></div><div id="ff-developer-scrim" aria-hidden="true" hidden></div><style id="ff-developer-rules"></style><aside id="ff-developer" aria-label="FFCrate developer tools" hidden></aside>"#,
        "<style>",
        include_str!("../assets/diagnostics.css"),
        "</style>",
        r#"<div id="ff-diagnostics-scrim" aria-hidden="true" hidden></div><style id="ff-diagnostics-rules"></style><aside id="ff-diagnostics" aria-label="FFCrate diagnostics" aria-live="polite" hidden></aside>"#,
    );
    #[cfg(not(debug_assertions))]
    let inspector = "";
    let entry = if cfg!(debug_assertions) {
        "diagnostics-bootstrap.js"
    } else {
        "storybook.js"
    };
    let mut origin = String::new();
    escape_html(&mut origin, base);
    let assets = format!("{origin}assets/{version}/");
    let catalogue = if inline {
        String::new()
    } else {
        workbench::navigation(&origin, &assets, route)
    };
    let docs_url = if base == "/playground/" {
        "/"
    } else {
        ffcrate_gallery_scene::documentation_url()
    };
    let controls = workbench::toolbar(&origin, &route_html, theme_action(), inline, docs_url);
    let mode_class = if inline { "inline" } else { "full" };
    let theme_palette = shell_palette();
    let theme_color = css_hex(ColorRole::Background.resolve(Theme::Light));
    format!(
        r##"<!doctype html>
<html lang="en" data-ff-theme="light"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>FFCrate Web Storybook</title>
<meta name="theme-color" content="{theme_color}">
<meta name="description" content="The shared FFCrate component gallery, rendered by Rust and WebAssembly.">
<link rel="manifest" href="{origin}manifest.webmanifest">
<link rel="icon" href="{assets}mark.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="{assets}icon-192.png">
<link rel="stylesheet" href="{assets}storybook.css">
<style>
@font-face {{ font-family: "FFCrate Display"; src: url("{assets}display.ttf"); font-display: swap; }}
@font-face {{ font-family: "FFCrateNavigation"; src: url("{assets}navigation.ttf"); }}
@font-face {{ font-family: "FFCrate Navigation"; src: url("{assets}navigation.ttf"); }}
@font-face {{ font-family: "FFCrateControls"; src: url("{assets}controls.ttf"); }}
@font-face {{ font-family: "FFCrate Controls"; src: url("{assets}controls.ttf"); }}
</style>
<style>{theme_palette}</style>
<style id="ff-rules">{css}</style>
<script type="module" src="{assets}{entry}"></script>
</head><body data-ff-base="{origin}" data-ff-version="{version}" data-ff-sdk-version="{sdk_version}" data-ff-app-id="local.factory.ffcrate.storybook" data-ff-app-name="FFCrate Storybook" data-ff-app-version="{app_version}" data-ff-route="{route_html}" data-workbench="{mode_class}" data-wb-set-arg="{set_arg}" data-wb-reset-args="{reset_args}" data-ff-webrtc="{webrtc}">
<a href="#ff-root" class="wb-skip">Skip to canvas</a>
<div class="shell">{catalogue}
<div class="wb-workspace">{controls}
<div class="wb-stage" id="wb-canvas" role="tabpanel" aria-labelledby="wb-canvas-tab">
<div class="wb-result"><div id="ff-root">{content}</div>{profile}</div>{story_controls}
</div>{panels}
<footer class="site-footer">
<span id="ff-render">{mode}</span><span id="ff-offline" role="status"></span>
<button id="ff-update" hidden>Reload update</button><button id="ff-install" hidden>Install app</button>{diagnostics}
</footer>
{inspector}
<noscript><p>The interactive examples require JavaScript and WebAssembly.</p></noscript>
</div></div></body></html>"##,
        app_version = env!("CARGO_PKG_VERSION"),
        sdk_version = ffcrate::SDK_VERSION,
        panels = workbench::PANELS,
        profile = workbench::PROFILE,
        story_controls = workbench::CONTROLS,
        set_arg = ffcrate_gallery_scene::components::SET_ARG,
        reset_args = ffcrate_gallery_scene::components::RESET_ARGS,
        webrtc = cfg!(feature = "webrtc"),
        mode = if ssr {
            "Server HTML"
        } else {
            "Client rendering"
        }
    )
}

pub fn valid_base(base: &str) -> bool {
    base.starts_with('/')
        && base.ends_with('/')
        && !base.contains("//")
        && base.split('/').all(|segment| {
            !matches!(segment, "." | "..")
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffcrate::{Point, PointerEvent, PointerPhase, web::Session};

    #[test]
    fn inline_story_exposes_the_canvas_and_platform_controls() {
        let markup = inline_html("/playground/", "0000000000000000", "/counter/");
        assert!(markup.contains("data-workbench=\"inline\""));
        assert!(markup.contains("value=\"macos\""));
        assert!(markup.contains("Next count"));
        assert!(!markup.contains("id=\"wb-catalogue\""));
        assert!(!markup.contains("data-wb-inspect"));
    }

    #[test]
    fn shared_gesture_story_accepts_raw_pointer_actions() {
        let scene = Storybook::new("/", "0000000000000000");
        let model = scene.model();
        let mut session = Session::new(scene, model, view_for("/gestures/"));
        session.render();
        for (phase, x, y, time) in [
            (PointerPhase::Down, 10.0, 10.0, 0),
            (PointerPhase::Move, 51.0, 11.0, 12),
            (PointerPhase::Move, 54.0, 45.0, 26),
            (PointerPhase::Up, 54.0, 45.0, 40),
        ] {
            let event = PointerEvent::new(1, phase, Point::new(x, y), time);
            session
                .pointer(721, event, true)
                .expect("gesture sends a raw action");
        }
        assert_eq!(session.model().get("gesture.manual"), "L recognized");
        assert!(session.render().contains("L recognized"));
    }

    #[test]
    fn html_and_static_routes_share_the_catalogue_and_the_callback() {
        assert!(route_exists("/navigation/1042/"));
        assert!(route_exists("/navigation/314/"));
        assert!(!route_exists("/deep-links/"));
        assert!(prerendered().contains(&"/navigation/1042/"));
        assert!(prerendered().contains(&"/thread-load/"));
        let workload = html("/", "0000000000000000", "/thread-load/", true);
        for control in ["Start Scan", "Start Aggregate", "Tap UI"] {
            assert!(workload.contains(control));
        }
        let handoff = html("/", "0000000000000000", "/connect/", true);
        assert!(handoff.contains("local.factory.ffcrate.storybook://app/connected/?demo=factory"));
        assert!(handoff.contains("Return to Storybook"));
    }

    #[test]
    fn shared_widgets_render_semantics_and_keep_file_metadata() {
        let widgets = html("/", "0000000000000000", "/widgets/", true);
        for control in [
            "role=\"radiogroup\"",
            "role=\"tablist\"",
            "role=\"tabpanel\"",
            "aria-expanded=\"false\"",
            "autocomplete=\"one-time-code\"",
            "type=\"password\"",
            "--ff-joined-radius:7px",
            "data-ff-selection-marker=\"\"",
            "aria-label=\"Copy order number\"",
        ] {
            assert!(widgets.contains(control), "{control}");
        }
        let scene = Storybook::new("/", "0000000000000000");
        let model = scene.model();
        let mut session = Session::new(scene, model, view_for("/files/"));
        session.render();
        let photo = "blob:http://localhost/example-photo";
        let rejected = "blob:http://localhost/rejected";
        let data = [
            "<gear>.png",
            photo,
            "image/png",
            "200",
            "example.rs",
            rejected,
            "text/plain",
            "60",
        ]
        .join("\0");
        let commands = session.files(251_100, 251_013, &data).unwrap();
        assert_eq!(commands, [WindowCommand::ReleaseFile(rejected.into())]);
        let patch = session.render();
        assert!(patch.contains(photo));
        assert!(patch.contains("gear"));
        assert!(patch.contains("200 B"));
        assert!(session.files(251_100, 1, &data).is_none());
    }

    #[test]
    fn pill_examples_dispatch_copy_and_toggle_review() {
        let scene = Storybook::new("/", "0000000000000000");
        let model = scene.model();
        let mut session = Session::new(scene, model, view_for("/widgets/"));
        session.render();
        let commands = session.event(ffcrate::ActionKind::Press, 251_096, 251_015, String::new());
        assert_eq!(commands, [WindowCommand::CopyText("1042".into())]);
        session.event(ffcrate::ActionKind::Press, 251_097, 251_016, String::new());
        assert!(
            session
                .render()
                .contains("The draft is ready for a second review.")
        );
    }

    #[test]
    fn colors_and_semantic_tokens_have_separate_stories_in_both_themes() {
        use ffcrate::Hue;

        let scene = Storybook::new("/", "0000000000000000");
        let mut model = scene.model();
        assert!(prerendered().contains(&"/semantic-tokens/"));
        for theme in ["light", "dark"] {
            model.set("appearance", theme);
            let html = Dom::new(&scene.view(&model, &view_for("/colors/"))).html();
            assert!(!html.contains("text-positive"));
            assert!(!html.contains("Semantic palette"));
            for hue in Hue::ALL {
                for &step in hue.steps() {
                    let swatch = format!("aria-label=\"bg-{}-{step} #", hue.name());
                    assert_eq!(html.matches(&swatch).count(), 1, "{swatch}");
                }
            }
            let tokens = Dom::new(&scene.view(&model, &view_for("/semantic-tokens/"))).html();
            assert!(!tokens.contains("aria-label=\"Color scales\""));
            for sample in [
                "aria-label=\"text-positive\"",
                "aria-label=\"text-danger\"",
                "Light · emerald-800",
                "Dark · emerald-300",
                "Light · red-900",
                "Dark · red-300",
            ] {
                assert!(tokens.contains(sample), "{sample}");
            }
            assert_eq!(
                tokens
                    .matches("aria-label=\"Token and theme shades\"")
                    .count(),
                ColorRole::ALL.len()
            );
        }
    }
}
#[test]
fn storybook_links_to_documentation_from_its_toolbar() {
    for (base, target) in [
        ("/playground/", "/"),
        ("/", ffcrate_gallery_scene::documentation_url()),
    ] {
        let markup = html(base, "0000000000000000", "/components/stack/", true);
        let toolbar = markup
            .split_once(r#"<header class="wb-bar">"#)
            .unwrap()
            .1
            .split_once("</header>")
            .unwrap()
            .0;
        assert!(toolbar.contains(&format!(r#"class="ff-docs-link" href="{target}""#)));
    }
}
