use alloc::string::String;

use crate::{Align, Animate, Color, ColorRole, Distribution, Node, Semantic, Transition, classes};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Xs,
    S,
    #[default]
    M,
    L,
    Xl,
}

impl ButtonSize {
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            Self::Xs => (22.0, 11.0, 8.0),
            Self::S => (26.0, 12.0, 10.0),
            Self::M => (32.0, 13.0, 13.0),
            Self::L => (38.0, 14.0, 15.0),
            Self::Xl => (44.0, 15.0, 18.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    #[default]
    Secondary,
    Outline,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonShape {
    #[default]
    Rounded,
    Pill,
    Square,
}

/// A themed pressable with keyboard and pointer activation, optional icons and a loading state.
pub struct Button {
    key: u64,
    action: u64,
    label: String,
    size: ButtonSize,
    variant: ButtonVariant,
    shape: ButtonShape,
    enabled: bool,
    loading: bool,
    selected: Option<bool>,
    leading: Option<Node>,
    trailing: Option<Node>,
    icon_only: bool,
    touch_target: bool,
    content_align: Align,
    shader: Option<crate::shader::Material>,
}

impl Button {
    pub fn new(key: u64, action: u64, label: impl Into<String>) -> Self {
        Self {
            key,
            action,
            label: label.into(),
            size: ButtonSize::default(),
            variant: ButtonVariant::default(),
            shape: ButtonShape::default(),
            enabled: true,
            loading: false,
            selected: None,
            leading: None,
            trailing: None,
            icon_only: false,
            touch_target: false,
            content_align: Align::Center,
            shader: None,
        }
    }

    /// A square button with a visible icon and a separate accessible name.
    pub fn icon(
        key: u64,
        action: u64,
        accessible_name: impl Into<String>,
        icon: impl Into<Node>,
    ) -> Self {
        let mut button = Self::new(key, action, accessible_name).leading(icon);
        button.icon_only = true;
        button
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn shape(mut self, shape: ButtonShape) -> Self {
        self.shape = shape;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    pub fn leading(mut self, icon: impl Into<Node>) -> Self {
        self.leading = Some(icon.into());
        self
    }

    pub fn trailing(mut self, icon: impl Into<Node>) -> Self {
        self.trailing = Some(icon.into());
        self
    }

    /// Raise the minimum hit target to 48 logical pixels for touch use.
    pub fn touch_target(mut self, enabled: bool) -> Self {
        self.touch_target = enabled;
        self
    }

    /// Set the horizontal alignment of the label and its icons.
    pub fn align_content(mut self, align: Align) -> Self {
        self.content_align = align;
        self
    }

    /// Add a procedural background while keeping the button's label and input behavior.
    pub fn shader_background(mut self, material: crate::shader::Material) -> Self {
        self.shader = Some(material);
        self
    }
}

impl From<Button> for Node {
    fn from(button: Button) -> Self {
        let (height, font, padding) = button.size.metrics();
        let (height, font, padding) = if button.touch_target {
            (height.max(48.0), font.max(14.0), padding.max(24.0))
        } else {
            (height, font, padding)
        };
        let radius = match button.shape {
            ButtonShape::Rounded => 7.0,
            ButtonShape::Pill => height / 2.0,
            ButtonShape::Square => 0.0,
        };
        let mut node = Self::pressable()
            .key(button.key)
            .action(button.action)
            .height(height)
            .radius(radius)
            .padding_xy(if button.icon_only { 0.0 } else { padding }, 0.0)
            .enabled(button.enabled && !button.loading)
            .classes(classes!("ripple"));
        if let Some(material) = button.shader {
            node = node.shader_background(material);
        }
        node = match button.variant {
            ButtonVariant::Primary => node.classes(classes!("bg-accent hover:bg-accent-hover")),
            ButtonVariant::Secondary => node.classes(classes!("bg-control hover:bg-control-hover")),
            ButtonVariant::Outline => {
                node.classes(classes!("bg-canvas border-border hover:bg-control"))
            }
            ButtonVariant::Ghost if button.loading => node.background_role(ColorRole::Control),
            ButtonVariant::Ghost => node.classes(classes!("hover:bg-control")),
            ButtonVariant::Danger => node.classes(classes!("bg-danger")),
        };
        let foreground = if button.selected == Some(true) {
            node = node.background_role(ColorRole::Selection);
            ColorRole::Text
        } else if matches!(
            button.variant,
            ButtonVariant::Primary | ButtonVariant::Danger
        ) {
            ColorRole::OnAccent
        } else {
            ColorRole::Text
        };
        let mut content = Self::row()
            .semantic(Semantic::Inline)
            .align(Align::Center)
            .gap(6.0);
        if let Some(icon) = button.leading {
            content = content.child(icon.color_role(foreground));
        }
        if button.icon_only {
            node = node.width(height).accessible_name(button.label);
        } else {
            content = content.child(
                Self::label()
                    .text(button.label)
                    .font_size(font)
                    .bold(true)
                    .color_role(foreground),
            );
        }
        if let Some(icon) = button.trailing {
            content = content.child(icon.color_role(foreground));
        }
        if !button.enabled && !button.loading {
            node = node.opacity(0.58);
        }
        node.loading = button.loading;
        node.selected = button.selected;
        if button.icon_only {
            return node
                .align(Align::Center)
                .justify_content(Distribution::Center)
                .child(content);
        }
        let (leading_space, trailing_space) = match button.content_align {
            Align::Start | Align::Baseline => (0.0, 1.0),
            Align::End | Align::EndSafe | Align::BaselineLast => (1.0, 0.0),
            Align::Center | Align::CenterSafe | Align::Stretch | Align::Normal => (1.0, 1.0),
        };
        node.children([
            Self::spacer().flex(leading_space),
            content,
            Self::spacer().flex(trailing_space),
        ])
    }
}

pub struct ButtonGroup(Node);

impl ButtonGroup {
    /// Place compact, individually keyed buttons next to each other.
    pub fn new(buttons: impl IntoIterator<Item = Button>) -> Self {
        Self(
            Node::row().gap(1.0).align(Align::Center).children(
                buttons
                    .into_iter()
                    .map(|button| Node::from(button.shape(ButtonShape::Square))),
            ),
        )
    }
}

impl From<ButtonGroup> for Node {
    fn from(group: ButtonGroup) -> Self {
        group.0
    }
}

pub(crate) const PROGRESS_TRANSITION_MS: u32 = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// A progress bar. Leave its value unset during operations with no measurable total.
pub struct Progress(Node, Option<String>);

impl Progress {
    pub fn new(key: u64) -> Self {
        Self(
            Node::progress()
                .key(key)
                .height(8.0)
                .radius(4.0)
                .background_role(ColorRole::Control)
                .color_role(ColorRole::Accent)
                .transition(Transition::new(Animate::Progress, PROGRESS_TRANSITION_MS)),
            None,
        )
    }

    /// Set a fraction from zero to one, clamping finite values to the track.
    pub fn value(mut self, fraction: f32) -> Self {
        self.0.style.progress = fraction.is_finite().then(|| fraction.clamp(0.0, 1.0));
        self
    }

    /// Animate stripes inside the filled portion while work continues.
    pub fn loading(mut self, loading: bool) -> Self {
        self.0.loading = loading;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0 = self.0.accessible_name(label);
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.1 = Some(text.into());
        self
    }

    pub fn size(mut self, size: ProgressSize) -> Self {
        let height = match size {
            ProgressSize::Small => 4.0,
            ProgressSize::Medium => 8.0,
            ProgressSize::Large => 12.0,
        };
        self.0 = self.0.height(height).radius(height / 2.0);
        self
    }

    pub fn color(mut self, role: ColorRole) -> Self {
        self.0 = self.0.color_role(role);
        self
    }

    /// Set a fixed color for the filled portion of the track.
    pub fn fill_color(mut self, color: Color) -> Self {
        self.0 = self.0.color(color);
        self
    }
}

impl From<Progress> for Node {
    fn from(progress: Progress) -> Self {
        let (mut bar, text) = (progress.0, progress.1);
        if let Some(text) = text {
            if bar.accessible_name.is_empty() {
                bar.accessible_name.clone_from(&text);
            }
            Self::column()
                .gap(5.0)
                .child(
                    Self::label()
                        .text(text)
                        .font_size(12.0)
                        .color_role(ColorRole::Secondary),
                )
                .child(bar)
        } else {
            bar
        }
    }
}
