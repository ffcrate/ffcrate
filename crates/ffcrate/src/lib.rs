#![forbid(unsafe_op_in_unsafe_fn)]
#![cfg_attr(
    not(any(feature = "desktop", all(feature = "live", debug_assertions))),
    no_std
)]
//! Use JSX with `view!` to build a retained FFCrate view. Write application logic in Rust.

extern crate alloc;
extern crate self as ffcrate;

mod animation;
mod geometry;
mod input;
mod layout;
mod navigation;
mod render;
mod runtime;
mod style;
mod text;
mod tree;
mod widgets;
pub use widgets::feed::{
    Edge as FeedEdge, FeedError, FeedRow, FeedViewport, Pagination as FeedPagination,
};
pub use widgets::mosaic::{Mosaic, MosaicError, MosaicLayout};

#[cfg(feature = "desktop")]
#[path = "host/native/mod.rs"]
pub mod desktop;
#[cfg(debug_assertions)]
#[path = "development/devtools/mod.rs"]
pub mod devtools;
#[path = "widgets/dnd.rs"]
pub mod dnd;
#[path = "runtime/hooks/mod.rs"]
pub mod hooks;
#[path = "navigation/routing.rs"]
pub mod routing;
#[cfg(feature = "mobile")]
pub mod mobile {
    //! UIKit and Android Canvas hosts for the native Scene runtime.
    #[cfg(target_os = "ios")]
    pub use crate::desktop::IosAttachment;
    #[cfg(target_os = "android")]
    pub use crate::desktop::{AndroidSession, register_android};
    pub use crate::desktop::{Application, SharedValue, Worker, WorkletContext, register_font};
    #[cfg(any(target_os = "ios", target_os = "android"))]
    pub use crate::desktop::{background, mobile_paths as paths, rasterize_square};
}
#[cfg(all(feature = "live", debug_assertions))]
#[path = "development/live/mod.rs"]
pub mod live;
#[cfg(feature = "ota")]
#[path = "distribution/ota/mod.rs"]
pub mod ota;
#[cfg(feature = "web")]
#[path = "render/dom/mod.rs"]
pub mod web;

/// Version of the SDK that defines the component and development contracts.
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use animation::{
    Animate, AnimatedNumber, AnimationOptions, AnimationOutcome, AnimationPhase, Easing, Entering,
    Exiting, FlipStyle, Hero, Keyframe, LayoutPreset, LayoutTransition, Motion, MotionDirection,
    MotionPreset, NumberFormat, Pose, Presence, PresenceMode, PresencePreset, ProgressRing,
    ReduceMotion, Repeat, RotationCorner, Spring, Timing, Transition, ZoomStyle,
};
#[cfg(feature = "app-info")]
pub use ffcrate_application as application;
#[cfg(feature = "assets")]
pub use ffcrate_assets as assets;
#[cfg(feature = "audio")]
pub use ffcrate_audio as audio;
#[cfg(feature = "auth-session")]
pub use ffcrate_auth_session as auth_session;
#[cfg(feature = "blob")]
pub use ffcrate_blob as blob;
#[cfg(feature = "cache")]
pub use ffcrate_cache as cache;
#[cfg(feature = "app-info")]
pub use ffcrate_constants as constants;
pub use ffcrate_crypto as crypto;
#[cfg(feature = "db")]
pub use ffcrate_db as db;
#[cfg(feature = "release-diagnostics")]
pub use ffcrate_diagnostics as release_diagnostics;
#[cfg(feature = "dimensions")]
pub use ffcrate_dimensions::{Dimensions, Extent};
#[cfg(feature = "files")]
pub use ffcrate_files as files;
#[cfg(feature = "i18n")]
pub use ffcrate_i18n as i18n;
pub use ffcrate_image as image;
#[cfg(feature = "live-transcription")]
pub use ffcrate_live_transcription as live_transcription;
#[cfg(feature = "local-auth")]
pub use ffcrate_local_auth as local_auth;
pub use ffcrate_macros::{classes, component, file_routes, view};
pub use ffcrate_mask as mask;
pub use ffcrate_media as media;
#[cfg(feature = "media-library")]
pub use ffcrate_media_library as media_library;
#[cfg(feature = "network")]
pub use ffcrate_network as network;
pub use ffcrate_notifications as notifications;
#[cfg(feature = "orientation")]
pub use ffcrate_orientation::{DeviceOrientation, Orientation, Rotation, ScreenOrientation};
pub use ffcrate_phone as phone;
#[cfg(feature = "safe-area")]
pub use ffcrate_safe_area::{Insets, SafeArea};
#[cfg(feature = "secrets")]
pub use ffcrate_secrets as secrets;
pub use ffcrate_shaders as shader;
#[cfg(feature = "share-inbox")]
pub use ffcrate_share as share;
#[cfg(feature = "speech")]
pub use ffcrate_speech as speech;
#[cfg(feature = "storage")]
pub use ffcrate_storage as storage;
pub use ffcrate_system as system;
pub use ffcrate_temporal::{
    Date, DateError, DateTime, DateTimeError, TemporalRange, TemporalRangeError, Time, TimeError,
    Weekday,
};
#[cfg(feature = "transfer")]
pub use ffcrate_transfer as transfer;
#[cfg(feature = "video")]
pub use ffcrate_video as video;
#[cfg(feature = "webrtc")]
pub use ffcrate_webrtc as webrtc;
#[cfg(feature = "webview")]
pub use ffcrate_webview as webview;
pub use geometry::{Affine, Color, Edges, Point, Rect, Size};
pub use input::{
    FlingDirection, Gesture, GestureBinding, GestureComposition, GestureConfig, GestureDetector,
    GestureEvent, GesturePhase, GestureRange, PointerEvent, PointerPhase,
};
pub use navigation::deeplink::{DeepLink, DeepLinks};
pub use navigation::{NavigationStack, Screen};
pub use render::canvas::ScrollEdgeFade;
pub use render::canvas::{
    AccessibilityAction, AccessibleNode, AccessibleRole, Canvas, Event, FontTraits, Key, Modifiers,
    ScrollPhysics, ScrollbarVisibility, Ui, UiResponse,
};
pub use render::paint::drawing::{Drawing, Graphic, Stroke, TextAnchor};
pub use render::paint::gradient::{GradientPaint, GradientStop, LinearGradient};
pub use render::paint::vector::{Vector, VectorPath};
pub use runtime::scene::{
    Action, ActionKind, FileDialog, Model, PhotoKind, PhotoPicker, Scene, View, WindowCommand,
    WindowPlacement, WindowSpec, WorkletCommand,
};
pub use runtime::services::{MissingService, Services};
pub use runtime::suspense::{RenderResult, Resolve, Resource, Resume, Suspense, Suspension};
#[cfg(all(feature = "dimensions", feature = "orientation"))]
pub use runtime::viewport::{ViewportSample, ViewportSnapshot};
pub use style::appearance::{IconGlyph, IconSize, Palette, WindowControl};
pub use style::{ColorRole, ColorToken, Cursor, Hue, Property, StyleRule, Theme, When};
pub use text::rich::{
    ImageCrop, Inline, InlineImage, RichChange, RichCommand, RichDocument, TextAlign, TextBlock,
    TextScript, TextStyle,
};
#[doc(hidden)]
pub use tree::ViewChild;
pub use tree::{
    Align, Axis, Basis, Direction, Distribution, FlashItem, FlexWrap, ImageFit, Layout, Node,
    NodeKind, Semantic, Track,
};
pub use widgets::adaptive_layout::AdaptiveLayout;
pub use widgets::builtin_icon::BuiltinIcon;
pub use widgets::collapsible_sidebar::CollapsibleSidebar;
pub use widgets::controls::{
    Button, ButtonGroup, ButtonShape, ButtonSize, ButtonVariant, Progress, ProgressSize,
};
pub use widgets::date_picker::{
    DatePicker, DateRangePicker, DateStyle, DateText, DateTimeFormat, DateTimePicker,
    DateTimeRangePicker, DateTimeText, HourCycle, MinuteStep, PickerPresentation, PickerState,
    PickerValue, RangePickerState, TemporalPicker, TemporalRangePicker, TemporalRangeText,
    TemporalText, TimePicker, TimeRangePicker, TimeText,
};
pub use widgets::disclosure::{Accordion, AccordionItem, Disclosure};
pub use widgets::file_drop::{FileDropZone, FilePreview, SelectedFile};
pub use widgets::forms::{
    CheckState, Checkbox, Field, GroupWidth, InputGroup, InputKind, PinInput, Radio, RadioGroup,
    SegmentedOption, SegmentedRadioGroup, Switch, TextAreaGrowth,
};
pub use widgets::keyboard::{KeyboardChatScrollView, KeyboardLiftBehavior, KeyboardStickyView};
pub use widgets::labels::{Label, LabelSize, LabelTone, LabelVariant};
pub use widgets::layers::{Dialog, GlobalId, Layer, Placement, Popover, Popup, Portal, Tooltip};
#[cfg(all(feature = "dimensions", feature = "orientation"))]
pub use widgets::media_panel::{MediaKind, MediaLayout, MediaPanel, MediaPosition};
pub use widgets::menu::{ContextMenu, MenuItem, MenuPreview, MenuReaction, MenuStyle};
pub use widgets::phone_input::{PhoneInput, PhoneInputState};
pub use widgets::select::{Select, SelectOption, SelectState};
pub use widgets::sticky_sidebar::{StickySidebar, StickySpacing};
pub use widgets::tabs::{Tab, Tabs, TabsWidth};
pub use widgets::toast::{ToastPosition, ToastViewport};
#[cfg(feature = "document-services")]
pub use {ffcrate_pdf as pdf, ffcrate_print as print, ffcrate_snapshot as snapshot};
