use alloc::{format, string::String, vec::Vec};

use crate::{Color, Edges, GlobalId, Node, Property, Theme, When};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Key(u64),
    Global(GlobalId),
    Component(u64),
}

impl Target {
    pub(super) fn view(node: &Node) -> Option<Self> {
        node.global
            .map(Self::Global)
            .or((node.key != 0).then_some(Self::Key(node.key)))
    }

    fn matches(self, node: &Node) -> bool {
        match self {
            Self::Key(key) => node.key == key,
            Self::Global(id) => node.global == Some(id),
            Self::Component(key) => node
                .components
                .iter()
                .any(|component| component.key == Some(key)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Background,
    TextColor,
    Radius,
    Padding,
    Gap,
    FontSize,
    Opacity,
}

impl Field {
    pub(super) const ALL: [Self; 7] = [
        Self::Background,
        Self::TextColor,
        Self::Radius,
        Self::Padding,
        Self::Gap,
        Self::FontSize,
        Self::Opacity,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Background => "Background color",
            Self::TextColor => "Text color",
            Self::Radius => "Corner radius",
            Self::Padding => "Padding",
            Self::Gap => "Gap",
            Self::FontSize => "Font size",
            Self::Opacity => "Opacity",
        }
    }

    fn parse(self, input: &str) -> Option<Change> {
        let input = input.trim();
        Some(match self {
            Self::Background | Self::TextColor => {
                let hex = input.strip_prefix('#')?;
                let value = u32::from_str_radix(hex, 16).ok()?;
                let color = match hex.len() {
                    6 => Color::hex(value),
                    8 => Color::hex(value >> 8).with_alpha(value as u8),
                    _ => return None,
                };
                if self == Self::Background {
                    Change::Background(color)
                } else {
                    Change::Text(color)
                }
            }
            Self::Padding => {
                let mut numbers = input
                    .split_whitespace()
                    .map(|value| bounded(value, 0.0, 512.0));
                let first = numbers.next()??;
                let edges = match (
                    numbers.next(),
                    numbers.next(),
                    numbers.next(),
                    numbers.next(),
                ) {
                    (None, None, None, None) => Edges::all(first),
                    (Some(Some(right)), Some(Some(bottom)), Some(Some(left)), None) => Edges {
                        top: first,
                        right,
                        bottom,
                        left,
                    },
                    _ => return None,
                };
                Change::Padding(edges)
            }
            Self::Radius => Change::Radius(bounded(input, 0.0, 512.0)?),
            Self::Gap => Change::Gap(bounded(input, 0.0, 512.0)?),
            Self::FontSize => Change::FontSize(bounded(input, 1.0, 160.0)?),
            Self::Opacity => Change::Opacity(bounded(input, 0.0, 1.0)?),
        })
    }

    pub(super) fn hint(self) -> &'static str {
        match self {
            Self::Background | Self::TextColor => "Enter #RRGGBB or #RRGGBBAA.",
            Self::Padding => {
                "Enter one value or four values (top right bottom left), from 0 to 512."
            }
            Self::Radius | Self::Gap => "Enter a value from 0 to 512.",
            Self::FontSize => "Enter a font size from 1 to 160.",
            Self::Opacity => "Enter an opacity from 0 to 1.",
        }
    }
}

fn bounded(text: &str, low: f32, high: f32) -> Option<f32> {
    let value = text.parse::<f32>().ok()?;
    (low..=high).contains(&value).then_some(value)
}

#[derive(Clone, Copy)]
pub(super) struct Snapshot {
    pub(super) target: Option<Target>,
    background: Color,
    text: Color,
    radius: f32,
    padding: Edges,
    gap: f32,
    font_size: f32,
    opacity: f32,
}

impl Snapshot {
    pub(super) fn of(node: &Node, theme: Theme) -> Self {
        let theme = node.style.theme.unwrap_or(theme);
        let mut style = node.style.clone();
        style.inherit_theme(theme);
        let theme_rule = if theme == Theme::Light {
            When::LIGHT
        } else {
            When::DARK
        };
        for condition in [When::ALWAYS, theme_rule] {
            for rule in node
                .style
                .rules
                .iter()
                .filter(|rule| rule.when == condition)
            {
                rule.apply(&mut style, theme, false);
            }
        }
        Self {
            target: Target::view(node),
            background: style.background,
            text: style.foreground,
            radius: style.radius,
            padding: style.padding,
            gap: style.gap,
            font_size: style.font_size,
            opacity: style.opacity,
        }
    }

    pub(super) fn value(self, field: Field) -> String {
        let color = |Color { r, g, b, a }| format!("#{r:02X}{g:02X}{b:02X}{a:02X}");
        match field {
            Field::Background => color(self.background),
            Field::TextColor => color(self.text),
            Field::Radius => format!("{}", self.radius),
            Field::Padding => format!(
                "{} {} {} {}",
                self.padding.top, self.padding.right, self.padding.bottom, self.padding.left
            ),
            Field::Gap => format!("{}", self.gap),
            Field::FontSize => format!("{}", self.font_size),
            Field::Opacity => format!("{}", self.opacity),
        }
    }
}

#[derive(Clone, Copy)]
enum Change {
    Background(Color),
    Text(Color),
    Radius(f32),
    Padding(Edges),
    Gap(f32),
    FontSize(f32),
    Opacity(f32),
}

impl Change {
    fn apply(self, node: &mut Node) {
        let style = &mut node.style;
        style.explicit |= match self {
            Self::Background(color) => {
                style.background = color;
                Property::Background.bit()
            }
            Self::Text(color) => {
                style.foreground = color;
                Property::Foreground.bit()
            }
            Self::Radius(value) => {
                style.radius = value;
                Property::Radius.bit()
            }
            Self::Padding(value) => {
                style.padding = value;
                Property::Padding.bit() | Property::PaddingX.bit() | Property::PaddingY.bit()
            }
            Self::Gap(value) => {
                style.gap = value;
                style.row_gap = None;
                style.column_gap = None;
                Property::Gap.bit() | Property::RowGap.bit() | Property::ColumnGap.bit()
            }
            Self::FontSize(value) => {
                style.font_size = value;
                Property::FontSize.bit()
            }
            Self::Opacity(value) => {
                style.opacity = value;
                Property::Opacity.bit()
            }
        };
    }
}

struct Override {
    window: u64,
    route: String,
    target: Target,
    field: Field,
    change: Change,
}

#[derive(Default)]
pub(super) struct Overrides(Vec<Override>);

impl Overrides {
    pub(super) fn set(
        &mut self,
        window: u64,
        route: &str,
        target: Target,
        field: Field,
        input: &str,
    ) -> Result<(), &'static str> {
        let change = field.parse(input).ok_or_else(|| field.hint())?;
        if let Some(entry) = self.0.iter_mut().find(|entry| {
            entry.window == window
                && entry.route == route
                && entry.target == target
                && entry.field == field
        }) {
            entry.change = change;
        } else {
            if self.0.len() >= 128 {
                return Err("Reset an override before adding another.");
            }
            self.0.push(Override {
                window,
                route: route.into(),
                target,
                field,
                change,
            });
        }
        Ok(())
    }

    pub(super) fn remove(&mut self, window: u64, route: &str, target: Target) {
        self.0.retain(|entry| {
            entry.window != window || entry.route != route || entry.target != target
        });
    }

    pub(super) fn remove_window(&mut self, window: u64) {
        self.0.retain(|entry| entry.window != window);
    }

    pub(super) fn style(&self, window: u64, route: &str, mut root: Node) -> Node {
        for entry in self
            .0
            .iter()
            .filter(|entry| entry.window == window && entry.route == route)
        {
            if occurrences(&root, entry.target, 2) == 1 {
                apply(&mut root, entry.target, entry.change);
            }
        }
        root
    }
}

fn occurrences(node: &Node, target: Target, limit: u8) -> u8 {
    let mut count = u8::from(target.matches(node));
    for child in &node.children {
        if count == limit {
            break;
        }
        count += occurrences(child, target, limit - count);
    }
    count
}

fn apply(node: &mut Node, target: Target, change: Change) -> bool {
    if target.matches(node) {
        change.apply(node);
        true
    } else {
        node.children
            .iter_mut()
            .any(|child| apply(child, target, change))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_route_scoped_and_ignore_duplicate_targets() {
        let mut overrides = Overrides::default();
        let view = || Node::pressable().key(42).background(Color::BLACK);
        let target = Target::Key(42);
        assert!(
            overrides
                .set(1, "/first/", target, Field::Background, "#34AA42")
                .is_ok()
        );
        assert!(
            overrides
                .set(1, "/first/", target, Field::Opacity, "NaN")
                .is_err()
        );
        assert_eq!(
            overrides.style(1, "/first/", view()).style.background,
            Color::hex(0x34AA42)
        );
        assert_eq!(
            overrides.style(1, "/other/", view()).style.background,
            Color::BLACK
        );
        let two = Node::row().children([view(), view()]);
        for node in overrides.style(1, "/first/", two).children {
            assert_eq!(node.style.background, Color::BLACK);
        }
        overrides.remove(1, "/first/", target);
        assert_eq!(
            overrides.style(1, "/first/", view()).style.background,
            Color::BLACK
        );
    }
}
