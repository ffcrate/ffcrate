use crate::{Color, ImageFit, When};

/// Width rules use logical pixels. Both upper bounds are exclusive.
/// A container query only matches inside a marked inline-size container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) viewport_min: u32,
    pub(crate) viewport_max: u32,
    pub(crate) container_min: u32,
    pub(crate) container_max: u32,
}

impl Query {
    pub(crate) const ANY: Self = Self {
        viewport_min: 0,
        viewport_max: 0,
        container_min: 0,
        container_max: 0,
    };

    pub(crate) fn viewport(self) -> bool {
        self.viewport_min != 0 || self.viewport_max != 0
    }

    pub(crate) fn container(self) -> bool {
        self.container_min != 0 || self.container_max != 0
    }

    pub(crate) fn matches(self, viewport: f32, container: Option<f32>) -> bool {
        let in_range =
            |width: f32, min, max| width >= min as f32 && (max == 0 || width < max as f32);
        in_range(viewport, self.viewport_min, self.viewport_max)
            && (!self.container()
                || container
                    .is_some_and(|width| in_range(width, self.container_min, self.container_max)))
    }

    pub(crate) fn priority(self, when: When) -> (bool, bool, bool, u32, u32, u32, u32) {
        (
            self.container(),
            self.viewport(),
            when != When::ALWAYS,
            u32::MAX - self.viewport_max,
            self.viewport_min,
            u32::MAX - self.container_max,
            self.container_min,
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Overflow {
    #[default]
    Default,
    Visible,
    Hidden,
    Clip,
    Auto,
    Scroll,
}

impl Overflow {
    pub(crate) const fn from_rule(value: f32) -> Self {
        match value as u8 {
            1 => Self::Visible,
            2 => Self::Hidden,
            3 => Self::Clip,
            4 => Self::Auto,
            5 => Self::Scroll,
            _ => Self::Default,
        }
    }

    pub(crate) const fn scrolls(self) -> bool {
        matches!(self, Self::Auto | Self::Scroll)
    }

    pub(crate) const fn clips(self) -> bool {
        matches!(self, Self::Hidden | Self::Clip | Self::Auto | Self::Scroll)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum GridLine {
    #[default]
    Auto,
    Line(i16),
    Span(u16),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GridAxis {
    pub(crate) start: GridLine,
    pub(crate) end: GridLine,
}

impl GridAxis {
    pub(crate) const fn span(tracks: u16) -> Self {
        Self {
            start: GridLine::Span(tracks),
            end: GridLine::Span(tracks),
        }
    }

    pub(crate) const FULL: Self = Self {
        start: GridLine::Line(1),
        end: GridLine::Line(-1),
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Utility {
    pub(crate) overflow_x: Overflow,
    pub(crate) overflow_y: Overflow,
    pub(crate) object_fit: Option<ImageFit>,
    pub(crate) column: GridAxis,
    pub(crate) row: GridAxis,
    pub(crate) grid_columns_none: bool,
    pub(crate) grid_rows_none: bool,
    pub(crate) inline_container: bool,
    pub(crate) border_width: Option<f32>,
    pub(crate) border_color: bool,
    pub(crate) ring_width: f32,
    pub(crate) ring_color: Option<Color>,
    pub(crate) ring_offset: f32,
    pub(crate) ring_offset_color: Option<Color>,
    pub(crate) ring_inset: bool,
    pub(crate) shadow: u8,
    pub(crate) shadow_color: Option<Color>,
}

#[derive(Clone, Copy)]
pub(crate) struct ShadowLayer {
    pub(crate) y: f32,
    pub(crate) blur: f32,
    pub(crate) spread: f32,
    pub(crate) alpha: u8,
}

const fn layer(y: f32, blur: f32, spread: f32, alpha: u8) -> ShadowLayer {
    ShadowLayer {
        y,
        blur,
        spread,
        alpha,
    }
}

impl Utility {
    pub(crate) fn shadows(self) -> &'static [ShadowLayer] {
        const PRESETS: [&[ShadowLayer]; 9] = [
            &[],
            &[layer(1.0, 0.0, 0.0, 13)],
            &[layer(1.0, 2.0, 0.0, 13)],
            &[layer(1.0, 3.0, 0.0, 26), layer(1.0, 2.0, -1.0, 26)],
            &[layer(4.0, 6.0, -1.0, 26), layer(2.0, 4.0, -2.0, 26)],
            &[layer(10.0, 15.0, -3.0, 26), layer(4.0, 6.0, -4.0, 26)],
            &[layer(20.0, 25.0, -5.0, 26), layer(8.0, 10.0, -6.0, 26)],
            &[layer(25.0, 50.0, -12.0, 64)],
            &[layer(2.0, 4.0, 0.0, 13)],
        ];
        PRESETS
            .get(usize::from(self.shadow))
            .copied()
            .unwrap_or(&[])
    }

    pub(crate) fn tint_shadow(self, layer: ShadowLayer) -> Color {
        self.shadow_color
            .unwrap_or(Color::rgba(0, 0, 0, layer.alpha))
    }
}
