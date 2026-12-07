use super::{Node, NodeKind, nonnegative};
use crate::{Color, Cursor, Point, Property, StyleRule, Theme, Transition};
use alloc::{boxed::Box, string::String};

impl Node {
    pub fn background(mut self, color: Color) -> Self {
        self.style.explicit |= Property::Background.bit();
        self.style.background = color;
        self
    }
    /// Choose a background from the active theme, with the precedence of a class.
    pub fn background_role(self, role: crate::ColorRole) -> Self {
        self.paint_role(Property::Background, role)
    }
    /// Set the pressed state of a toggle button for semantic renderers.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
    pub fn color(mut self, color: Color) -> Self {
        self.style.explicit |= Property::Foreground.bit();
        self.style.foreground = color;
        self
    }
    /// Choose a foreground from the active theme.
    pub fn color_role(self, role: crate::ColorRole) -> Self {
        self.paint_role(Property::Foreground, role)
    }
    pub fn border(mut self, color: Color) -> Self {
        self.style.explicit |= Property::Border.bit();
        self.style.border = color;
        self
    }
    /// Choose a border from the active theme.
    pub fn border_role(self, role: crate::ColorRole) -> Self {
        self.paint_role(Property::Border, role)
    }

    fn paint_role(self, property: Property, role: crate::ColorRole) -> Self {
        self.classes([crate::StyleRule::paint(
            crate::When::ALWAYS,
            property,
            crate::ColorToken::Role(role),
        )])
    }
    pub fn radius(mut self, radius: f32) -> Self {
        self.style.explicit |= Property::Radius.bit();
        self.style.radius = nonnegative(radius);
        self
    }
    pub fn font(mut self, name: impl Into<String>) -> Self {
        self.style.font = name.into();
        self
    }
    pub fn font_size(mut self, size: f32) -> Self {
        self.style.explicit |= Property::FontSize.bit();
        self.style.font_size = nonnegative(size).max(1.0);
        self
    }
    pub fn bold(mut self, bold: bool) -> Self {
        self.style.explicit |= Property::Bold.bit();
        self.style.bold = bold;
        self
    }
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.style.wrap = wrap;
        self
    }

    pub fn theme(mut self, theme: Theme) -> Self {
        self.style.theme = Some(theme);
        self
    }

    /// Adds compiled utility classes. Explicit builder properties take precedence.
    pub fn classes(mut self, rules: impl IntoIterator<Item = StyleRule>) -> Self {
        self.style.rules.extend(rules);
        self.style.rules.sort_by_key(|rule| {
            (
                rule.query.priority(rule.when),
                rule.property.utility_priority(),
            )
        });
        self
    }

    /// Apply interaction style rules in an isolated visual preview without
    /// moving focus, synthesizing input events or changing accessibility state.
    pub fn preview_style_state(mut self, state: crate::When) -> Self {
        use crate::When;
        if !self.enabled || state == When::ALWAYS {
            return self;
        }
        let interaction = When::HOVER.and(When::FOCUS).and(When::PRESSED).0;
        let active = state.0 & interaction;
        let rules: alloc::vec::Vec<_> = self
            .style
            .rules
            .iter()
            .filter_map(|rule| {
                let required = rule.when.0 & interaction;
                (required != 0 && active & required == required).then(|| StyleRule {
                    when: When(rule.when.0 & !interaction),
                    ..*rule
                })
            })
            .collect();
        if active & When::FOCUS.0 != 0
            && !rules.iter().any(|rule| rule.property == Property::Border)
        {
            self = self.border_role(crate::ColorRole::Focus);
        }
        self.style.rules.extend(rules);
        self
    }

    pub fn transition(mut self, transition: Transition) -> Self {
        self.style
            .transitions
            .retain(|value| value.property != transition.property);
        self.style.transitions.push(transition);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.style.explicit |= Property::Opacity.bit();
        self.style.opacity = nonnegative(opacity).min(1.0);
        self
    }

    /// Set the pointer shape for this view and descendants without their own cursor.
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.style.explicit |= Property::Cursor.bit();
        self.style.cursor = Some(cursor);
        self
    }

    pub(crate) fn default_cursor(&self) -> Option<Cursor> {
        matches!(self.kind, NodeKind::Input | NodeKind::TextArea).then_some(if self.enabled {
            Cursor::Text
        } else {
            Cursor::Default
        })
    }

    pub fn motion(mut self, animation: crate::Motion) -> Self {
        self.motion = Some(Box::new(animation));
        self
    }

    pub fn entering(mut self, animation: crate::Entering) -> Self {
        self.entering = Some(Box::new(animation));
        self
    }

    pub fn exiting(mut self, animation: crate::Exiting) -> Self {
        self.exiting = Some(Box::new(animation));
        self
    }

    pub fn layout_transition(mut self, transition: crate::LayoutTransition) -> Self {
        self.layout_motion = Some(Box::new(transition));
        self
    }

    pub(crate) fn progress_ring() -> Self {
        Self::new(NodeKind::ProgressRing)
    }

    pub fn translate(mut self, x: f32, y: f32) -> Self {
        self.style.translation = Point::new(
            if x.is_finite() { x } else { 0.0 },
            if y.is_finite() { y } else { 0.0 },
        );
        self
    }
}
