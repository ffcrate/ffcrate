use alloc::{boxed::Box, string::String, vec::Vec};

use crate::{ContextMenu, Edges, Gesture, RichDocument, WindowControl, style::Style};

use super::{FlashItem, ImageFit, NodeKind, Semantic, Track};

/// A view description. Interactive nodes should use an explicit, stable key
/// unique within their window so edits, focus and scroll survive view updates.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    #[cfg(feature = "i18n")]
    pub(crate) reading_direction: Option<crate::i18n::TextDirection>,
    pub(crate) kind: NodeKind,
    pub(crate) key: u64,
    pub(crate) measure_key: u64,
    pub(crate) global: Option<crate::GlobalId>,
    pub(crate) layer: Option<crate::Layer>,
    pub(crate) toast: Option<crate::widgets::toast::ToastTimer>,
    pub(crate) toast_waiting: Vec<(u64, u64)>,
    pub(crate) sticky: Option<crate::StickySpacing>,
    pub(crate) keyboard: Option<crate::widgets::keyboard::KeyboardLayout>,
    pub(crate) reveal: Option<crate::widgets::adaptive_layout::RevealSpec>,
    pub(crate) motion: Option<Box<crate::Motion>>,
    pub(crate) presence: Option<crate::animation::PresenceSpec>,
    pub(crate) entering: Option<Box<crate::Entering>>,
    pub(crate) exiting: Option<Box<crate::Exiting>>,
    pub(crate) layout_motion: Option<Box<crate::LayoutTransition>>,
    pub(crate) hero: Option<crate::animation::HeroSpec>,
    pub(crate) number_motion: Option<Box<crate::animation::NumberSpec>>,
    pub(crate) ring: Option<crate::animation::RingSpec>,
    pub(crate) vector: Option<Box<crate::Vector>>,
    pub(crate) gradient: Option<Box<crate::LinearGradient>>,
    pub(crate) shader: Option<Box<crate::shader::Material>>,
    pub(crate) drawing: Option<Box<crate::Drawing>>,
    pub(crate) input_options: Option<crate::widgets::forms::FieldInput>,
    pub(crate) text_area_growth: Option<crate::TextAreaGrowth>,
    pub(crate) input_mask: Option<String>,
    pub(crate) choice: Option<crate::widgets::forms::Choice>,
    pub(crate) file_drop: Option<Box<crate::FileDialog>>,
    pub(crate) sortable: Option<Box<crate::dnd::Role>>,
    pub(crate) action: u64,
    pub(crate) action_item: Option<u64>,
    pub(crate) enabled: bool,
    pub(crate) inert: bool,
    pub(crate) clip_contents: bool,
    pub(crate) loading: bool,
    pub(crate) selected: Option<bool>,
    pub(crate) style: Style,
    pub(crate) text: String,
    pub(crate) placeholder: String,
    pub(crate) children: Vec<Node>,
    pub(crate) tracks: Vec<Track>,
    pub(crate) row_tracks: Vec<Track>,
    pub(crate) grid_cell: Option<[u16; 4]>,
    pub(crate) gestures: Gesture,
    pub(crate) gesture_config: Option<crate::GestureConfig>,
    pub(crate) gesture_bindings: Vec<crate::GestureBinding>,
    pub(crate) pointer_action: u64,
    pub(crate) pointer_surface: Option<u64>,
    pub(crate) scroll_end_action: u64,
    pub(crate) scroll_boundary: bool,
    pub(crate) scrollbar: crate::ScrollbarVisibility,
    pub(crate) content_padding: Edges,
    pub(crate) scroll_auto_height: bool,
    pub(crate) scroll_edge_fade: Option<crate::ScrollEdgeFade>,
    pub(crate) fit: ImageFit,
    pub(crate) row_height: f32,
    pub(crate) anchored_rows: Option<crate::widgets::feed::Rows>,
    pub(crate) indexed_rows: Option<crate::widgets::feed::IndexedRows>,
    pub(crate) overscan: usize,
    pub(crate) items: Vec<FlashItem>,
    pub(crate) count: usize,
    pub(crate) document: Option<RichDocument>,
    pub(crate) text_align: crate::TextAlign,
    pub(crate) line_height: Option<f32>,
    #[cfg(feature = "webview")]
    pub(crate) web_view: Option<crate::webview::WebView>,
    #[cfg(feature = "webview")]
    pub(crate) web_view_regions: Option<Vec<crate::Rect>>,
    pub(crate) menu: Option<ContextMenu>,
    pub(crate) window_drag: bool,
    pub(crate) window_control: Option<WindowControl>,
    pub(crate) navigation: Option<crate::navigation::NavigationFrame>,
    pub(crate) semantic: Semantic,
    pub(crate) href: String,
    pub(crate) accessible_name: String,
    #[cfg(debug_assertions)]
    pub(crate) components: Vec<crate::devtools::Component>,
    #[cfg(debug_assertions)]
    pub(crate) view_source: Option<crate::devtools::ViewSource>,
}

impl Node {
    #[doc(hidden)]
    #[inline]
    pub fn __view_source(self, _file: &'static str, _line: u32, _column: u32) -> Self {
        #[cfg(debug_assertions)]
        let this = {
            let mut node = self;
            node.view_source = Some(crate::devtools::ViewSource {
                file: _file.into(),
                line: _line,
                column: _column,
            });
            node
        };
        #[cfg(not(debug_assertions))]
        let this = self;
        this
    }

    pub(crate) fn joined_group(&self) -> bool {
        self.clip_contents && self.semantic == Semantic::Group
    }

    pub(crate) fn selection_strip(&self) -> bool {
        self.semantic == Semantic::TabList
            || (self.semantic == Semantic::RadioGroup && self.clip_contents)
    }

    pub(super) fn new(kind: NodeKind) -> Self {
        Self {
            #[cfg(feature = "i18n")]
            reading_direction: None,
            kind,
            key: 0,
            measure_key: 0,
            global: None,
            layer: None,
            toast: None,
            toast_waiting: Vec::new(),
            sticky: None,
            keyboard: None,
            reveal: None,
            motion: None,
            presence: None,
            entering: None,
            exiting: None,
            layout_motion: None,
            hero: None,
            number_motion: None,
            ring: None,
            vector: None,
            gradient: None,
            shader: None,
            drawing: None,
            input_options: None,
            text_area_growth: None,
            input_mask: None,
            choice: None,
            file_drop: None,
            sortable: None,
            action: 0,
            action_item: None,
            enabled: true,
            inert: false,
            clip_contents: false,
            loading: false,
            selected: None,
            style: Style::default(),
            text: String::new(),
            placeholder: String::new(),
            children: Vec::new(),
            tracks: Vec::new(),
            row_tracks: Vec::new(),
            grid_cell: None,
            gestures: Gesture::NONE,
            gesture_config: None,
            gesture_bindings: Vec::new(),
            pointer_action: 0,
            pointer_surface: None,
            scroll_end_action: 0,
            scroll_boundary: false,
            scrollbar: crate::ScrollbarVisibility::Auto,
            content_padding: Edges::default(),
            scroll_auto_height: false,
            scroll_edge_fade: None,
            fit: ImageFit::Contain,
            row_height: 54.0,
            anchored_rows: None,
            indexed_rows: None,
            overscan: 3,
            items: Vec::new(),
            count: 0,
            document: None,
            text_align: crate::TextAlign::Start,
            line_height: None,
            #[cfg(feature = "webview")]
            web_view: None,
            #[cfg(feature = "webview")]
            web_view_regions: None,
            menu: None,
            window_drag: false,
            window_control: None,
            navigation: None,
            semantic: Semantic::Auto,
            href: String::new(),
            accessible_name: String::new(),
            #[cfg(debug_assertions)]
            components: Vec::new(),
            #[cfg(debug_assertions)]
            view_source: None,
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn push_component(&mut self, component: crate::devtools::Component) {
        self.components.push(component);
    }

    /// Give a composed view a name in DevTools without adding a layout node.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn named_component(self, name: &str) -> Self {
        #[cfg(debug_assertions)]
        {
            let mut node = self;
            node.push_component(crate::devtools::Component::new(None, name));
            node
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = name;
            self
        }
    }

    /// Use a Rust struct or enum's name for a composed view in DevTools.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn component_type<T: ?Sized>(self) -> Self {
        #[cfg(debug_assertions)]
        return self.named_component(crate::devtools::type_label::<T>().unwrap_or("Component"));
        #[cfg(not(debug_assertions))]
        self
    }

    #[cfg(any(debug_assertions, feature = "web"))]
    pub(crate) fn dom_id(&self, path: String) -> String {
        if let Some(id) = self.global {
            alloc::format!("g{:x}", id.key())
        } else if self.key == 0 {
            path
        } else {
            alloc::format!("k{:x}", self.key)
        }
    }
}

#[doc(hidden)]
pub trait ViewChild<Kind = ()> {
    fn append_to(self, children: &mut Vec<Node>);
}

impl<T: Into<Node>> ViewChild for T {
    fn append_to(self, children: &mut Vec<Node>) {
        children.push(self.into());
    }
}

impl<T: ViewChild<K>, K> ViewChild<Option<K>> for Option<T> {
    fn append_to(self, children: &mut Vec<Node>) {
        if let Some(child) = self {
            child.append_to(children);
        }
    }
}

impl<T: ViewChild<K>, K, const N: usize> ViewChild<[K; N]> for [T; N] {
    fn append_to(self, children: &mut Vec<Node>) {
        for child in self {
            child.append_to(children);
        }
    }
}

impl ViewChild for Vec<Node> {
    fn append_to(self, children: &mut Vec<Node>) {
        if children.is_empty() {
            *children = self;
        } else {
            children.extend(self);
        }
    }
}

impl<I, K> ViewChild<fn() -> K> for I
where
    I: Iterator,
    I::Item: ViewChild<K>,
{
    fn append_to(self, children: &mut Vec<Node>) {
        for child in self {
            child.append_to(children);
        }
    }
}

impl From<&str> for Node {
    fn from(text: &str) -> Self {
        Self::label().text(text)
    }
}

impl From<String> for Node {
    fn from(text: String) -> Self {
        Self::label().text(text)
    }
}

pub(crate) fn nonnegative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}
