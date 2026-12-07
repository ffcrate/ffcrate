use ffcrate::{
    Action, ColorRole, Model, Node, RenderResult, Resolve, Resource, Semantic, WindowCommand,
    classes, hooks::Scope,
};
use std::{cell::RefCell, rc::Rc};

use crate::{button, card, catalog::StoryView, label};

const COMPONENT: u64 = 64_100;

trait ActivitySource {
    fn name(&self) -> &'static str;
    fn entries(&self) -> usize;
}

struct SampleSource {
    name: &'static str,
    count: usize,
}

impl ActivitySource for SampleSource {
    fn name(&self) -> &'static str {
        self.name
    }
    fn entries(&self) -> usize {
        self.count
    }
}

struct Report {
    source: &'static str,
    count: usize,
}

struct ReportBuilder(Rc<dyn ActivitySource>);

impl ReportBuilder {
    fn build(&self) -> Report {
        Report {
            source: self.0.name(),
            count: self.0.entries(),
        }
    }
}

type Loaded = Result<Report, &'static str>;

struct Loading {
    resource: Resource<Loaded>,
    producer: RefCell<Option<Resolve<Loaded>>>,
}

impl Loading {
    fn new() -> Self {
        let (resource, resolve) = Resource::pending();
        Self {
            resource,
            producer: RefCell::new(Some(resolve)),
        }
    }

    fn finish(&self, value: Loaded) {
        if let Some(resolve) = self.producer.borrow_mut().take() {
            resolve.complete(value);
        }
    }
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    vec![Scope::render(cx.model, cx.view, COMPONENT, demo)]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    Scope::dispatch(model, action, commands, COMPONENT, demo)
}

fn demo(cx: &mut Scope<'_>) -> Node {
    cx.component_name("Project reporting runtime");
    let preview = cx.use_state("local override", || false);
    let toggle = cx.on_press("toggle adapter", |event| {
        preview.update(event, |enabled| !enabled)
    });
    let content = cx.provide_services(
        |services| {
            services.insert::<dyn ActivitySource>(Rc::new(SampleSource {
                name: "Workspace demo",
                count: 84,
            }));
        },
        |cx| {
            let source = cx
                .use_service::<dyn ActivitySource>()
                .expect("application adapter");
            let outer = label(
                format!("Application adapter · {}", source.name()),
                13.0,
                ColorRole::Secondary,
            );
            let panel = if *preview.get() {
                cx.provide_services(
                    |services| {
                        services.insert::<dyn ActivitySource>(Rc::new(SampleSource {
                            name: "Preview",
                            count: 12,
                        }));
                    },
                    |cx| cx.child("report", report),
                )
            } else {
                cx.child("report", report)
            };
            Node::view()
                .gap(8.0)
                .child(outer)
                .child(button(
                    if *preview.get() {
                        "Use application adapter"
                    } else {
                        "Override this panel"
                    },
                    toggle,
                    false,
                ))
                .child(panel)
        },
    );
    card(
        "Typed loading and scoped services",
        "Resolve the report or simulate an error. A local adapter override affects only the report panel.",
        content,
    )
}

fn report(cx: &mut Scope<'_>) -> Node {
    let services = cx.services();
    let builder = services
        .inject::<dyn ActivitySource, _>(ReportBuilder)
        .expect("report adapter");
    let reload = cx.use_state("request", || 0_u64);
    let loading = cx.use_memo("result", (*reload.get(), builder.0.name()), Loading::new);
    let ready = loading.resource.read().is_ok();
    let success = cx.on_press("resolve", |_| loading.finish(Ok(builder.build())));
    let fail = cx.on_press("fail", |_| {
        loading.finish(Err("The project summary is unavailable."))
    });
    let restart = cx.on_press("restart", |event| {
        reload.update(event, |id| id.wrapping_add(1))
    });
    let body = cx.suspense(
        |_| {
            Node::view()
                .gap(8.0)
                .child(Node::skeleton().width(210.0))
                .child(
                    label("Waiting for report data", 14.0, ColorRole::Secondary)
                        .semantic(Semantic::Status),
                )
        },
        |cx| cx.try_child("loaded", |_| render_report(&loading.resource)),
    );
    Node::view()
        .gap(9.0)
        .padding(12.0)
        .radius(7.0)
        .background_role(ColorRole::Field)
        .child(label(
            format!("Panel adapter · {}", builder.0.name()),
            13.0,
            ColorRole::Text,
        ))
        .child(
            Node::view()
                .classes(classes!("flex-row flex-wrap gap-2"))
                .children([
                    button("Publish report", success, true).enabled(!ready),
                    button("Simulate error", fail, false).enabled(!ready),
                    button("New request", restart, false).enabled(ready),
                ]),
        )
        .child(body)
}

fn render_report(resource: &Resource<Loaded>) -> RenderResult {
    let result = resource.read()?;
    let node = match result.as_ref() {
        Ok(report) => label(
            format!("{} entries from {}", report.count, report.source),
            16.0,
            ColorRole::Positive,
        ),
        Err(error) => label(*error, 14.0, ColorRole::Danger),
    };
    Ok(node.semantic(Semantic::Status))
}
