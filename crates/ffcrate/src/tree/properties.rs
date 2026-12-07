use alloc::string::String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    #[default]
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Flex,
    Grid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Column,
    Row,
    ColumnReverse,
    RowReverse,
}

impl Direction {
    pub(crate) const fn axis(self) -> Axis {
        match self {
            Self::Row | Self::RowReverse => Axis::Horizontal,
            Self::Column | Self::ColumnReverse => Axis::Vertical,
        }
    }

    pub(crate) const fn reversed(self) -> bool {
        matches!(self, Self::ColumnReverse | Self::RowReverse)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

/// Distribute spare space along the main axis or between flex and grid tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Distribution {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    Stretch,
    Normal,
    CenterSafe,
    EndSafe,
    Baseline,
}

/// A flex item's main size before growth or shrink. Percent uses 0 to 100.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Basis {
    #[default]
    Auto,
    Pixels(f32),
    Percent(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    #[default]
    Stretch,
    Normal,
    CenterSafe,
    EndSafe,
    Baseline,
    BaselineLast,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Pixels(f32),
    Fr(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
    Stretch,
    None,
    ScaleDown,
}

impl ImageFit {
    pub(crate) fn bounds(self, area: crate::Rect, image: crate::Size) -> crate::Rect {
        if self == Self::Stretch || image.width <= 0.0 || image.height <= 0.0 {
            return area;
        }
        let x = area.width / image.width;
        let y = area.height / image.height;
        let scale = match self {
            Self::Cover => x.max(y),
            Self::Contain => x.min(y),
            Self::None => 1.0,
            Self::ScaleDown => x.min(y).min(1.0),
            Self::Stretch => unreachable!(),
        };
        let width = image.width * scale;
        let height = image.height * scale;
        crate::Rect::new(
            area.x + (area.width - width) / 2.0,
            area.y + (area.height - height) / 2.0,
            width,
            height,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Container,
    Text,
    Pressable,
    GestureDetector,
    ScrollView,
    FlashList,
    Input,
    TextArea,
    Image,
    Spacer,
    Stack,
    Icon,
    VirtualRows,
    Progress,
    Skeleton,
    Vector,
    ProgressRing,
    WebView,
}

/// Meaning expressed by a node in semantic renderers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Semantic {
    #[default]
    Auto,
    Header,
    Navigation,
    Main,
    Section,
    Footer,
    Heading(u8),
    Paragraph,
    Form,
    FieldLabel,
    Submit,
    Link,
    AppLink,
    List,
    ListItem,
    Status,
    Inline,
    FieldLabelFor(u64),
    FieldDescription(u64),
    RadioGroup,
    Table,
    TableHeader,
    TableBody,
    TableRow,
    ColumnHeader(Option<bool>),
    TableCell,
    SelectTrigger {
        list: u64,
        active: Option<u64>,
        open: bool,
        searchable: bool,
    },
    SelectSearch {
        trigger: u64,
        list: u64,
        active: Option<u64>,
    },
    ListBox {
        multiple: bool,
    },
    ListOption {
        selected: bool,
        active: bool,
    },
    Presentation,
    Aside,
    CalendarGrid,
    CalendarRow,
    CalendarWeekday,
    CalendarCell {
        selected: bool,
    },
    CalendarDay {
        active: bool,
        today: bool,
    },
    PickerTrigger {
        open: bool,
    },
    ToastStack,
    ToastMessage {
        urgent: bool,
    },
    TemporalInput,
    Temporal {
        date: Option<crate::Date>,
        time: Option<crate::Time>,
    },
    Group,
    DisclosureFrame {
        trigger: u64,
    },
    DisclosureTrigger {
        panel: u64,
        open: bool,
    },
    DisclosurePanel {
        trigger: u64,
    },
    PinInput {
        length: u8,
        masked: bool,
    },
    TabList,
    Tab {
        panel: u64,
    },
    TabPanel {
        tab: u64,
    },
    FileImage,
    VideoSurface(u64),
    DisclosureIndicator {
        panel: u64,
        milliseconds: u32,
    },
}

/// Data belongs to the list. Only the rows near the viewport are laid out and painted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashItem {
    pub key: u64,
    pub title: String,
    pub subtitle: String,
}

impl FlashItem {
    pub fn new(key: u64, title: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Self {
            key,
            title: title.into(),
            subtitle: subtitle.into(),
        }
    }
}
