use super::{
    Align, Axis, Basis, Direction, Distribution, FlashItem, FlexWrap, ImageFit, Layout, Node,
    NodeKind, Semantic, Track, nonnegative,
};
use crate::{
    Color, ContextMenu, Cursor, Edges, Gesture, IconGlyph, Inline, Point, Property, RichDocument,
    StyleRule, WindowControl,
};
use alloc::{boxed::Box, string::String};

impl Node {
    pub fn context_menu(mut self, menu: ContextMenu) -> Self {
        self.menu = Some(menu);
        self
    }

    /// Lets the native platform drag a custom-title-bar window from this node.
    pub fn window_drag_region(mut self, enabled: bool) -> Self {
        self.window_drag = enabled;
        self
    }

    /// A draggable title bar with close, minimize and maximize controls wired to the native window.
    pub fn title_bar() -> Self {
        Self::row()
            .height(44.0)
            .padding_xy(16.0, 0.0)
            .gap(9.0)
            .align(Align::Center)
            .window_drag_region(true)
            .children([
                Self::window_button(WindowControl::Close),
                Self::window_button(WindowControl::Minimize),
                Self::window_button(WindowControl::ToggleMaximized),
            ])
    }

    /// The space reserved at the trailing edge of `windows_title_bar` in logical pixels.
    pub const WINDOWS_CAPTION_WIDTH: f32 = 3.0 * 46.0;

    /// A client-drawn Windows title bar with draggable space and caption controls on the right.
    /// Use it with `WindowSpec::custom_chrome(true)` and pass the current maximized state.
    pub fn windows_title_bar(content: impl Into<Node>, maximized: bool) -> Self {
        Self::row()
            .height(42.0)
            .semantic(Semantic::Header)
            .window_drag_region(true)
            .child(content.into().flex(1.0))
            .children(
                [
                    WindowControl::Minimize,
                    WindowControl::ToggleMaximized,
                    WindowControl::Close,
                ]
                .map(|control| Self::windows_caption_button(control, maximized)),
            )
    }

    /// Build a Windows title bar from `Model::window_placement`. Fullscreen presents its content alone.
    pub fn windows_title_bar_with_placement(
        content: impl Into<Node>,
        placement: crate::WindowPlacement,
    ) -> Self {
        match placement {
            crate::WindowPlacement::Restored => Self::windows_title_bar(content, false),
            crate::WindowPlacement::Maximized => Self::windows_title_bar(content, true),
            crate::WindowPlacement::Fullscreen => content.into().height(42.0),
        }
    }

    fn windows_caption_button(control: WindowControl, maximized: bool) -> Self {
        use crate::{ColorRole, ColorToken, Size, Vector, VectorPath, When};

        let (name, outlines): (&str, &[&[(f32, f32)]]) = match control {
            WindowControl::Minimize => ("Minimize window", &[&[(1.0, 5.0), (9.0, 5.0)]]),
            WindowControl::ToggleMaximized if maximized => (
                "Restore window",
                &[
                    &[(3.0, 3.0), (3.0, 1.0), (9.0, 1.0), (9.0, 7.0), (7.0, 7.0)],
                    &[(1.0, 3.0), (7.0, 3.0), (7.0, 9.0), (1.0, 9.0), (1.0, 3.0)],
                ],
            ),
            WindowControl::ToggleMaximized => (
                "Maximize window",
                &[&[(1.0, 1.0), (9.0, 1.0), (9.0, 9.0), (1.0, 9.0), (1.0, 1.0)]],
            ),
            WindowControl::Close => (
                "Close window",
                &[&[(1.0, 1.0), (9.0, 9.0)], &[(9.0, 1.0), (1.0, 9.0)]],
            ),
        };
        let icon = Vector::new(Size::new(10.0, 10.0)).stroke(1.0).paths(
            outlines
                .iter()
                .map(|outline| VectorPath::new(outline.iter().map(|&(x, y)| Point::new(x, y)))),
        );
        let (hover, pressed, ink) = if control == WindowControl::Close {
            (ColorRole::Danger, ColorRole::Danger, ColorRole::Surface)
        } else {
            (
                ColorRole::ControlHover,
                ColorRole::Selection,
                ColorRole::Text,
            )
        };
        let mut button = Self::pressable()
            .width(Self::WINDOWS_CAPTION_WIDTH / 3.0)
            .flex_shrink(0.0)
            .padding_xy(18.0, 0.0)
            .cursor(Cursor::Default)
            .accessible_name(name)
            .classes([
                StyleRule::paint(
                    When::ALWAYS,
                    Property::Foreground,
                    ColorToken::Role(ColorRole::Text),
                ),
                StyleRule::paint(When::HOVER, Property::Background, ColorToken::Role(hover)),
                StyleRule::paint(
                    When::PRESSED,
                    Property::Background,
                    ColorToken::Role(pressed),
                ),
                StyleRule::paint(When::HOVER, Property::Foreground, ColorToken::Role(ink)),
            ]);
        button.window_control = Some(control);
        button.vector = Some(Box::new(icon));
        button
    }

    pub fn window_button(control: WindowControl) -> Self {
        use crate::ColorRole;
        let (role, name) = match control {
            WindowControl::Close => (ColorRole::WindowClose, "Close window"),
            WindowControl::Minimize => (ColorRole::WindowMinimize, "Minimize window"),
            WindowControl::ToggleMaximized => {
                (ColorRole::WindowMaximize, "Toggle maximized window")
            }
        };
        let mut node = Self::pressable()
            .width(14.0)
            .height(14.0)
            .radius(7.0)
            .background_role(role)
            .accessible_name(name);
        node.window_control = Some(control);
        node
    }

    /// A translucent wave originating at the point where this pressable was pressed.
    pub fn ripple(mut self, color: Color) -> Self {
        self.style.explicit |= Property::Ripple.bit();
        self.style.ripple = color;
        self
    }

    pub fn icon<G: IconGlyph>(glyph: G) -> Self {
        Self::label().glyph(glyph)
    }

    pub fn icon_size(self, size: crate::IconSize) -> Self {
        let pixels = size.pixels();
        self.width(pixels).height(pixels).font_size(pixels)
    }

    /// Selects a glyph and its font together. Used by the JSX-style `Icon` element.
    pub fn glyph<G: IconGlyph>(mut self, glyph: G) -> Self {
        let font = if cfg!(target_os = "macos") {
            G::POSTSCRIPT_NAME
        } else {
            G::FONT_FAMILY
        };
        self.kind = NodeKind::Icon;
        self.font(font).text(String::from(glyph.codepoint()))
    }

    /// Draw a glyph selected at runtime, for example in an icon font editor.
    pub fn font_glyph(font: impl Into<String>, codepoint: char) -> Self {
        Self::new(NodeKind::Icon)
            .font(font)
            .text(String::from(codepoint))
    }

    /// Apply a palette transformation to this view and its inline components.
    pub fn map_colors(mut self, map: impl Fn(Color) -> Color) -> Self {
        self.transform_colors(&map);
        self
    }

    pub(super) fn transform_colors(&mut self, map: &impl Fn(Color) -> Color) {
        let style = &mut self.style;
        for color in [
            &mut style.background,
            &mut style.foreground,
            &mut style.border,
            &mut style.ripple,
        ] {
            *color = map(*color);
        }
        if let Some(menu) = &mut self.menu {
            let style = menu.style.get_or_insert_with(|| {
                crate::MenuStyle::for_theme(style.theme.unwrap_or_default())
            });
            for color in [
                &mut style.background,
                &mut style.foreground,
                &mut style.disabled,
                &mut style.highlight,
                &mut style.border,
            ] {
                *color = map(*color);
            }
        }
        if let Some(document) = &mut self.document {
            for item in &mut document.items {
                match item {
                    Inline::Text { style, .. } | Inline::Link { style, .. } => {
                        style.color = style.color.map(map);
                        style.highlight = style.highlight.map(map);
                    }
                    Inline::Widget { node, .. } => node.transform_colors(map),
                    Inline::Image(_) => {}
                }
            }
        }
        for child in &mut self.children {
            child.transform_colors(map);
        }
    }

    /// Blurs previously drawn content in this window, then applies the node's background as a tint.
    pub fn backdrop_blur(mut self, radius: f32) -> Self {
        self.style.blur = if radius.is_finite() {
            radius.clamp(0.0, 64.0)
        } else {
            0.0
        };
        self.style.blur_fade = false;
        self
    }

    /// Blend an untinted backdrop blur into the pixels behind this node, from
    /// full strength at the top to clear at the bottom. Desktop raster hosts
    /// implement this effect.
    pub fn backdrop_blur_fade(mut self, radius: f32) -> Self {
        self = self.backdrop_blur(radius);
        self.style.blur_fade = true;
        self
    }

    #[cfg(all(
        feature = "desktop",
        any(target_os = "macos", target_os = "ios", target_os = "android")
    ))]
    pub(crate) fn uses_backdrop(&self) -> bool {
        (self.style.blur > 0.0 && (!self.style.blur_fade || cfg!(target_os = "macos")))
            || self.children.iter().any(Self::uses_backdrop)
            || self.document.as_ref().is_some_and(|document| {
                document.items().iter().any(|item|
                matches!(item, crate::Inline::Widget { node, .. } if node.uses_backdrop()))
            })
    }

    /// A layout container. Configure it as flex or grid with props or classes.
    pub fn view() -> Self {
        Self::new(NodeKind::Container)
    }
    pub fn column() -> Self {
        Self::view()
    }
    pub fn row() -> Self {
        let mut row = Self::view();
        row.style.direction = Direction::Row;
        row
    }
    pub fn grid() -> Self {
        let mut grid = Self::view();
        grid.style.layout = Layout::Grid;
        grid
    }
    pub fn stack() -> Self {
        Self::new(NodeKind::Stack)
    }
    pub fn vector(vector: crate::Vector) -> Self {
        let mut node = Self::new(NodeKind::Vector);
        node.style.width = Some(vector.size.width);
        node.style.height = Some(vector.size.height);
        node.vector = Some(Box::new(vector));
        node
    }
    /// A drawing with a consistent viewport for vector paint and pointer gestures.
    /// Gesture and pointer positions use the drawing's logical coordinates.
    /// Present a sampled Lottie frame inside the scene.
    #[cfg(feature = "lottie")]
    pub fn lottie_frame(
        clip: &crate::media::animation::Lottie,
        frame: f64,
        resolution: [u32; 2],
        palette: crate::media::animation::Palette<'_>,
    ) -> Result<Self, crate::media::animation::Error> {
        let [width, height] = resolution;
        let image = clip.raster(frame, width, height, palette)?;
        let bounds = crate::Rect::new(0.0, 0.0, width as f32, height as f32);
        Ok(Self::drawing(crate::Drawing::new(
            crate::Size::new(bounds.width, bounds.height),
            [crate::Graphic::raster(bounds, image)],
        )))
    }

    pub fn drawing(drawing: crate::Drawing) -> Self {
        let size = drawing.size();
        let mut node = Self::new(NodeKind::Vector)
            .width(size.width)
            .height(size.height);
        node.drawing = Some(Box::new(drawing));
        node
    }
    pub fn label() -> Self {
        Self::new(NodeKind::Text)
    }
    pub fn heading(level: u8) -> Self {
        Self::label().semantic(Semantic::Heading(level.clamp(1, 6)))
    }
    pub fn link() -> Self {
        Self::pressable().semantic(Semantic::Link)
    }
    /// A browser link to a validated, OS-registered application URL.
    pub fn app_link(link: &crate::DeepLink) -> Self {
        Self::link().semantic(Semantic::AppLink).href(link.as_str())
    }
    pub fn form() -> Self {
        Self::column().semantic(Semantic::Form)
    }
    pub fn pressable() -> Self {
        let mut node = Self::new(NodeKind::Pressable).gestures(Gesture::TAP);
        node.style.direction = Direction::Row;
        node.style.align = Align::Center;
        node
    }
    pub(crate) fn progress() -> Self {
        Self::new(NodeKind::Progress)
    }
    pub fn skeleton() -> Self {
        Self::new(NodeKind::Skeleton)
            .height(16.0)
            .radius(6.0)
            .background_role(crate::ColorRole::Control)
    }
    pub fn detector() -> Self {
        Self::new(NodeKind::GestureDetector).gestures(Gesture::TAP | Gesture::PAN)
    }
    pub fn scroll_view() -> Self {
        Self::new(NodeKind::ScrollView)
    }

    /// Contain pointer scrolling within this surface on Canvas hosts.
    /// Wheel events can fall back to a scroll ancestor inside the surface.
    pub fn scroll_boundary(mut self) -> Self {
        self.scroll_boundary = true;
        self
    }

    /// Choose whether the scrollbar fades while idle or remains visible.
    pub fn scrollbar(mut self, visibility: crate::ScrollbarVisibility) -> Self {
        self.scrollbar = visibility;
        self
    }

    /// Add space to the scrollable content of a ScrollView, FlashList or VirtualRows.
    /// The outer scrollport and its scrollbar extend to the viewport's edges.
    pub fn content_padding(mut self, padding: Edges) -> Self {
        let nonnegative = |value: f32| {
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        };
        self.content_padding = Edges {
            top: nonnegative(padding.top),
            right: nonnegative(padding.right),
            bottom: nonnegative(padding.bottom),
            left: nonnegative(padding.left),
        };
        self
    }

    /// Let a horizontal scroll view measure its height from its children.
    pub fn auto_scroll_height(mut self) -> Self {
        self.scroll_auto_height = true;
        self
    }

    /// Fade out content near each edge that can still scroll.
    pub fn scroll_edge_fade(mut self, fade: crate::ScrollEdgeFade) -> Self {
        self.scroll_edge_fade = Some(fade);
        self
    }

    /// Paint a gradient above the background color and behind the children.
    pub fn gradient(mut self, gradient: crate::LinearGradient) -> Self {
        self.gradient = Some(Box::new(gradient));
        self
    }

    /// Keep descendants inside the view's border radius.
    pub fn clip_children(mut self) -> Self {
        self.clip_contents = true;
        self
    }

    /// Paint a procedural material behind the node's children and inside its border.
    /// Hosts without a shader backend use a static gradient with the material's palette.
    pub fn shader_background(mut self, material: crate::shader::Material) -> Self {
        self.shader = Some(Box::new(material));
        self
    }
    pub fn flash_list() -> Self {
        Self::new(NodeKind::FlashList)
    }

    /// Scrolls fixed-height custom rows. Only visible rows and their overscan are laid out.
    pub fn virtual_rows() -> Self {
        Self::new(NodeKind::VirtualRows)
    }
    pub fn input() -> Self {
        let mut node = Self::new(NodeKind::Input);
        node.style.padding = Edges::axes(11.0, 9.0);
        node.style.height = Some(38.0);
        node
    }
    pub fn text_area() -> Self {
        let mut node = Self::new(NodeKind::TextArea).wrap(true);
        node.style.padding = Edges::axes(11.0, 9.0);
        node.style.height = Some(105.0);
        node
    }
    /// Fit a text area to the visual lines it contains. An explicit height set
    /// after this call fixes the height while allowing the content to scroll.
    pub fn auto_grow(mut self, growth: crate::TextAreaGrowth) -> Self {
        if self.kind == NodeKind::TextArea {
            self.text_area_growth = Some(growth);
            self.style.explicit |= Property::Height.bit();
            self.style.height = None;
            self.style.wrap = true;
        }
        self
    }

    pub(crate) fn growth(&self) -> Option<crate::TextAreaGrowth> {
        self.text_area_growth
            .filter(|_| self.style.height.is_none())
    }
    pub fn picture() -> Self {
        Self::new(NodeKind::Image)
    }
    /// Embed a page in a platform WebView or a sandboxed browser iframe.
    /// A supplied child is the fallback for hosts without an embedded browser.
    #[cfg(feature = "webview")]
    pub fn web_view(key: u64, view: crate::webview::WebView) -> Self {
        assert!(key != 0, "WebView needs a stable nonzero key");
        let mut node = Self::new(NodeKind::WebView)
            .key(key)
            .height(240.0)
            .accessible_name("Embedded page");
        node.web_view = Some(view);
        node
    }

    /// Constrain a Windows native web surface to the union of these rectangles.
    /// The rectangles are in window coordinates, in logical pixels. An empty
    /// list hides the native surface while preserving the mounted page.
    #[cfg(feature = "webview")]
    pub fn web_view_regions(mut self, regions: alloc::vec::Vec<crate::Rect>) -> Self {
        self.web_view_regions = Some(regions);
        self
    }

    pub fn spacer() -> Self {
        Self::new(NodeKind::Spacer)
    }

    pub fn kind(&self) -> NodeKind {
        self.kind
    }
    pub fn key(mut self, key: u64) -> Self {
        self.key = key;
        self
    }
    /// Keep this subtree's identity when moving it to another parent or layer.
    /// Use an ID only once per window.
    pub fn global_id(mut self, id: crate::GlobalId) -> Self {
        self.global = Some(id);
        if self.key == 0 {
            self.key = id.key();
        }
        self
    }
    /// Bind this interactive node to the stable key of its parent's element ref.
    pub fn reference(self, reference: crate::hooks::ElementRef) -> Self {
        self.key(reference.key())
    }
    pub fn action(mut self, action: u64) -> Self {
        self.action = action;
        self
    }
    /// Deliver `ItemPress` with this application item ID when activated.
    pub fn action_item(mut self, item: u64) -> Self {
        self.action_item = Some(item);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Keep a subtree mounted while hiding it from pointer and keyboard input.
    pub fn inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    #[doc(hidden)]
    pub fn __view_text(self, text: core::fmt::Arguments<'_>) -> Self {
        self.text(alloc::fmt::format(text))
    }
    pub fn semantic(mut self, semantic: Semantic) -> Self {
        self.semantic = semantic;
        self
    }
    pub fn href(mut self, href: impl Into<String>) -> Self {
        self.href = href.into();
        self
    }
    pub fn accessible_name(mut self, name: impl Into<String>) -> Self {
        self.accessible_name = name.into();
        self
    }

    /// Reserve a visible rectangle for a player opened with `open_inline`.
    #[cfg(feature = "video")]
    pub fn video_surface(player: crate::video::Player) -> Self {
        Self::view()
            .key(player.id())
            .semantic(Semantic::VideoSurface(player.id()))
            .accessible_name("Video")
    }
    pub fn camera_surface(camera: crate::media::Camera) -> Self {
        Self::view()
            .key(camera.0)
            .semantic(Semantic::VideoSurface(camera.0))
            .accessible_name("Camera preview")
    }
    pub fn src(self, path: impl Into<String>) -> Self {
        self.text(path)
    }
    /// Rich content for an Input, TextArea or read-only Text node.
    pub fn document(mut self, document: RichDocument) -> Self {
        self.document = Some(document);
        self
    }

    pub fn text_align(mut self, align: crate::TextAlign) -> Self {
        self.text_align = align;
        self
    }

    pub fn line_height(mut self, height: f32) -> Self {
        self.line_height = (height.is_finite() && height > 0.0).then_some(height);
        self
    }
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Keep a text input focusable and selectable while preventing edits.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.input_options
            .get_or_insert_with(Default::default)
            .read_only = read_only;
        self
    }

    /// Set the inline direction for this subtree, including layers attached to it.
    #[cfg(feature = "i18n")]
    pub fn reading_direction(mut self, direction: crate::i18n::TextDirection) -> Self {
        self.reading_direction = Some(direction);
        self
    }

    /// Localize application-supplied labels while preserving input values and resource paths.
    #[cfg(feature = "i18n")]
    pub fn localize_labels(&mut self, translate: &impl Fn(&str) -> Option<String>) {
        fn localize(text: &mut String, translate: &impl Fn(&str) -> Option<String>) {
            if !text.is_empty()
                && let Some(value) = translate(text)
            {
                *text = value;
            }
        }

        fn menu(item: &mut crate::MenuItem, translate: &impl Fn(&str) -> Option<String>) {
            localize(&mut item.label, translate);
            for child in &mut item.children {
                menu(child, translate);
            }
        }

        if matches!(
            self.kind,
            NodeKind::Text | NodeKind::Pressable | NodeKind::Progress
        ) {
            localize(&mut self.text, translate);
        }
        localize(&mut self.placeholder, translate);
        localize(&mut self.accessible_name, translate);
        if let Some(context_menu) = &mut self.menu {
            for item in &mut context_menu.items {
                menu(item, translate);
            }
        }
        for item in &mut self.items {
            localize(&mut item.title, translate);
            localize(&mut item.subtitle, translate);
        }
        for child in &mut self.children {
            child.localize_labels(translate);
        }
    }
    pub fn child(mut self, child: impl Into<Node>) -> Self {
        self.anchored_rows = None;
        self.indexed_rows = None;
        self.children.push(child.into());
        self
    }

    #[doc(hidden)]
    pub fn __view_child<K>(mut self, child: impl super::ViewChild<K>) -> Self {
        self.anchored_rows = None;
        self.indexed_rows = None;
        child.append_to(&mut self.children);
        self
    }
    pub fn children(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.anchored_rows = None;
        self.indexed_rows = None;
        self.children.extend(children);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.style.explicit |= Property::Width.bit();
        self.style.width = Some(nonnegative(width));
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.style.explicit |= Property::Height.bit();
        self.style.height = Some(nonnegative(height));
        self
    }
    pub fn flex(mut self, flex: f32) -> Self {
        let grow = nonnegative(flex);
        self.style.explicit |= Property::FLEX_BITS;
        self.style.flex = grow;
        (self.style.shrink, self.style.basis) = if grow > 0.0 {
            (1.0, Basis::Pixels(0.0))
        } else {
            (0.0, Basis::Auto)
        };
        self
    }
    pub fn flex_grow(mut self, grow: f32) -> Self {
        self.style.explicit |= Property::Grow.bit();
        self.style.flex = nonnegative(grow);
        self
    }
    pub fn flex_shrink(mut self, shrink: f32) -> Self {
        self.style.explicit |= Property::Shrink.bit();
        self.style.shrink = nonnegative(shrink);
        self
    }
    pub fn flex_basis(mut self, basis: Basis) -> Self {
        self.style.explicit |= Property::BASIS_BITS;
        self.style.basis = match basis {
            Basis::Pixels(px) => Basis::Pixels(nonnegative(px)),
            Basis::Percent(percent) => Basis::Percent(nonnegative(percent)),
            Basis::Auto => Basis::Auto,
        };
        self
    }
    pub fn gap(mut self, gap: f32) -> Self {
        self.style.explicit |=
            Property::Gap.bit() | Property::RowGap.bit() | Property::ColumnGap.bit();
        self.style.gap = nonnegative(gap);
        self.style.row_gap = None;
        self.style.column_gap = None;
        self
    }
    pub fn row_gap(mut self, gap: f32) -> Self {
        self.style.explicit |= Property::RowGap.bit();
        self.style.row_gap = Some(nonnegative(gap));
        self
    }
    pub fn column_gap(mut self, gap: f32) -> Self {
        self.style.explicit |= Property::ColumnGap.bit();
        self.style.column_gap = Some(nonnegative(gap));
        self
    }
    pub fn padding(self, value: f32) -> Self {
        self.padding_xy(value, value)
    }
    pub fn padding_xy(self, x: f32, y: f32) -> Self {
        self.padding_edges(Edges::axes(x, y))
    }
    pub fn padding_edges(mut self, edges: Edges) -> Self {
        self.style.explicit |= Property::PADDING_BITS;
        self.style.padding = Edges {
            top: nonnegative(edges.top),
            right: nonnegative(edges.right),
            bottom: nonnegative(edges.bottom),
            left: nonnegative(edges.left),
        };
        self
    }
    pub fn display(mut self, layout: Layout) -> Self {
        self.style.explicit |= Property::Layout.bit();
        self.style.layout = layout;
        self
    }
    pub fn axis(self, axis: Axis) -> Self {
        self.direction(match axis {
            Axis::Horizontal => Direction::Row,
            Axis::Vertical => Direction::Column,
        })
    }
    pub fn direction(mut self, direction: Direction) -> Self {
        self.style.explicit |= Property::Axis.bit();
        self.style.direction = direction;
        self
    }
    pub fn flex_wrap(mut self, wrap: FlexWrap) -> Self {
        self.style.explicit |= Property::FlexWrap.bit();
        self.style.flex_wrap = wrap;
        self
    }
    pub fn align(self, align: Align) -> Self {
        self.align_items(align)
    }
    pub fn align_items(mut self, align: Align) -> Self {
        self.style.explicit |= Property::Align.bit();
        self.style.align = align;
        self
    }
    pub fn align_self(mut self, align: Align) -> Self {
        self.style.explicit |= Property::AlignSelf.bit();
        self.style.align_self = Some(align);
        self
    }
    pub fn justify_content(mut self, justify: Distribution) -> Self {
        self.style.explicit |= Property::Justify.bit();
        self.style.justify = justify;
        self
    }
    pub fn align_content(mut self, align: Distribution) -> Self {
        self.style.explicit |= Property::AlignContent.bit();
        self.style.align_content = align;
        self
    }
    pub fn justify_items(mut self, justify: Align) -> Self {
        self.style.explicit |= Property::JustifyItems.bit();
        self.style.justify_items = justify;
        self
    }
    pub fn justify_self(mut self, justify: Align) -> Self {
        self.style.explicit |= Property::JustifySelf.bit();
        self.style.justify_self = Some(justify);
        self
    }
    pub fn gestures(mut self, gestures: Gesture) -> Self {
        self.gestures = gestures;
        self
    }

    pub fn gesture_config(mut self, config: crate::GestureConfig) -> Self {
        self.gesture_config = Some(config);
        self
    }

    pub fn on_gesture(mut self, gesture: Gesture, phase: crate::GesturePhase, action: u64) -> Self {
        self.gestures = self.gestures | gesture;
        self.gesture_bindings.push(crate::GestureBinding {
            gesture,
            phase,
            action,
        });
        self
    }

    /// Deliver raw pointer phases so a scene can implement a recognizer of its own.
    pub fn on_pointer(mut self, action: u64) -> Self {
        self.pointer_action = action;
        self
    }

    /// Keep pointer input and hover within this surface on Canvas hosts, including blank areas.
    /// A nonzero action receives the first pointer down before the normal child target.
    pub fn pointer_surface(mut self, action: u64) -> Self {
        self.pointer_surface = Some(action);
        self
    }

    /// Keep a foreground panel's blank area from passing presses and scroll to its backdrop.
    pub fn pointer_boundary(mut self, enabled: bool) -> Self {
        if enabled {
            self.pointer_surface.get_or_insert(0);
        } else if self.pointer_surface == Some(0) {
            self.pointer_surface = None;
        }
        self
    }

    /// Observe the pointer entering and leaving this node on Canvas hosts.
    pub fn on_hover(self, enter: u64, leave: u64) -> Self {
        self.on_gesture(Gesture::HOVER, crate::GesturePhase::Began, enter)
            .on_gesture(Gesture::HOVER, crate::GesturePhase::Ended, leave)
    }

    /// Emit `ScrollEnd` when a native scroll view reveals its content end.
    /// This includes the first layout of content that fits entirely in the viewport.
    pub fn on_scroll_end(mut self, action: u64) -> Self {
        self.scroll_end_action = action;
        self
    }
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.style.explicit |= Property::ObjectFit.bit();
        self.fit = fit;
        self
    }

    pub fn columns(mut self, tracks: impl IntoIterator<Item = Track>) -> Self {
        self.style.explicit |= Property::GridColumns.bit();
        self.tracks = tracks.into_iter().collect();
        if self.tracks.is_empty() {
            self.tracks.push(Track::Fr(1.0));
        }
        self
    }

    pub fn rows(mut self, tracks: impl IntoIterator<Item = Track>) -> Self {
        self.style.explicit |= Property::GridRows.bit();
        self.row_tracks = tracks.into_iter().collect();
        self
    }

    /// Place this child at a zero-based grid cell and optionally span adjacent tracks.
    pub fn grid_cell(mut self, column: u16, row: u16, columns: u16, rows: u16) -> Self {
        self.grid_cell = Some([column, row.min(4095), columns.max(1), rows.clamp(1, 256)]);
        self
    }

    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = nonnegative(height).max(1.0);
        self
    }
    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }
    pub fn items(mut self, items: impl IntoIterator<Item = FlashItem>) -> Self {
        self.items = items.into_iter().collect();
        self.count = self.items.len();
        self
    }

    /// Creates a numbered source without storing one description per row.
    pub fn numbered(mut self, count: usize, prefix: impl Into<String>) -> Self {
        self.count = count;
        self.items.clear();
        self.text = prefix.into();
        self
    }
}
