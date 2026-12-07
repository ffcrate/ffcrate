use ffcrate::ColorRole::{Accent, Background, Border, Muted, Positive, Secondary, Surface, Text};
use ffcrate::{
    Action, ActionKind, Align, Button, ButtonSize, ButtonVariant, Field, Model, NavigationStack,
    Node, Progress, Scene, View, WindowCommand,
};
use ffcrate_field_notes::{FieldLesson, FieldNotes};
use ffcrate_gallery_scene::{
    Gallery,
    catalog::{self, Platform, StoryView, find},
    themed,
};
use ffcrate_night_signal::{Lesson as SignalLesson, NightSignal};
use ffcrate_order_desk::{Lesson, OrderDesk};

const DETAILS: u64 = 1;
const RETURN: u64 = 2;
const NOTE: u64 = 3;
const SAVE: u64 = 4;
const TAB: u64 = 5;
const IMAGE: &str = "/assets/preview/press.png";

pub struct Demo;

pub fn mount(source: &str) -> (Demo, Model, String) {
    if let Some(spec) = source.strip_prefix("story:") {
        let mut fields = spec.split('\n');
        if let (Some(base), Some(assets), Some(route), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
            && [base, assets, route]
                .iter()
                .all(|path| path.starts_with('/') && !path.starts_with("//"))
        {
            let mut model = Model::default();
            model.set("storybook:canvas", "yes");
            model.set("storybook:base", base);
            for (key, file) in [
                ("brand", "mark.svg"),
                ("image", "press.png"),
                ("sample-video", "sample-motion.mp4"),
                ("sample-audio", "sample-tone.wav"),
                ("sample-pdf", "sample-report.pdf"),
            ] {
                model.set(key, format!("{assets}{file}"));
            }
            model.set("custom_font", "FFCrate Display");
            return (Demo, model, route.into());
        }
    }
    let route = match source {
        "projects" => "/projects/".into(),
        "counter" | "form" | "navigation" | "select" | "gestures" | "adaptive-layout"
        | "media-panel" => format!("/{source}/"),
        component
            if component.starts_with("component:")
                || component.starts_with("sandbox:")
                || order_desk(component).is_some()
                || night_signal(component).is_some()
                || field_notes(component).is_some()
                || component.starts_with("library:") =>
        {
            component.to_owned()
        }
        _ => "/projects/".into(),
    };
    let mut model = Model::default();
    model.set("image", IMAGE);
    model.set("brand", "/assets/mark.svg");
    (Demo, model, route)
}

#[cfg(target_arch = "wasm32")]
crate::browser_preview!(Demo, mount);

fn order_desk(route: &str) -> Option<OrderDesk> {
    Lesson::from_slug(route.strip_prefix("order-desk:")?).map(OrderDesk::new)
}

fn night_signal(route: &str) -> Option<NightSignal> {
    let lesson = SignalLesson::from_slug(route.strip_prefix("night-signal:")?)?;
    Some(NightSignal::new(lesson, "/assets/night-signal"))
}

fn field_notes(route: &str) -> Option<FieldNotes> {
    FieldLesson::from_slug(route.strip_prefix("field-notes:")?).map(FieldNotes)
}

impl Scene for Demo {
    fn view(&self, model: &Model, view: &View) -> Node {
        if let Some(app) = night_signal(&view.route) {
            return app.view(model, view);
        }
        if let Some(app) = field_notes(&view.route) {
            return app.view(model, view);
        }
        let node = if model.get("storybook:canvas") == "yes" {
            let platform = catalog::preview_platform(model);
            if let Some(story) = find(&view.route, platform) {
                let canvas = if view.route == "/chat-composer/" {
                    Node::column().flex(1.0)
                } else {
                    scroll(310)
                };
                canvas
                    .padding(16.0)
                    .gap(12.0)
                    .child(title(story.route.page.title, 24.0))
                    .children(catalog::render(
                        &story,
                        &StoryView {
                            model,
                            view,
                            base: model.get("storybook:base"),
                            platform,
                            path: &view.route,
                        },
                    ))
            } else {
                Node::column().padding(16.0).child(title(
                    "This story is unavailable on the selected platform",
                    20.0,
                ))
            }
        } else if let Some(desk) = order_desk(&view.route) {
            desk.view(model, view)
        } else if view.route == "/projects/" {
            projects(model, view.window)
        } else if let Some(component) = view.route.strip_prefix("component:") {
            legacy_component(model, view, component)
        } else if let Some(component) = view.route.strip_prefix("sandbox:") {
            let width = (model.number("preview:width") as f32 - 36.).clamp(0., 440.);
            centered_sample(
                model,
                width,
                Align::Stretch,
                ffcrate_gallery_scene::components::examples::render(model, view, component),
            )
        } else if let Some(example) = view.route.strip_prefix("library:") {
            let width = (model.number("preview:width") as f32 - 36.).clamp(0., 500.);
            centered_sample(
                model,
                width,
                Align::Stretch,
                crate::library_examples::render(model, view, example),
            )
        } else {
            let mut scene = scroll(310).padding(18.).gap(12.);
            if let Some(story) = find(&view.route, Platform::Web) {
                scene = scene
                    .child(title(story.route.page.title, 24.))
                    .children((story.route.page.render)(&StoryView {
                        model,
                        view,
                        base: "/playground/",
                        platform: Platform::Web,
                        path: &view.route,
                    }));
            }
            scene
        };
        themed(
            Node::column().background_role(Background).child(node),
            model,
        )
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if let Some(app) = night_signal(&action.route) {
            app.update(model, action, commands);
        } else if let Some(app) = field_notes(&action.route) {
            app.update(model, action, commands);
        } else if let Some(desk) = order_desk(&action.route) {
            desk.update(model, action, commands);
        } else if action.route == "/projects/" {
            let mut navigation = stack(model, action.window);
            match (action.id, action.kind) {
                (DETAILS, ActionKind::Press) => {
                    navigation.push(model, "details");
                }
                (RETURN, ActionKind::Press) => {
                    navigation.pop(model);
                }
                (NOTE, ActionKind::Change) => {
                    navigation.current().set(model, "note", &action.value)
                }
                (SAVE, ActionKind::Press | ActionKind::Submit) => {
                    navigation.current().set(model, "saved", "yes")
                }
                (TAB, ActionKind::Press) => model.set(
                    "tab",
                    if model.get("tab") == "Activity" {
                        ""
                    } else {
                        "Activity"
                    },
                ),
                _ => {}
            }
        } else if let Some(component) = action.route.strip_prefix("sandbox:") {
            ffcrate_gallery_scene::components::examples::update(model, action, commands, component);
        } else if let Some(example) = action.route.strip_prefix("library:") {
            crate::library_examples::update(model, action, commands, example);
        } else if let Some(component) = action.route.strip_prefix("component:") {
            ffcrate_gallery_scene::components::update(model, action, commands, component);
        } else {
            Gallery.update(model, action, commands);
        }
    }
}

fn text(value: impl Into<String>, size: f32, role: ffcrate::ColorRole) -> Node {
    Node::label()
        .text(value)
        .font_size(size)
        .color_role(role)
        .wrap(true)
}
fn title(value: impl Into<String>, size: f32) -> Node {
    text(value, size, Text).bold(true)
}
fn scroll(key: u64) -> Node {
    Node::scroll_view().key(key).flex(1.)
}

fn surface() -> Node {
    Node::column()
        .padding(16.)
        .gap(8.)
        .radius(12.)
        .background_role(Surface)
        .border_role(Border)
}

fn stack(model: &Model, window: u64) -> NavigationStack {
    NavigationStack::load(model, window, "projects-preview", "projects")
}

fn projects(model: &Model, window: u64) -> Node {
    let navigation = stack(model, window);
    let screen = navigation.current();
    let mut page = scroll(screen.key(1)).padding_xy(22., 20.).gap(12.);
    if navigation.can_pop() {
        page = page
            .child(
                Button::new(screen.key(2), RETURN, "Back to projects")
                    .leading(ffcrate::BuiltinIcon::ArrowLeft)
                    .variant(ButtonVariant::Ghost),
            )
            .child(title("Project Atlas details", 27.))
            .child(text(
                "Design and writing · Wednesday, 22 November",
                13.,
                Secondary,
            ))
            .child(
                surface().child(
                    Field::new(screen.key(3), NOTE, "Comment")
                        .multiline()
                        .placeholder("Add a note for the reviewer.")
                        .value(screen.get(model, "note")),
                ),
            )
            .child(
                Button::new(screen.key(4), SAVE, "Save note")
                    .variant(ButtonVariant::Primary)
                    .touch_target(true),
            );
        if screen.get(model, "saved") == "yes" {
            page = page.child(text("Note saved", 14., Positive));
        }
        return navigation.render(|_| page);
    }

    let reports = model.get("tab") == "Activity";
    let wide = model.number("preview:width") >= 570;
    let metric = surface()
        .flex(1.)
        .child(text("Completed tasks", 13., Secondary))
        .child(title("86 items", 24.))
        .child(Progress::new(125).value(0.75).text("75% complete"));
    let lines = surface()
        .flex(1.)
        .child(title("Project Atlas", 16.))
        .child(text("In review", 13., Positive))
        .child(title("Project Nova", 16.))
        .child(text("Ready to share", 13., Secondary));
    let distribution = if wide { Node::row() } else { Node::column() };
    page = page
        .child(
            Node::row()
                .align(Align::Center)
                .gap(10.)
                .child(title(if reports { "Activity" } else { "Projects" }, 17.).flex(1.))
                .child(
                    Button::new(111, TAB, if reports { "Projects" } else { "Activity" })
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::S),
                ),
        )
        .child(text("Wednesday, 22 November", 13., Muted))
        .child(title("Project Atlas", 30.))
        .child(distribution.gap(12.).children([metric, lines]))
        .child(
            Button::new(120, DETAILS, "Open activity")
                .variant(ButtonVariant::Primary)
                .touch_target(true),
        )
        .child(title("Activity log", 17.));
    for (time, label) in [
        ("07:00", "Project started"),
        ("08:15", "Brief reviewed"),
        ("09:32", "Research notes shared"),
        ("10:28", "Changes requested"),
        ("11:47", "Project Nova created"),
        ("12:00", "Review scheduled"),
        ("13:42", "Draft approved"),
        ("14:10", "Summary published"),
    ] {
        page = page.child(
            surface()
                .child(text(time, 12., Accent))
                .child(text(label, 13., Text)),
        );
    }
    navigation.render(|_| page)
}

fn centered_sample(model: &Model, width: f32, alignment: Align, child: Node) -> Node {
    let padding = 18.;
    let min_height = (model.number("preview:height") as f32 - 2. * padding).max(0.);
    let sample = Node::column().width(width).align(alignment).child(child);
    // The spacers fill any extra width and establish the viewport's minimum row height.
    let row = Node::row()
        .align(Align::Center)
        .child(Node::spacer().flex(1.).height(min_height))
        .child(sample)
        .child(Node::spacer().flex(1.));
    scroll(500).padding(padding).child(row)
}

fn legacy_component(model: &Model, view: &View, component: &str) -> Node {
    let available = (model.number("preview:width") as f32 - 36.0).max(0.0);
    let width = model
        .get("knob:area")
        .parse::<f32>()
        .ok()
        .filter(|width| *width > 0.0)
        .unwrap_or(available)
        .min(available);
    let sample = ffcrate_gallery_scene::components::sample(model, view, component, width);
    centered_sample(model, width, Align::Stretch, sample)
}
