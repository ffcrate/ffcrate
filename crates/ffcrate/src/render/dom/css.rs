use super::*;

pub(super) const CONTROL_MOTION: &str = r#"
[data-ff-progress]{position:relative;overflow:hidden}
[data-ff-progress-fill]{position:absolute;inset-block:0;inset-inline-start:0;border-radius:inherit;overflow:hidden}
[data-ff-loading]{position:relative;isolation:isolate}
[data-ff-loading]::before,[data-ff-progress-fill][data-ff-striped]::before{
  content:"";position:absolute;inset:0;pointer-events:none;border-radius:inherit;
  background:repeating-linear-gradient(135deg,var(--ff-progress-stripe) 0 3.54px,transparent 3.54px 9.9px);
  animation:ff-control-stripes 680ms linear infinite;
}
[data-ff-loading]::before{z-index:-1}
[data-ff-progress="indeterminate"]>[data-ff-progress-fill]{width:28%;animation:ff-control-slide 1500ms linear infinite}
@keyframes ff-control-stripes{to{background-position:14px 0}}
[data-ff-progress]:dir(rtl){--ff-slide-from:100%;--ff-slide-to:-357.15%}
@keyframes ff-control-slide{from{transform:translateX(var(--ff-slide-from,-100%))}to{transform:translateX(var(--ff-slide-to,357.15%))}}
[data-ff-skeleton]{animation:ff-skeleton 1200ms ease-in-out infinite alternate}
[data-ff-select-list]{overscroll-behavior:contain}
[data-ff-select-list]>*{flex-shrink:0}
[data-ff-joined]>:first-child{
  border-start-start-radius:var(--ff-joined-radius)!important;
  border-end-start-radius:var(--ff-joined-radius)!important;
}
[data-ff-joined]>:last-child{
  border-start-end-radius:var(--ff-joined-radius)!important;
  border-end-end-radius:var(--ff-joined-radius)!important;
}
[data-ff-joined]:focus-within{border-color:var(--ff-joined-focus)!important}
[data-ff-joined]>:is(button,input,textarea):focus-visible{outline:none}
[data-ff-autogrow]:placeholder-shown{height:var(--ff-editor-min-height)!important}
[data-ff-joined]>button:focus-visible{box-shadow:inset 0 -2px var(--ff-joined-focus)}
[data-ff-disclosure-frame]>h3{margin:0}
[data-ff-disclosure-trigger]{text-align:start}
@supports selector(:has(*)){
  [data-ff-disclosure-frame]>h3>[data-ff-disclosure-trigger]:focus-visible{outline:none}
  [data-ff-disclosure-frame]:has(>h3>[data-ff-disclosure-trigger]:focus-visible){border-color:var(--ff-disclosure-focus)!important}
}
[data-ff-tab-strip]{overflow-x:auto;overflow-y:hidden;scrollbar-width:thin;overscroll-behavior-inline:contain}
[data-ff-tab-strip]>button{flex-shrink:0}
[data-ff-keyboard-sticky]{position:relative;top:calc(-1 * var(--ff-keyboard-lift,0px))}
[data-ff-chat-scroll]{min-height:0;max-height:var(--ff-chat-max-height,none);
  overflow-anchor:none;overscroll-behavior-y:contain}
[data-ff-selection-strip]{position:relative;isolation:isolate}
[data-ff-selection-strip]>[data-ff-choice-group]{position:relative;z-index:1}
[data-ff-selection-marker]{display:none;position:absolute;left:0;top:0;z-index:0;pointer-events:none;
  border-radius:var(--ff-selection-radius);background:var(--ff-selection-fill)}
[data-ff-selection-marker][data-ff-selection-ready]{display:block}
[data-ff-selection-marker]:not([data-ff-selection-ready])~:is([aria-selected="true"],[aria-checked="true"]){
  background-color:var(--ff-selection-fill)!important}
[data-ff-selection-moving]{transition:transform var(--ff-selection-timing),width var(--ff-selection-timing),height var(--ff-selection-timing)}
[data-ff-scrollbar-always]::-webkit-scrollbar{width:10px;height:10px;background:var(--ff-scrollbar-track)}
[data-ff-scrollbar-always]::-webkit-scrollbar-thumb{background:var(--ff-scrollbar-thumb);border-radius:8px}
@supports not selector(::-webkit-scrollbar){
  [data-ff-scrollbar-always]{scrollbar-width:thin;scrollbar-color:var(--ff-scrollbar-thumb) var(--ff-scrollbar-track)}
}
[data-ff-file-drop].ff-file-over{background-color:var(--ff-file-highlight)!important;border-color:var(--ff-file-outline)!important}
[data-ff-sort-handle]{touch-action:none;user-select:none;-webkit-user-select:none}
[data-ff-sort-visual],[data-ff-sort-visual] *{pointer-events:none!important}
[data-ff-pin]{position:relative;display:grid;align-self:flex-start;max-width:100%;direction:ltr}
[data-ff-pin-cells]{display:grid;grid-template-columns:repeat(var(--ff-pin-count),minmax(0,1fr));gap:6px;pointer-events:none}
[data-ff-pin-cell]{display:grid;place-items:center;border:1px solid var(--ff-pin-border);border-radius:8px;
  background:var(--ff-pin-field);color:var(--ff-pin-text);font-size:18px;font-weight:650}
[data-ff-pin-filled]::before{content:"";width:8px;height:8px;border-radius:50%;background:currentColor}
[data-ff-pin-input]{position:absolute;inset:0;width:100%!important;height:100%!important;
  padding:0!important;border:0!important;outline:none!important;color:transparent!important;
  background:transparent!important;caret-color:transparent;letter-spacing:.35em}
[data-ff-pin-input]::selection{background:transparent;color:transparent}
[data-ff-pin]:focus-within [data-ff-pin-caret]{border-color:var(--ff-pin-focus);box-shadow:inset 0 0 0 1px var(--ff-pin-focus)}
[data-ff-pin]:focus-within [data-ff-pin-selection]{background:var(--ff-pin-selection)}
[data-ff-pin]:has(input:disabled){opacity:.58}
@keyframes ff-skeleton{from{opacity:.66}to{opacity:1}}
@media(prefers-reduced-motion:reduce){
  [data-ff-transition]{transition:none!important}
  [data-ff-selection-moving]{transition:none!important}
  [data-ff-loading]::before,[data-ff-progress-fill],[data-ff-progress-fill][data-ff-striped]::before{animation:none!important;transition:none!important}
  [data-ff-progress="indeterminate"]>[data-ff-progress-fill]{left:36%}
  [data-ff-skeleton]{animation:none!important}
}
"#;

pub(super) fn declarations(out: &mut String, properties: &BTreeMap<&str, String>, priority: &str) {
    for (name, value) in properties {
        write!(out, "{name}:{value}{priority};").unwrap();
    }
}

fn alignment(align: Align) -> &'static str {
    match align {
        Align::Start => "flex-start",
        Align::Center => "center",
        Align::End => "flex-end",
        Align::Stretch => "stretch",
        Align::Normal => "normal",
        Align::CenterSafe => "safe center",
        Align::EndSafe => "safe flex-end",
        Align::Baseline => "baseline",
        Align::BaselineLast => "last baseline",
    }
}

fn distribution(distribution: Distribution) -> &'static str {
    match distribution {
        Distribution::Start => "flex-start",
        Distribution::Center => "center",
        Distribution::End => "flex-end",
        Distribution::SpaceBetween => "space-between",
        Distribution::SpaceAround => "space-around",
        Distribution::SpaceEvenly => "space-evenly",
        Distribution::Stretch => "stretch",
        Distribution::Normal => "normal",
        Distribution::CenterSafe => "safe center",
        Distribution::EndSafe => "safe flex-end",
        Distribution::Baseline => "baseline",
    }
}

fn grid_tracks(count: u8, tracks: &[Track], fallback: &str) -> String {
    if count > 0 {
        return format!("repeat({count},minmax(0,1fr))");
    }
    if tracks.is_empty() {
        return fallback.into();
    }
    tracks
        .iter()
        .map(|track| match track {
            Track::Pixels(value) => format!("{}px", value.max(0.0)),
            Track::Fr(value) => format!("minmax(0,{}fr)", value.max(0.0)),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn grid_axis(axis: crate::style::GridAxis) -> Option<String> {
    use crate::style::GridLine;
    use alloc::string::ToString;

    if axis == crate::style::GridAxis::default() {
        return None;
    }
    let line = |line| match line {
        GridLine::Auto => "auto".into(),
        GridLine::Line(value) => value.to_string(),
        GridLine::Span(value) => format!("span {value}"),
    };
    Some(format!("{} / {}", line(axis.start), line(axis.end)))
}

fn overflow(value: crate::style::Overflow) -> Option<&'static str> {
    use crate::style::Overflow::*;
    Some(match value {
        Default => return None,
        Visible => "visible",
        Hidden => "hidden",
        Clip => "clip",
        Auto => "auto",
        Scroll => "scroll",
    })
}

pub(super) fn fit(value: ImageFit) -> &'static str {
    match value {
        ImageFit::Contain => "contain",
        ImageFit::Cover => "cover",
        ImageFit::Stretch => "fill",
        ImageFit::None => "none",
        ImageFit::ScaleDown => "scale-down",
    }
}

fn box_shadow(style: &Style) -> Option<String> {
    let extra = style.utility;
    let mut effects = Vec::new();
    if extra.ring_width > 0.0 {
        let inset = if extra.ring_inset { "inset " } else { "" };
        if extra.ring_offset > 0.0 {
            let paint = color(extra.ring_offset_color.unwrap_or(Color::WHITE));
            effects.push(format!("{inset}0 0 0 {}px {paint}", extra.ring_offset));
        }
        let paint = color(extra.ring_color.unwrap_or(style.foreground));
        effects.push(format!(
            "{inset}0 0 0 {}px {paint}",
            extra.ring_width + extra.ring_offset
        ));
    }
    for &layer in extra.shadows() {
        let inset = if extra.shadow == 8 { "inset " } else { "" };
        let paint = color(extra.tint_shadow(layer));
        effects.push(format!(
            "{inset}0 {}px {}px {}px {paint}",
            layer.y, layer.blur, layer.spread
        ));
    }
    (!effects.is_empty()).then(|| effects.join(","))
}

pub(super) fn style_properties(node: &Node, style: &Style) -> BTreeMap<&'static str, String> {
    let mut css = BTreeMap::new();
    if node.kind == NodeKind::WebView {
        css.insert("display", "block".into());
        css.insert("border", "0".into());
        css.insert("width", "100%".into());
    }
    if let Some([column, row, across, down]) = node.grid_cell {
        css.insert(
            "grid-column",
            format!("{} / span {across}", u32::from(column) + 1),
        );
        css.insert("grid-row", format!("{} / span {down}", u32::from(row) + 1));
    } else {
        if let Some(column) = grid_axis(style.utility.column) {
            css.insert("grid-column", column);
        }
        if let Some(row) = grid_axis(style.utility.row) {
            css.insert("grid-row", row);
        }
    }
    if style.utility.inline_container {
        css.insert("container-type", "inline-size".into());
    }
    if node.kind == NodeKind::Text {
        let align = match node.text_align {
            crate::TextAlign::Start => "start",
            crate::TextAlign::Center => "center",
            crate::TextAlign::End => "end",
            crate::TextAlign::Left => "left",
            crate::TextAlign::Right => "right",
        };
        css.insert("text-align", align.into());
        if let Some(height) = node.line_height {
            css.insert("line-height", format!("{height}px"));
        }
    }
    if let Some(cursor) = style.cursor.or_else(|| node.default_cursor()) {
        css.insert("cursor", cursor.css().into());
    }
    if node.kind == NodeKind::Icon {
        css.insert("display", "inline-flex".into());
        css.insert("align-items", "center".into());
        css.insert("justify-content", "center".into());
        css.insert("line-height", "1".into());
    }
    if node.semantic == Semantic::TemporalInput {
        css.insert("line-height", "1.32".into());
    }
    if input::captures(node) && node.gestures != crate::Gesture::HOVER {
        let horizontal = node.gesture_config.is_some_and(|config| {
            config.pan_activation_x.is_some()
                && config.pan_activation_y.is_none()
                && config.pan_failure_y.is_some()
        });
        css.insert(
            "touch-action",
            if horizontal { "pan-y" } else { "none" }.into(),
        );
        css.insert("user-select", "none".into());
    }
    if matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows) {
        css.insert("overflow-anchor", "none".into());
    }
    if node.drawing.is_some() {
        css.insert("display", "block".into());
        css.insert("max-width", "100%".into());
        css.insert("touch-action", "pan-y".into());
    }
    if matches!(node.semantic, Semantic::TableBody | Semantic::TableHeader) {
        css.insert("scrollbar-gutter", "stable".into());
        if node.semantic == Semantic::TableHeader {
            css.insert("overflow-y", "hidden".into());
        }
    }
    let flow = matches!(
        node.kind,
        NodeKind::Container
            | NodeKind::Stack
            | NodeKind::ScrollView
            | NodeKind::VirtualRows
            | NodeKind::FlashList
            | NodeKind::GestureDetector
            | NodeKind::Pressable
    );
    if flow && node.semantic != Semantic::Status {
        let display = match (style.layout, node.kind) {
            (_, NodeKind::Stack) => "grid",
            (Layout::Grid, _) => "grid",
            (_, NodeKind::Pressable) => "inline-flex",
            _ => "flex",
        };
        css.insert("display", display.into());
        css.insert(
            "flex-direction",
            match style.direction {
                Direction::Row => "row",
                Direction::RowReverse => "row-reverse",
                Direction::Column => "column",
                Direction::ColumnReverse => "column-reverse",
            }
            .into(),
        );
        css.insert(
            "flex-wrap",
            match style.flex_wrap {
                FlexWrap::NoWrap => "nowrap",
                FlexWrap::Wrap => "wrap",
                FlexWrap::WrapReverse => "wrap-reverse",
            }
            .into(),
        );
        let justify = match (node.keyboard, style.justify) {
            (Some(crate::widgets::keyboard::KeyboardLayout::Chat(_)), crate::Distribution::End) => {
                "safe flex-end"
            }
            _ => distribution(style.justify),
        };
        css.insert("justify-content", justify.into());
        css.insert("align-items", alignment(style.align).into());
        css.insert("align-content", distribution(style.align_content).into());
        css.insert("justify-items", alignment(style.justify_items).into());
        if node.kind == NodeKind::Stack {
            css.insert("grid-template-columns", "minmax(0,1fr)".into());
            css.insert("grid-template-rows", "minmax(0,1fr)".into());
        } else if style.layout == Layout::Grid {
            css.insert(
                "grid-template-columns",
                if style.utility.grid_columns_none {
                    "none".into()
                } else {
                    grid_tracks(style.grid_columns, &node.tracks, "minmax(0,1fr)")
                },
            );
            css.insert(
                "grid-template-rows",
                if style.utility.grid_rows_none {
                    "none".into()
                } else {
                    grid_tracks(style.grid_rows, &node.row_tracks, "none")
                },
            );
        }
    }
    if node.scrollbar == crate::ScrollbarVisibility::Always
        && matches!(
            node.kind,
            NodeKind::ScrollView | NodeKind::VirtualRows | NodeKind::FlashList
        )
    {
        let horizontal =
            node.kind == NodeKind::ScrollView && style.direction.axis() == crate::Axis::Horizontal;
        css.insert(
            "overflow-x",
            if horizontal { "scroll" } else { "hidden" }.into(),
        );
        css.insert(
            "overflow-y",
            if horizontal { "hidden" } else { "scroll" }.into(),
        );
        css.insert("scrollbar-gutter", "stable".into());
        let tint = ColorRole::Text.resolve(style.theme.unwrap_or_default());
        css.insert("--ff-scrollbar-thumb", color(tint.with_alpha(105)));
        css.insert("--ff-scrollbar-track", color(tint.with_alpha(22)));
    } else if node.semantic == Semantic::TabList && node.kind == NodeKind::ScrollView {
        css.insert("overflow-x", "auto".into());
        css.insert("overflow-y", "hidden".into());
    } else if matches!(
        node.kind,
        NodeKind::ScrollView | NodeKind::VirtualRows | NodeKind::FlashList
    ) {
        css.insert("overflow", "auto".into());
    } else if node.clip_contents {
        css.insert("overflow", "clip".into());
    }
    if let Some(fraction) = style.collapse {
        css.insert("display", "grid".into());
        css.insert("grid-template-rows", format!("{fraction}fr"));
    }
    if matches!(node.semantic, Semantic::TabPanel { .. }) && node.inert {
        css.insert("display", "none".into());
    }
    css.insert(
        "width",
        style
            .width
            .map_or_else(|| "auto".into(), |value| format!("{value}px")),
    );
    css.insert(
        "height",
        style
            .height
            .map_or_else(|| "auto".into(), |value| format!("{value}px")),
    );
    if let Some(drawing) = &node.drawing
        && style.height == Some(drawing.size().height)
    {
        css.insert("height", "auto".into());
    }
    if node.kind == NodeKind::Pressable && style.height.is_some() {
        css.insert("min-height", "0".into());
    }
    css.insert("flex-grow", style.flex.to_string());
    css.insert("flex-shrink", style.shrink.to_string());
    css.insert(
        "flex-basis",
        match style.basis {
            Basis::Auto => "auto".into(),
            Basis::Pixels(value) => format!("{value}px"),
            Basis::Percent(value) => format!("{value}%"),
        },
    );
    if style.shrink > 0.0 {
        css.insert("min-height", "0".into());
        css.insert("min-width", "0".into());
    }
    if node.kind == NodeKind::Pressable && style.height.is_some() {
        css.insert("min-height", "0".into());
    }
    css.insert(
        "align-self",
        style.align_self.map_or("auto", alignment).into(),
    );
    css.insert(
        "justify-self",
        style.justify_self.map_or("auto", alignment).into(),
    );
    css.insert(
        "gap",
        format!("{}px {}px", style.row_gap(), style.column_gap()),
    );
    let border = style.frame_color();
    let border_width = style
        .utility
        .border_width
        .unwrap_or(if border.a == 0 { 0.0 } else { 1.0 });
    let joined = node.joined_group();
    let mut pad = style.padding;
    if style.utility.border_width.is_none()
        && (joined
            || node.selection_strip()
            || matches!(node.semantic, Semantic::DisclosureFrame { .. }))
    {
        // The browser already reserves space for the border drawn inside the native frame.
        (pad.top, pad.right, pad.bottom, pad.left) = (
            (pad.top - border_width).max(0.0),
            (pad.right - border_width).max(0.0),
            (pad.bottom - border_width).max(0.0),
            (pad.left - border_width).max(0.0),
        );
    }
    if matches!(
        node.kind,
        NodeKind::ScrollView | NodeKind::FlashList | NodeKind::VirtualRows
    ) {
        pad.top += node.content_padding.top;
        pad.right += node.content_padding.right;
        pad.bottom += node.content_padding.bottom;
        pad.left += node.content_padding.left;
    }
    css.insert(
        "padding",
        format!(
            "{}px {}px {}px {}px",
            pad.top, pad.right, pad.bottom, pad.left
        ),
    );
    if matches!(
        node.keyboard,
        Some(crate::widgets::keyboard::KeyboardLayout::Dock(_))
    ) {
        css.insert("min-height", "0".into());
        css.insert(
            "padding-bottom",
            format!("calc({}px + var(--ff-keyboard-lift,0px))", pad.bottom),
        );
    }
    css.insert("color", color(style.foreground));
    css.insert("background-color", color(style.background));
    if let Some(gradient) = node.gradient.as_deref() {
        scroll_edges::gradient(gradient, &mut css);
    }
    if let Some(material) = node
        .shader
        .as_deref()
        .filter(|material| material.effect != crate::shader::Effect::Dust)
    {
        let [start, mid, end] = crate::render::paint::shader::fallback_stops(*material);
        let mut background = if material.effect == crate::shader::Effect::Glow {
            let peak = (f32::from(start.color.a) * material.strength).clamp(0.0, 255.0);
            let glow = |strength| color(start.color.with_alpha((peak * strength) as u8));
            format!(
                "radial-gradient(ellipse closest-side,{},{} 45%,{} 72%,transparent)",
                glow(1.0),
                glow(0.36),
                glow(0.05)
            )
        } else {
            format!(
                "linear-gradient(to bottom right,{},{} 45%,{})",
                color(start.color),
                color(mid.color),
                color(end.color)
            )
        };
        if let Some(gradient) = css.get("background-image") {
            background.push(',');
            background.push_str(gradient);
        }
        css.insert("background-image", background);
        css.insert("background-clip", "padding-box".into());
    }
    css.insert("border-color", color(border));
    css.insert("border-width", format!("{border_width}px"));
    if style.utility.border_width.is_some() {
        css.insert("border-style", "solid".into());
        css.insert("box-sizing", "border-box".into());
    }
    if let Some(effects) = box_shadow(style) {
        css.insert("box-shadow", effects);
    }
    if style.height.is_none()
        && let Some(growth) = node.text_area_growth
    {
        let row = crate::layout::text_row_height(style.font_size);
        let insets = pad.y() + 2.0 * border_width;
        let minimum = growth.minimum(row, insets);
        let maximum = growth.cap(row * f32::from(growth.max_rows) + insets);
        css.insert("field-sizing", "content".into());
        css.insert("resize", "none".into());
        css.insert("overflow-y", "auto".into());
        css.insert("box-sizing", "border-box".into());
        css.insert("line-height", format!("{row}px"));
        css.insert("min-height", format!("{minimum}px"));
        css.insert("max-height", format!("{maximum}px"));
        css.insert("--ff-editor-min-height", format!("{minimum}px"));
        if style.width.is_none() {
            css.insert("width", "100%".into());
        }
    }
    css.insert("border-radius", format!("{}px", style.radius));
    if joined {
        css.insert(
            "--ff-joined-radius",
            format!("{}px", (style.radius - border_width).max(0.0)),
        );
    }
    css.insert("font-size", format!("{}px", style.font_size));
    css.insert("font-weight", if style.bold { "650" } else { "400" }.into());
    if !style.font.is_empty() {
        let mut name = String::from("\"");
        for ch in style.font.chars() {
            if ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '-' | '_') {
                name.push(ch);
            } else {
                write!(name, "\\{:x} ", u32::from(ch)).unwrap();
            }
        }
        name.push_str("\",system-ui,sans-serif");
        css.insert("font-family", name);
    }
    if style.wrap {
        css.insert("overflow-wrap", "anywhere".into());
    }
    if node.motion.is_some()
        || node.entering.is_some()
        || node.exiting.is_some()
        || node.layout_motion.is_some()
    {
        css.insert("--ff-motion-alpha", style.opacity.to_string());
        css.insert("--ff-motion-x", format!("{}px", style.translation.x));
        css.insert("--ff-motion-y", format!("{}px", style.translation.y));
        css.insert("opacity", "var(--ff-motion-alpha)".into());
        css.insert(
            "transform",
            "translate(var(--ff-motion-x),var(--ff-motion-y))".into(),
        );
    } else {
        css.insert("opacity", style.opacity.to_string());
        if style.translation.x != 0.0 || style.translation.y != 0.0 {
            css.insert(
                "transform",
                format!(
                    "translate({}px,{}px)",
                    style.translation.x, style.translation.y
                ),
            );
        }
    }
    if style.blur > 0.0 && !style.blur_fade {
        css.insert("backdrop-filter", format!("blur({}px)", style.blur));
    }
    if !style.transitions.is_empty() {
        css.insert(
            "transition",
            style
                .transitions
                .iter()
                .filter_map(|transition| {
                    let name = match transition.property {
                        Animate::Width => "width",
                        Animate::Height => "height",
                        Animate::Opacity => "opacity",
                        Animate::TranslateX | Animate::TranslateY => "transform",
                        Animate::Background => "background-color",
                        Animate::Foreground => "color",
                        Animate::Collapse => "grid-template-rows",
                        Animate::Progress => return None,
                    };
                    Some(format!(
                        "{name} {}ms {}",
                        transition.milliseconds,
                        easing(transition.easing)
                    ))
                })
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    if node.kind == NodeKind::Image {
        css.insert(
            "object-fit",
            fit(style.utility.object_fit.unwrap_or(node.fit)).into(),
        );
    }
    for (name, value) in [
        ("overflow-x", style.utility.overflow_x),
        ("overflow-y", style.utility.overflow_y),
    ] {
        if let Some(value) = overflow(value) {
            css.insert(name, value.into());
        }
    }
    css
}

pub(super) fn easing(easing: Easing) -> &'static str {
    match easing {
        Easing::Linear => "linear",
        Easing::EaseOut => "cubic-bezier(0.333333,1,0.666667,1)",
        Easing::EaseInOut => "cubic-bezier(0.333333,0,0.666667,1)",
        Easing::EaseIn => "cubic-bezier(0.333333,0,0.666667,0)",
        Easing::QuadraticIn => "cubic-bezier(0.333333,0,0.666667,0.333333)",
        Easing::QuadraticOut => "cubic-bezier(0.333333,0.666667,0.666667,1)",
        Easing::QuadraticInOut => "cubic-bezier(0.5,0,0.5,1)",
        Easing::SineInOut => "cubic-bezier(0.37,0,0.63,1)",
        Easing::BackOut => "cubic-bezier(0.333333,1.567193,0.666667,1)",
    }
}

pub(super) fn color(value: Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        value.r, value.g, value.b, value.a
    )
}
