use super::workbench;
use crate::*;

#[derive(Default)]
pub struct Gallery;

const PICK_STORY: u64 = 204_000;
const OPEN_DOCUMENTATION: u64 = 205_000;

pub fn main_window() -> WindowSpec {
    WindowSpec::new("FFCrate Storybook", "main", 1220, 790).custom_chrome(true)
}

fn navigation(
    model: &Model,
    window: u64,
    page: usize,
    pages: &[&ffcrate::routing::Route<catalog::Story>],
) -> Node {
    let brand = view! {
        <Row gap={9.0} align={Align::Center}>
            <Image src={model.get("brand")} width={33.0} height={33.0}/>
            <Column gap={2.0}>
                <Text text={"FFCrate"} color_role={Text} bold={true} font_size={17.0} />
                <Text text={"Storybook"} color_role={Muted} font_size={11.0} />
            </Column>
        </Row>
    };
    let header = Node::column()
        .padding_edges(Edges {
            top: 20.0,
            right: 18.0,
            bottom: 6.0,
            left: 18.0,
        })
        .gap(12.0)
        .child(brand)
        .child(workbench::search(model, window));
    let mut list = Node::scroll_view()
        .key(1963)
        .flex(1.0)
        .gap(8.0)
        .content_padding(Edges::axes(18.0, 6.0))
        .scroll_edge_fade(ScrollEdgeFade::new(16.0).color_role(Sidebar));
    let mut count = 0;
    for section in catalog::Section::ALL {
        let visible = pages
            .iter()
            .enumerate()
            .filter(|(_, story)| {
                catalog::Section::of(story.pattern) == section
                    && workbench::matches(model, window, &story.page, story.pattern)
            })
            .collect::<Vec<_>>();
        if visible.is_empty() {
            continue;
        }
        count += visible.len();
        list = list.child(workbench::section_title(section).padding_xy(0.0, 3.0));
        let mut group = "";
        for (index, story) in visible {
            if let Some(component) = components::from_path(story.pattern)
                && group != component.group
            {
                group = component.group;
                list = list.child(label(group, 11.0, Muted).bold(true).padding_xy(8.0, 2.0));
            }
            let selected = index == page;
            let row = Node::pressable()
                .key(80 + index as u64)
                .action(PICK_STORY + index as u64)
                .height(35.0)
                .gap(8.0)
                .padding_xy(9.0, 6.0)
                .radius(6.0)
                .background_role(if selected {
                    ColorRole::AccentSoft
                } else {
                    Sidebar
                })
                .child(
                    Node::spacer()
                        .width(3.0)
                        .height(15.0)
                        .radius(1.5)
                        .background_role(if selected { Accent } else { Border }),
                )
                .child(
                    label(
                        story.page.label,
                        13.0,
                        if selected { Accent } else { Secondary },
                    )
                    .bold(selected),
                );
            list = list.child(row);
        }
    }
    if count == 0 {
        list = list.child(caption("No stories match your search."));
    }
    Node::column()
        .width(appearance::SIDEBAR_WIDTH)
        .background_role(Sidebar)
        .child(header)
        .child(list)
        .child(
            label("FFCrate  /  0.1.0", 11.0, Muted).padding_edges(Edges {
                top: 9.0,
                right: 18.0,
                bottom: 20.0,
                left: 18.0,
            }),
        )
}

impl Scene for Gallery {
    fn view(&self, model: &Model, view: &View) -> Node {
        if let Some(center) = notifications_demo::center_view(model, &view.route) {
            return appearance::apply(center, model);
        }
        match view.route.as_str() {
            "custom" => return appearance::apply(desktop_demo::custom(), model),
            "status" => return appearance::apply(desktop_demo::extra(model), model),
            _ => {}
        }
        if view.route == "inspector" {
            let inspector = Node::column()
                .background_role(Background)
                .padding(25.0)
                .gap(15.0)
                .child(label("FFCrate  /  SECONDARY WINDOW", 11.0, Accent).bold(true))
                .child(title("Window inspector", 30.0))
                .child(caption(
                    "This window has its own keyboard focus and scroll position.",
                ))
                .child(field(
                    model.get(&field_key(view.window, EDIT)),
                    "Independent input",
                    702,
                    EDIT,
                    false,
                ))
                .child(Node::row().gap(8.0).children([
                    button("Fullscreen", FULL, true),
                    button("Close window", CLOSE, false),
                ]));
            return appearance::apply(inspector, model);
        }
        let pages = catalog::listed(catalog::Platform::Desktop);
        let page = selected_page(model, view.window, pages.len());
        let mut path = pages[page].pattern;
        if path == file_layout_demo::HOME {
            path = file_layout_demo::path(model, view.window);
        }
        let matched = catalog::find(path, catalog::Platform::Desktop).expect("listed story");
        let route = matched.route;
        let content = catalog::render(
            &matched,
            &catalog::StoryView {
                model,
                view,
                base: "/",
                path,
                platform: catalog::Platform::Desktop,
            },
        );
        let mode = if model.get("development") == "live" {
            "Live refresh"
        } else {
            "Native canvas"
        };
        let header = Node::row()
            .align(Align::Center)
            .flex_wrap(ffcrate::FlexWrap::Wrap)
            .gap(10.0)
            .child(title(route.page.title, 31.0).semantic(ffcrate::Semantic::Heading(1)))
            .child(Node::spacer().flex(1.0))
            .child(label(mode, 10.0, Positive).bold(true));
        #[cfg(debug_assertions)]
        let header = header
            .child(portable::control(
                "Dev menu",
                ffcrate::devtools::TOGGLE_DEV_MENU,
                false,
            ))
            .child(portable::control(
                "Perf",
                ffcrate::devtools::TOGGLE_PERFORMANCE,
                false,
            ));
        let heading = Node::column()
            .gap(12.0)
            .padding_edges(Edges {
                top: 21.0,
                right: 24.0,
                bottom: 6.0,
                left: 24.0,
            })
            .child(label(catalog::Section::of(path).label(), 12.0, Muted))
            .child(header.child(portable::control(
                "Documentation",
                OPEN_DOCUMENTATION,
                false,
            )))
            .child(caption(route.page.summary))
            .children(workbench::libraries(path))
            .child(workbench::toolbar(model, view.window, path));
        let canvas = Node::column().flex(1.0).child(heading).child(
            Node::scroll_view()
                .key(800 + page as u64)
                .flex(1.0)
                .gap(15.0)
                .content_padding(Edges {
                    top: 11.0,
                    right: 24.0,
                    bottom: 26.0,
                    left: 24.0,
                })
                .scroll_edge_fade(ScrollEdgeFade::new(19.0).color_role(Background))
                .children(workbench::notes(model, view.window, &route.page, path))
                .children(content),
        );
        let main = Node::row()
            .flex(1.0)
            .child(canvas)
            .children(workbench::desktop_controls(model, view, path));
        let sidebar_width = if model.get(&format!("hide_sidebar:{}", view.window)) == "yes" {
            0.0
        } else {
            appearance::SIDEBAR_WIDTH
        };
        let sidebar = ffcrate::CollapsibleSidebar::new(
            1962,
            appearance::SIDEBAR_WIDTH,
            navigation(model, view.window, page, &pages),
        )
        .open(sidebar_width > 0.0);
        let body = Node::row().flex(1.0).child(sidebar).child(main);
        appearance::apply(
            Node::column()
                .component_type::<Self>()
                .background_role(Background)
                .child(appearance::title_bar(
                    model,
                    view.window,
                    page,
                    pages.len(),
                    sidebar_width,
                ))
                .child(body)
                .child(toast_viewport(model, view.window)),
            model,
        )
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if workbench::update(model, action)
            || notifications_demo::update(model, action, commands)
            || system_demo::update(model, action, commands)
        {
            return;
        }
        let pages = catalog::listed(catalog::Platform::Desktop);
        let active = pages[selected_page(model, action.window, pages.len())].pattern;
        let child = (active == file_layout_demo::HOME)
            .then(|| file_layout_demo::path(model, action.window).to_owned());
        let (path, platform) = if action.route.starts_with('/') {
            let platform = if model.get("storybook:canvas") == "yes" {
                catalog::preview_platform(model)
            } else {
                catalog::Platform::Web
            };
            (action.route.as_str(), platform)
        } else {
            (
                child.as_deref().unwrap_or(active),
                if mobile_gallery::is_mobile(model) {
                    catalog::Platform::Mobile
                } else {
                    catalog::Platform::Desktop
                },
            )
        };
        if crate::components::control_slug(path)
            .is_some_and(|slug| crate::components::update(model, action, commands, slug))
            || catalog::find(path, platform)
                .is_some_and(|matched| matched.dispatch_layouts(model, action, commands))
            || portable::update(path, model, action, commands)
            || (path == "/controls/" && controls_demo::update(model, action))
            || (matches!(path, "/html-content/" | "/context-preview/")
                && content_demo::update(model, action, commands))
            || (path == "/layers/" && layers_demo::update(model, action, commands))
            || (path == "/table/" && table_demo::update(model, action))
            || (path == "/select/" && select_demo::update(model, action, commands))
            || (path == "/sticky-sidebar/" && sticky_demo::update(model, action))
            || (path == "/animation/" && motion_demo::update(model, action))
            || (path == "/shaders/" && crate::demos::content::shader_demo::update(model, action))
            || (path == "/drag-and-drop/" && dnd_demo::update(model, action))
            || (path == "/kanban/" && dnd_demo::update_board(model, action))
            || (path == "/hero-images/" && crate::hero_demo::update(model, action))
            || (matches!(path, "/date-and-time/" | "/input-masks/")
                && date_picker_demo::update(model, action, commands))
            || (path == "/phone-input/" && phone_demo::update(model, action, commands))
            || (path == "/charts/" && chart_demo::update(model, action, commands, platform))
            || (path == "/data-loading/" && runtime_demo::update(model, action, commands))
            || (path == "/adaptive-layout/" && adaptive_demo::update(model, action))
            || (path == "/media-panel/" && media_panel_demo::update(model, action))
            || (matches!(path, "/widgets/" | "/files/")
                && widgets_demo::update(model, action, commands))
        {
            return;
        }
        let worklet_event = matches!(
            action.kind,
            ActionKind::WorkletStarted
                | ActionKind::WorkletProgress
                | ActionKind::WorkletSucceeded
                | ActionKind::WorkletFailed
                | ActionKind::WorkletCancelled
                | ActionKind::WorkletStopped
        );
        if ((path == "/thread-load/" || worklet_event)
            && thread_load::update(model, action, commands))
            || ((path == "/worklets/" || worklet_event)
                && worklet_demo::update(model, action, commands))
        {
            return;
        }
        if rich_demo::update(model, action, commands)
            || markdown_demo::update(model, action, commands)
            || navigation_demo::update(model, action)
            || desktop_demo::update(model, action, commands)
            || studio::update(model, action, commands)
            || colors::update(model, action, commands)
        {
            return;
        }
        match action.id {
            OPEN_DOCUMENTATION if action.kind == ActionKind::Press => {
                let url = portable::documentation_url();
                let url = if url.starts_with('/') {
                    portable::LOCAL_DOCS_URL
                } else {
                    url
                };
                commands.push(WindowCommand::OpenBrowser(url.into()));
            }
            id if action.kind == ActionKind::Press
                && (PICK_STORY..PICK_STORY + pages.len() as u64).contains(&id) =>
            {
                model.set(page_key(action.window), (id - PICK_STORY).to_string());
                workbench::new_story(model, action.window);
            }
            appearance::TOGGLE_THEME => model.set(
                "appearance",
                if model.get("appearance") == "light" {
                    "dark"
                } else {
                    "light"
                },
            ),
            appearance::TOGGLE_SIDEBAR => {
                let key = format!("hide_sidebar:{}", action.window);
                let hide = model.get(&key) != "yes";
                model.set(key, if hide { "yes" } else { "no" });
            }
            appearance::PREVIOUS | appearance::NEXT => {
                let key = page_key(action.window);
                let step = if action.id == appearance::PREVIOUS {
                    -1
                } else {
                    1
                };
                let index = (model.number(&key) + step).clamp(0, pages.len() as i64 - 1);
                model.set(key, index.to_string());
            }
            PRESS if action.kind == ActionKind::Press => {
                model.set("presses", (model.number("presses") + 1).to_string());
                model.set("gesture", "Tap ended");
            }
            PRESS if action.kind == ActionKind::LongPress => {
                model.set("gesture", "Long press recognized")
            }
            DOUBLE => model.set("gesture", "Double tap recognized"),
            ROTATE => {
                if let Some(event) = action.gesture {
                    model.set(
                        "gesture",
                        format!("Rotation {:+.1}°", event.rotation.to_degrees()),
                    );
                }
            }
            HORIZONTAL => {
                if let Some(event) = action.gesture {
                    model.set(
                        "gesture.horizontal",
                        format!(
                            "{:?} · x {:+.0} · velocity {:+.0} px/s",
                            event.phase, event.translation.x, event.velocity.x
                        ),
                    );
                }
            }
            FLING => model.set("gesture.horizontal", "Right fling recognized"),
            HOVER => {
                if let Some(event) = action.gesture {
                    model.set(
                        "gesture.hover",
                        if event.phase == GesturePhase::Began {
                            "Pointer entered"
                        } else {
                            "Pointer left"
                        },
                    );
                }
            }
            RAW => manual_gesture(model, action),
            GESTURE => {
                let info = match action.kind {
                    ActionKind::PanStart | ActionKind::PanMove | ActionKind::PanEnd => {
                        format!("Pan  Δx {:+.0}  Δy {:+.0}", action.delta.x, action.delta.y)
                    }
                    ActionKind::Pinch => format!("Pinch  {:.2}×", action.scale),
                    ActionKind::LongPress => "Long press recognized".to_owned(),
                    ActionKind::Press => "Tap ended".to_owned(),
                    ActionKind::Cancel => "Gesture cancelled".to_owned(),
                    _ => return,
                };
                model.set("gesture", info);
            }
            OPEN => commands.push(WindowCommand::Open(WindowSpec::new(
                "FFCrate · Window inspector",
                "inspector",
                535,
                345,
            ))),
            FULL => commands.push(WindowCommand::ToggleFullscreen(action.window)),
            CLOSE => commands.push(WindowCommand::Close(action.window)),
            FEED_EARLIER => model.set(
                "feed.earlier",
                (model.number("feed.earlier") + 6).min(60).to_string(),
            ),
            FEED_LATER => model.set(
                "feed.later",
                (model.number("feed.later") + 6).min(60).to_string(),
            ),
            ITEM if action.kind == ActionKind::ItemPress => model.set(
                "selected",
                format!("Selected order {:05}", action.item.unwrap_or(0)),
            ),
            EDIT | NOTES
                if action.kind == ActionKind::Change || action.kind == ActionKind::Submit =>
            {
                model.set(field_key(action.window, action.id), &action.value)
            }
            SWITCH_FIT => model.set(
                "contain",
                if model.get("contain") == "yes" {
                    "no"
                } else {
                    "yes"
                },
            ),
            _ => {}
        }
    }
}
