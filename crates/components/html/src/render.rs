use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use ffcrate::{
    Align, Checkbox, ColorRole, Edges, InlineImage, Layout, Node, RichDocument, Semantic, Size,
    Theme, Track, webview,
};

use crate::{
    Document, Element, HtmlNode,
    styles::{self, Display, Rule, Style, WhiteSpace},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Link,
    Image,
    Embed,
    Audio,
    Video,
    Attachment,
}

pub struct Resource<'a> {
    pub kind: ResourceKind,
    /// The decoded attribute before relative resolution.
    pub reference: &'a str,
    pub resolved: Option<&'a str>,
    /// Width in physical pixels, rounded up to a reusable asset-size bucket.
    pub image_request_width: Option<u32>,
}

pub struct RenderContext {
    pub key: u64,
    pub width: f32,
    pub theme: Theme,
    pub display: Display,
    pub font_size: f32,
}

/// Convert supported clipboard representations to an editable document. HTML is
/// parsed in Rust. Remote images are represented by their alternative text.
pub fn rich_clipboard(clip: ffcrate_share::Clipboard, image_size: Size) -> RichDocument {
    use ffcrate_share::Clipboard;
    match clip {
        Clipboard::Text(text) => RichDocument::new().text(text),
        Clipboard::Image(image) => {
            RichDocument::new().image(InlineImage::new(image.source, image_size).alt(image.name))
        }
        Clipboard::Html { html, text } => {
            let Ok(parsed) = Document::parse(&html) else {
                return RichDocument::new().text(text);
            };
            let renderer =
                Renderer::new(1, image_size.width).resolve_with(&|resource| match resource.kind {
                    ResourceKind::Link => resource.resolved.map(str::to_string),
                    _ => None,
                });
            let mut state = Render {
                renderer: &renderer,
                rules: Vec::new(),
                ancestors: Vec::new(),
                next: 1,
                rich_blocks: true,
            };
            let mut run = Run::default();
            state.inline(
                &parsed.root,
                &Style::default(),
                renderer.width,
                None,
                &mut run,
            );
            if run.document.is_empty() {
                RichDocument::new().text(text)
            } else {
                run.document
            }
        }
    }
}

type Resolve<'a> = dyn Fn(Resource<'_>) -> Option<String> + 'a;
type Visitor<'a> = dyn Fn(&mut Element) + 'a;
type Custom<'a> = dyn Fn(&Element, &RenderContext, Vec<Node>) -> Option<Node> + 'a;

/// Builds native FFCrate nodes from an inert HTML document. Keep the parsed
/// document to reuse it when available width or application state changes.
pub struct Renderer<'a> {
    key: u64,
    width: f32,
    font_size: f32,
    pixels: f32,
    theme: Theme,
    base: Option<&'a str>,
    lesson: bool,
    embeds: bool,
    link: u64,
    resolve: Option<&'a Resolve<'a>>,
    visitors: Vec<&'a Visitor<'a>>,
    tags: BTreeMap<String, (Display, &'a Custom<'a>)>,
    rules: Vec<Rule>,
    ignore: Vec<&'a str>,
    ignored_styles: Vec<&'a str>,
    allowed_styles: Option<Vec<&'a str>>,
}

impl<'a> Renderer<'a> {
    pub fn new(key: u64, content_width: f32) -> Self {
        assert!(key != 0, "An HTML document needs a stable nonzero key");
        let width = if content_width.is_finite() {
            content_width.clamp(1.0, 24_000.0)
        } else {
            640.0
        };
        Self {
            key,
            width,
            font_size: 16.0,
            pixels: 1.0,
            theme: Theme::default(),
            base: None,
            lesson: false,
            embeds: false,
            link: 0,
            resolve: None,
            visitors: Vec::new(),
            tags: BTreeMap::new(),
            rules: Vec::new(),
            ignore: Vec::new(),
            ignored_styles: Vec::new(),
            allowed_styles: None,
        }
    }

    pub fn base_url(mut self, url: &'a str) -> Self {
        self.base = Some(url);
        self
    }
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }
    pub fn font_size(mut self, size: f32) -> Self {
        if size.is_finite() {
            self.font_size = size.clamp(6.0, 88.0);
        }
        self
    }
    pub fn pixel_scale(mut self, scale: f32) -> Self {
        if scale.is_finite() {
            self.pixels = scale.clamp(1.0, 6.0);
        }
        self
    }
    /// Enable the saved LMS lesson conventions, including placeholder paragraphs and callouts.
    pub fn lesson_markup(mut self, enabled: bool) -> Self {
        self.lesson = enabled;
        self
    }
    pub fn embeds(mut self, enabled: bool) -> Self {
        self.embeds = enabled;
        self
    }
    /// Receive the resolved destination as the action value on native or web.
    pub fn on_link(mut self, action: u64) -> Self {
        self.link = action;
        self
    }
    pub fn resolve_with(mut self, resolver: &'a Resolve<'a>) -> Self {
        self.resolve = Some(resolver);
        self
    }
    pub fn visit(mut self, visitor: &'a Visitor<'a>) -> Self {
        self.visitors.push(visitor);
        self
    }
    pub fn tag(mut self, name: &str, display: Display, render: &'a Custom<'a>) -> Self {
        self.tags
            .insert(name.to_ascii_lowercase(), (display, render));
        self
    }
    pub fn ignore_tags(mut self, tags: impl IntoIterator<Item = &'a str>) -> Self {
        self.ignore.extend(tags);
        self
    }
    pub fn allow_styles(mut self, styles: impl IntoIterator<Item = &'a str>) -> Self {
        self.allowed_styles = Some(styles.into_iter().collect());
        self
    }
    pub fn ignore_styles(mut self, styles: impl IntoIterator<Item = &'a str>) -> Self {
        self.ignored_styles.extend(styles);
        self
    }
    pub fn stylesheet(mut self, input: &str) -> Self {
        styles::stylesheet(input, &mut self.rules);
        self
    }
    /// Set a default base, tag, class, or ID rule.
    pub fn style(mut self, selector: &str, declarations: &str) -> Self {
        self.rules.push(Rule {
            selector: selector.into(),
            declarations: declarations.into(),
        });
        self
    }

    pub fn render(&self, document: &Document) -> Node {
        let visited;
        let root = if self.visitors.is_empty() {
            &document.root
        } else {
            visited = visit(document.root.clone(), &self.visitors, 0);
            &visited
        };
        let mut rules = self.rules.clone();
        for sheet in &document.stylesheets {
            styles::stylesheet(sheet, &mut rules);
        }
        let mut state = Render {
            renderer: self,
            rules,
            ancestors: Vec::new(),
            next: self.key,
            rich_blocks: false,
        };
        let style = Style::default();
        Node::column()
            .width(self.width)
            .theme(self.theme)
            .key(self.key)
            .named_component("RenderHtml")
            .children(state.blocks(&root.children, &style, self.width))
    }
}

fn visit(mut element: Element, visitors: &[&Visitor<'_>], depth: u8) -> Element {
    for visitor in visitors {
        visitor(&mut element);
    }
    if depth == 95 {
        element
            .children
            .retain(|node| matches!(node, HtmlNode::Text(_)));
    } else {
        for node in &mut element.children {
            if let HtmlNode::Element(inner) = node {
                let old = core::mem::replace(inner, Element::new(""));
                *inner = visit(old, visitors, depth + 1);
            }
        }
    }
    element
}

struct Render<'a, 'b, 'tree> {
    renderer: &'a Renderer<'b>,
    rules: Vec<Rule>,
    ancestors: Vec<&'tree Element>,
    next: u64,
    rich_blocks: bool,
}

impl<'tree> Render<'_, '_, 'tree> {
    fn key(&mut self) -> u64 {
        self.next = self.next.wrapping_add(0x9e37_79b9_7f4a_7c15);
        self.next.max(1)
    }
    fn style(&self, element: &Element, parent: &Style, width: f32) -> Style {
        let renderer = self.renderer;
        let rem = renderer.font_size;
        let mut style = parent.for_element(element, width, rem, renderer.theme, renderer.lesson);
        if let Some((display, _)) = renderer.tags.get(&element.tag) {
            style.display = *display;
        }
        let mut rules = self
            .rules
            .iter()
            .enumerate()
            .filter_map(|(order, rule)| {
                styles::specificity(&rule.selector, element, &self.ancestors)
                    .map(|score| (score, order, rule.declarations.as_str()))
            })
            .collect::<Vec<_>>();
        rules.sort_unstable_by_key(|&(score, order, _)| (score, order));
        let mut important = Vec::new();
        for declarations in rules
            .into_iter()
            .map(|(_, _, declarations)| declarations)
            .chain(element.attribute("style"))
        {
            for declaration in declarations.split(';') {
                let Some((name, value)) = declaration.split_once(':') else {
                    continue;
                };
                let name = name.trim().to_ascii_lowercase();
                if renderer.ignored_styles.contains(&name.as_str())
                    || renderer
                        .allowed_styles
                        .as_ref()
                        .is_some_and(|list| !list.contains(&name.as_str()))
                {
                    continue;
                }
                let value = value.trim();
                if let Some(value) = value.strip_suffix("!important") {
                    important.push((name, value.trim()));
                } else {
                    style.apply(&name, value, width, rem);
                }
            }
        }
        for (name, value) in important {
            style.apply(&name, value, width, rem);
        }
        if element.attribute("hidden").is_some()
            || renderer.ignore.contains(&element.tag.as_str())
            || matches!(
                element.tag.as_str(),
                "script" | "style" | "template" | "head"
            )
        {
            style.display = Display::None;
        }
        style
    }

    fn width(&self, style: &Style, available: f32) -> f32 {
        style
            .width
            .unwrap_or(available)
            .min(style.max_width.unwrap_or(available))
            .min(available)
    }

    fn url(&self, kind: ResourceKind, reference: &str, width: f32) -> Option<String> {
        let resolved = webview::resolve(self.renderer.base, reference);
        if let Some(resolve) = self.renderer.resolve {
            let width = (width * self.renderer.pixels).clamp(1.0, 8192.0) as u32;
            resolve(Resource {
                kind,
                reference,
                resolved: resolved.as_deref(),
                image_request_width: (kind == ResourceKind::Image)
                    .then_some(width.div_ceil(256) * 256),
            })
        } else {
            resolved
        }
    }

    fn paragraph(&self, content: Run, style: &Style, width: f32) -> Node {
        let mut text = Node::label()
            .width(width)
            .font_size(style.text.size.unwrap_or(self.renderer.font_size))
            .text_align(style.align)
            .wrap(!matches!(
                style.space,
                WhiteSpace::Preserve | WhiteSpace::NoWrap
            ))
            .action(self.renderer.link)
            .document(content.document);
        if let Some(font) = &style.font {
            text = text.font(font);
        }
        if let Some(direction) = style.direction {
            text = text.reading_direction(direction);
        }
        if let Some(height) = style.line_height.filter(|_| !content.has_inline_widget) {
            text = text.line_height(height);
        }
        text
    }

    fn blocks(&mut self, children: &'tree [HtmlNode], parent: &Style, width: f32) -> Vec<Node> {
        let mut result = Vec::new();
        let mut run = Run::default();
        for child in children {
            match child {
                HtmlNode::Text(text) => run.text(text, parent, None),
                HtmlNode::Element(element) => {
                    let style = self.style(element, parent, width);
                    match style.display {
                        Display::None => {}
                        Display::Inline | Display::InlineBlock => {
                            self.inline(element, &style, width, None, &mut run)
                        }
                        _ => {
                            if !run.document.is_empty() {
                                result.push(self.paragraph(
                                    core::mem::take(&mut run),
                                    parent,
                                    width,
                                ));
                            }
                            result.push(self.block(element, &style, width));
                        }
                    }
                }
            }
        }
        if !run.document.is_empty() {
            result.push(self.paragraph(run, parent, width));
        }
        result
    }

    fn inside(&mut self, element: &'tree Element, style: &Style, width: f32) -> Vec<Node> {
        self.ancestors.push(element);
        let children = self.blocks(&element.children, style, width);
        self.ancestors.pop();
        children
    }

    fn custom(&mut self, element: &'tree Element, style: &Style, width: f32) -> Option<Node> {
        let (_, render) = self.renderer.tags.get(&element.tag).copied()?;
        let context = RenderContext {
            key: self.key(),
            width,
            theme: self.renderer.theme,
            display: style.display,
            font_size: style.text.size.unwrap_or(self.renderer.font_size),
        };
        render(element, &context, self.inside(element, style, width))
    }

    fn inline(
        &mut self,
        element: &'tree Element,
        style: &Style,
        width: f32,
        link: Option<&str>,
        run: &mut Run,
    ) {
        let em = style.text.size.unwrap_or(self.renderer.font_size);
        let size = self.width(style, width);
        if let Some(view) = self.custom(element, style, size) {
            run.widget(
                view,
                Size::new(
                    style.width.unwrap_or(size.min(em * 8.0)),
                    style.height.unwrap_or(em * 1.5),
                ),
                &element.text(),
            );
            return;
        }
        match element.tag.as_str() {
            "br" => {
                run.line_break();
                return;
            }
            "wbr" => {
                run.text("\u{200b}", style, link);
                return;
            }
            "img" => {
                let alt = element.attribute("alt").unwrap_or_default();
                let (source, dimensions) = self.image(element, style, width);
                if let Some(source) = source {
                    if let Some(destination) = link {
                        let view = self
                            .link_button(alt, destination)
                            .width(dimensions.width)
                            .height(dimensions.height)
                            .child(
                                Node::picture()
                                    .src(source)
                                    .fit(style.object_fit)
                                    .width(dimensions.width)
                                    .height(dimensions.height),
                            );
                        run.widget(view, dimensions, alt);
                    } else {
                        run.flush_space(style, link);
                        run.document = core::mem::take(&mut run.document).image(
                            InlineImage::new(source, dimensions)
                                .fit(style.object_fit)
                                .alt(alt),
                        );
                    }
                } else {
                    run.text(alt, style, link);
                }
                return;
            }
            "input"
                if element
                    .attribute("type")
                    .is_some_and(|value| value.eq_ignore_ascii_case("checkbox")) =>
            {
                let view = Checkbox::new(self.key(), 0, "", element.attribute("checked").is_some())
                    .enabled(false);
                run.widget(view.into(), Size::new(em * 1.45, em * 1.45), "Checkbox");
                return;
            }
            "input" => {
                run.text(
                    element
                        .attribute("value")
                        .or(element.attribute("placeholder"))
                        .unwrap_or_default(),
                    style,
                    link,
                );
                return;
            }
            "math-inline" | "math" => {
                let math = element
                    .attribute("data-latex")
                    .or(element.attribute("data-tex"))
                    .map_or_else(|| element.text(), str::to_string);
                run.flush_space(style, link);
                let (view, size) = crate::math::render(&math, em, width);
                run.widget(view, size, &math);
                return;
            }
            _ => {}
        }
        let destination = if element.tag == "a" {
            element
                .attribute("href")
                .and_then(|value| self.url(ResourceKind::Link, value, width))
        } else {
            None
        };
        let link = destination.as_deref().or(link);
        self.ancestors.push(element);
        for child in &element.children {
            match child {
                HtmlNode::Text(text) => run.text(text, style, link),
                HtmlNode::Element(element) => {
                    let nested = self.style(element, style, width);
                    if nested.display != Display::None {
                        let block = self.rich_blocks
                            && !matches!(nested.display, Display::Inline | Display::InlineBlock);
                        if block && !run.at_start && !run.document.is_empty() {
                            run.line_break();
                        }
                        self.inline(element, &nested, width, link, run);
                        if block && !run.at_start {
                            run.line_break();
                        }
                    }
                }
            }
        }
        self.ancestors.pop();
    }

    fn image(&self, element: &Element, style: &Style, width: f32) -> (Option<String>, Size) {
        let original_width = style.width.unwrap_or(width.min(360.0)).max(1.0);
        let width = original_width
            .min(width)
            .min(style.max_width.unwrap_or(width));
        let height = style
            .height
            .map_or(width * 0.62, |height| height * width / original_width)
            .max(1.0);
        let source = element
            .attribute("src")
            .or(element.attribute("data-src"))
            .and_then(|value| self.url(ResourceKind::Image, value, width));
        (source, Size::new(width, height))
    }

    fn block(&mut self, element: &'tree Element, style: &Style, available: f32) -> Node {
        let width = self.width(
            style,
            (available - style.margin.left - style.margin.right).max(1.0),
        );
        let inner = (width - style.padding.left - style.padding.right).max(1.0);
        let em = style.text.size.unwrap_or(self.renderer.font_size);
        let tag = element.tag.as_str();
        let content = if let Some(node) = self.custom(element, style, inner) {
            node
        } else {
            match tag {
                "ol" | "ul" | "menu" => self.list(element, style, inner),
                "table" => self.table(element, style, inner),
                "hr" => Node::view().height(1.0).background_role(ColorRole::Border),
                "iframe" | "audio" | "video" => self.embed(element, style, inner),
                "file" => self.attachment(element, inner),
                "div" if self.renderer.lesson && element.has_class("js-node-file") => {
                    self.attachment(element, inner)
                }
                "pre" => {
                    let mut run = Run::default();
                    run.text(&element.text(), style, None);
                    let longest = element
                        .text()
                        .lines()
                        .map(|line| line.chars().count())
                        .max()
                        .unwrap_or(0);
                    let need = (longest as f32 * em * 0.61).max(inner);
                    let lines = run.document.plain_text().lines().count().max(1);
                    Node::scroll_view()
                        .direction(ffcrate::Direction::Row)
                        .width(inner)
                        .height(lines as f32 * em * 1.4 + 16.0)
                        .child(self.paragraph(run, style, need))
                }
                "img" => {
                    let (source, size) = self.image(element, style, inner);
                    let alt = element.attribute("alt").unwrap_or_default();
                    source.map_or_else(
                        || Node::label().text(alt),
                        |source| {
                            Node::picture()
                                .src(source)
                                .fit(style.object_fit)
                                .height(size.height)
                                .accessible_name(alt)
                        },
                    )
                }
                _ => {
                    let mut children = self.inside(element, style, inner);
                    if children.is_empty() && tag == "p" {
                        let mut run = Run::default();
                        run.text("\u{a0}", style, None);
                        children.push(self.paragraph(run, style, inner));
                    }
                    let semantic = match tag {
                        "p" => Semantic::Paragraph,
                        "header" => Semantic::Header,
                        "main" => Semantic::Main,
                        "nav" => Semantic::Navigation,
                        "footer" => Semantic::Footer,
                        "aside" => Semantic::Aside,
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            Semantic::Heading(tag.as_bytes()[1] - b'0')
                        }
                        _ => Semantic::Auto,
                    };
                    let view = Node::column().semantic(semantic).children(children);
                    match style.display {
                        Display::Flex => view
                            .direction(style.flex_direction)
                            .flex_wrap(style.wrap)
                            .justify_content(style.justify)
                            .align_items(style.items)
                            .gap(style.gap),
                        Display::Grid => view.display(Layout::Grid).gap(style.gap),
                        _ => view,
                    }
                }
            }
        };
        let mut node = content
            .width(width)
            .padding_edges(style.padding)
            .radius(style.radius);
        if let Some(height) = style
            .height
            .filter(|_| !matches!(tag, "iframe" | "audio" | "video"))
        {
            node = node.height(height);
        }
        if let Some(background) = style.background {
            node = node.background(background);
        }
        if let Some(border) = style.border {
            node = node.border(border);
        }
        if style.margin != Edges::default() {
            node = Node::column()
                .padding_edges(style.margin)
                .width(available)
                .child(node);
        }
        node
    }

    fn link_button(&mut self, label: &str, url: &str) -> Node {
        Node::link()
            .key(self.key())
            .href(url)
            .action(self.renderer.link)
            .text(label)
            .accessible_name(label)
    }

    fn embed(&mut self, element: &Element, style: &Style, width: f32) -> Node {
        let kind = match element.tag.as_str() {
            "iframe" => ResourceKind::Embed,
            "audio" => ResourceKind::Audio,
            _ => ResourceKind::Video,
        };
        let name = element.attribute("title").unwrap_or(match kind {
            ResourceKind::Audio => "Audio",
            ResourceKind::Video => "Video",
            _ => "Embedded page",
        });
        let source = element
            .attribute("src")
            .or_else(|| element.elements().find_map(|node| node.attribute("src")));
        let Some(url) = source.and_then(|src| self.url(kind, src, width)) else {
            return Node::label().text(name).color_role(ColorRole::Muted);
        };
        let fallback = self.link_button(name, &url);
        if !self.renderer.embeds || element.attribute("fullscreeninmobileapp").is_some() {
            return fallback;
        }
        let view = match kind {
            ResourceKind::Embed => webview::WebView::url(&url).map(|view| {
                view.scripts(true).fullscreen(
                    element.attribute("allowfullscreen").is_some()
                        || element
                            .attribute("allow")
                            .is_some_and(|allow| allow.contains("fullscreen")),
                )
            }),
            ResourceKind::Audio | ResourceKind::Video => {
                if webview::Origin::parse(&url).is_err() {
                    return fallback;
                }
                let tag = &element.tag;
                webview::WebView::document(format!(
                    "<meta name=viewport content=\"width=device-width,initial-scale=1\"><style>body{{margin:0}}audio,video{{width:100%;max-height:100vh}}</style><{tag} controls preload=metadata controlslist=nodownload src=\"{}\"></{tag}>",
                    escape(&url)
                ))
            }
            _ => unreachable!(),
        };
        let Ok(view) = view else {
            return fallback;
        };
        let explicit = style
            .height
            .map(|height| height * width / style.width.unwrap_or(width).max(1.0));
        let ratio = element
            .attribute("aspect-ratio")
            .and_then(ratio)
            .or_else(|| {
                element.attribute("style").and_then(|style| {
                    style.split(';').find_map(|decl| {
                        let (name, value) = decl.split_once(':')?;
                        (name.trim() == "aspect-ratio")
                            .then(|| ratio(value.trim()))
                            .flatten()
                    })
                })
            });
        let height = explicit.unwrap_or_else(|| {
            if kind == ResourceKind::Audio {
                66.0
            } else {
                width / ratio.unwrap_or(1.975)
            }
        });
        Node::web_view(self.key(), view)
            .width(width)
            .height(height)
            .accessible_name(name)
            .child(fallback)
    }

    fn attachment(&mut self, element: &Element, width: f32) -> Node {
        let json = element.attribute("data-data").unwrap_or_default();
        let name = element
            .attribute("name")
            .or(element.attribute("title"))
            .map(str::to_string)
            .or_else(|| json_field(json, "name"))
            .unwrap_or_else(|| "Attachment".into());
        let source = element
            .attribute("href")
            .or(element.attribute("src"))
            .map(str::to_string)
            .or_else(|| json_field(json, "url"))
            .or_else(|| json_field(json, "path"));
        source
            .and_then(|source| self.url(ResourceKind::Attachment, &source, width))
            .map_or_else(
                || Node::label().text(&name),
                |url| self.link_button(&name, &url),
            )
    }

    fn list(&mut self, element: &'tree Element, style: &Style, width: f32) -> Node {
        let items: Vec<_> = element.elements().filter(|item| item.tag == "li").collect();
        let ordered = element.tag == "ol";
        let reversed = element.attribute("reversed").is_some();
        let kind = style
            .list_marker
            .as_deref()
            .or(element.attribute("type"))
            .unwrap_or(if ordered { "decimal" } else { "disc" });
        let mut number = element
            .attribute("start")
            .and_then(|number| number.parse::<i64>().ok())
            .unwrap_or(if reversed { items.len() as i64 } else { 1 });
        let em = style.text.size.unwrap_or(self.renderer.font_size);
        let gutter = if kind == "none" {
            0.0
        } else if ordered {
            em * 2.8
        } else {
            em * 1.3
        };
        let inner = (width - gutter).max(1.0);
        let mut list = Node::column()
            .semantic(Semantic::List)
            .gap(if self.renderer.lesson { 8.0 } else { 4.0 });
        self.ancestors.push(element);
        for item in items {
            let style = self.style(item, style, inner);
            if style.display == Display::None {
                continue;
            }
            if let Some(value) = item.attribute("value").and_then(|value| value.parse().ok()) {
                number = value;
            }
            let checkbox = item
                .attribute("data-checked")
                .map(|value| value == "true" || value == "checked");
            let marker = if let Some(checked) = checkbox {
                Node::from(Checkbox::new(self.key(), 0, "", checked).enabled(false))
            } else {
                Node::label()
                    .font_size(em)
                    .text(list_marker(kind, number, ordered))
            };
            list = list.child(
                Node::row()
                    .semantic(Semantic::ListItem)
                    .align_items(Align::Start)
                    .child(marker.width(gutter))
                    .child(self.block(item, &style, inner)),
            );
            number = number.saturating_add(if reversed { -1 } else { 1 });
        }
        self.ancestors.pop();
        list
    }

    fn table(&mut self, table: &'tree Element, style: &Style, width: f32) -> Node {
        let mut rows = Vec::new();
        for item in table.elements() {
            if item.tag == "tr" {
                rows.push(item);
            }
            if matches!(item.tag.as_str(), "thead" | "tbody" | "tfoot") {
                rows.extend(item.elements().filter(|row| row.tag == "tr"));
            }
        }
        rows.truncate(512);
        let mut cells = Vec::new();
        let mut occupied = [0; 48];
        for (row_index, row) in rows.iter().enumerate() {
            let mut column = 0;
            for cell in row
                .elements()
                .filter(|cell| matches!(cell.tag.as_str(), "td" | "th"))
            {
                while column < occupied.len() && occupied[column] > row_index {
                    column += 1;
                }
                if column == occupied.len() {
                    break;
                }
                let across = cell
                    .attribute("colspan")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, occupied.len() - column);
                let across = occupied[column..column + across]
                    .iter()
                    .take_while(|used| **used <= row_index)
                    .count()
                    .max(1);
                let down = cell
                    .attribute("rowspan")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, rows.len() - row_index);
                occupied[column..column + across].fill(row_index + down);
                cells.push((cell, column, row_index, across, down));
                column += across;
            }
        }
        let count = cells
            .iter()
            .map(|(_, column, _, across, _)| column + across)
            .max()
            .unwrap_or(1);
        let em = style.text.size.unwrap_or(self.renderer.font_size);
        let mut min = vec![em * 2.3; count];
        let mut desired = min.clone();
        for (cell, column, _, across, _) in &cells {
            let text = cell.text();
            let word = text
                .split_whitespace()
                .map(|word| word.chars().count())
                .max()
                .unwrap_or(0);
            let embedded = structural(cell);
            let floor = if embedded {
                168.0_f32.max(em * 9.0)
            } else {
                (word as f32 * em * 0.55 + 18.0).min(em * 25.0)
            };
            let preferred =
                (text.chars().count() as f32 * em * 0.52 + 18.0).clamp(floor, floor.max(em * 27.0));
            for at in *column..column + across {
                min[at] = min[at].max(floor / *across as f32);
                desired[at] = desired[at].max(preferred / *across as f32);
            }
        }
        let minimum: f32 = min.iter().sum();
        let preferred: f32 = desired.iter().sum();
        let width = width.max(1.0);
        let total = minimum.max(width);
        let ratio = if preferred > minimum {
            ((total - minimum) / (preferred - minimum)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let surplus = (total - preferred).max(0.0) / count as f32;
        let columns: Vec<_> = min
            .into_iter()
            .zip(desired)
            .map(|(min, desired)| min + (desired - min) * ratio + surplus)
            .collect();
        let mut grid = Node::view()
            .display(Layout::Grid)
            .width(total)
            .columns(columns.iter().copied().map(Track::Pixels))
            .semantic(Semantic::Table)
            .align_items(Align::Stretch)
            .justify_items(Align::Stretch);
        self.ancestors.push(table);
        for (cell, column, row, across, down) in cells {
            let cell_width: f32 = columns[column..column + across].iter().sum();
            let cell_style = self.style(cell, style, (cell_width - 16.0).max(1.0));
            let heading = cell.tag == "th";
            let node = Node::column()
                .padding_xy(8.0, 6.0)
                .border_role(ColorRole::Border)
                .semantic(if heading {
                    Semantic::ColumnHeader(None)
                } else {
                    Semantic::TableCell
                })
                .grid_cell(column as u16, row as u16, across as u16, down as u16)
                .children(self.inside(cell, &cell_style, (cell_width - 16.0).max(1.0)));
            let node = if let Some(background) = cell_style.background {
                node.background(background)
            } else if heading {
                node.background_role(ColorRole::Field)
            } else {
                node
            };
            grid = grid.child(node);
        }
        self.ancestors.pop();
        let result = if total > width + 0.5 {
            Node::scroll_view()
                .direction(ffcrate::Direction::Row)
                .width(width)
                .auto_scroll_height()
                .child(grid)
        } else {
            grid
        };
        if let Some(caption) = table.elements().find(|item| item.tag == "caption") {
            Node::column()
                .gap(6.0)
                .child(self.block(caption, &self.style(caption, style, width), width))
                .child(result)
        } else {
            result
        }
    }
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;

    #[test]
    fn keeps_block_breaks_and_marks_during_rich_paste() {
        let value = rich_clipboard(ffcrate_share::Clipboard::Html {
            html: "<p><b>One</b></p><p>Two<img src='https://invalid.test/image' alt=' three'></p><script>hidden</script>".into(),
            text: "One Two three".into(),
        }, Size::new(300.0, 200.0));
        assert_eq!(value.plain_text(), "One\nTwo three\n");
        assert!(
            matches!(&value.items()[0], ffcrate::Inline::Text { style, .. } if style.bold == Some(true))
        );
    }
}

#[derive(Default)]
struct Run {
    document: RichDocument,
    pending_space: bool,
    at_start: bool,
    has_inline_widget: bool,
}

impl Run {
    fn text(&mut self, text: &str, style: &Style, link: Option<&str>) {
        let mut chunk = String::new();
        let preserve = matches!(style.space, WhiteSpace::Preserve | WhiteSpace::PreWrap);
        for ch in text.chars() {
            if preserve || (style.space == WhiteSpace::PreLine && ch == '\n') {
                if ch == '\n' {
                    self.pending_space = false;
                    self.at_start = true;
                } else {
                    self.at_start = false;
                }
                chunk.push(ch);
            } else if matches!(ch, '\u{9}' | '\u{a}' | '\u{c}' | '\u{d}' | ' ') {
                if !self.at_start && (!self.document.is_empty() || !chunk.is_empty()) {
                    self.pending_space = true;
                }
            } else {
                if self.pending_space {
                    chunk.push(' ');
                }
                self.pending_space = false;
                self.at_start = false;
                chunk.push(ch);
            }
        }
        self.append(&chunk, style, link);
    }

    fn append(&mut self, text: &str, style: &Style, link: Option<&str>) {
        if text.is_empty() {
            return;
        }
        let document = core::mem::take(&mut self.document);
        self.document = if let Some(link) = link {
            document.link(text, link, style.text)
        } else {
            document.span(text, style.text)
        };
    }

    fn flush_space(&mut self, style: &Style, link: Option<&str>) {
        if core::mem::take(&mut self.pending_space) {
            self.append(" ", style, link);
        }
        self.at_start = false;
    }

    fn line_break(&mut self) {
        self.pending_space = false;
        self.at_start = true;
        self.document = core::mem::take(&mut self.document).text("\n");
    }

    fn widget(&mut self, node: Node, size: Size, label: &str) {
        self.flush_space(&Style::default(), None);
        self.has_inline_widget = true;
        self.document = core::mem::take(&mut self.document).widget(node, size, label);
    }
}

fn ratio(value: &str) -> Option<f32> {
    let value = if let Some((left, right)) = value.split_once('/') {
        left.trim().parse::<f32>().ok()? / right.trim().parse::<f32>().ok()?
    } else {
        value.parse().ok()?
    };
    (value.is_finite() && value > 0.05 && value < 20.0).then_some(value)
}

fn structural(element: &Element) -> bool {
    element.elements().any(|child| {
        matches!(
            child.tag.as_str(),
            "img"
                | "audio"
                | "video"
                | "iframe"
                | "file"
                | "table"
                | "ul"
                | "ol"
                | "math"
                | "math-inline"
        ) || structural(child)
    })
}

fn list_marker(kind: &str, number: i64, ordered: bool) -> String {
    if kind == "none" {
        return String::new();
    }
    if !ordered {
        return match kind {
            "square" => "▪",
            "circle" => "◦",
            _ => "•",
        }
        .into();
    }
    let value = match kind {
        "a" | "A" | "lower-alpha" | "upper-alpha" | "lower-latin" | "upper-latin" if number > 0 => {
            let mut number = number as u64;
            let base = if kind == "A" || kind.starts_with("upper-") {
                b'A'
            } else {
                b'a'
            };
            let mut reversed = Vec::new();
            while number != 0 {
                number -= 1;
                reversed.push(char::from(base + (number % 26) as u8));
                number /= 26;
            }
            reversed.into_iter().rev().collect()
        }
        "i" | "I" | "lower-roman" | "upper-roman" if (1..4000).contains(&number) => {
            let mut remain = number;
            let mut result = String::new();
            for (value, letters) in [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ] {
                while remain >= value {
                    result.push_str(letters);
                    remain -= value;
                }
            }
            if kind == "i" || kind == "lower-roman" {
                result.to_ascii_lowercase()
            } else {
                result
            }
        }
        "decimal-leading-zero" if (0..10).contains(&number) => format!("0{number}"),
        _ => number.to_string(),
    };
    format!("{value}.")
}

fn escape(value: &str) -> String {
    let mut escaped = String::new();
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn json_field(json: &str, field: &str) -> Option<String> {
    // Legacy attachment metadata is a small dictionary of scalar fields.
    let raw = json
        .split_once(&format!("\"{field}\""))?
        .1
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let mut text = String::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                '"' => text.push('"'),
                '\\' => text.push('\\'),
                '/' => text.push('/'),
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                'u' => {
                    let code: String = chars.by_ref().take(4).collect();
                    text.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
                }
                _ => return None,
            },
            ch => text.push(ch),
        }
    }
    None
}
