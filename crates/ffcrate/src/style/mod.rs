pub(crate) mod appearance;

mod node;
mod utility;

use crate::{Color, Palette};
pub(crate) use node::Style;
pub(crate) use utility::{GridAxis, GridLine, Overflow, Query, Utility};

/// Pointer shape over a component on desktop and the web.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Cursor {
    Auto,
    #[default]
    Default,
    Pointer,
    Text,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    ResizeHorizontal,
    ResizeVertical,
}

impl Cursor {
    fn from_rule(number: f32) -> Self {
        [
            Self::Auto,
            Self::Default,
            Self::Pointer,
            Self::Text,
            Self::Crosshair,
            Self::Move,
            Self::Grab,
            Self::Grabbing,
            Self::NotAllowed,
            Self::ResizeHorizontal,
            Self::ResizeVertical,
        ]
        .get(number as usize)
        .copied()
        .unwrap_or_default()
    }

    #[cfg(feature = "web")]
    pub(crate) const fn css(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Default => "default",
            Self::Pointer => "pointer",
            Self::Text => "text",
            Self::Crosshair => "crosshair",
            Self::Move => "move",
            Self::Grab => "grab",
            Self::Grabbing => "grabbing",
            Self::NotAllowed => "not-allowed",
            Self::ResizeHorizontal => "ew-resize",
            Self::ResizeVertical => "ns-resize",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub const fn palette(self) -> Palette {
        match self {
            Self::Dark => Palette::DARK,
            Self::Light => Palette::LIGHT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hue {
    Slate,
    Gray,
    Zinc,
    Neutral,
    Stone,
    Red,
    Orange,
    Amber,
    Yellow,
    Lime,
    Green,
    Emerald,
    Teal,
    Cyan,
    Sky,
    Blue,
    Indigo,
    Violet,
    Purple,
    Fuchsia,
    Pink,
    Rose,
    Graphite,
    Steel,
    Copper,
}

impl Hue {
    pub const ALL: [Self; 25] = [
        Self::Slate,
        Self::Gray,
        Self::Zinc,
        Self::Neutral,
        Self::Stone,
        Self::Red,
        Self::Orange,
        Self::Amber,
        Self::Yellow,
        Self::Lime,
        Self::Green,
        Self::Emerald,
        Self::Teal,
        Self::Cyan,
        Self::Sky,
        Self::Blue,
        Self::Indigo,
        Self::Violet,
        Self::Purple,
        Self::Fuchsia,
        Self::Pink,
        Self::Rose,
        Self::Graphite,
        Self::Steel,
        Self::Copper,
    ];
    pub const BRAND: [Self; 3] = [Self::Graphite, Self::Steel, Self::Copper];
    pub const STEPS: [u16; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];
    const NEUTRAL_STEPS: [u16; 13] = [
        0, 50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950, 1000,
    ];

    /// The published shade numbers for this scale.
    pub const fn steps(self) -> &'static [u16] {
        match self {
            Self::Neutral => &Self::NEUTRAL_STEPS,
            _ => &Self::STEPS,
        }
    }

    pub const fn name(self) -> &'static str {
        [
            "slate", "gray", "zinc", "neutral", "stone", "red", "orange", "amber", "yellow",
            "lime", "green", "emerald", "teal", "cyan", "sky", "blue", "indigo", "violet",
            "purple", "fuchsia", "pink", "rose", "graphite", "steel", "copper",
        ][self as usize]
    }

    /// An sRGB shade from a brand or general-purpose scale.
    pub const fn color(self, step: u16) -> Color {
        match (self, step) {
            (Self::Neutral, 0) => return Color::WHITE,
            (Self::Neutral, 1000) => return Color::BLACK,
            _ => {}
        }
        let anchors = match self {
            Self::Graphite => Some([
                0xf8f9fc, 0xeff2f6, 0xe1e7ef, 0xd1dbe8, 0xaeb9ca, 0x8998ad, 0x46566b, 0x303a49,
                0x222935, 0x171c26, 0x11151c,
            ]),
            Self::Steel => Some([
                0xf3f7fa, 0xe8eef3, 0xd4e0ea, 0xb7c9d9, 0x90adc2, 0x6a8ba3, 0x4a6b84, 0x415e75,
                0x344e64, 0x263b4f, 0x1b2b3a,
            ]),
            Self::Copper => Some([
                0xfff5ee, 0xffe7d8, 0xffb78d, 0xffa36f, 0xf8894e, 0xd76b38, 0xb2542a, 0x884021,
                0x62341f, 0x482e25, 0x33251f,
            ]),
            _ => None,
        };
        if let Some(anchors) = anchors {
            let mut index = 1;
            while index < Self::STEPS.len() - 1 && step > Self::STEPS[index] {
                index += 1;
            }
            let start = Self::STEPS[index - 1];
            let end = Self::STEPS[index];
            return Color::hex(anchors[index - 1]).mix(
                Color::hex(anchors[index]),
                step.saturating_sub(start) as f32 / (end - start) as f32,
            );
        }
        let [soft, vivid, deep] = [
            [0xe9eef4, 0x667891, 0x233146],
            [0xedeff2, 0x737b88, 0x292e39],
            [0xf0eff1, 0x787981, 0x2b2b34],
            [0xf0f0f0, 0x767676, 0x292929],
            [0xf0edea, 0x827970, 0x332c25],
            [0xfce5e3, 0xdb493f, 0x702023],
            [0xffeddf, 0xe87434, 0x783614],
            [0xfff1d9, 0xd58b1a, 0x704113],
            [0xfff5d1, 0xc59d1b, 0x64471a],
            [0xebf6d9, 0x83af38, 0x3a5218],
            [0xe2f4e6, 0x39a564, 0x1b5337],
            [0xdaf3e8, 0x2aa582, 0x124e43],
            [0xd9f4ef, 0x229d94, 0x164b49],
            [0xe0f4f8, 0x329eb8, 0x18485d],
            [0xe2f2fb, 0x3e92c4, 0x1c486c],
            [0xe6effc, 0x4d7ecc, 0x213f79],
            [0xebedfc, 0x676ed0, 0x333877],
            [0xf1eafc, 0x8b65ce, 0x4c3178],
            [0xf5e9fa, 0x9d63c1, 0x58316f],
            [0xfae9f8, 0xb85abb, 0x682964],
            [0xfbe9f2, 0xc95990, 0x6c2c51],
            [0xfce7ec, 0xd45373, 0x752840],
        ][self as usize];
        let (soft, vivid, deep) = (Color::hex(soft), Color::hex(vivid), Color::hex(deep));
        match step {
            0..=50 => soft.mix(Color::WHITE, 0.58),
            51..=500 => soft.mix(vivid, (step as f32 - 100.0) / 400.0),
            501..=900 => vivid.mix(deep, (step - 500) as f32 / 400.0),
            _ => deep.mix(Color::BLACK, 0.36),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorRole {
    Background,
    Sidebar,
    Surface,
    Field,
    Border,
    Text,
    Secondary,
    Muted,
    Accent,
    AccentHover,
    AccentSoft,
    OnAccent,
    Positive,
    Control,
    ControlHover,
    Selection,
    Focus,
    Info,
    Danger,
    PositiveSoft,
    Ripple,
    ProgressStripe,
    Shadow,
    WindowClose,
    WindowMinimize,
    WindowMaximize,
    InspectOutline,
    InspectTint,
}

impl ColorRole {
    pub const ALL: [Self; 28] = [
        Self::Background,
        Self::Sidebar,
        Self::Surface,
        Self::Field,
        Self::Border,
        Self::Text,
        Self::Secondary,
        Self::Muted,
        Self::Accent,
        Self::AccentHover,
        Self::AccentSoft,
        Self::OnAccent,
        Self::Positive,
        Self::Control,
        Self::ControlHover,
        Self::Selection,
        Self::Focus,
        Self::Info,
        Self::Danger,
        Self::PositiveSoft,
        Self::Ripple,
        Self::ProgressStripe,
        Self::Shadow,
        Self::WindowClose,
        Self::WindowMinimize,
        Self::WindowMaximize,
        Self::InspectOutline,
        Self::InspectTint,
    ];

    pub const fn name(self) -> &'static str {
        [
            "canvas",
            "sidebar",
            "surface",
            "field",
            "border",
            "primary",
            "secondary",
            "muted",
            "accent",
            "accent-hover",
            "accent-soft",
            "on-accent",
            "positive",
            "control",
            "control-hover",
            "selection",
            "focus",
            "info",
            "danger",
            "positive-soft",
            "ripple",
            "progress-stripe",
            "shadow",
            "window-close",
            "window-minimize",
            "window-maximize",
            "inspect-outline",
            "inspect-tint",
        ][self as usize]
    }

    /// The palette entry this role uses in the given theme.
    pub const fn shade(self, theme: Theme) -> (Hue, u16) {
        use Hue::{Blue, Copper, Emerald, Graphite, Green, Neutral, Red, Steel, Yellow};
        let (light, dark) = match self {
            Self::Background => ((Graphite, 50), (Graphite, 950)),
            Self::Sidebar => ((Graphite, 100), (Graphite, 900)),
            Self::Surface => ((Neutral, 0), (Graphite, 900)),
            Self::Field => ((Graphite, 100), (Graphite, 950)),
            Self::Border => ((Graphite, 300), (Graphite, 700)),
            Self::Text | Self::Ripple => ((Graphite, 950), (Graphite, 50)),
            Self::Secondary => ((Graphite, 600), (Graphite, 400)),
            Self::Muted => ((Steel, 600), (Graphite, 500)),
            Self::Accent => ((Steel, 700), (Copper, 300)),
            Self::AccentHover => ((Steel, 800), (Copper, 200)),
            Self::AccentSoft => ((Steel, 100), (Copper, 950)),
            Self::OnAccent => ((Neutral, 0), (Copper, 950)),
            Self::Positive => ((Emerald, 800), (Emerald, 300)),
            Self::Control => ((Graphite, 200), (Steel, 950)),
            Self::ControlHover => ((Graphite, 300), (Steel, 900)),
            Self::Selection => ((Steel, 200), (Steel, 900)),
            Self::Focus => ((Steel, 700), (Steel, 400)),
            Self::Info => ((Steel, 800), (Steel, 300)),
            Self::Danger => ((Red, 900), (Red, 300)),
            Self::PositiveSoft => ((Emerald, 100), (Emerald, 950)),
            Self::ProgressStripe => ((Neutral, 0), (Neutral, 0)),
            Self::Shadow => ((Graphite, 950), (Graphite, 950)),
            Self::WindowClose => ((Red, 400), (Red, 400)),
            Self::WindowMinimize => ((Yellow, 400), (Yellow, 400)),
            Self::WindowMaximize => ((Green, 500), (Green, 500)),
            Self::InspectOutline | Self::InspectTint => ((Blue, 700), (Blue, 300)),
        };
        match theme {
            Theme::Light => light,
            Theme::Dark => dark,
        }
    }

    pub const fn resolve(self, theme: Theme) -> Color {
        let (hue, step) = self.shade(theme);
        let color = hue.color(step);
        match self {
            Self::Ripple => color.with_alpha(52),
            Self::ProgressStripe => color.with_alpha(48),
            Self::Shadow => color.with_alpha(96),
            Self::InspectTint => color.with_alpha(44),
            _ => color,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorToken {
    Role(ColorRole),
    Shade(Hue, u16),
    Solid(Color),
}

impl ColorToken {
    pub const fn resolve(self, theme: Theme) -> Color {
        match self {
            Self::Role(role) => role.resolve(theme),
            Self::Shade(hue, step) => hue.color(step),
            Self::Solid(color) => color,
        }
    }
}

/// The property a compiled utility class writes. Padding classes may target either axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    Width,
    Height,
    Flex,
    Gap,
    Padding,
    PaddingX,
    PaddingY,
    Axis,
    Align,
    Background,
    Foreground,
    Border,
    Radius,
    FontSize,
    Bold,
    Opacity,
    GridColumns,
    Ripple,
    Layout,
    FlexWrap,
    Justify,
    AlignContent,
    AlignSelf,
    JustifyItems,
    JustifySelf,
    RowGap,
    ColumnGap,
    Grow,
    Shrink,
    Basis,
    BasisPercent,
    GridRows,
    Cursor,
    PaddingTop,
    PaddingRight,
    PaddingBottom,
    PaddingLeft,
    PaddingStart,
    PaddingEnd,
    GridColumnSpan,
    GridColumnStart,
    GridColumnEnd,
    GridRowSpan,
    GridRowStart,
    GridRowEnd,
    OverflowX,
    OverflowY,
    ObjectFit,
    BorderWidth,
    RingWidth,
    RingColor,
    RingOffsetWidth,
    RingOffsetColor,
    RingInset,
    Shadow,
    ShadowColor,
    Container,
    GridColumnLine,
    GridRowLine,
    OverflowBoth,
}

impl Property {
    pub(crate) const PADDING_BITS: u64 = Self::Padding.bit()
        | Self::PaddingX.bit()
        | Self::PaddingY.bit()
        | Self::PaddingTop.bit()
        | Self::PaddingRight.bit()
        | Self::PaddingBottom.bit()
        | Self::PaddingLeft.bit()
        | Self::PaddingStart.bit()
        | Self::PaddingEnd.bit();
    pub(crate) const BASIS_BITS: u64 = Self::Basis.bit() | Self::BasisPercent.bit();
    pub(crate) const FLEX_BITS: u64 =
        Self::Flex.bit() | Self::Grow.bit() | Self::Shrink.bit() | Self::BASIS_BITS;

    pub(crate) const fn bit(self) -> u64 {
        1 << self as u32
    }

    pub(crate) const fn utility_priority(self) -> u8 {
        match self {
            Self::PaddingX
            | Self::PaddingY
            | Self::OverflowX
            | Self::OverflowY
            | Self::GridColumnStart
            | Self::GridColumnEnd
            | Self::GridRowStart
            | Self::GridRowEnd => 1,
            Self::PaddingStart | Self::PaddingEnd => 2,
            Self::PaddingTop | Self::PaddingRight | Self::PaddingBottom | Self::PaddingLeft => 3,
            _ => 0,
        }
    }
}

/// Conditions for a utility class. Combine theme and interaction conditions with `and`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct When(pub(crate) u8);

impl When {
    pub const ALWAYS: Self = Self(0);
    pub const DARK: Self = Self(1);
    pub const LIGHT: Self = Self(2);
    pub const HOVER: Self = Self(4);
    pub const FOCUS: Self = Self(8);
    pub const PRESSED: Self = Self(16);
    pub const DISABLED: Self = Self(32);

    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub(crate) const fn applies(self, state: Self) -> bool {
        self.0 & state.0 == self.0
    }
}

/// Compiled by `classes!` or the `class` attribute of `view!`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StyleRule {
    pub(crate) when: When,
    pub(crate) query: Query,
    pub(crate) property: Property,
    pub(crate) number: f32,
    pub(crate) color: Option<ColorToken>,
}

impl StyleRule {
    #[doc(hidden)]
    pub const fn number(when: When, property: Property, number: f32) -> Self {
        Self {
            when,
            query: Query::ANY,
            property,
            number,
            color: None,
        }
    }
    #[doc(hidden)]
    pub const fn paint(when: When, property: Property, color: ColorToken) -> Self {
        Self {
            when,
            query: Query::ANY,
            property,
            number: 1.0,
            color: Some(color),
        }
    }

    pub const fn cursor(when: When, cursor: Cursor) -> Self {
        Self::number(when, Property::Cursor, cursor as u8 as f32)
    }

    #[doc(hidden)]
    pub const fn responsive(
        mut self,
        viewport_min: u32,
        viewport_max: u32,
        container_min: u32,
        container_max: u32,
    ) -> Self {
        self.query = Query {
            viewport_min,
            viewport_max,
            container_min,
            container_max,
        };
        self
    }

    #[doc(hidden)]
    pub const fn alpha(mut self, alpha: f32) -> Self {
        self.number = alpha;
        self
    }

    pub(crate) fn apply(&self, style: &mut Style, theme: Theme, right_to_left: bool) {
        use crate::{Direction, Distribution, Edges};
        use Property::*;
        if style.explicit & self.property.bit() != 0 {
            return;
        }
        let n = self.number;
        let paint = || {
            self.color.map(|token| {
                let mut color = token.resolve(theme);
                color.a = (f32::from(color.a) * n.clamp(0.0, 1.0) + 0.5) as u8;
                color
            })
        };
        match self.property {
            Width => style.width = Some(n),
            Height => style.height = Some(n),
            Flex => {
                if style.explicit & Grow.bit() == 0 {
                    style.flex = if n == -1.0 { 1.0 } else { n.max(0.0) };
                }
                if style.explicit & Shrink.bit() == 0 {
                    style.shrink = if n == 0.0 { 0.0 } else { 1.0 };
                }
                if style.explicit & Property::BASIS_BITS == 0 {
                    style.basis = if n > 0.0 {
                        crate::Basis::Pixels(0.0)
                    } else {
                        crate::Basis::Auto
                    };
                }
            }
            Gap => style.gap = n,
            RowGap => style.row_gap = Some(n),
            ColumnGap => style.column_gap = Some(n),
            Grow => style.flex = n,
            Shrink => style.shrink = n,
            Basis => {
                style.basis = if n < 0.0 {
                    crate::Basis::Auto
                } else {
                    crate::Basis::Pixels(n)
                }
            }
            BasisPercent => style.basis = crate::Basis::Percent(n),
            Padding => style.padding = Edges::all(n),
            PaddingX => {
                style.padding.left = n;
                style.padding.right = n;
            }
            PaddingY => {
                style.padding.top = n;
                style.padding.bottom = n;
            }
            PaddingTop => style.padding.top = n,
            PaddingRight => style.padding.right = n,
            PaddingBottom => style.padding.bottom = n,
            PaddingLeft => style.padding.left = n,
            PaddingStart | PaddingEnd => {
                if (self.property == PaddingStart) != right_to_left {
                    style.padding.left = n;
                } else {
                    style.padding.right = n;
                }
            }
            Axis => {
                style.direction = [
                    Direction::Column,
                    Direction::Row,
                    Direction::ColumnReverse,
                    Direction::RowReverse,
                ]
                .get(n as usize)
                .copied()
                .unwrap_or_default();
            }
            Layout => {
                style.layout = if n == 1.0 {
                    crate::Layout::Grid
                } else {
                    crate::Layout::Flex
                }
            }
            FlexWrap => {
                style.flex_wrap = [
                    crate::FlexWrap::NoWrap,
                    crate::FlexWrap::Wrap,
                    crate::FlexWrap::WrapReverse,
                ]
                .get(n as usize)
                .copied()
                .unwrap_or_default();
            }
            Align | AlignSelf | JustifyItems | JustifySelf => {
                let alignment = [
                    crate::Align::Start,
                    crate::Align::Center,
                    crate::Align::End,
                    crate::Align::Stretch,
                    crate::Align::Normal,
                    crate::Align::CenterSafe,
                    crate::Align::EndSafe,
                    crate::Align::Baseline,
                    crate::Align::BaselineLast,
                ]
                .get(n as usize)
                .copied()
                .unwrap_or_default();
                match self.property {
                    Align => style.align = alignment,
                    AlignSelf => style.align_self = (n >= 0.0).then_some(alignment),
                    JustifyItems => style.justify_items = alignment,
                    _ => style.justify_self = (n >= 0.0).then_some(alignment),
                }
            }
            Justify | AlignContent => {
                let distribution = [
                    Distribution::Start,
                    Distribution::Center,
                    Distribution::End,
                    Distribution::SpaceBetween,
                    Distribution::SpaceAround,
                    Distribution::SpaceEvenly,
                    Distribution::Stretch,
                    Distribution::Normal,
                    Distribution::CenterSafe,
                    Distribution::EndSafe,
                    Distribution::Baseline,
                ]
                .get(n as usize)
                .copied()
                .unwrap_or_default();
                if self.property == Justify {
                    style.justify = distribution;
                } else {
                    style.align_content = distribution;
                }
            }
            Background => {
                style.background = paint().unwrap_or(style.background);
            }
            Foreground => {
                style.foreground = paint().unwrap_or(style.foreground);
            }
            Border => {
                style.border = paint().unwrap_or(style.border);
                style.utility.border_color = true;
            }
            Ripple => {
                style.ripple = paint().unwrap_or(style.ripple);
            }
            Radius => style.radius = n,
            FontSize => style.font_size = n,
            Bold => style.bold = n != 0.0,
            Opacity => style.opacity = n.clamp(0.0, 1.0),
            GridColumns => {
                style.grid_columns = n.clamp(0.0, 255.0) as u8;
                style.utility.grid_columns_none = n < 0.0;
            }
            GridRows => {
                style.grid_rows = n.clamp(0.0, 255.0) as u8;
                style.utility.grid_rows_none = n < 0.0;
            }
            Cursor => style.cursor = Some(crate::Cursor::from_rule(n)),
            GridColumnSpan | GridRowSpan => {
                let axis = if self.property == GridColumnSpan {
                    &mut style.utility.column
                } else {
                    &mut style.utility.row
                };
                *axis = match n as i16 {
                    -1 => GridAxis::FULL,
                    0 => GridAxis::default(),
                    span => GridAxis::span(span as u16),
                };
            }
            GridColumnStart | GridColumnEnd | GridRowStart | GridRowEnd => {
                let line = if n == 0.0 {
                    GridLine::Auto
                } else {
                    GridLine::Line(n as i16)
                };
                match self.property {
                    GridColumnStart => style.utility.column.start = line,
                    GridColumnEnd => style.utility.column.end = line,
                    GridRowStart => style.utility.row.start = line,
                    _ => style.utility.row.end = line,
                }
            }
            GridColumnLine | GridRowLine => {
                let axis = if self.property == GridColumnLine {
                    &mut style.utility.column
                } else {
                    &mut style.utility.row
                };
                *axis = GridAxis {
                    start: if n == 0.0 {
                        GridLine::Auto
                    } else {
                        GridLine::Line(n as i16)
                    },
                    end: GridLine::Auto,
                };
            }
            OverflowBoth => {
                style.utility.overflow_x = Overflow::from_rule(n);
                style.utility.overflow_y = Overflow::from_rule(n);
            }
            OverflowX => style.utility.overflow_x = Overflow::from_rule(n),
            OverflowY => style.utility.overflow_y = Overflow::from_rule(n),
            ObjectFit => {
                style.utility.object_fit = Some(match n as u8 {
                    1 => crate::ImageFit::Cover,
                    2 => crate::ImageFit::Stretch,
                    3 => crate::ImageFit::None,
                    4 => crate::ImageFit::ScaleDown,
                    _ => crate::ImageFit::Contain,
                })
            }
            BorderWidth => style.utility.border_width = Some(n.max(0.0)),
            RingWidth => style.utility.ring_width = n.max(0.0),
            RingColor => style.utility.ring_color = paint(),
            RingOffsetWidth => style.utility.ring_offset = n.max(0.0),
            RingOffsetColor => style.utility.ring_offset_color = paint(),
            RingInset => style.utility.ring_inset = n != 0.0,
            Shadow => style.utility.shadow = n as u8,
            ShadowColor => style.utility.shadow_color = paint(),
            Container => style.utility.inline_container = n != 0.0,
        }
    }
}
