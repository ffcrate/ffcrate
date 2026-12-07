use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
use core::fmt::Write;

use crate::{Axis, LinearGradient, Node, NodeKind, Theme};

use super::{Element, color};

pub(super) const CSS: &str = r#"
:where([data-ff-scroll-edge]){position:relative;isolation:isolate}
[data-ff-scroll-edge-overlay]{position:absolute;top:0;left:0;width:0;height:0;z-index:2;
  pointer-events:none;contain:strict;overflow:clip}
[data-ff-scroll-edge-overlay]::before,[data-ff-scroll-edge-overlay]::after{
  content:"";position:absolute;pointer-events:none}
[data-ff-scroll-edge-overlay]::before{opacity:var(--ff-edge-near-opacity,0)}
[data-ff-scroll-edge-overlay]::after{opacity:var(--ff-edge-far-opacity,0)}
[data-ff-scroll-edge="vertical"]>[data-ff-scroll-edge-overlay]::before{
  inset:0 0 auto;height:var(--ff-edge-near-size);background:linear-gradient(to bottom,var(--ff-edge-color),transparent)}
[data-ff-scroll-edge="vertical"]>[data-ff-scroll-edge-overlay]::after{
  inset:auto 0 0;height:var(--ff-edge-far-size);background:linear-gradient(to top,var(--ff-edge-color),transparent)}
[data-ff-scroll-edge="horizontal"]>[data-ff-scroll-edge-overlay]::before{
  inset:0 auto 0 0;width:var(--ff-edge-near-size);background:linear-gradient(to right,var(--ff-edge-color),transparent)}
[data-ff-scroll-edge="horizontal"]>[data-ff-scroll-edge-overlay]::after{
  inset:0 0 0 auto;width:var(--ff-edge-far-size);background:linear-gradient(to left,var(--ff-edge-color),transparent)}
"#;

pub(super) fn overlay(
    node: &Node,
    id: &str,
    theme: Theme,
    attrs: &mut BTreeMap<&'static str, String>,
) -> Option<Element> {
    let fade = node
        .scroll_edge_fade
        .filter(|fade| fade.start > 0.0 || fade.end > 0.0)?;
    let axis = match node.kind {
        NodeKind::ScrollView => node.style.direction.axis(),
        NodeKind::FlashList | NodeKind::VirtualRows => Axis::Vertical,
        _ => return None,
    };
    attrs.insert(
        "data-ff-scroll-edge",
        match axis {
            Axis::Horizontal => "horizontal",
            Axis::Vertical => "vertical",
        }
        .into(),
    );
    let style = attrs.entry("style").or_default();
    write!(
        style,
        "--ff-edge-start:{}px;--ff-edge-end:{}px;--ff-edge-color:{};",
        fade.start,
        fade.end,
        color(fade.color.resolve(theme))
    )
    .unwrap();
    Some(Element {
        id: format!("{id}.edges"),
        tag: "div",
        attrs: BTreeMap::from([
            ("data-ff-scroll-edge-overlay", String::new()),
            ("aria-hidden", "true".into()),
        ]),
        text: String::new(),
        children: Vec::new(),
    })
}

pub(super) fn gradient(gradient: &LinearGradient, css: &mut BTreeMap<&'static str, String>) {
    let Some(last) = gradient.stops.last() else {
        return;
    };
    if gradient.stops.len() == 1 || gradient.start == gradient.end {
        let solid = format!("linear-gradient({0},{0})", color(last.color));
        css.insert("background-image", solid);
        return;
    }
    // Object space keeps arbitrary fractional start and end points on all aspect ratios.
    let mut image = format!(
        "url(\"data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='100%25'%20height='100%25'%3E%3Cdefs%3E%3ClinearGradient%20id='g'%20x1='{}'%20y1='{}'%20x2='{}'%20y2='{}'%3E",
        gradient.start.x, gradient.start.y, gradient.end.x, gradient.end.y
    );
    for stop in &gradient.stops {
        let tint = stop.color;
        write!(
            image,
            "%3Cstop%20offset='{}'%20stop-color='%23{:02x}{:02x}{:02x}'%20stop-opacity='{}'/%3E",
            stop.offset,
            tint.r,
            tint.g,
            tint.b,
            f32::from(tint.a) / 255.0,
        )
        .unwrap();
    }
    image.push_str("%3C/linearGradient%3E%3C/defs%3E%3Crect%20width='100%25'%20height='100%25'%20fill='url(%23g)'/%3E%3C/svg%3E\")");
    css.insert("background-image", image);
    css.insert("background-clip", "padding-box".into());
    css.insert("background-repeat", "no-repeat".into());
    css.insert("background-size", "100% 100%".into());
}
