#[cfg(feature = "i18n")]
use crate::i18n::TextDirection;
use crate::navigation::NavigationFrame;
use crate::style::{GridAxis, GridLine, Overflow, Query, Style, Utility};
use crate::{
    Action, ActionKind, Align, Basis, Color, ContextMenu, Cursor, Direction, Distribution, Edges,
    FileDialog, FlashItem, FlexWrap, Gesture, ImageFit, Layout, MenuItem, MenuStyle, Model, Node,
    NodeKind, PhotoKind, PhotoPicker, Point, Semantic, Track, View, WindowCommand, WindowControl,
    WindowSpec,
};
use crate::{
    Animate, ColorRole, ColorToken, Easing, Hue, Keyframe, Motion, Property, Repeat, StyleRule,
    Theme, Timing, Transition, Vector, VectorPath, When, WorkletCommand,
};
use crate::{
    AnimationOptions, Entering, Exiting, LayoutPreset, LayoutTransition, NumberFormat, Pose,
    PresenceMode, ReduceMotion, Spring,
    animation::{NumberSpec, PhaseClip, PresenceSpec, RingSpec},
};
use crate::{Drawing, Graphic, Rect, Stroke, TextAnchor};
use crate::{
    ImageCrop, Inline, InlineImage, RichChange, RichCommand, RichDocument, Size, TextBlock,
    TextStyle,
};

pub(super) const MAX_PACKET: usize = 32 * 1024 * 1024;

pub(super) trait Wire: Sized {
    fn write(&self, bytes: &mut Vec<u8>);
    fn read(bytes: &mut Reader<'_>) -> Option<Self>;
}

pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    depth: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.bytes.split_at_checked(length)?;
        self.bytes = rest;
        Some(part)
    }
}
pub(super) fn decode<T: Wire>(bytes: &[u8]) -> Option<T> {
    if bytes.len() > MAX_PACKET {
        return None;
    }
    let mut reader = Reader { bytes, depth: 0 };
    let value = T::read(&mut reader)?;
    reader.bytes.is_empty().then_some(value)
}

pub(super) fn encode<T: Wire>(value: &T) -> Vec<u8> {
    let mut bytes = Vec::new();
    value.write(&mut bytes);
    bytes
}

macro_rules! primitive {
    ($($ty:ty),+) => {$(
        impl Wire for $ty {
            fn write(&self, to: &mut Vec<u8>) { to.extend_from_slice(&self.to_le_bytes()); }
            fn read(from: &mut Reader<'_>) -> Option<Self> {
                Some(Self::from_le_bytes(from.take(std::mem::size_of::<Self>())?.try_into().ok()?))
            }
        }
    )+};
}
primitive!(u8, u16, u32, u64, f32, f64);
impl Wire for char {
    fn write(&self, to: &mut Vec<u8>) {
        u32::from(*self).write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        char::from_u32(u32::read(from)?)
    }
}
impl Wire for crate::Date {
    fn write(&self, to: &mut Vec<u8>) {
        self.day_number().write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Self::from_day_number(u32::read(from)?)
    }
}
impl Wire for crate::Time {
    fn write(&self, to: &mut Vec<u8>) {
        self.seconds().write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Self::from_seconds(u32::read(from)?)
    }
}
impl Wire for usize {
    fn write(&self, to: &mut Vec<u8>) {
        (*self as u64).write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        u64::read(from)?.try_into().ok()
    }
}
impl Wire for bool {
    fn write(&self, to: &mut Vec<u8>) {
        (*self as u8).write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}
impl Wire for String {
    fn write(&self, to: &mut Vec<u8>) {
        self.len().write(to);
        to.extend_from_slice(self.as_bytes());
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let length = usize::read(from)?;
        Some(std::str::from_utf8(from.take(length)?).ok()?.to_owned())
    }
}
impl<T: Wire> Wire for Vec<T> {
    fn write(&self, to: &mut Vec<u8>) {
        self.len().write(to);
        for item in self {
            item.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let length = usize::read(from)?;
        if length > from.bytes.len() || length > 500_000 {
            return None;
        }
        let mut items = Vec::with_capacity(length.min(256));
        for _ in 0..length {
            items.push(T::read(from)?);
        }
        Some(items)
    }
}
impl<T: Wire> Wire for Option<T> {
    fn write(&self, to: &mut Vec<u8>) {
        self.is_some().write(to);
        if let Some(value) = self {
            value.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        if bool::read(from)? {
            Some(Some(T::read(from)?))
        } else {
            Some(None)
        }
    }
}
impl<A: Wire, B: Wire> Wire for (A, B) {
    fn write(&self, to: &mut Vec<u8>) {
        self.0.write(to);
        self.1.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some((A::read(from)?, B::read(from)?))
    }
}

impl<T: Wire> Wire for Box<T> {
    fn write(&self, to: &mut Vec<u8>) {
        self.as_ref().write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Box::new(T::read(from)?))
    }
}

macro_rules! record {
    ($ty:ident: $($field:ident),+ $(,)?) => {
        impl Wire for $ty {
            fn write(&self,to:&mut Vec<u8>) { $(self.$field.write(to);)+ }
            fn read(from:&mut Reader<'_>) -> Option<Self> {
                Some(Self { $($field: Wire::read(from)?,)+ })
            }
        }
    };
}
macro_rules! flags {
    ($ty:ident: $($case:ident),+ $(,)?) => {
        impl Wire for $ty {
            fn write(&self,to:&mut Vec<u8>) {
                let cases = [$(Self::$case,)+];
                (cases.iter().position(|value| value == self).unwrap() as u8).write(to);
            }
            fn read(from:&mut Reader<'_>) -> Option<Self> {
                [$(Self::$case,)+].get(u8::read(from)? as usize).copied()
            }
        }
    };
}
use crate::widgets::feed::{IndexedRows, RowMetrics, Rows};
record!(RowMetrics: keys, offsets, report);
record!(IndexedRows: first, count, report, initial, copy, select_all);
impl Wire for Rows {
    fn write(&self, output: &mut Vec<u8>) {
        self.0.as_ref().write(output);
    }
    fn read(input: &mut Reader<'_>) -> Option<Self> {
        let metrics = RowMetrics::read(input)?;
        if metrics.offsets.len() != metrics.keys.len().checked_add(1)?
            || metrics.offsets.first() != Some(&0.0)
            || metrics
                .offsets
                .windows(2)
                .any(|pair| !pair[1].is_finite() || pair[1] <= pair[0])
        {
            return None;
        }
        Some(Self(metrics.into()))
    }
}

flags!(Direction: Column, Row, ColumnReverse, RowReverse);
flags!(Layout: Flex, Grid);
flags!(FlexWrap: NoWrap, Wrap, WrapReverse);
flags!(Distribution: Start, Center, End, SpaceBetween, SpaceAround, SpaceEvenly, Stretch, Normal, CenterSafe, EndSafe, Baseline);
use crate::{
    CheckState, InputKind, TextAreaGrowth,
    widgets::forms::{Choice, ChoiceKind, FieldInput},
};
use crate::{Layer, Placement, StickySpacing, widgets::layers::LayerKind};
flags!(Placement: Center, Below, Above, Right, Left, TopStart, TopCenter, TopEnd, BottomStart, BottomCenter, BottomEnd, Fill, BottomDock);
flags!(LayerKind: Portal, Popup, Popover, Dialog, Tooltip, Toast);
use crate::widgets::toast::ToastTimer;
record!(ToastTimer: callback,revision,milliseconds,tint);
record!(Layer: kind,anchor,placement,dismiss,outside,outside_passthrough,tooltip_delay_ms,tooltip_hover_only,tooltip_interactive);
use crate::widgets::adaptive_layout::RevealSpec;
record!(RevealSpec: header,cover,radius,snap);
#[cfg(feature = "i18n")]
flags!(TextDirection: Ltr, Rtl);
record!(StickySpacing: top,bottom);
flags!(InputKind: Text, Number, Date, Digits, Phone, Password);
flags!(ChoiceKind: Checkbox, Radio, Switch, Tab);
flags!(CheckState: Unchecked, Checked, Mixed);
record!(FieldInput: kind,read_only,required,invalid,description);
record!(Choice: kind,state,group,tab_stop);

impl Wire for TextAreaGrowth {
    fn write(&self, to: &mut Vec<u8>) {
        self.min_rows.write(to);
        self.max_rows.write(to);
        self.max_height.write(to);
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let growth = Self::new(Wire::read(from)?, Wire::read(from)?);
        let height: Option<f32> = Wire::read(from)?;
        Some(height.map_or(growth, |height| growth.max_height(height)))
    }
}

use crate::KeyboardLiftBehavior;
flags!(KeyboardLiftBehavior: WhenAtEnd, Always);

impl Wire for crate::widgets::keyboard::KeyboardLayout {
    fn write(&self, to: &mut Vec<u8>) {
        match *self {
            Self::Sticky(gap) => {
                0_u8.write(to);
                gap.write(to);
            }
            Self::Dock(gap) => {
                1_u8.write(to);
                gap.write(to);
            }
            Self::Chat(behavior) => {
                2_u8.write(to);
                behavior.write(to);
            }
        }
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::read(from)? {
            0 => Self::Sticky(Wire::read(from)?),
            1 => Self::Dock(Wire::read(from)?),
            2 => Self::Chat(Wire::read(from)?),
            _ => return None,
        })
    }
}

impl Wire for crate::GlobalId {
    fn write(&self, to: &mut Vec<u8>) {
        self.key().write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let key = u64::read(from)?;
        (key != 0).then(|| Self::new(key))
    }
}
flags!(Align: Start, Center, End, Stretch, Normal, CenterSafe, EndSafe, Baseline, BaselineLast);
flags!(ImageFit: Contain, Cover, Stretch, None, ScaleDown);
flags!(WindowControl: Close, Minimize, ToggleMaximized);
flags!(NodeKind: Container, Text, Pressable, GestureDetector, ScrollView, FlashList,
       Input, TextArea, Image, Spacer, Stack, Icon, VirtualRows, Progress, Skeleton, Vector, ProgressRing, WebView);
flags!(ActionKind: Press, LongPress, PanStart, PanMove, PanEnd, Pinch, Cancel, Change, Submit, ItemPress,
    Selection, MenuSelect, TaskSucceeded, TaskFailed, WorkerEvent, FilesSelected, WorkletStarted,
    WorkletProgress, WorkletSucceeded, WorkletFailed, WorkletCancelled, WorkletStopped, Gesture, Pointer, DeepLink, ScrollEnd, Key, FilesCancelled, AnimationEnd, ToastTimeout, Notification, Reorder, WebMessage, System, ScrollViewport);
use crate::dnd::{
    DropAnimation, Layout as SortLayout, Mode as SortMode, PickupAnimation, Role as SortRole,
    Sortable,
};
flags!(SortLayout: Vertical, Horizontal, Grid);
flags!(SortMode: Move, Swap);
record!(PickupAnimation: pose,duration,easing);
record!(DropAnimation: duration,easing,arc);
record!(Sortable: key,action,mode,layout,pickup,drop,reflow_duration,reflow_easing,board,insertion_indicator);

impl Wire for SortRole {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Group(group) => {
                0_u8.write(to);
                group.write(to);
            }
            Self::Item {
                group,
                placeholder,
                overlay,
            } => {
                1_u8.write(to);
                group.write(to);
                placeholder.write(to);
                overlay.write(to);
            }
            Self::Handle { group, item } => {
                2_u8.write(to);
                group.write(to);
                item.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match Wire::read(from)? {
            0_u8 => Some(Self::Group(Wire::read(from)?)),
            1 => Some(Self::Item {
                group: Wire::read(from)?,
                placeholder: Wire::read(from)?,
                overlay: Wire::read(from)?,
            }),
            2 => Some(Self::Handle {
                group: Wire::read(from)?,
                item: Wire::read(from)?,
            }),
            _ => None,
        }
    }
}
record!(Point: x,y);
record!(Rect: x,y,width,height);
record!(Stroke: color,width);
flags!(TextAnchor: Start, Middle, End);
use crate::{
    FlingDirection, GestureBinding, GestureComposition, GestureConfig, GestureEvent, GesturePhase,
    GestureRange, PointerEvent, PointerPhase,
    devtools::{Component, Value},
};
record!(Component: key,name,values,evaluated);
record!(Value: name,kind,value,slot);
flags!(GestureComposition: Competing, Simultaneous);
flags!(FlingDirection: Any, Left, Right, Up, Down);
flags!(GesturePhase: Began, Changed, Ended, Cancelled);
flags!(PointerPhase: Down, Move, Up, Cancel);
record!(GestureRange: min,max);
record!(GestureConfig: slop,pan_distance,pan_activation_x,pan_activation_y,pan_failure_x,pan_failure_y,
    pan_min_velocity,pan_delay_ms,min_pointers,max_pointers,tap_count,tap_max_ms,tap_interval_ms,long_press_ms,
    cancel_outside,fling_velocity,fling_direction,composition);
record!(GestureBinding: gesture,phase,action);
record!(PointerEvent: id,phase,position,milliseconds);
record!(GestureEvent: gesture,phase,position,translation,delta,velocity,scale,rotation,pointers);
record!(Color: r,g,b,a);
record!(Edges: top,right,bottom,left);
record!(FlashItem: key,title,subtitle);
flags!(Theme: Dark, Light);
flags!(Hue: Slate, Gray, Zinc, Neutral, Stone, Red, Orange, Amber, Yellow, Lime, Green, Emerald,
       Teal, Cyan, Sky, Blue, Indigo, Violet, Purple, Fuchsia, Pink, Rose, Graphite, Steel, Copper);
flags!(ColorRole: Background, Sidebar, Surface, Field, Border, Text, Secondary, Muted, Accent,
       AccentHover, AccentSoft, OnAccent, Positive, Control, ControlHover, Selection, Focus, Info,
       Danger, PositiveSoft, Ripple, ProgressStripe, Shadow, WindowClose, WindowMinimize,
       WindowMaximize, InspectOutline, InspectTint);
flags!(Property: Width, Height, Flex, Gap, Padding, PaddingX, PaddingY, Axis, Align, Background,
       Foreground, Border, Radius, FontSize, Bold, Opacity, GridColumns, Ripple, Layout, FlexWrap,
       Justify, AlignContent, AlignSelf, JustifyItems, JustifySelf, RowGap, ColumnGap, Grow,
       Shrink, Basis, BasisPercent, GridRows, Cursor, PaddingTop, PaddingRight, PaddingBottom,
       PaddingLeft, PaddingStart, PaddingEnd, GridColumnSpan, GridColumnStart, GridColumnEnd,
       GridRowSpan, GridRowStart, GridRowEnd, OverflowX, OverflowY, ObjectFit, BorderWidth,
       RingWidth, RingColor, RingOffsetWidth, RingOffsetColor, RingInset, Shadow, ShadowColor,
       Container, GridColumnLine, GridRowLine, OverflowBoth);
flags!(Cursor: Auto, Default, Pointer, Text, Crosshair, Move, Grab, Grabbing, NotAllowed,
       ResizeHorizontal, ResizeVertical);
flags!(Animate: Width, Height, Opacity, TranslateX, TranslateY, Background, Foreground, Progress, Collapse);
flags!(Easing: Linear, EaseOut, EaseInOut, EaseIn, QuadraticIn, QuadraticOut, QuadraticInOut, SineInOut, BackOut);
record!(Style: width,height,flex,shrink,basis,gap,row_gap,column_gap,padding,layout,direction,flex_wrap,
        justify,align,align_content,align_self,justify_items,justify_self,background,foreground,border,radius,
        font,font_size,bold,wrap,blur,blur_fade,ripple,theme,rules,explicit,cursor,transitions,translation,opacity,grid_columns,grid_rows,progress,collapse,utility);
record!(StyleRule: when,query,property,number,color);
record!(Query: viewport_min,viewport_max,container_min,container_max);
flags!(Overflow: Default, Visible, Hidden, Clip, Auto, Scroll);
record!(GridAxis: start,end);
record!(Utility: overflow_x,overflow_y,object_fit,column,row,grid_columns_none,grid_rows_none,
    inline_container,border_width,border_color,ring_width,ring_color,ring_offset,ring_offset_color,
    ring_inset,shadow,shadow_color);
record!(Transition: property,milliseconds,easing);
record!(Timing: milliseconds,delay_ms,easing,repeat,alternate);
record!(Pose: opacity,translation,relative,scale,turn,tilt,skew,origin);
record!(Keyframe: at,pose,easing);
flags!(PresenceMode: Sync, Wait);
flags!(ReduceMotion: System, Always, Never);
record!(PresenceSpec: mode,initial);
record!(Spring: frequency,damping,milliseconds,velocity,clamp);
record!(AnimationOptions: milliseconds,delay_ms,jitter_ms,easing,spring,reduce,finish);
record!(PhaseClip: options,motion);
record!(NumberFormat: decimals,group,decimal,prefix,suffix);
record!(NumberSpec: value,from,format,options);
record!(RingSpec: stroke,track,options);
record!(LayoutTransition: preset,options,entering,exiting,viewport_relative);
use crate::animation::HeroSpec;
record!(HeroSpec: id,duration,easing,destination);
use crate::{GradientStop, LinearGradient, ScrollEdgeFade, ScrollbarVisibility};
flags!(ScrollbarVisibility: Auto, Always);
record!(GradientStop: offset,color);
record!(LinearGradient: start,end,stops);
use crate::shader::{Effect, Material};
flags!(Effect: Sheen, Glass, Orbits, Aurora, Foil, Glow, Dust);
impl Wire for [f32; 4] {
    fn write(&self, to: &mut Vec<u8>) {
        for channel in self {
            channel.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some([
            f32::read(from)?,
            f32::read(from)?,
            f32::read(from)?,
            f32::read(from)?,
        ])
    }
}
record!(Material: effect,primary,secondary,strength,speed);
record!(ScrollEdgeFade: start,end,color);

#[test]
fn shader_material_survives_scene_wire_round_trip() {
    for effect in [Effect::Orbits, Effect::Foil, Effect::Glow, Effect::Dust] {
        let material = Material::new(effect, [0.1, 0.2, 0.3, 1.0], [0.6, 0.5, 0.8, 0.9])
            .strength(1.2)
            .speed(-0.5);
        let node = Node::view().shader_background(material);
        let decoded = decode::<Node>(&encode(&node)).expect("decode node with shader material");
        assert_eq!(decoded.shader.as_deref(), Some(&material));
    }
}

macro_rules! motion_phase {
    ($($phase:ident),+) => {$(
        impl Wire for $phase {
            fn write(&self, to: &mut Vec<u8>) { self.0.write(to); }
            fn read(from: &mut Reader<'_>) -> Option<Self> { Some(Self(Wire::read(from)?)) }
        }
    )+};
}
motion_phase!(Entering, Exiting);

impl Wire for LayoutPreset {
    fn write(&self, to: &mut Vec<u8>) {
        match *self {
            Self::Linear => 0_u8.write(to),
            Self::Sequenced { reverse } => {
                1_u8.write(to);
                reverse.write(to);
            }
            Self::Fading => 2_u8.write(to),
            Self::Jumping { height } => {
                3_u8.write(to);
                height.write(to);
            }
            Self::Curved {
                x,
                y,
                width,
                height,
            } => {
                4_u8.write(to);
                x.write(to);
                y.write(to);
                width.write(to);
                height.write(to);
            }
            Self::EntryExit => 5_u8.write(to),
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::read(from)? {
            0 => Self::Linear,
            1 => Self::Sequenced {
                reverse: Wire::read(from)?,
            },
            2 => Self::Fading,
            3 => Self::Jumping {
                height: Wire::read(from)?,
            },
            4 => Self::Curved {
                x: Wire::read(from)?,
                y: Wire::read(from)?,
                width: Wire::read(from)?,
                height: Wire::read(from)?,
            },
            5 => Self::EntryExit,
            _ => return None,
        })
    }
}

impl Wire for Repeat {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Once => 0_u8.write(to),
            Self::Times(count) => {
                1_u8.write(to);
                count.write(to);
            }
            Self::Forever => 2_u8.write(to),
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Once),
            1 => Some(Self::Times(Wire::read(from)?)),
            2 => Some(Self::Forever),
            _ => None,
        }
    }
}

impl Wire for Motion {
    fn write(&self, to: &mut Vec<u8>) {
        self.timing.write(to);
        self.frames.write(to);
        self.revision.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let timing = Timing::read(from)?;
        let frames = Vec::<Keyframe>::read(from)?
            .into_iter()
            .map(|frame| Keyframe {
                at: Keyframe::new(frame.at).at,
                ..frame
            });
        Some(Self::new(timing, frames).replay(u64::read(from)?))
    }
}

impl Wire for VectorPath {
    fn write(&self, to: &mut Vec<u8>) {
        self.points.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self::new(Vec::<Point>::read(from)?))
    }
}

impl Wire for Vector {
    fn write(&self, to: &mut Vec<u8>) {
        self.size.write(to);
        self.paths.write(to);
        self.stroke.write(to);
        self.timing.write(to);
        self.revision.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let mut vector = Self::new(Size::read(from)?)
            .paths(Vec::<VectorPath>::read(from)?)
            .stroke(f32::read(from)?);
        vector.timing = Wire::read(from)?;
        Some(vector.replay(u64::read(from)?))
    }
}

impl Wire for Drawing {
    fn write(&self, to: &mut Vec<u8>) {
        self.size.write(to);
        self.shapes.write(to);
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self::new(Size::read(from)?, Vec::<Graphic>::read(from)?))
    }
}

impl Wire for Graphic {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Rect {
                bounds,
                radius,
                fill,
            } => {
                0_u8.write(to);
                bounds.write(to);
                radius.write(to);
                fill.write(to);
            }
            Self::Ellipse { bounds, fill } => {
                1_u8.write(to);
                bounds.write(to);
                fill.write(to);
            }
            Self::Path {
                points,
                fill,
                stroke,
                closed,
            } => {
                2_u8.write(to);
                points.write(to);
                fill.write(to);
                stroke.write(to);
                closed.write(to);
            }
            Self::Text {
                at,
                content,
                size,
                fill,
                anchor,
                bold,
            } => {
                3_u8.write(to);
                at.write(to);
                content.write(to);
                size.write(to);
                fill.write(to);
                anchor.write(to);
                bold.write(to);
            }
            Self::Raster { bounds, image, .. } => {
                4_u8.write(to);
                bounds.write(to);
                image.width().write(to);
                image.height().write(to);
                to.extend_from_slice(image.pixels());
            }
        }
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::read(from)? {
            0 => Self::Rect {
                bounds: Wire::read(from)?,
                radius: Wire::read(from)?,
                fill: Wire::read(from)?,
            },
            1 => Self::Ellipse {
                bounds: Wire::read(from)?,
                fill: Wire::read(from)?,
            },
            2 => Self::Path {
                points: Wire::read(from)?,
                fill: Wire::read(from)?,
                stroke: Wire::read(from)?,
                closed: Wire::read(from)?,
            },
            3 => Self::Text {
                at: Wire::read(from)?,
                content: Wire::read(from)?,
                size: Wire::read(from)?,
                fill: Wire::read(from)?,
                anchor: Wire::read(from)?,
                bold: Wire::read(from)?,
            },
            4 => {
                let bounds = Rect::read(from)?;
                let width = u32::read(from)?;
                let height = u32::read(from)?;
                let length = usize::try_from(width)
                    .ok()?
                    .checked_mul(height as usize)?
                    .checked_mul(4)?;
                let bytes = from.take(length)?.to_vec();
                Self::raster(
                    bounds,
                    ffcrate_image::Image::rgba(width, height, bytes).ok()?,
                )
            }
            _ => return None,
        })
    }
}

impl Wire for Basis {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Auto => 0_u8.write(to),
            Self::Pixels(value) => {
                1_u8.write(to);
                value.write(to);
            }
            Self::Percent(value) => {
                2_u8.write(to);
                value.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Auto),
            1 => Some(Self::Pixels(Wire::read(from)?)),
            2 => Some(Self::Percent(Wire::read(from)?)),
            _ => None,
        }
    }
}

impl Wire for GridLine {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Auto => 0_u8.write(to),
            Self::Line(value) => {
                1_u8.write(to);
                (*value as u16).write(to);
            }
            Self::Span(value) => {
                2_u8.write(to);
                value.write(to);
            }
        }
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Auto),
            1 => Some(Self::Line(u16::read(from)? as i16)),
            2 => Some(Self::Span(u16::read(from)?)),
            _ => None,
        }
    }
}

impl Wire for When {
    fn write(&self, to: &mut Vec<u8>) {
        self.0.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self(u8::read(from)?))
    }
}
impl Wire for ColorToken {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Role(value) => {
                0_u8.write(to);
                value.write(to);
            }
            Self::Shade(hue, step) => {
                1_u8.write(to);
                hue.write(to);
                step.write(to);
            }
            Self::Solid(value) => {
                2_u8.write(to);
                value.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Role(Wire::read(from)?)),
            1 => Some(Self::Shade(Wire::read(from)?, Wire::read(from)?)),
            2 => Some(Self::Solid(Wire::read(from)?)),
            _ => None,
        }
    }
}
record!(View: window,route);
record!(WindowSpec: title,route,width,height,fullscreen,custom_chrome,fullscreen_on_maximize);
record!(Action: target,id,kind,window,route,position,target_bounds,delta,scale,value,item,rich,files,gesture,pointer);
record!(FileDialog: title,extensions,multiple,save_name);
flags!(PhotoKind: Images, Videos, ImagesAndVideos);
record!(PhotoPicker: title,kind,limit);
record!(Size: width,height);
record!(ImageCrop: x,y,width,height);
use crate::{TextAlign, TextScript};
flags!(TextAlign: Start, Center, End, Left, Right);
flags!(TextScript: Normal, Sub, Sup);
record!(TextStyle: color,highlight,size,bold,italic,code,block,underline,strike,script);
record!(InlineImage: source,markdown_source,alt,size,crop,fit);
record!(RichDocument: items);
record!(RichChange: document,anchor,caret,style);
record!(NavigationFrame: stack,active,live);
use crate::{MenuPreview, MenuReaction};
record!(ContextMenu: items,style,preview,open);
record!(MenuPreview: blur,hold_ms,reactions);
record!(MenuReaction: emoji,label,action);
record!(MenuStyle: background,foreground,disabled,highlight,border,font,font_size,min_width,row_height,radius);

impl Wire for MenuItem {
    fn write(&self, to: &mut Vec<u8>) {
        self.label.write(to);
        self.action.write(to);
        self.enabled.write(to);
        self.separator.write(to);
        self.children.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        if from.depth > 128 {
            return None;
        }
        let (label, action, enabled, separator) = (
            Wire::read(from)?,
            Wire::read(from)?,
            Wire::read(from)?,
            Wire::read(from)?,
        );
        from.depth += 1;
        let children = Wire::read(from);
        from.depth -= 1;
        Some(Self {
            label,
            action,
            enabled,
            separator,
            children: children?,
        })
    }
}

impl Wire for Inline {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Text { text, style } => {
                0_u8.write(to);
                text.write(to);
                style.write(to);
            }
            Self::Image(image) => {
                1_u8.write(to);
                image.write(to);
            }
            Self::Widget { node, size, label } => {
                2_u8.write(to);
                node.write(to);
                size.write(to);
                label.write(to);
            }
            Self::Link {
                text,
                destination,
                style,
            } => {
                3_u8.write(to);
                text.write(to);
                destination.write(to);
                style.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Text {
                text: Wire::read(from)?,
                style: Wire::read(from)?,
            }),
            1 => Some(Self::Image(Wire::read(from)?)),
            2 => Some(Self::Widget {
                node: Box::new(Wire::read(from)?),
                size: Wire::read(from)?,
                label: Wire::read(from)?,
            }),
            3 => Some(Self::Link {
                text: Wire::read(from)?,
                destination: Wire::read(from)?,
                style: Wire::read(from)?,
            }),
            _ => None,
        }
    }
}

impl Wire for TextBlock {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Plain => 0_u8.write(to),
            Self::Heading(level) => {
                1_u8.write(to);
                level.write(to);
            }
            Self::Quote => 2_u8.write(to),
            Self::ListItem => 3_u8.write(to),
            Self::Code => 4_u8.write(to),
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::read(from)? {
            0 => Self::Plain,
            1 => Self::Heading(Wire::read(from)?),
            2 => Self::Quote,
            3 => Self::ListItem,
            4 => Self::Code,
            _ => return None,
        })
    }
}

impl Wire for RichCommand {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Insert(value) => {
                0_u8.write(to);
                value.write(to);
            }
            Self::Color(value) => {
                1_u8.write(to);
                value.write(to);
            }
            Self::Highlight(value) => {
                2_u8.write(to);
                value.write(to);
            }
            Self::FontSize(value) => {
                3_u8.write(to);
                value.write(to);
            }
            Self::ToggleBold => 4_u8.write(to),
            Self::ImageSize(value) => {
                5_u8.write(to);
                value.write(to);
            }
            Self::ImageFit(value) => {
                6_u8.write(to);
                value.write(to);
            }
            Self::ImageCrop(value) => {
                7_u8.write(to);
                value.write(to);
            }
            Self::SelectAll => 8_u8.write(to),
            Self::Undo => 9_u8.write(to),
            Self::Redo => 10_u8.write(to),
            Self::ClearFormatting => 11_u8.write(to),
            Self::ReplaceDocument(value) => {
                12_u8.write(to);
                value.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::read(from)? {
            0 => Self::Insert(Wire::read(from)?),
            1 => Self::Color(Wire::read(from)?),
            2 => Self::Highlight(Wire::read(from)?),
            3 => Self::FontSize(Wire::read(from)?),
            4 => Self::ToggleBold,
            5 => Self::ImageSize(Wire::read(from)?),
            6 => Self::ImageFit(Wire::read(from)?),
            7 => Self::ImageCrop(Wire::read(from)?),
            8 => Self::SelectAll,
            9 => Self::Undo,
            10 => Self::Redo,
            11 => Self::ClearFormatting,
            12 => Self::ReplaceDocument(Wire::read(from)?),
            _ => return None,
        })
    }
}

impl Wire for Gesture {
    fn write(&self, to: &mut Vec<u8>) {
        self.0.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self(u16::read(from)?))
    }
}
impl Wire for Track {
    fn write(&self, to: &mut Vec<u8>) {
        let (tag, value) = match *self {
            Self::Pixels(v) => (0_u8, v),
            Self::Fr(v) => (1, v),
        };
        (tag, value).write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let (tag, value) = <(u8, f32)>::read(from)?;
        match tag {
            0 => Some(Self::Pixels(value)),
            1 => Some(Self::Fr(value)),
            _ => None,
        }
    }
}
impl Wire for Model {
    fn write(&self, to: &mut Vec<u8>) {
        self.0.len().write(to);
        for (key, value) in &self.0 {
            key.write(to);
            value.write(to);
        }
        #[cfg(feature = "safe-area")]
        {
            self.3.standalone.len().write(to);
            for (window, area) in &self.3.standalone {
                window.write(to);
                area.write(to);
            }
        }
        #[cfg(all(feature = "dimensions", feature = "orientation"))]
        {
            self.3.viewports.len().write(to);
            for (window, viewport) in &self.3.viewports {
                window.write(to);
                viewport.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            0: Vec::<(String, String)>::read(from)?.into_iter().collect(),
            #[cfg(feature = "safe-area")]
            3: crate::runtime::safe_area::Measurements {
                standalone: Vec::<(u64, crate::SafeArea)>::read(from)?
                    .into_iter()
                    .collect(),
                #[cfg(all(feature = "dimensions", feature = "orientation"))]
                viewports: Vec::<(u64, crate::runtime::viewport::ViewportHistory)>::read(from)?
                    .into_iter()
                    .collect(),
            },
            ..Self::default()
        })
    }
}

#[cfg(test)]
#[test]
fn window_fullscreen_maximize_policy_survives_scene_wire_round_trip() {
    let standard = WindowSpec::new("A window", "main", 800, 600);
    assert!(!standard.fullscreen_on_maximize);
    let borderless = standard.custom_chrome(true).fullscreen_on_maximize(true);
    assert_eq!(decode::<WindowSpec>(&encode(&borderless)), Some(borderless));
}

#[cfg(test)]
#[test]
fn window_placement_is_preserved_in_reloadable_scenes() {
    use crate::WindowPlacement;

    let mut model = Model::default();
    assert!(model.set_window_placement(3, WindowPlacement::Maximized));
    assert!(model.set_window_placement(4, WindowPlacement::Fullscreen));
    assert!(!model.set_window_placement(3, WindowPlacement::Maximized));
    let mut reloaded: Model = decode(&encode(&model)).unwrap();
    assert_eq!(reloaded.window_placement(3), WindowPlacement::Maximized);
    assert_eq!(reloaded.window_placement(4), WindowPlacement::Fullscreen);
    assert!(reloaded.set_window_placement(3, WindowPlacement::Restored));
    assert_eq!(reloaded.window_placement(3), WindowPlacement::Restored);
    assert_eq!(reloaded.window_placement(4), WindowPlacement::Fullscreen);
}

#[cfg(test)]
#[test]
fn sortable_metadata_survives_scene_wire_round_trip() {
    use crate::dnd::ItemPlacement;

    let group = Sortable::new(81, 91, SortMode::Swap)
        .layout(SortLayout::Grid)
        .pickup_animation(PickupAnimation::tilt())
        .drop_animation(DropAnimation::arc());
    let view = group.container(Node::grid().child(group.item_with(21, |placement| {
        Some(match placement {
            ItemPlacement::Inline => Node::column().child(group.handle(21, 31, "Card")),
            ItemPlacement::Placeholder => Node::label().text("Free slot"),
            ItemPlacement::Overlay => Node::label().text("Moving card"),
        })
    })));
    let decoded: Node = decode(&encode(&view)).unwrap();
    assert_eq!(decoded, view);
    let drop = group.dropped(21, 22).unwrap();
    let decoded: Action = decode(&encode(&drop)).unwrap();
    assert_eq!(decoded.reorder(), drop.reorder());
}

#[cfg(test)]
#[test]
fn scroll_boundary_survives_scene_wire_round_trip() {
    let surface = Node::column()
        .scroll_boundary()
        .pointer_surface(15)
        .backdrop_blur_fade(18.0)
        .child(Node::scroll_view().key(14));
    let decoded: Node = decode(&encode(&surface)).unwrap();
    assert_eq!(decoded, surface);
}

#[cfg(feature = "safe-area")]
mod safe_area_wire {
    use super::*;
    use crate::{Insets, SafeArea};

    impl Wire for Insets {
        fn write(&self, to: &mut Vec<u8>) {
            for side in [self.top(), self.right(), self.bottom(), self.left()] {
                side.write(to);
            }
        }
        fn read(from: &mut Reader<'_>) -> Option<Self> {
            Some(Self::new(
                f32::read(from)?,
                f32::read(from)?,
                f32::read(from)?,
                f32::read(from)?,
            ))
        }
    }

    impl Wire for SafeArea {
        fn write(&self, to: &mut Vec<u8>) {
            self.insets().write(to);
            self.system_insets().write(to);
        }
        fn read(from: &mut Reader<'_>) -> Option<Self> {
            Some(Self::new(Insets::read(from)?, Insets::read(from)?))
        }
    }

    #[cfg(test)]
    #[test]
    fn safe_area_survives_scene_wire_round_trip() {
        let mut model = Model::default();
        let system = Insets::new(61.0, 2.0, 34.0, 4.0);
        let area = SafeArea::from_window(system).consume(Insets::new(61.0, 0.0, 0.0, 0.0));
        model.publish_safe_area(10, area);
        #[cfg(all(feature = "dimensions", feature = "orientation"))]
        {
            use crate::{Dimensions, Extent, Orientation, ViewportSample};
            model.publish_viewport(
                20,
                ViewportSample::new(
                    Dimensions::new(Extent::new(402.0, 874.0), 3.0).with_safe_area_metrics(area),
                    Orientation::default(),
                ),
            );
        }
        let decoded: Model = super::decode(&super::encode(&model)).unwrap();
        assert_eq!(decoded.safe_area(10), Some(area));
        #[cfg(all(feature = "dimensions", feature = "orientation"))]
        assert_eq!(decoded.viewport(20).unwrap().safe_area(), area);
    }
}

#[cfg(all(feature = "dimensions", feature = "orientation"))]
mod viewport_wire {
    use super::*;
    use crate::{
        DeviceOrientation, Dimensions, Extent, Orientation, Rotation, SafeArea, ScreenOrientation,
        ViewportSnapshot, runtime::viewport::ViewportHistory,
    };

    flags!(DeviceOrientation: Unknown, PortraitUp, PortraitDown, LandscapeLeft, LandscapeRight, FaceUp, FaceDown);
    flags!(ScreenOrientation: Unknown, Portrait, Landscape);
    flags!(Rotation: Zero, Right, Inverted, Left);
    record!(Orientation: device,screen,rotation);
    record!(ViewportSnapshot: revision,dimensions,orientation);
    record!(ViewportHistory: current,measured);

    impl Wire for Extent {
        fn write(&self, to: &mut Vec<u8>) {
            self.width().write(to);
            self.height().write(to);
        }
        fn read(from: &mut Reader<'_>) -> Option<Self> {
            Some(Self::new(f32::read(from)?, f32::read(from)?))
        }
    }

    impl Wire for Dimensions {
        fn write(&self, to: &mut Vec<u8>) {
            self.window().write(to);
            self.scale().write(to);
            self.root().write(to);
            self.visible().write(to);
            self.safe_area_metrics().write(to);
            self.screen().write(to);
        }
        fn read(from: &mut Reader<'_>) -> Option<Self> {
            let measured = Self::new(Extent::read(from)?, f32::read(from)?)
                .with_root(Extent::read(from)?)
                .with_visible(Extent::read(from)?)
                .with_safe_area_metrics(SafeArea::read(from)?);
            Some(
                Option::<Extent>::read(from)?
                    .map_or(measured, |screen| measured.with_screen(screen)),
            )
        }
    }
}
impl Wire for WindowCommand {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Open(spec) => {
                0_u8.write(to);
                spec.write(to);
            }
            Self::Close(id) => {
                1_u8.write(to);
                id.write(to);
            }
            Self::ToggleFullscreen(id) => {
                2_u8.write(to);
                id.write(to);
            }
            Self::Edit {
                window,
                target,
                command,
            } => {
                3_u8.write(to);
                window.write(to);
                target.write(to);
                command.write(to);
            }
            Self::Show(spec) => {
                4_u8.write(to);
                spec.write(to);
            }
            Self::ToggleMaximized(id) => {
                5_u8.write(to);
                id.write(to);
            }
            Self::Minimize(id) => {
                6_u8.write(to);
                id.write(to);
            }
            Self::Quit => 7_u8.write(to),
            Self::RunTask(id) => {
                8_u8.write(to);
                id.write(to);
            }
            Self::ToggleMenuBarExtra => 9_u8.write(to),
            Self::RunTaskWith { task, input } => {
                10_u8.write(to);
                task.write(to);
                input.write(to);
            }
            Self::ChooseFiles { action, dialog } => {
                11_u8.write(to);
                action.write(to);
                dialog.write(to);
            }
            Self::CopyText(value) => {
                12_u8.write(to);
                value.write(to);
            }
            Self::Worklet(command) => {
                13_u8.write(to);
                command.write(to);
            }
            Self::FocusWidget {
                window,
                target,
                select_all,
            } => {
                14_u8.write(to);
                window.write(to);
                target.write(to);
                select_all.write(to);
            }
            Self::OpenBrowser(url) => {
                15_u8.write(to);
                url.write(to);
            }
            Self::ExportDocuments { action, paths } => {
                16_u8.write(to);
                action.write(to);
                paths.write(to);
            }
            Self::Notification(request) => {
                18_u8.write(to);
                request.callback.write(to);
                crate::notifications::wire::operation(&request.operation).write(to);
            }
            Self::ChoosePhotos { action, picker } => {
                17_u8.write(to);
                action.write(to);
                picker.write(to);
            }
            Self::ReleaseFile(source) => {
                19_u8.write(to);
                source.write(to);
            }
            Self::ChooseDirectory {
                action,
                title,
                initial_directory,
            } => {
                20_u8.write(to);
                action.write(to);
                title.write(to);
                initial_directory.write(to);
            }
            Self::DebugDiagnostic(report) => {
                21_u8.write(to);
                report.error.write(to);
                report.message.write(to);
                report.source.write(to);
            }
            Self::System(request) => {
                22_u8.write(to);
                request.action.write(to);
                request.encode().write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Open(WindowSpec::read(from)?)),
            1 => Some(Self::Close(u64::read(from)?)),
            2 => Some(Self::ToggleFullscreen(u64::read(from)?)),
            3 => Some(Self::Edit {
                window: Wire::read(from)?,
                target: Wire::read(from)?,
                command: Wire::read(from)?,
            }),
            4 => Some(Self::Show(Wire::read(from)?)),
            5 => Some(Self::ToggleMaximized(Wire::read(from)?)),
            6 => Some(Self::Minimize(Wire::read(from)?)),
            7 => Some(Self::Quit),
            8 => Some(Self::RunTask(Wire::read(from)?)),
            9 => Some(Self::ToggleMenuBarExtra),
            10 => Some(Self::RunTaskWith {
                task: Wire::read(from)?,
                input: Wire::read(from)?,
            }),
            11 => Some(Self::ChooseFiles {
                action: Wire::read(from)?,
                dialog: Wire::read(from)?,
            }),
            12 => Some(Self::CopyText(Wire::read(from)?)),
            13 => Some(Self::Worklet(Wire::read(from)?)),
            14 => Some(Self::FocusWidget {
                window: Wire::read(from)?,
                target: Wire::read(from)?,
                select_all: Wire::read(from)?,
            }),
            15 => Some(Self::OpenBrowser(Wire::read(from)?)),
            16 => Some(Self::ExportDocuments {
                action: Wire::read(from)?,
                paths: Wire::read(from)?,
            }),
            18 => {
                let callback = u64::read(from)?;
                let operation = crate::notifications::wire::decode_operation(&String::read(from)?)?;
                Some(Self::Notification(crate::notifications::Request::new(
                    callback, operation,
                )))
            }
            17 => Some(Self::ChoosePhotos {
                action: Wire::read(from)?,
                picker: Wire::read(from)?,
            }),
            19 => Some(Self::ReleaseFile(Wire::read(from)?)),
            20 => Some(Self::ChooseDirectory {
                action: Wire::read(from)?,
                title: Wire::read(from)?,
                initial_directory: Wire::read(from)?,
            }),
            21 => Some(Self::DebugDiagnostic(
                crate::devtools::diagnostics::Report {
                    error: Wire::read(from)?,
                    message: Wire::read(from)?,
                    source: Wire::read(from)?,
                },
            )),
            22 => {
                let action = u64::read(from)?;
                Some(Self::System(crate::system::Request::decode(
                    action,
                    &String::read(from)?,
                )?))
            }
            _ => None,
        }
    }
}

impl Wire for crate::devtools::diagnostics::SourceFrame {
    fn write(&self, to: &mut Vec<u8>) {
        self.file.write(to);
        self.line.write(to);
        self.column.write(to);
        self.lines.write(to);
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            file: Wire::read(from)?,
            line: Wire::read(from)?,
            column: Wire::read(from)?,
            lines: Wire::read(from)?,
        })
    }
}

impl Wire for Semantic {
    fn write(&self, to: &mut Vec<u8>) {
        let tag: u8 = match self {
            Self::Auto => 0,
            Self::Header => 1,
            Self::Navigation => 2,
            Self::Main => 3,
            Self::Section => 4,
            Self::Footer => 5,
            Self::Paragraph => 6,
            Self::Form => 7,
            Self::FieldLabel => 8,
            Self::Submit => 9,
            Self::Link => 10,
            Self::List => 11,
            Self::ListItem => 12,
            Self::Status => 13,
            Self::AppLink => 15,
            Self::Inline => 16,
            Self::RadioGroup => 17,
            Self::Table => 18,
            Self::TableHeader => 19,
            Self::TableBody => 20,
            Self::TableRow => 21,
            Self::TableCell => 22,
            Self::Presentation => 30,
            Self::Aside => 31,
            Self::CalendarGrid => 32,
            Self::CalendarRow => 33,
            Self::CalendarWeekday => 34,
            Self::CalendarCell { selected } => {
                35_u8.write(to);
                selected.write(to);
                return;
            }
            Self::CalendarDay { active, today } => {
                36_u8.write(to);
                active.write(to);
                today.write(to);
                return;
            }
            Self::PickerTrigger { open } => {
                37_u8.write(to);
                open.write(to);
                return;
            }
            Self::ToastMessage { urgent } => {
                40_u8.write(to);
                urgent.write(to);
                return;
            }
            Self::ToastStack => 50,
            Self::TemporalInput => 38,
            Self::Group => 41,
            Self::DisclosureTrigger { panel, open } => {
                42_u8.write(to);
                panel.write(to);
                open.write(to);
                return;
            }
            Self::DisclosurePanel { trigger } => {
                43_u8.write(to);
                trigger.write(to);
                return;
            }
            Self::PinInput { length, masked } => {
                44_u8.write(to);
                length.write(to);
                masked.write(to);
                return;
            }
            Self::TabList => 45,
            Self::Tab { panel } => {
                46_u8.write(to);
                panel.write(to);
                return;
            }
            Self::TabPanel { tab } => {
                47_u8.write(to);
                tab.write(to);
                return;
            }
            Self::FileImage => 48,
            Self::VideoSurface(player) => {
                51_u8.write(to);
                player.write(to);
                return;
            }
            Self::DisclosureFrame { trigger } => {
                49_u8.write(to);
                trigger.write(to);
                return;
            }
            Self::DisclosureIndicator {
                panel,
                milliseconds,
            } => {
                52_u8.write(to);
                panel.write(to);
                milliseconds.write(to);
                return;
            }
            Self::Temporal { date, time } => {
                39_u8.write(to);
                date.write(to);
                time.write(to);
                return;
            }
            Self::FieldLabelFor(key) => {
                23_u8.write(to);
                key.write(to);
                return;
            }
            Self::FieldDescription(key) => {
                24_u8.write(to);
                key.write(to);
                return;
            }
            Self::ColumnHeader(sort) => {
                25_u8.write(to);
                sort.write(to);
                return;
            }
            Self::SelectTrigger {
                list,
                active,
                open,
                searchable,
            } => {
                26_u8.write(to);
                list.write(to);
                active.write(to);
                open.write(to);
                searchable.write(to);
                return;
            }
            Self::SelectSearch {
                trigger,
                list,
                active,
            } => {
                27_u8.write(to);
                trigger.write(to);
                list.write(to);
                active.write(to);
                return;
            }
            Self::ListBox { multiple } => {
                28_u8.write(to);
                multiple.write(to);
                return;
            }
            Self::ListOption { selected, active } => {
                29_u8.write(to);
                selected.write(to);
                active.write(to);
                return;
            }
            Self::Heading(level) => {
                14_u8.write(to);
                level.write(to);
                return;
            }
        };
        tag.write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::read(from)? {
            0 => Self::Auto,
            1 => Self::Header,
            2 => Self::Navigation,
            3 => Self::Main,
            4 => Self::Section,
            5 => Self::Footer,
            6 => Self::Paragraph,
            7 => Self::Form,
            8 => Self::FieldLabel,
            9 => Self::Submit,
            10 => Self::Link,
            11 => Self::List,
            12 => Self::ListItem,
            13 => Self::Status,
            14 => Self::Heading(Wire::read(from)?),
            15 => Self::AppLink,
            16 => Self::Inline,
            17 => Self::RadioGroup,
            18 => Self::Table,
            19 => Self::TableHeader,
            20 => Self::TableBody,
            21 => Self::TableRow,
            22 => Self::TableCell,
            23 => Self::FieldLabelFor(Wire::read(from)?),
            24 => Self::FieldDescription(Wire::read(from)?),
            25 => Self::ColumnHeader(Wire::read(from)?),
            26 => Self::SelectTrigger {
                list: Wire::read(from)?,
                active: Wire::read(from)?,
                open: Wire::read(from)?,
                searchable: Wire::read(from)?,
            },
            27 => Self::SelectSearch {
                trigger: Wire::read(from)?,
                list: Wire::read(from)?,
                active: Wire::read(from)?,
            },
            28 => Self::ListBox {
                multiple: Wire::read(from)?,
            },
            29 => Self::ListOption {
                selected: Wire::read(from)?,
                active: Wire::read(from)?,
            },
            30 => Self::Presentation,
            31 => Self::Aside,
            32 => Self::CalendarGrid,
            33 => Self::CalendarRow,
            34 => Self::CalendarWeekday,
            35 => Self::CalendarCell {
                selected: Wire::read(from)?,
            },
            36 => Self::CalendarDay {
                active: Wire::read(from)?,
                today: Wire::read(from)?,
            },
            37 => Self::PickerTrigger {
                open: Wire::read(from)?,
            },
            38 => Self::TemporalInput,
            40 => Self::ToastMessage {
                urgent: Wire::read(from)?,
            },
            39 => Self::Temporal {
                date: Wire::read(from)?,
                time: Wire::read(from)?,
            },
            41 => Self::Group,
            42 => Self::DisclosureTrigger {
                panel: Wire::read(from)?,
                open: Wire::read(from)?,
            },
            43 => Self::DisclosurePanel {
                trigger: Wire::read(from)?,
            },
            44 => Self::PinInput {
                length: Wire::read(from)?,
                masked: Wire::read(from)?,
            },
            45 => Self::TabList,
            46 => Self::Tab {
                panel: Wire::read(from)?,
            },
            47 => Self::TabPanel {
                tab: Wire::read(from)?,
            },
            48 => Self::FileImage,
            49 => Self::DisclosureFrame {
                trigger: Wire::read(from)?,
            },
            50 => Self::ToastStack,
            51 => Self::VideoSurface(Wire::read(from)?),
            52 => Self::DisclosureIndicator {
                panel: Wire::read(from)?,
                milliseconds: Wire::read(from)?,
            },
            _ => return None,
        })
    }
}

impl Wire for WorkletCommand {
    fn write(&self, to: &mut Vec<u8>) {
        match self {
            Self::Spawn {
                lane,
                program,
                name,
            } => {
                0_u8.write(to);
                lane.write(to);
                program.write(to);
                name.write(to);
            }
            Self::Run { lane, input } => {
                1_u8.write(to);
                lane.write(to);
                input.write(to);
            }
            Self::Cancel(lane) => {
                2_u8.write(to);
                lane.write(to);
            }
            Self::Stop(lane) => {
                3_u8.write(to);
                lane.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match u8::read(from)? {
            0 => Some(Self::Spawn {
                lane: Wire::read(from)?,
                program: Wire::read(from)?,
                name: Wire::read(from)?,
            }),
            1 => Some(Self::Run {
                lane: Wire::read(from)?,
                input: Wire::read(from)?,
            }),
            2 => Some(Self::Cancel(Wire::read(from)?)),
            3 => Some(Self::Stop(Wire::read(from)?)),
            _ => None,
        }
    }
}
impl Wire for crate::devtools::ViewSource {
    fn write(&self, to: &mut Vec<u8>) {
        self.file.len().write(to);
        to.extend_from_slice(self.file.as_bytes());
        self.line.write(to);
        self.column.write(to);
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            file: String::read(from)?.into(),
            line: Wire::read(from)?,
            column: Wire::read(from)?,
        })
    }
}

impl Wire for Node {
    fn write(&self, to: &mut Vec<u8>) {
        #[cfg(feature = "i18n")]
        self.reading_direction.write(to);
        self.kind.write(to);
        #[cfg(feature = "webview")]
        {
            self.web_view.write(to);
            self.web_view_regions.write(to);
        }
        self.key.write(to);
        self.global.write(to);
        self.layer.write(to);
        self.toast.write(to);
        self.toast_waiting.write(to);
        self.sticky.write(to);
        self.keyboard.write(to);
        self.reveal.write(to);
        self.motion.write(to);
        self.presence.write(to);
        self.entering.write(to);
        self.exiting.write(to);
        self.layout_motion.write(to);
        self.hero.write(to);
        self.number_motion.write(to);
        self.ring.write(to);
        self.vector.write(to);
        self.gradient.write(to);
        self.shader.write(to);
        self.drawing.write(to);
        self.input_options.write(to);
        self.text_area_growth.write(to);
        self.input_mask.write(to);
        self.choice.write(to);
        self.file_drop.write(to);
        self.sortable.write(to);
        self.action.write(to);
        self.action_item.write(to);
        self.enabled.write(to);
        self.inert.write(to);
        self.clip_contents.write(to);
        self.loading.write(to);
        self.selected.write(to);
        self.style.write(to);
        self.text.write(to);
        self.placeholder.write(to);
        self.tracks.write(to);
        self.row_tracks.write(to);
        self.grid_cell
            .map(|[column, row, across, down]| ((column, row), (across, down)))
            .write(to);
        self.gestures.write(to);
        self.gesture_config.write(to);
        self.gesture_bindings.write(to);
        self.pointer_action.write(to);
        self.pointer_surface.write(to);
        self.scroll_end_action.write(to);
        self.scroll_boundary.write(to);
        self.scrollbar.write(to);
        self.content_padding.write(to);
        self.scroll_auto_height.write(to);
        self.scroll_edge_fade.write(to);
        self.fit.write(to);
        self.row_height.write(to);
        self.anchored_rows.write(to);
        self.indexed_rows.write(to);
        self.overscan.write(to);
        self.items.write(to);
        self.count.write(to);
        self.window_drag.write(to);
        self.window_control.write(to);
        self.menu.write(to);
        self.navigation.write(to);
        self.semantic.write(to);
        self.href.write(to);
        self.accessible_name.write(to);
        self.components.write(to);
        self.view_source.write(to);
        self.children.write(to);
        self.document.write(to);
        self.text_align.write(to);
        self.line_height.write(to);
    }

    fn read(from: &mut Reader<'_>) -> Option<Self> {
        if from.depth > 128 {
            return None;
        }
        let mut node = Self {
            #[cfg(feature = "i18n")]
            reading_direction: Wire::read(from)?,
            kind: Wire::read(from)?,
            #[cfg(feature = "webview")]
            web_view: Wire::read(from)?,
            #[cfg(feature = "webview")]
            web_view_regions: Wire::read(from)?,
            key: Wire::read(from)?,
            measure_key: 0,
            global: Wire::read(from)?,
            layer: Wire::read(from)?,
            toast: Wire::read(from)?,
            toast_waiting: Wire::read(from)?,
            sticky: Wire::read(from)?,
            keyboard: Wire::read(from)?,
            reveal: Wire::read(from)?,
            motion: Wire::read(from)?,
            presence: Wire::read(from)?,
            entering: Wire::read(from)?,
            exiting: Wire::read(from)?,
            layout_motion: Wire::read(from)?,
            hero: Wire::read(from)?,
            number_motion: Wire::read(from)?,
            ring: Wire::read(from)?,
            vector: Wire::read(from)?,
            gradient: Wire::read(from)?,
            shader: Wire::read(from)?,
            drawing: Wire::read(from)?,
            input_options: Wire::read(from)?,
            text_area_growth: Wire::read(from)?,
            input_mask: Wire::read(from)?,
            choice: Wire::read(from)?,
            file_drop: Wire::read(from)?,
            sortable: Wire::read(from)?,
            action: Wire::read(from)?,
            action_item: Wire::read(from)?,
            enabled: Wire::read(from)?,
            inert: Wire::read(from)?,
            clip_contents: Wire::read(from)?,
            loading: Wire::read(from)?,
            selected: Wire::read(from)?,
            style: Wire::read(from)?,
            text: Wire::read(from)?,
            placeholder: Wire::read(from)?,
            tracks: Wire::read(from)?,
            row_tracks: Wire::read(from)?,
            grid_cell: Option::<((u16, u16), (u16, u16))>::read(from)?
                .map(|((column, row), (across, down))| [column, row, across.max(1), down.max(1)]),
            gestures: Wire::read(from)?,
            gesture_config: Wire::read(from)?,
            gesture_bindings: Wire::read(from)?,
            pointer_action: Wire::read(from)?,
            pointer_surface: Wire::read(from)?,
            scroll_end_action: Wire::read(from)?,
            scroll_boundary: Wire::read(from)?,
            scrollbar: Wire::read(from)?,
            content_padding: Wire::read(from)?,
            scroll_auto_height: Wire::read(from)?,
            scroll_edge_fade: Wire::read(from)?,
            fit: Wire::read(from)?,
            row_height: Wire::read(from)?,
            anchored_rows: Wire::read(from)?,
            indexed_rows: Wire::read(from)?,
            overscan: Wire::read(from)?,
            items: Wire::read(from)?,
            count: Wire::read(from)?,
            window_drag: Wire::read(from)?,
            window_control: Wire::read(from)?,
            menu: Wire::read(from)?,
            navigation: Wire::read(from)?,
            semantic: Wire::read(from)?,
            href: Wire::read(from)?,
            accessible_name: Wire::read(from)?,
            components: Wire::read(from)?,
            view_source: Wire::read(from)?,
            children: Vec::new(),
            document: None,
            text_align: crate::TextAlign::Start,
            line_height: None,
        };
        from.depth += 1;
        let nested = <(Vec<Node>, Option<RichDocument>)>::read(from);
        from.depth -= 1;
        (node.children, node.document) = nested?;
        node.text_align = Wire::read(from)?;
        node.line_height = Wire::read(from)?;
        Some(node)
    }
}

#[cfg(feature = "webview")]
use crate::webview::WebCommand;
#[cfg(feature = "webview")]
flags!(WebCommand: Back, Reload);

#[cfg(feature = "webview")]
impl Wire for crate::webview::WebView {
    fn write(&self, to: &mut Vec<u8>) {
        self.is_document().write(to);
        self.document_html()
            .unwrap_or(self.source())
            .to_string()
            .write(to);
        self.allows_scripts().write(to);
        self.allows_fullscreen().write(to);
        self.message_action().write(to);
        self.navigation_origins()
            .map(|origin| origin.as_str().to_string())
            .collect::<Vec<_>>()
            .write(to);
        self.persistent_profile_names()
            .map(|(application, profile)| (application.to_string(), profile.to_string()))
            .write(to);
        self.document_created_script().map(str::to_string).write(to);
        self.additional_message_origins()
            .iter()
            .map(|origin| origin.as_str().to_string())
            .collect::<Vec<_>>()
            .write(to);
        self.requested_command().write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let document = bool::read(from)?;
        let source = String::read(from)?;
        let mut view = if document {
            Self::document(source)
        } else {
            Self::url(source)
        }
        .ok()?
        .scripts(bool::read(from)?)
        .fullscreen(bool::read(from)?)
        .on_message(u64::read(from)?);
        for origin in Vec::<String>::read(from)? {
            view = view.allow_navigation(crate::webview::Origin::parse(&origin).ok()?);
        }
        if let Some((application, profile)) = Option::<(String, String)>::read(from)? {
            view = view.persistent_profile(&application, &profile);
            view.persistent_profile_names()?;
        }
        if let Some(script) = Option::<String>::read(from)? {
            view = view.init_script(script);
            view.document_created_script()?;
        }
        for origin in Vec::<String>::read(from)? {
            view = view.allow_message_from(crate::webview::Origin::parse(&origin).ok()?);
        }
        if let Some((revision, command)) = Option::<(u64, WebCommand)>::read(from)? {
            view = view.command(revision, command);
        }
        Some(view)
    }
}

#[cfg(all(test, feature = "webview"))]
#[test]
fn web_profile_and_permissions_survive_live_scene_replacement() {
    let extra = crate::webview::Origin::parse("https://school.example").unwrap();
    let view = crate::webview::WebView::url("https://identity.example")
        .unwrap()
        .persistent_profile("teacher", "two")
        .scripts(true)
        .on_message(11)
        .init_script("document.title = 'Cabinet'")
        .allow_navigation(extra.clone())
        .allow_message_from(extra)
        .command(7, WebCommand::Reload);
    let node = Node::web_view(9, view).web_view_regions(vec![Rect::new(1.0, 20.0, 500.0, 600.0)]);
    let restored = decode::<Node>(&encode(&node)).unwrap();
    assert_eq!(restored.web_view, node.web_view);
    assert_eq!(restored.web_view_regions, node.web_view_regions);
}
