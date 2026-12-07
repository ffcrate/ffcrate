use crate::{Color, ColorRole, Theme};

/// Named colors for a consistent application theme. Explicit component colors remain available.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub sidebar: Color,
    pub surface: Color,
    pub field: Color,
    pub border: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub positive: Color,
}

impl Palette {
    pub const DARK: Self = Self::for_theme(Theme::Dark);
    pub const LIGHT: Self = Self::for_theme(Theme::Light);

    const fn for_theme(theme: Theme) -> Self {
        use ColorRole::*;
        Self {
            background: Background.resolve(theme),
            sidebar: Sidebar.resolve(theme),
            surface: Surface.resolve(theme),
            field: Field.resolve(theme),
            border: Border.resolve(theme),
            text: Text.resolve(theme),
            secondary: Secondary.resolve(theme),
            muted: Muted.resolve(theme),
            accent: Accent.resolve(theme),
            accent_hover: AccentHover.resolve(theme),
            accent_soft: AccentSoft.resolve(theme),
            on_accent: OnAccent.resolve(theme),
            positive: Positive.resolve(theme),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControl {
    Close,
    Minimize,
    ToggleMaximized,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconSize {
    Xs,
    S,
    #[default]
    M,
    L,
    Xl,
}

impl IconSize {
    pub const fn pixels(self) -> f32 {
        match self {
            Self::Xs => 12.0,
            Self::S => 16.0,
            Self::M => 20.0,
            Self::L => 24.0,
            Self::Xl => 32.0,
        }
    }
}

/// An enum generated for one font. Separate fonts use separate enum types.
pub trait IconGlyph: Copy {
    const FONT_FAMILY: &'static str;
    const POSTSCRIPT_NAME: &'static str = Self::FONT_FAMILY;
    fn codepoint(self) -> char;
}
