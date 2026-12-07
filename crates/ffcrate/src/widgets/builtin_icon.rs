use alloc::{format, string::String};
use core::fmt::Write;

use crate::{Canvas, Color, IconSize, Node, Point, Rect, Size, Vector, VectorPath};

macro_rules! builtin_icons {
    ($($name:ident),+ $(,)?) => {
        /// Standard interface symbols drawn from FFCrate paths on every host.
        /// A standalone icon can be named with `Node::accessible_name`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum BuiltinIcon { $($name),+ }

        impl BuiltinIcon {
            /// Every built-in vector symbol, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),+ }
            }
        }
    };
}

builtin_icons! {
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    ArrowsVertical,
    Close,
    Check,
    Plus,
    Minus,
    Info,
    Warning,
    Lightbulb,
    Error,
    MoreHorizontal,
    Calendar,
    Clock,
    ExternalLink,
    File,
    Upload,
    Search,
    Copy,
}

type Outline = &'static [(f32, f32)];
const VIEWBOX: f32 = 24.0;
const STROKE: f32 = 2.0;

const CIRCLE: Outline = &[
    (12., 3.),
    (15.44, 3.68),
    (18.36, 5.64),
    (20.32, 8.56),
    (21., 12.),
    (20.32, 15.44),
    (18.36, 18.36),
    (15.44, 20.32),
    (12., 21.),
    (8.56, 20.32),
    (5.64, 18.36),
    (3.68, 15.44),
    (3., 12.),
    (3.68, 8.56),
    (5.64, 5.64),
    (8.56, 3.68),
    (12., 3.),
];
const DOT: Outline = &[(12., 16.2), (12., 16.45)];
const ALERT: Outline = &[(12., 8.8), (12., 13.2)];

impl BuiltinIcon {
    /// Serialize the same outlines used by the native and web renderers.
    pub fn to_svg(self, color: Color) -> String {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {VIEWBOX} {VIEWBOX}\" fill=\"none\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-opacity=\"{}\" stroke-width=\"{STROKE}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
            color.r,
            color.g,
            color.b,
            f32::from(color.a) / 255.0,
        );
        for outline in self.paths() {
            svg.push_str("<polyline points=\"");
            for (i, (x, y)) in outline.iter().enumerate() {
                if i > 0 {
                    svg.push(' ');
                }
                write!(svg, "{x},{y}").unwrap();
            }
            svg.push_str("\"/>");
        }
        svg.push_str("</svg>");
        svg
    }

    pub fn render(self, size: IconSize) -> Node {
        let pixels = size.pixels();
        Node::vector(self.vector()).width(pixels).height(pixels)
    }

    pub(crate) fn paint(self, canvas: &mut dyn Canvas, area: Rect, color: Color) {
        self.vector().paint(canvas, area, color);
    }

    fn vector(self) -> Vector {
        Vector::new(Size::new(VIEWBOX, VIEWBOX))
            .stroke(STROKE)
            .paths(
                self.paths()
                    .iter()
                    .map(|path| VectorPath::new(path.iter().map(|&(x, y)| Point::new(x, y)))),
            )
    }

    fn paths(self) -> &'static [Outline] {
        match self {
            Self::ChevronLeft => &[&[(14.5, 6.5), (9., 12.), (14.5, 17.5)]],
            Self::ChevronRight => &[&[(9.5, 6.5), (15., 12.), (9.5, 17.5)]],
            Self::ChevronUp => &[&[(6.5, 14.5), (12., 9.), (17.5, 14.5)]],
            Self::ChevronDown => &[&[(6.5, 9.5), (12., 15.), (17.5, 9.5)]],
            Self::ArrowLeft => &[
                &[(11., 5.), (4., 12.), (11., 19.)],
                &[(4., 12.), (20., 12.)],
            ],
            Self::ArrowRight => &[
                &[(13., 5.), (20., 12.), (13., 19.)],
                &[(4., 12.), (20., 12.)],
            ],
            Self::ArrowUp => &[
                &[(5., 11.), (12., 4.), (19., 11.)],
                &[(12., 4.), (12., 20.)],
            ],
            Self::ArrowDown => &[
                &[(5., 13.), (12., 20.), (19., 13.)],
                &[(12., 4.), (12., 20.)],
            ],
            Self::ArrowsVertical => &[
                &[(7.5, 8.5), (12., 4.), (16.5, 8.5)],
                &[(7.5, 15.5), (12., 20.), (16.5, 15.5)],
                &[(12., 4.), (12., 20.)],
            ],
            Self::Close => &[&[(6., 6.), (18., 18.)], &[(18., 6.), (6., 18.)]],
            Self::Check => &[&[(4.5, 12.), (9.5, 17.), (19.5, 7.)]],
            Self::Plus => &[&[(5., 12.), (19., 12.)], &[(12., 5.), (12., 19.)]],
            Self::Minus => &[&[(5., 12.), (19., 12.)]],
            Self::Info => &[
                CIRCLE,
                &[(12., 7.5), (12., 7.75)],
                &[(12., 11.25), (12., 16.5)],
            ],
            Self::Warning => &[&[(12., 3.), (22., 20.), (2., 20.), (12., 3.)], ALERT, DOT],
            Self::Lightbulb => &[
                &[
                    (9., 17.),
                    (9., 15.),
                    (6.6, 12.5),
                    (5.8, 10.1),
                    (6.2, 7.7),
                    (7.5, 5.6),
                    (9.5, 4.3),
                    (12., 4.),
                    (14.5, 4.3),
                    (16.5, 5.6),
                    (17.8, 7.7),
                    (18.2, 10.1),
                    (17.4, 12.5),
                    (15., 15.),
                    (15., 17.),
                    (9., 17.),
                ],
                &[(10., 21.), (14., 21.)],
            ],
            Self::Error => &[CIRCLE, ALERT, DOT],
            Self::MoreHorizontal => &[
                &[(5.5, 12.), (6.5, 12.)],
                &[(11.5, 12.), (12.5, 12.)],
                &[(17.5, 12.), (18.5, 12.)],
            ],
            Self::Clock => &[CIRCLE, &[(12., 6.5), (12., 12.), (15.5, 14.)]],
            Self::ExternalLink => &[&[(6., 18.), (18., 6.)], &[(9., 6.), (18., 6.), (18., 15.)]],
            Self::Calendar => &[
                &[(4., 6.), (20., 6.), (20., 20.), (4., 20.), (4., 6.)],
                &[(4., 10.), (20., 10.)],
                &[(8., 4.), (8., 8.)],
                &[(16., 4.), (16., 8.)],
            ],
            Self::File => &[
                &[
                    (6., 3.),
                    (13., 3.),
                    (18., 8.),
                    (18., 21.),
                    (6., 21.),
                    (6., 3.),
                ],
                &[(13., 3.), (13., 8.), (18., 8.)],
                &[(9., 13.), (15., 13.)],
                &[(9., 16.), (15., 16.)],
            ],
            Self::Upload => &[
                &[(7., 9.), (12., 4.), (17., 9.)],
                &[(12., 4.), (12., 15.)],
                &[(4., 15.), (4., 20.), (20., 20.), (20., 15.)],
            ],
            Self::Search => &[
                &[
                    (16., 10.),
                    (15.2, 13.),
                    (13., 15.2),
                    (10., 16.),
                    (7., 15.2),
                    (4.8, 13.),
                    (4., 10.),
                    (4.8, 7.),
                    (7., 4.8),
                    (10., 4.),
                    (13., 4.8),
                    (15.2, 7.),
                    (16., 10.),
                ],
                &[(14.5, 14.5), (20., 20.)],
            ],
            Self::Copy => &[
                &[
                    (9., 8.),
                    (19., 8.),
                    (20., 9.),
                    (20., 20.),
                    (19., 21.),
                    (9., 21.),
                    (8., 20.),
                    (8., 9.),
                    (9., 8.),
                ],
                &[(4., 16.), (4., 4.), (5., 3.), (16., 3.)],
            ],
        }
    }
}

impl From<BuiltinIcon> for Node {
    fn from(icon: BuiltinIcon) -> Self {
        icon.render(IconSize::S)
    }
}
