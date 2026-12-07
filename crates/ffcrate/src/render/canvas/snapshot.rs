use alloc::{boxed::Box, collections::BTreeMap};

use crate::{Affine, Canvas, Node, Pose, Rect, Theme};

use super::{Ui, visual::Frame};

pub(super) struct Snapshot {
    node: Node,
    ui: Box<Ui>,
}

impl Snapshot {
    pub(super) fn new(mut node: Node, theme: Theme, rtl: bool, custom: bool) -> Self {
        let mut ui = Box::new(Ui::new());
        ui.painting_exit = true;
        ui.right_to_left = rtl;
        if custom {
            node.style.theme = Some(theme);
            ui.visuals.prepare(
                &mut node,
                &mut [],
                Frame {
                    now: 0,
                    width: 0.0,
                    memoize_layout: false,
                    pointer: None,
                    hover_floor: 0,
                    hover_scope: None,
                    focused: None,
                    pressed: None,
                },
                false,
                &BTreeMap::new(),
                None,
            );
        }
        Self { node, ui }
    }

    pub(super) fn paint(&mut self, area: Rect, pose: Pose, canvas: &mut dyn Canvas) {
        let transform = Affine::pose(pose, area);
        let transformed = transform != Affine::IDENTITY && canvas.push_transform(transform);
        let bounds = if transformed {
            area
        } else {
            transform.bounds(area)
        };
        self.ui.paint_exit_snapshot(
            &self.node,
            bounds,
            bounds,
            super::lifecycle::path(&self.node, 1),
            pose.opacity,
            canvas,
        );
        if transformed {
            canvas.pop_transform();
        }
    }
}
