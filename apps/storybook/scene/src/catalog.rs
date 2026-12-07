use ffcrate::{
    Model, Node, View, file_routes,
    routing::{self, Match, Route},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Desktop,
    Mobile,
    Web,
}

pub fn preview_platform(model: &Model) -> Platform {
    match model.get("preview:device") {
        "macos" | "windows" => Platform::Desktop,
        "ios" | "android" => Platform::Mobile,
        _ => Platform::Web,
    }
}

#[derive(Clone, Copy)]
pub enum Availability {
    Shared,
    Native,
    Browser,
    Debug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Start,
    Components,
    Libraries,
    Screens,
    Scenarios,
    Platforms,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Start,
        Self::Components,
        Self::Libraries,
        Self::Screens,
        Self::Scenarios,
        Self::Platforms,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "Start here",
            Self::Components => "Components",
            Self::Libraries => "Libraries",
            Self::Screens => "Screens & flows",
            Self::Scenarios => "Scenarios & fixtures",
            Self::Platforms => "Platform integrations",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Components => "components",
            Self::Libraries => "libraries",
            Self::Screens => "screens",
            Self::Scenarios => "scenarios",
            Self::Platforms => "platforms",
        }
    }

    pub fn of(route: &str) -> Self {
        match route.split('/').nth(1).unwrap_or_default() {
            "" | "connect" => Self::Start,
            "components" | "controls" | "select" | "layout" | "lists" | "sticky-sidebar"
            | "media-panel" | "phone-input" | "date-and-time" => Self::Components,
            "counter" | "form" | "chat-composer" | "navigation" | "kanban" | "file-layouts"
            | "adaptive-layout" => Self::Screens,
            "data-loading" | "context-preview" | "diagnostics" | "thread-load" => Self::Scenarios,
            "desktop" | "windows" | "system-services" | "safe-area" | "deep-links"
            | "notifications" | "widgets" | "updates" | "icon-studio" => Self::Platforms,
            _ => Self::Libraries,
        }
    }
}

pub struct Story {
    pub order: u8,
    pub label: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub availability: Availability,
    pub listed: bool,
    pub prerender: &'static [&'static str],
    pub render: fn(&StoryView<'_>) -> Vec<Node>,
}

impl Story {
    pub const fn new(
        order: u8,
        label: &'static str,
        title: &'static str,
        summary: &'static str,
        availability: Availability,
        render: fn(&StoryView<'_>) -> Vec<Node>,
    ) -> Self {
        Self {
            order,
            label,
            title,
            summary,
            availability,
            listed: true,
            prerender: &[],
            render,
        }
    }

    const fn detail(mut self, prerender: &'static [&'static str]) -> Self {
        self.listed = false;
        self.prerender = prerender;
        self
    }

    pub fn available(&self, platform: Platform) -> bool {
        if matches!(self.availability, Availability::Debug) {
            return cfg!(debug_assertions);
        }
        matches!(
            (self.availability, platform),
            (Availability::Shared, _)
                | (Availability::Native, Platform::Desktop | Platform::Mobile)
                | (Availability::Browser, Platform::Web)
        )
    }
}

pub struct StoryView<'a> {
    pub model: &'a Model,
    pub view: &'a View,
    pub base: &'a str,
    pub platform: Platform,
    pub path: &'a str,
}

impl StoryView<'_> {
    pub fn href(&self, route: &str) -> String {
        format!("{}{}", self.base, route.trim_start_matches('/'))
    }
}

file_routes!("src/stories", FILE_ROUTES, Story);

pub fn listed(platform: Platform) -> Vec<&'static Route<Story>> {
    let mut pages: Vec<_> = all()
        .filter(|route| route.page.listed && route.page.available(platform))
        .collect();
    pages.sort_by_key(|route| route.page.order);
    pages
}

pub fn find(path: &str, platform: Platform) -> Option<Match<'static, Story>> {
    let catalogue = if path.starts_with("/components/") {
        crate::components::ROUTES
    } else {
        FILE_ROUTES
    };
    routing::recognize(catalogue, path).filter(|matched| matched.route.page.available(platform))
}

pub fn all() -> impl Iterator<Item = &'static Route<Story>> {
    FILE_ROUTES.iter().chain(crate::components::ROUTES)
}

/// First-party packages used by the scene beyond the core UI primitives.
pub fn used_libraries(path: &str) -> &'static [&'static str] {
    match path {
        "/table/" | "/components/table/" => &["ffcrate-table"],
        "/components/bottom-sheet/" => &["ffcrate-bottom-sheet"],
        "/date-and-time/" => &["ffcrate-pickers", "ffcrate-temporal"],
        "/input-masks/" => &["ffcrate-mask", "ffcrate-temporal"],
        "/phone-input/" => &["ffcrate-phone"],
        "/charts/" => &["ffcrate-charts"],
        "/graphics-surfaces/" => &["ffcrate-graphics"],
        "/shaders/" => &["ffcrate-shaders"],
        "/html-content/" => &["ffcrate-html", "ffcrate-webview"],
        "/drag-and-drop/" | "/kanban/" => &["ffcrate-dnd"],
        "/files/" => &["ffcrate-files"],
        "/files-and-transfers/" => &[
            "ffcrate-transfer",
            "ffcrate-share",
            "ffcrate-files",
            "ffcrate-pdf",
            "ffcrate-crypto",
            "ffcrate-system",
        ],
        "/safe-area/" | "/media-panel/" => &[
            "ffcrate-safe-area",
            "ffcrate-dimensions",
            "ffcrate-orientation",
        ],
        "/notifications/" => &["ffcrate-notifications"],
        "/speech/" => &["ffcrate-speech"],
        "/live-transcription/" => &["ffcrate-live-transcription", "ffcrate-audio"],
        "/system-services/" => &[
            "ffcrate-system",
            "ffcrate-audio",
            "ffcrate-video",
            "ffcrate-media",
            "ffcrate-media-stream",
            "ffcrate-maps",
            "ffcrate-network",
            "ffcrate-pdf",
            "ffcrate-print",
            "ffcrate-snapshot",
            "ffcrate-image",
            "ffcrate-application",
        ],
        "/icon-studio/" => &["ffcrate-icon-font"],
        _ => &[],
    }
}

pub fn render(matched: &Match<'_, Story>, cx: &StoryView<'_>) -> Vec<Node> {
    let content = (matched.route.page.render)(cx);
    if matched.route.layouts().is_empty() {
        content
    } else {
        vec![matched.render_layouts(
            cx.model,
            cx.view,
            Node::column().gap(12.0).children(content),
        )]
    }
}

pub fn prerendered() -> Vec<&'static str> {
    let mut paths: Vec<_> = all()
        .filter(|route| route.page.available(Platform::Web))
        .flat_map(|route| {
            if route.page.prerender.is_empty() {
                std::slice::from_ref(&route.pattern)
            } else {
                route.page.prerender
            }
        })
        .copied()
        .collect();
    paths.sort_unstable();
    paths
}
