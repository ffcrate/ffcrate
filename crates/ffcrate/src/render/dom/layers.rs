use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use crate::{
    Node, Theme,
    widgets::layers::{Entry, LayerKind, LayerScope, LayerTree},
};

use super::{Element, project};

pub(super) fn project_frame(
    node: &Node,
    scroll: &BTreeMap<u64, (f32, f32)>,
    css: &mut String,
) -> Element {
    css.push_str(STYLES);
    let mut layers = Vec::new();
    let mut body = if LayerTree::has_layers(node) {
        let tree = LayerTree::split(node);
        let mut foreground = LayerScope::default();
        for entry in &tree.entries {
            foreground.consider(entry.layer, entry.scope);
        }
        let visible = tree
            .entries
            .iter()
            .filter(|entry| !entry.covered_by_modal(foreground.modal));
        layers.extend(visible.clone().map(|entry| {
            let mut layer = project_layer(entry, css, scroll);
            if entry.scope.hover != foreground.hover {
                layer.attrs.insert("data-ff-hover-blocked", String::new());
            }
            layer
        }));
        let mut body = project(&tree.body, "r".into(), Theme::Dark, css, scroll);
        for entry in visible {
            annotate_trigger(&mut body, entry);
            for layer in &mut layers {
                annotate_trigger(layer, entry);
            }
        }
        if foreground.modal.is_some() {
            body.attrs.insert("inert", String::new());
        }
        if foreground.hover != 0 {
            body.attrs.insert("data-ff-hover-blocked", String::new());
        }
        body
    } else {
        project(node, "r".into(), Theme::Dark, css, scroll)
    };
    body.attrs.insert("data-ff-surface", String::new());
    let mut attrs = BTreeMap::from([("style", "display:contents".into())]);
    if let Some(theme) = body.attrs.get("data-ff-theme") {
        attrs.insert("data-ff-theme", theme.clone());
    }
    let host = Element {
        id: "layer-host".into(),
        tag: "div",
        attrs: BTreeMap::from([("data-ff-layer-host", String::new())]),
        text: String::new(),
        children: layers,
    };
    Element {
        id: "ff-view".into(),
        tag: "div",
        attrs,
        text: String::new(),
        children: vec![body, host],
    }
}

fn project_layer(entry: &Entry, css: &mut String, scroll: &BTreeMap<u64, (f32, f32)>) -> Element {
    let layer = entry.layer;
    let key = entry.node.global.map_or(entry.node.key, |id| id.key());
    let id = format!("layer-{key:x}");
    let kind = match layer.kind {
        LayerKind::Portal => "portal",
        LayerKind::Popup => "popup",
        LayerKind::Popover => "popover",
        LayerKind::Dialog => "dialog",
        LayerKind::Tooltip => "tooltip",
        LayerKind::Toast => "toast",
    };
    let mut attrs = BTreeMap::from([
        ("data-ff-layer", kind.into()),
        ("data-ff-layer-key", entry.node.key.to_string()),
        ("data-ff-placement", (layer.placement as u8).to_string()),
    ]);
    if layer.anchor != 0 {
        attrs.insert("data-ff-anchor", layer.anchor.to_string());
    }
    if layer.placement == crate::Placement::Fill {
        attrs.insert("data-ff-layer-fill", String::new());
    }
    if layer.placement == crate::Placement::BottomDock {
        attrs.insert("data-ff-layer-dock", String::new());
    }
    if layer.kind == LayerKind::Tooltip {
        attrs.insert(
            "data-ff-tooltip-delay-ms",
            layer.tooltip_delay_ms.to_string(),
        );
        if layer.tooltip_hover_only {
            attrs.insert("data-ff-tooltip-hover-only", String::new());
        }
        if layer.tooltip_interactive {
            attrs.insert("data-ff-tooltip-interactive", String::new());
        }
    }
    if layer.dismiss != 0 {
        attrs.insert("data-ff-dismiss", layer.dismiss.to_string());
    }
    if layer.outside {
        attrs.insert("data-ff-outside", String::new());
    }
    if layer.outside_passthrough {
        attrs.insert("data-ff-outside-passthrough", String::new());
    }
    let mut panel = project(&entry.node, format!("{id}.panel"), Theme::Dark, css, scroll);
    panel.attrs.insert("data-ff-layer-panel", String::new());
    let reference = format!("ff-{id}");
    if panel.attrs.contains_key("id") {
        attrs.insert("id", reference);
    } else {
        panel.attrs.insert("id", reference);
    }
    match layer.kind {
        LayerKind::Dialog | LayerKind::Popover => {
            panel.attrs.insert("role", "dialog".into());
            if layer.kind == LayerKind::Dialog {
                panel.attrs.insert("aria-modal", "true".into());
                panel.attrs.insert("tabindex", "-1".into());
            }
        }
        LayerKind::Tooltip if layer.tooltip_interactive => {
            panel.attrs.insert("role", "dialog".into());
        }
        LayerKind::Tooltip => {
            panel.attrs.insert("role", "tooltip".into());
        }
        LayerKind::Toast => {
            panel.attrs.insert("role", "region".into());
        }
        LayerKind::Popup | LayerKind::Portal => {}
    }
    Element {
        id,
        tag: "div",
        attrs,
        text: String::new(),
        children: vec![panel],
    }
}

fn annotate_trigger(node: &mut Element, entry: &Entry) {
    if entry.layer.anchor != 0
        && node
            .attrs
            .get("data-ff-key")
            .and_then(|value| value.parse::<u64>().ok())
            == Some(entry.layer.anchor)
    {
        let key = entry.node.global.map_or(entry.node.key, |id| id.key());
        let target = format!("ff-layer-{key:x}");
        if entry.layer.tooltip_interactive {
            node.attrs.insert("aria-haspopup", "dialog".into());
        } else if entry.layer.kind == LayerKind::Tooltip {
            node.attrs
                .entry("aria-describedby")
                .and_modify(|value| {
                    value.push(' ');
                    value.push_str(&target);
                })
                .or_insert(target);
        } else {
            node.attrs.entry("aria-controls").or_insert(target);
        }
        return;
    }
    for child in &mut node.children {
        annotate_trigger(child, entry);
    }
}

const STYLES: &str = r#"
[data-ff-layer-host]{position:fixed;inset:0;z-index:80;pointer-events:none}
[data-ff-layer]{position:absolute;inset:0;pointer-events:none}
[data-ff-layer="dialog"]{pointer-events:auto;background:rgba(12,18,28,.52)}
[data-ff-layer-panel]{position:absolute;left:var(--ff-layer-x,50%);top:var(--ff-layer-y,50%);
  max-width:calc(100% - 16px);max-height:calc(100% - 16px);pointer-events:auto;overflow:auto}
[data-ff-layer]:not([data-ff-positioned]):not([data-ff-anchor])>[data-ff-layer-panel]{translate:-50% -50%}
[data-ff-layer][data-ff-layer-fill]>[data-ff-layer-panel]{inset:0;translate:none;width:100%;height:100%;max-width:none;max-height:none;overflow:hidden}
[data-ff-layer][data-ff-layer-dock]>[data-ff-layer-panel]{left:50%;top:auto;bottom:var(--ff-layer-bottom,0px);translate:-50% 0;max-width:100%;max-height:var(--ff-layer-height,100%);overflow:hidden}
[data-ff-layer][data-ff-anchor]:not([data-ff-positioned])>[data-ff-layer-panel]{visibility:hidden;pointer-events:none}
[data-ff-layer="toast"]>[data-ff-layer-panel]{pointer-events:none;overflow:visible}
[data-ff-layer="toast"] [data-ff-toast-card]{pointer-events:auto;touch-action:pan-y;position:relative}
[data-ff-layer="toast"] button{pointer-events:auto}
[data-ff-toast-card]{--ff-toast-elapsed:100%}
[data-ff-toast-card][data-ff-toast-ms]{--ff-toast-elapsed:0%}
[data-ff-toast-card]::before{
  content:"";position:absolute;inset:-1px;border-radius:inherit;pointer-events:none;
  background:linear-gradient(var(--ff-toast-tint),var(--ff-toast-tint))
    left top/var(--ff-toast-elapsed) 2px no-repeat;
}
[data-ff-layer="tooltip"]>[data-ff-layer-panel]{pointer-events:none;visibility:hidden}
[data-ff-layer="tooltip"][data-ff-positioned][data-ff-tip-open]>[data-ff-layer-panel]{visibility:visible}
[data-ff-tooltip-interactive][data-ff-positioned][data-ff-tip-open]>[data-ff-layer-panel]{pointer-events:auto}
[data-ff-layer-panel]:focus-visible{outline:2px solid var(--ff-focus,currentColor);outline-offset:2px}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dialog, GlobalId, Popover, Tooltip};

    #[test]
    fn modal_projection_marks_backdrop_hover_and_excludes_its_popover() {
        let view = Node::column()
            .child(
                Node::pressable()
                    .key(1)
                    .classes(crate::classes!("hover:bg-accent")),
            )
            .child(Dialog::new(
                GlobalId::new(2),
                "Calendar",
                Node::label().text("Calendar body"),
            ))
            .child(Popover::new(
                GlobalId::new(3),
                1,
                "Background popover",
                Node::label(),
            ))
            .child(Tooltip::new(GlobalId::new(4), 1, "Background tip"));
        let mut css = String::new();
        let tree = project_frame(&view, &BTreeMap::new(), &mut css);
        let body = &tree.children[0];
        let layers = &tree.children[1].children;
        assert!(body.attrs.contains_key("inert"));
        assert!(body.attrs.contains_key("data-ff-hover-blocked"));
        assert_eq!(layers.len(), 2);
        assert!(!layers[0].attrs.contains_key("data-ff-hover-blocked"));
        assert!(layers[1].attrs.contains_key("data-ff-hover-blocked"));
        assert!(css.contains(":hover:not(:where([data-ff-hover-blocked],"));
    }
}
