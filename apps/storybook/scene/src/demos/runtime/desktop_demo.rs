use ffcrate::{
    Action, ActionKind, Align, ContextMenu, ImageFit, MenuItem, MenuStyle, Model, Node, Theme,
    WindowCommand, WindowSpec,
};

use crate::{
    Accent, Background, Border, Field, Muted, Positive, Surface, button, caption, label, title,
};

const OPEN_CUSTOM: u64 = 100;
const PREVIEW_EXTRA: u64 = 101;
const TOGGLE_BLUR: u64 = 102;
const SHOW_MAIN: u64 = 103;
const QUIT: u64 = 104;
const MINIMIZE: u64 = 105;
const MAXIMIZE: u64 = 106;
const CLOSE: u64 = 107;
const FULLSCREEN: u64 = 108;
const MENU_CSV: u64 = 110;
const MENU_EXCEL: u64 = 111;
const MENU_DAY: u64 = 112;
const MENU_WEEK: u64 = 113;
const MENU_REFRESH: u64 = 114;
pub const WORKER_EVENT: u64 = 150;
pub const OTA_CHECK: u64 = 160;
pub const OTA_STAGE: u64 = 161;
pub const OTA_INSTALL: u64 = 162;
pub const OTA_AUTO_CHECK: u64 = 163;

fn card() -> Node {
    Node::column()
        .padding(18.0)
        .gap(11.0)
        .background_role(Surface)
        .border_role(Border)
        .radius(12.0)
}

pub(crate) fn desktop(model: &Model, window: u64) -> Vec<Node> {
    let mobile = crate::mobile_gallery::is_mobile(model);
    let theme = crate::appearance::theme(model);
    let menu = ContextMenu::new([
        MenuItem::submenu(
            "Export",
            [
                MenuItem::action("CSV", MENU_CSV),
                MenuItem::action("Excel", MENU_EXCEL),
            ],
        ),
        MenuItem::submenu(
            "Period",
            [
                MenuItem::action("Today", MENU_DAY),
                MenuItem::action("This week", MENU_WEEK),
            ],
        ),
        MenuItem::separator(),
        MenuItem::action("Refresh", MENU_REFRESH),
        MenuItem::action("Archived", 0).enabled(false),
    ])
    .style(MenuStyle {
        min_width: 170.0,
        ..MenuStyle::for_theme(theme)
    });
    let result = model.get("desktop_menu");
    let targets = Node::view()
        .direction(if mobile {
            ffcrate::Direction::Column
        } else {
            ffcrate::Direction::Row
        })
        .gap(15.0)
        .children([
            card()
                .flex(1.0)
                .child(title("Context menu", 19.0))
                .child(
                    Node::column()
                        .key(920)
                        .padding(16.0)
                        .gap(6.0)
                        .radius(8.0)
                        .background_role(Field)
                        .context_menu(menu)
                        .child(label("Project summary", 16.0, Positive).bold(true))
                        .child(caption(if mobile {
                            "Touch and hold, then tap Export or Period."
                        } else {
                            "Right-click this card and move diagonally into Export or Period."
                        })),
                )
                .child(label(
                    if result.is_empty() {
                        "Choose a menu item"
                    } else {
                        result
                    },
                    13.0,
                    Muted,
                )),
            card()
                .flex(1.0)
                .child(title("Windows and background", 19.0))
                .child(button("Open custom title bar", OPEN_CUSTOM, true))
                .child(button("Open status panel", PREVIEW_EXTRA, false))
                .child(caption(if mobile {
                    "The status panel and worker are available while the app is active."
                } else {
                    "The worker keeps running when the last window closes."
                })),
        ]);
    let enabled = model.get("blur") != "off";
    let frost = Node::stack().height(220.0).children([
        Node::picture()
            .text(model.get("image"))
            .fit(ImageFit::Cover),
        Node::column()
            .padding(20.0)
            .child(Node::spacer().flex(1.0))
            .child(
                Node::column()
                    .width(if mobile {
                        model.dimensions(window).map_or(255.0, |value| {
                            (value.content().width() - 112.0).clamp(170.0, 420.0)
                        })
                    } else {
                        420.0
                    })
                    .padding(16.0)
                    .gap(6.0)
                    .radius(11.0)
                    .backdrop_blur(if enabled { 20.0 } else { 0.0 })
                    .background(theme.palette().surface.with_alpha(match (enabled, theme) {
                        (true, Theme::Light) => 198,
                        (true, Theme::Dark) => 150,
                        (false, _) => 240,
                    }))
                    .child(title("Project overview", 19.0))
                    .child(caption("The surface samples the image underneath it.")),
            ),
    ]);
    vec![
        targets,
        card()
            .child(title("Backdrop blur", 19.0))
            .child(frost)
            .child(
                Node::row()
                    .gap(12.0)
                    .align(Align::Center)
                    .child(button("Toggle blur", TOGGLE_BLUR, false))
                    .child(label(
                        if enabled { "20 px blur" } else { "Blur off" },
                        13.0,
                        Positive,
                    )),
            ),
    ]
}

pub(crate) fn custom() -> Node {
    Node::column()
        .background_role(Background)
        .child(
            Node::row()
                .key(922)
                .height(58.0)
                .window_drag_region(true)
                .background_role(Surface)
                .padding_xy(15.0, 8.0)
                .gap(8.0)
                .align(Align::Center)
                .child(label("FFCrate  /  WORKSPACE", 12.0, Accent).bold(true))
                .child(Node::spacer().flex(1.0))
                .children([
                    button("Minimize", MINIMIZE, false),
                    button("Maximize", MAXIMIZE, false),
                    button("Close", CLOSE, true),
                ]),
        )
        .child(
            Node::column()
                .padding(25.0)
                .gap(15.0)
                .child(title("Custom window", 30.0))
                .child(caption(
                    "Drag the title bar to move the window, or double-click it to zoom.",
                ))
                .child(Node::row().child(button("Toggle fullscreen", FULLSCREEN, false))),
        )
}

pub(crate) fn extra(model: &Model) -> Node {
    let ticks = model.number("worker_ticks");
    let mut panel = Node::column()
        .background_role(Background)
        .padding(21.0)
        .gap(10.0)
        .child(title("Project activity", 22.0))
        .child(label(
            format!("Background worker  ·  {ticks} ticks"),
            14.0,
            Positive,
        ))
        .child(caption(
            "This panel stays available after you close the Storybook window.",
        ));
    if !model.get("ota_report").is_empty() {
        let status = model.get("ota_report").lines().next().unwrap_or("");
        panel = panel.child(caption(status));
    }
    panel.child(Node::row().gap(8.0).children([
        button("Open Storybook", SHOW_MAIN, true),
        button("Quit FFCrate", QUIT, false),
    ]))
}

pub(crate) fn updates(model: &Model) -> Vec<Node> {
    let demo = model.get("ota_mode") != "live";
    let platform = model.get("ota_platform");
    let running = model.get("ota_running") == "yes";
    let ready = model.get("ota_offer") == "yes";
    let staged = model.get("ota_staged") == "yes";
    let report = model.get("ota_report");
    let mut actions = Node::row()
        .flex_wrap(ffcrate::FlexWrap::Wrap)
        .gap(10.0)
        .child(button("Check for updates", OTA_CHECK, true).enabled(!running))
        .child(
            button(
                match (platform, demo) {
                    ("ios", true) => "Verify App Store link",
                    ("ios", false) => "Open App Store",
                    _ => "Download and verify",
                },
                OTA_STAGE,
                false,
            )
            .enabled(ready && !running),
        );
    if platform != "ios" {
        actions = actions.child(
            button("Install package", OTA_INSTALL, false).enabled(!demo && staged && !running),
        );
    }
    let mut panels = vec![card()
        .child(Node::row().align(Align::Center).gap(16.0)
            .child(title("Application updates", 21.0))
            .child(label(if demo { "Offline fixture" } else { "HTTPS feeds" },13.0,Positive)))
        .child(caption(if demo {
            "Two signed indexes and an unavailable mirror. Check the feeds, then stage the sample payload."
        } else {
            "Check all configured feeds and install the newest verified application package."
        }))
        .child(label(format!("Installed version  {}", model.get("ota_version")),14.0,Muted))
        .child(actions),
        card().child(title("Update status", 18.0)).child(
            Node::label().font_size(14.0).color_role(Positive).wrap(true).text(if report.is_empty() { "Ready to check the feeds." } else { report }))];
    let sources = model.get("ota_sources");
    if !sources.is_empty() {
        panels.push(card().child(title("Sources", 18.0)).child(caption(sources)));
    }
    panels
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let command = match action.id {
        OPEN_CUSTOM => WindowCommand::Open(
            WindowSpec::new("FFCrate · Custom window", "custom", 640, 340).custom_chrome(true),
        ),
        PREVIEW_EXTRA => WindowCommand::ToggleMenuBarExtra,
        SHOW_MAIN => {
            commands.push(WindowCommand::Close(action.window));
            WindowCommand::Show(crate::main_window())
        }
        QUIT => WindowCommand::Quit,
        MINIMIZE => WindowCommand::Minimize(action.window),
        MAXIMIZE => WindowCommand::ToggleMaximized(action.window),
        CLOSE => WindowCommand::Close(action.window),
        FULLSCREEN => WindowCommand::ToggleFullscreen(action.window),
        TOGGLE_BLUR => {
            model.set(
                "blur",
                if model.get("blur") == "off" {
                    "on"
                } else {
                    "off"
                },
            );
            return true;
        }
        MENU_CSV..=MENU_REFRESH => {
            let choice = match action.id {
                MENU_CSV => "Export → CSV",
                MENU_EXCEL => "Export → Excel",
                MENU_DAY => "Period → Today",
                MENU_WEEK => "Period → This week",
                _ => "Refresh",
            };
            model.set("desktop_menu", format!("Selected {choice}"));
            return true;
        }
        WORKER_EVENT => {
            if action.kind == ActionKind::WorkerEvent {
                model.set("worker_ticks", &action.value);
            }
            return true;
        }
        OTA_CHECK..=OTA_INSTALL => {
            ota_action(model, action, commands);
            return true;
        }
        OTA_AUTO_CHECK => {
            if action.kind == ActionKind::WorkerEvent && model.get("ota_running") != "yes" {
                ota_report(model, &action.value);
            }
            return true;
        }
        _ => return false,
    };
    commands.push(command);
    true
}

fn ota_action(model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
    match action.kind {
        ActionKind::Press => {
            if model.get("ota_running") == "yes" {
                return;
            }
            let message = match action.id {
                OTA_CHECK => {
                    model.set("ota_offer", "no");
                    model.set("ota_staged", "no");
                    model.set("ota_sources", "");
                    "Checking the configured feeds…"
                }
                OTA_STAGE => {
                    model.set("ota_staged", "no");
                    "Downloading and verifying the package…"
                }
                _ => "Waiting for the system installer…",
            };
            model.set("ota_running", "yes");
            model.set("ota_report", message);
            commands.push(WindowCommand::RunTask(action.id));
        }
        ActionKind::TaskSucceeded => {
            model.set("ota_running", "no");
            if action.id == OTA_CHECK {
                ota_report(model, &action.value);
            } else if action.id == OTA_STAGE && model.get("ota_platform") == "ios" {
                model.set("ota_report", "App Store listing verified");
                if model.get("ota_mode") == "live" {
                    commands.push(WindowCommand::OpenBrowser(action.value.clone()));
                }
            } else {
                if action.id == OTA_STAGE {
                    model.set("ota_staged", "yes");
                }
                model.set("ota_report", &action.value);
            }
        }
        ActionKind::TaskFailed => {
            model.set("ota_running", "no");
            model.set("ota_report", &action.value);
        }
        _ => {}
    }
}

fn ota_report(model: &mut Model, value: &str) {
    let mut lines = value.splitn(3, '\n');
    let offered = lines.next() == Some("offer");
    model.set("ota_offer", if offered { "yes" } else { "no" });
    model.set("ota_report", lines.next().unwrap_or(""));
    model.set("ota_sources", lines.next().unwrap_or(""));
}
