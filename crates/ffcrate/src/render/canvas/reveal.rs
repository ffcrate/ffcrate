use crate::{
    Canvas, ColorRole, Node, Rect, Size, layout,
    widgets::adaptive_layout::{RevealGeometry, RevealSpec},
};

use super::{Ui, child_path};

#[derive(Clone, Copy)]
pub(super) struct Reveal {
    pub(super) geometry: RevealGeometry,
    area: Rect,
    sheet_height: f32,
    radius: f32,
}

impl Reveal {
    pub(super) fn measure(
        node: &Node,
        spec: RevealSpec,
        area: Rect,
        key: u64,
        cache: &mut super::layout_cache::LayoutCache,
        canvas: &mut dyn Canvas,
    ) -> Self {
        let geometry = spec.geometry(Size::new(area.width, area.height));
        let sheet = &node.children[1];
        let natural = cache.content_size(
            key,
            sheet,
            Size::new(area.width, layout::UNBOUNDED),
            canvas,
            |layout, available| layout.measure(sheet, available),
        );
        Self {
            geometry,
            area,
            sheet_height: natural.height.max(geometry.viewport),
            radius: spec.radius,
        }
    }

    pub(super) fn length(self) -> f32 {
        self.geometry.header + self.geometry.travel + self.sheet_height
    }

    pub(super) fn panel_bounds(self, offset: f32) -> Rect {
        let top = self.geometry.header + (self.geometry.travel - offset).max(0.0);
        Rect::new(
            self.area.x,
            self.area.y + top,
            self.area.width,
            (self.area.height - top).max(0.0),
        )
    }
}

impl Ui {
    pub(super) fn paint_reveal(
        &mut self,
        node: &Node,
        reveal: Reveal,
        path: u64,
        scroll: Option<u64>,
        (offset, amount): (f32, f32),
        canvas: &mut dyn Canvas,
    ) {
        let progress = reveal.geometry.progress(offset);
        let surface = ColorRole::Surface.resolve(node.style.theme.unwrap_or_default());
        let panel = reveal.panel_bounds(amount);
        // Extend the rounded rectangle below the visible edge for square bottom corners.
        let radius = (1.0 - progress) * reveal.radius;
        let silhouette = Rect::new(panel.x, panel.y, panel.width, panel.height + radius);
        if panel.visible() {
            canvas.fill(silhouette, surface, radius);
            canvas.push_rounded_clip(silhouette, radius);
            let body = Rect::new(
                panel.x,
                panel.y - (amount - reveal.geometry.travel).max(0.0),
                panel.width,
                reveal.sheet_height,
            );
            self.paint_node(
                &node.children[1],
                body,
                self.scrollport.intersection(panel),
                child_path(path, 1),
                scroll,
                canvas,
            );
            canvas.pop_clip();
        }
        let header = Rect::new(
            reveal.area.x,
            reveal.area.y,
            reveal.area.width,
            reveal.geometry.header,
        );
        if header.visible() {
            canvas.fill(
                header,
                surface.with_alpha((f32::from(surface.a) * progress) as u8),
                0.0,
            );
            self.paint_node(
                &node.children[0],
                header,
                self.scrollport.intersection(header),
                child_path(path, 0),
                scroll,
                canvas,
            );
        }
    }
}
