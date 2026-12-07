use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::fmt::Write;

use crate::{ColorRole, Node, Theme, widgets::adaptive_layout::RevealSpec};

use super::{Element, color, project};

pub(super) fn attributes(
    attrs: &mut BTreeMap<&'static str, String>,
    inline: &mut String,
    theme: Theme,
    spec: RevealSpec,
) {
    attrs.insert("data-ff-reveal", spec.header.to_string());
    attrs.insert("data-ff-cover", spec.cover.unwrap_or(-1.0).to_string());
    attrs.insert("tabindex", "0".into());
    if spec.snap {
        attrs.insert("data-ff-reveal-snap", String::new());
    }
    write!(
        inline,
        "--ff-reveal-radius:{}px;--ff-reveal-header:{}px;--ff-reveal-surface:{};",
        spec.radius,
        spec.header,
        color(ColorRole::Surface.resolve(theme))
    )
    .unwrap();
    if let Some(cover) = spec.cover {
        write!(inline, "--ff-cover-height:{cover}px;").unwrap();
    }
}

pub(super) fn children(
    node: &Node,
    id: &str,
    theme: Theme,
    css: &mut String,
    scroll: &BTreeMap<u64, (f32, f32)>,
) -> Vec<Element> {
    let mut header = project(&node.children[0], format!("{id}.0"), theme, css, scroll);
    header.attrs.insert("data-ff-reveal-header", String::new());
    let spacer = Element {
        id: format!("{id}.reveal-spacer"),
        tag: "div",
        attrs: BTreeMap::from([
            ("data-ff-reveal-spacer", String::new()),
            ("aria-hidden", "true".into()),
        ]),
        text: String::new(),
        children: Vec::new(),
    };
    let mut sheet = project(&node.children[1], format!("{id}.1"), theme, css, scroll);
    sheet.attrs.insert("data-ff-reveal-sheet", String::new());
    vec![header, spacer, sheet]
}

pub(super) const CSS: &str = r#"
[data-ff-stack]>[data-ff-id]{grid-area:1/1;min-width:0;min-height:0}
[data-ff-reveal]{display:block!important;container-type:inline-size;overflow:auto;pointer-events:none;scrollbar-width:none;overflow-anchor:none}
[data-ff-reveal]::-webkit-scrollbar{display:none}
[data-ff-reveal-header]{isolation:isolate;position:sticky;top:0;z-index:1;height:var(--ff-reveal-header)!important}
[data-ff-reveal-header]::before{position:absolute;inset:0;content:'';z-index:-1;
  background:var(--ff-reveal-surface);opacity:var(--ff-reveal-progress,0);pointer-events:none}
[data-ff-reveal-header] :is(button,input,textarea,a[href],[data-ff-gestures]){pointer-events:auto}
[data-ff-reveal-spacer]{--ff-cover-fallback:min(54.054cqw,62%);height:var(--ff-reveal-travel,
  clamp(0px,calc(var(--ff-cover-height,var(--ff-cover-fallback)) - var(--ff-reveal-header)),
    max(0px,calc(100% - var(--ff-reveal-header) - 48px))));pointer-events:none}
@container (min-width:600px){[data-ff-reveal-spacer]{--ff-cover-fallback:min(54.054cqw,44%)}}
[data-ff-reveal-sheet]{min-height:calc(100% - var(--ff-reveal-header));overflow:hidden;pointer-events:auto;
  border-radius:calc(var(--ff-reveal-radius) * (1 - var(--ff-reveal-progress,0))) calc(var(--ff-reveal-radius) * (1 - var(--ff-reveal-progress,0))) 0 0!important;
  background:var(--ff-reveal-surface)!important}
[data-ff-reveal-snap]{scroll-snap-type:y mandatory;scroll-padding-top:var(--ff-reveal-header)}
[data-ff-reveal-snap]>:is([data-ff-reveal-spacer],[data-ff-reveal-sheet]){scroll-snap-align:start}
"#;
