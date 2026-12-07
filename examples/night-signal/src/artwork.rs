use ffcrate::{
    Color, Direction, Drawing, Graphic, ImageFit, LinearGradient, Node, Point, Rect, Size, Stroke,
    Theme, view,
};

use crate::{HOME, LIBRARY, Lesson, NightSignal, tracks::Track};

pub(crate) const INK: Color = Color::hex(0x151421);
pub(crate) const PAGE: Color = Color::hex(0x131320);
pub(crate) const PANEL: Color = Color::hex(0x201f30);
pub(crate) const TILE: Color = Color::hex(0x252436);
pub(crate) const BORDER: Color = Color::hex(0x414056);
pub(crate) const PAPER: Color = Color::hex(0xfff6ee);
pub(crate) const SUBTLE: Color = Color::hex(0xc3bcd2);
pub(crate) const COPPER: Color = Color::hex(0xffba97);
pub(crate) const VIOLET: Color = Color::hex(0xd8c6ff);

pub(crate) fn title(level: u8, text: impl Into<String>, size: f32) -> Node {
    view! { <Heading level={level} text={text} font_size={size} bold={true} color={PAPER} /> }
}

// docs:cover
pub(crate) fn cover(app: &NightSignal, track: &Track, height: f32, describe: bool) -> Node {
    let description = if describe { track.art_description } else { "" };
    view! {
        <View height={height} radius={11.0} background={TILE} clip_children>
            <Image src={app.asset(track, "jpg")} fit={ImageFit::Cover} height={height} accessible_name={description} />
        </View>
    }
}
// docs:end

pub(crate) fn wash() -> LinearGradient {
    LinearGradient::new([Color::hex(0x3c293a), Color::hex(0x211d30)])
        .start(Point::new(0.0, 0.1))
        .end(Point::new(1.0, 0.9))
}

fn mark() -> Node {
    let bars = [8.0, 15.0, 11.0].map(|height| {
        view! {
            <View width={2.5} height={height} radius={1.25} background={INK} />
        }
    });
    view! {
        <Row class="items-center justify-center" gap={2.5} width={34.0} height={34.0}
            radius={10.0} background={COPPER}>
            {bars}
        </Row>
    }
}

fn header(lesson: Lesson, route: &str, wide: bool) -> Node {
    let tabs = (lesson >= Lesson::Navigation && wide).then(|| {
        [
            chip(200, HOME, 0, "Discover", route == "discover"),
            chip(201, LIBRARY, 0, "Saved", route == "saved"),
        ]
    });
    view! {
        <Row class="items-center gap-2" padding_xy={(16.0, 9.0)} height={55.0} background={PAGE}>
            {mark()}
            <Text class="text-lg font-bold" text="Night Signal" color={PAPER} />
            <Spacer class="flex-1" />
            {tabs}
        </Row>
    }
}

// docs:shell
pub(crate) fn shell(
    lesson: Lesson,
    route: &str,
    page: Node,
    dock: Option<Node>,
    wide: bool,
) -> Node {
    let bottom = (!wide && lesson >= Lesson::Navigation)
        .then(|| crate::panel::bottom_navigation(route, lesson));
    view! {
        <View class="flex-1" theme={Theme::Dark} background={PAGE}>
            {header(lesson, route, wide)}
            <ScrollView class="flex-1" key={if route == "discover" { 10 } else { 11 }} padding_xy={(16.0, 10.0)}>
                {page}
            </ScrollView>
            <View padding_xy={(if wide { 14.0 } else { 12.0 }, 6.0)} gap={7.0}>
                {dock}
                {bottom}
            </View>
        </View>
    }
}
// docs:end

// docs:pressable
pub(crate) fn chip(key: u64, action: u64, item: u64, name: &str, selected: bool) -> Node {
    let background = if selected { VIOLET } else { PANEL };
    let foreground = if selected { INK } else { PAPER };
    view! {
        <Pressable class="justify-center rounded-full ripple" key={key} action={action}
            action_item={item} accessible_name={name} selected={selected}
            height={36.0} padding_xy={(11.0, 0.0)} background={background}>
            <Text text={name} font_size={13.0} color={foreground} bold={selected} />
        </Pressable>
    }
}
// docs:end

pub(crate) struct IconButton {
    pub(crate) glyph: Glyph,
    pub(crate) diameter: f32,
    pub(crate) ink: Color,
    pub(crate) fill: Color,
}

impl IconButton {
    pub(crate) fn render(self, key: u64, action: u64, item: u64, name: &str) -> Node {
        view! {
            <Pressable class="justify-center rounded-full ripple" key={key} action={action}
                action_item={item} accessible_name={name} background={self.fill}
                width={self.diameter} height={self.diameter}>
                {self.glyph.paint(self.ink)}
            </Pressable>
        }
    }
}

pub(crate) enum Glyph {
    Play,
    Pause,
    Back,
    Previous,
    Next,
    Save,
    Saved,
    Open,
    Up,
    Down,
    Rewind,
    Advance,
    Discover,
}

impl Glyph {
    pub(crate) fn paint(self, color: Color) -> Node {
        let line = |points: &[(f32, f32)]| {
            Graphic::line(
                points.iter().map(|&(x, y)| Point::new(x, y)),
                Stroke::new(color, 1.65),
            )
        };
        let rect = |x, y, w, h| Graphic::Rect {
            bounds: Rect::new(x, y, w, h),
            radius: 1.0,
            fill: color,
        };
        let triangle = |points: [(f32, f32); 3]| {
            Graphic::polygon(points.map(|(x, y)| Point::new(x, y)), color, None)
        };
        let ribbon = [
            (5.0, 3.0),
            (13.0, 3.0),
            (13.0, 15.0),
            (9.0, 12.0),
            (5.0, 15.0),
        ];
        let shapes = match self {
            Self::Play => vec![triangle([(5.5, 3.0), (15.0, 9.0), (5.5, 15.0)])],
            Self::Pause => vec![rect(5.0, 3.5, 2.8, 11.0), rect(10.2, 3.5, 2.8, 11.0)],
            Self::Back => vec![
                line(&[(9.0, 4.0), (4.0, 9.0), (9.0, 14.0)]),
                line(&[(4.0, 9.0), (15.0, 9.0)]),
            ],
            Self::Previous => vec![
                rect(3.0, 4.0, 1.8, 10.0),
                triangle([(6.0, 9.0), (14.5, 4.0), (14.5, 14.0)]),
            ],
            Self::Next => vec![
                triangle([(3.5, 4.0), (12.0, 9.0), (3.5, 14.0)]),
                rect(13.2, 4.0, 1.8, 10.0),
            ],
            Self::Save => vec![line(&[
                ribbon[0], ribbon[1], ribbon[2], ribbon[3], ribbon[4], ribbon[0],
            ])],
            Self::Saved => vec![Graphic::polygon(
                ribbon.map(|(x, y)| Point::new(x, y)),
                color,
                Some(Stroke::new(color, 1.65)),
            )],
            Self::Open => vec![line(&[(6.0, 5.0), (11.0, 9.0), (6.0, 13.0)])],
            Self::Up => vec![line(&[(4.0, 11.0), (9.0, 6.0), (14.0, 11.0)])],
            Self::Down => vec![line(&[(4.0, 7.0), (9.0, 12.0), (14.0, 7.0)])],
            Self::Rewind => vec![
                line(&[(7.0, 3.0), (3.0, 6.0), (7.0, 8.0)]),
                line(&[
                    (3.0, 6.0),
                    (10.0, 6.0),
                    (13.5, 8.0),
                    (14.5, 11.0),
                    (12.0, 14.0),
                    (8.5, 14.5),
                    (5.5, 12.5),
                ]),
            ],
            Self::Advance => vec![
                line(&[(11.0, 3.0), (15.0, 6.0), (11.0, 8.0)]),
                line(&[
                    (15.0, 6.0),
                    (8.0, 6.0),
                    (4.5, 8.0),
                    (3.5, 11.0),
                    (6.0, 14.0),
                    (9.5, 14.5),
                    (12.5, 12.5),
                ]),
            ],
            Self::Discover => vec![
                line(&[
                    (9.0, 2.0),
                    (15.0, 5.0),
                    (16.0, 12.0),
                    (10.0, 16.0),
                    (3.0, 13.0),
                    (2.0, 6.0),
                    (9.0, 2.0),
                ]),
                triangle([(12.0, 6.0), (10.0, 11.0), (6.0, 12.0)]),
            ],
        };
        Node::drawing(Drawing::new(Size::new(18.0, 18.0), shapes))
    }
}

pub(crate) fn axis(wide: bool) -> Direction {
    if wide {
        Direction::Row
    } else {
        Direction::Column
    }
}
