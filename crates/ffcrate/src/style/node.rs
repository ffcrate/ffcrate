use alloc::{string::String, vec::Vec};

use super::Utility;
use crate::{
    Align, Basis, Color, Cursor, Direction, Distribution, Edges, FlexWrap, Layout, Point, Property,
    StyleRule, Theme, Transition, When,
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Style {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub flex: f32,
    pub shrink: f32,
    pub basis: Basis,
    pub gap: f32,
    pub row_gap: Option<f32>,
    pub column_gap: Option<f32>,
    pub padding: Edges,
    pub layout: Layout,
    pub direction: Direction,
    pub flex_wrap: FlexWrap,
    pub justify: Distribution,
    pub align: Align,
    pub align_content: Distribution,
    pub align_self: Option<Align>,
    pub justify_items: Align,
    pub justify_self: Option<Align>,
    pub background: Color,
    pub foreground: Color,
    pub border: Color,
    pub radius: f32,
    pub font: String,
    pub font_size: f32,
    pub bold: bool,
    pub wrap: bool,
    pub blur: f32,
    pub blur_fade: bool,
    pub ripple: Color,
    pub theme: Option<Theme>,
    pub rules: Vec<StyleRule>,
    pub explicit: u64,
    pub cursor: Option<Cursor>,
    pub transitions: Vec<Transition>,
    pub translation: Point,
    pub opacity: f32,
    pub grid_columns: u8,
    pub grid_rows: u8,
    pub progress: Option<f32>,
    pub collapse: Option<f32>,
    pub utility: Utility,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            flex: 0.0,
            shrink: 0.0,
            basis: Basis::Auto,
            gap: 0.0,
            row_gap: None,
            column_gap: None,
            padding: Edges::default(),
            layout: Layout::Flex,
            direction: Direction::Column,
            flex_wrap: FlexWrap::NoWrap,
            justify: Distribution::Start,
            align: Align::Stretch,
            align_content: Distribution::Stretch,
            align_self: None,
            justify_items: Align::Stretch,
            justify_self: None,
            background: Color::TRANSPARENT,
            foreground: crate::Palette::DARK.text,
            border: Color::TRANSPARENT,
            radius: 0.0,
            font: String::new(),
            font_size: 15.0,
            bold: false,
            wrap: false,
            blur: 0.0,
            blur_fade: false,
            ripple: Color::TRANSPARENT,
            theme: None,
            rules: Vec::new(),
            explicit: 0,
            cursor: None,
            transitions: Vec::new(),
            translation: Point::default(),
            opacity: 1.0,
            grid_columns: 0,
            grid_rows: 0,
            progress: None,
            collapse: None,
            utility: Utility::default(),
        }
    }
}

impl Style {
    pub(crate) fn resolve(
        &mut self,
        theme: Theme,
        state: When,
        width: f32,
        container: Option<f32>,
        right_to_left: bool,
    ) {
        self.inherit_theme(theme);
        let rules = core::mem::take(&mut self.rules);
        for rule in rules
            .iter()
            .filter(|rule| rule.when.applies(state) && rule.query.matches(width, container))
        {
            rule.apply(self, theme, right_to_left);
        }
        self.rules = rules;
    }

    pub(crate) fn frame_color(&self) -> Color {
        if self.utility.border_width.is_some()
            && self.explicit & Property::Border.bit() == 0
            && !self.utility.border_color
            && self.border.a == 0
        {
            self.foreground
        } else {
            self.border
        }
    }

    pub(crate) fn layout_padding(&self) -> Edges {
        let width = self.utility.border_width.unwrap_or(0.0);
        Edges {
            top: self.padding.top + width,
            right: self.padding.right + width,
            bottom: self.padding.bottom + width,
            left: self.padding.left + width,
        }
    }

    pub(crate) fn row_gap(&self) -> f32 {
        self.row_gap.unwrap_or(self.gap)
    }

    pub(crate) fn column_gap(&self) -> f32 {
        self.column_gap.unwrap_or(self.gap)
    }

    pub(crate) fn inherit_theme(&mut self, theme: Theme) {
        self.theme = Some(theme);
        if self.explicit & Property::Foreground.bit() == 0
            && self.foreground == crate::Palette::DARK.text
        {
            self.foreground = theme.palette().text;
        }
    }

    pub(crate) fn list_surface(&self) -> Color {
        if self.background.a == 0 {
            self.theme.unwrap_or_default().palette().surface
        } else {
            self.background
        }
    }
}
