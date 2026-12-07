use ffcrate::ColorRole::{
    Accent, Background, Border, Field, Muted, Positive, Secondary, Sidebar, Surface, Text,
};
use ffcrate::{
    Action, ActionKind, Align, ColorRole, Edges, FlingDirection, Gesture, GestureComposition,
    GestureConfig, GesturePhase, GestureRange, ImageFit, Model, Node, PointerPhase, Scene,
    ScrollEdgeFade, ScrollbarVisibility, Track, View, WindowCommand, WindowSpec, classes, view,
};

pub mod catalog;
pub mod components;
mod demos;
mod shared;
mod shell;
#[cfg(debug_assertions)]
use demos::runtime::diagnostics_demo;
#[cfg(debug_assertions)]
pub use diagnostics_demo::browser_case as diagnostics_browser_case;
#[cfg(feature = "native-studio")]
#[path = "demos/studio_host.rs"]
pub mod studio_host;
#[cfg(feature = "native-updates")]
#[path = "demos/updates_host.rs"]
pub mod updates_host;

use demos::{
    basics::{
        forms, gestures, layout_examples, lists, manual_gesture, media, overview, window_actions,
    },
    content::{chart_demo, colors, content_demo, markdown_demo, rich_demo, table_demo},
    portable,
    runtime::{
        desktop_demo, file_layout_demo, hero_demo, live_transcription_demo, motion_demo,
        navigation_demo, notifications_demo, runtime_demo, speech_demo, system_demo, thread_load,
        transfer_demo, worklet_demo,
    },
    studio,
    widgets::{
        adaptive_demo, controls_demo, date_picker_demo, dnd_demo, layers_demo, media_panel_demo,
        phone_demo, select_demo, sticky_demo, widgets_demo,
    },
};
use shared::{
    button, caption, card, field, field_key, icon_button, label, labeled_icon_button, page_key,
    selected_page, title,
};
use shell::{appearance, mobile as mobile_gallery};

pub use appearance::{ControlIcon, NavIcon};
pub use desktop_demo::{OTA_AUTO_CHECK, OTA_CHECK, OTA_INSTALL, OTA_STAGE, WORKER_EVENT};
pub use mobile_gallery::MobileGallery;
#[cfg(debug_assertions)]
pub use mobile_gallery::{BACKGROUND_CHECK, PLATFORM_CHECK};
pub use notifications_demo::toast_viewport;
pub use portable::{LINK_SCHEME, demo_links, documentation_url};
pub use shell::desktop::{Gallery, main_window};
pub use studio::{
    BUILD_TASK as STUDIO_BUILD, EXPORT_TASK as STUDIO_EXPORT, encode as studio_preview_data,
};
pub use thread_load::{PROGRAM as LOAD_PROGRAM, load_batch};
pub use worklet_demo::PROGRAM as WORKLET_PROGRAM;

const PRESS: u64 = 30;
const GESTURE: u64 = 31;
const OPEN: u64 = 32;
const FULL: u64 = 33;
const CLOSE: u64 = 34;
const ITEM: u64 = 35;
const FEED_EARLIER: u64 = 44_001;
const FEED_LATER: u64 = 44_002;
const EDIT: u64 = 36;
const NOTES: u64 = 37;
const SWITCH_FIT: u64 = 38;
const DOUBLE: u64 = 321;
const HORIZONTAL: u64 = 322;
const ROTATE: u64 = 323;
const FLING: u64 = 324;
const RAW: u64 = 325;
const HOVER: u64 = 326;

pub fn themed(node: Node, model: &Model) -> Node {
    appearance::apply(node, model)
}

pub fn theme_action() -> u64 {
    appearance::TOGGLE_THEME
}
