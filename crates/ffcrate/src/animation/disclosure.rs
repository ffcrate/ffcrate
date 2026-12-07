use alloc::collections::BTreeMap;

use crate::{Animate, Node, widgets::layers::Entry};

use super::{Tween, Value};

struct Panel {
    tween: Tween,
    fraction: f32,
}

/// Native disclosure geometry is sampled separately from the retained styled tree.
#[derive(Default)]
pub(crate) struct Disclosures {
    panels: BTreeMap<u64, Panel>,
    generation: u64,
    pub(crate) active: bool,
}

impl Disclosures {
    pub(crate) fn sync(&mut self, root: &Node, layers: &[Entry], now: u64) {
        self.generation = self.generation.wrapping_add(1);
        self.visit(root, now);
        for layer in layers {
            self.visit(&layer.node, now);
        }
        self.panels
            .retain(|_, panel| panel.tween.frame == self.generation);
    }

    fn visit(&mut self, node: &Node, now: u64) {
        if let Some(fraction) = node.style.collapse
            && let Some(&transition) = node
                .style
                .transitions
                .iter()
                .find(|t| t.property == Animate::Collapse)
        {
            let target = Value::Scalar(fraction);
            let panel = self.panels.entry(node.key).or_insert(Panel {
                fraction,
                tween: Tween {
                    from: target,
                    target,
                    start: now,
                    transition,
                    frame: self.generation,
                },
            });
            panel.tween.frame = self.generation;
            panel.tween.retarget(target, transition, now);
        }
        for child in &node.children {
            self.visit(child, now);
        }
        if let Some(document) = &node.document {
            for item in document.items() {
                if let crate::Inline::Widget { node, .. } = item {
                    self.visit(node, now);
                }
            }
        }
    }

    pub(crate) fn sample(&mut self, now: u64, reduced: bool) {
        self.active = false;
        for panel in self.panels.values_mut() {
            if reduced {
                panel.tween.from = panel.tween.target;
            }
            let (value, active) = panel.tween.sample(now);
            if let Value::Scalar(fraction) = value {
                panel.fraction = fraction.clamp(0.0, 1.0);
            }
            self.active |= active;
        }
    }

    pub(crate) fn fraction(&self, key: u64) -> Option<f32> {
        self.panels.get(&key).map(|panel| panel.fraction)
    }
}
