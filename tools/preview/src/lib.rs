#![forbid(unsafe_op_in_unsafe_fn)]
//! Run a real FFCrate [`Scene`] in a viewport, using the retained [`Ui`] and a [`Canvas`].
//! Device profiles supply logical dimensions and safe insets.
//!
//! The browser adapter is in `tools/preview/browser.mjs`. Enable `gallery` to build a
//! Wasm module with the device and component examples, or use the `browser`
//! module as the graphics backend for your own Wasm entry points.

use ffcrate::{
    Canvas, Edges, Event, Model, Rect, Scene, ScrollPhysics, Size, Theme, Ui, UiResponse, View,
    WindowCommand,
};

#[cfg(target_arch = "wasm32")]
pub mod browser;
#[cfg(target_arch = "wasm32")]
mod copy;
#[cfg(feature = "gallery")]
pub mod gallery;
#[cfg(feature = "gallery")]
mod library_examples;
#[cfg(feature = "gallery")]
#[cfg(feature = "gallery")]
extern crate self as ffcrate_preview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Device {
    Mac = 0,
    Windows = 1,
    Ios = 2,
    Android = 3,
    Canvas = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub device: Device,
    pub orientation: Orientation,
    pub size: Size,
    pub insets: Edges,
}

impl Device {
    pub fn viewport(self, orientation: Orientation) -> Viewport {
        use Orientation::{Landscape, Portrait};
        let (width, height, top, right, bottom, left) = match (self, orientation) {
            (Self::Mac, _) => (900., 580., 34., 0., 0., 0.),
            (Self::Windows, _) => (960., 600., 38., 0., 0., 0.),
            (Self::Ios, Portrait) => (393., 852., 52., 0., 30., 0.),
            (Self::Ios, Landscape) => (852., 393., 0., 52., 22., 52.),
            (Self::Android, Portrait) => (412., 892., 30., 0., 24., 0.),
            (Self::Android, Landscape) => (892., 412., 24., 24., 24., 24.),
            (Self::Canvas, _) => (680., 320., 0., 0., 0., 0.),
        };
        Viewport {
            device: self,
            orientation,
            size: Size::new(width, height),
            insets: Edges {
                top,
                right,
                bottom,
                left,
            },
        }
    }
}

impl Viewport {
    pub fn content(self) -> Rect {
        let Edges {
            top,
            right,
            bottom,
            left,
        } = self.insets;
        Rect::new(
            left,
            top,
            (self.size.width - left - right).max(0.),
            (self.size.height - top - bottom).max(0.),
        )
    }
}

/// A single retained view. Provide a new `Preview` to mount a fresh instance.
/// The target should translate its Canvas and pointer coordinates to the content rect.
pub struct Preview<S: Scene> {
    scene: S,
    model: Model,
    view: View,
    ui: Ui,
    viewport: Viewport,
    theme: Theme,
    tree: Option<ffcrate::Node>,
    #[cfg(target_arch = "wasm32")]
    labels: copy::Labels,
    redraw: bool,
    deferred: Vec<WindowCommand>,
    host_commands: Vec<WindowCommand>,
}

impl<S: Scene> Preview<S> {
    pub fn new(
        scene: S,
        model: Model,
        route: impl Into<String>,
        viewport: Viewport,
        theme: Theme,
    ) -> Self {
        let mut preview = Self {
            scene,
            model,
            view: View {
                window: 1,
                route: route.into(),
            },
            ui: Ui::new(),
            viewport,
            theme,
            tree: None,
            #[cfg(target_arch = "wasm32")]
            labels: copy::Labels::default(),
            redraw: true,
            deferred: Vec::new(),
            host_commands: Vec::new(),
        };
        preview.sync_environment();
        preview
    }

    pub fn configure(&mut self, viewport: Viewport, theme: Theme, reduced_motion: bool) {
        self.ui.set_reduced_motion(reduced_motion);
        if self.viewport != viewport || self.theme != theme {
            self.viewport = viewport;
            self.theme = theme;
            self.sync_environment();
            self.invalidate();
        }
    }

    fn sync_environment(&mut self) {
        let viewport = self.viewport.content();
        let extent = ffcrate::Extent::new(self.viewport.size.width, self.viewport.size.height);
        let root = ffcrate::Extent::new(viewport.width, viewport.height);
        let edges = self.viewport.insets;
        let system = ffcrate::Insets::new(edges.top, edges.right, edges.bottom, edges.left);
        let mobile = matches!(self.viewport.device, Device::Ios | Device::Android);
        let landscape = self.viewport.orientation == Orientation::Landscape;
        self.model.publish_viewport(
            self.view.window,
            ffcrate::ViewportSample::new(
                ffcrate::Dimensions::new(extent, 1.0)
                    .with_root(root)
                    .with_screen(extent)
                    .with_safe_area_metrics(ffcrate::SafeArea::from_window(system).consume(system)),
                ffcrate::Orientation {
                    device: match (mobile, landscape) {
                        (true, true) => ffcrate::DeviceOrientation::LandscapeLeft,
                        (true, false) => ffcrate::DeviceOrientation::PortraitUp,
                        _ => ffcrate::DeviceOrientation::Unknown,
                    },
                    screen: ffcrate::ScreenOrientation::from_landscape(extent.landscape()),
                    rotation: mobile.then_some(if landscape {
                        ffcrate::Rotation::Right
                    } else {
                        ffcrate::Rotation::Zero
                    }),
                },
            )
            .rotates_with_display(mobile),
        );
        self.ui.set_scroll_physics(match self.viewport.device {
            Device::Ios => ScrollPhysics::Ios,
            Device::Android => ScrollPhysics::Android,
            _ => ScrollPhysics::Direct,
        });
        self.model.set("preview:width", viewport.width.to_string());
        self.model
            .set("preview:height", viewport.height.to_string());
        self.model.set(
            "preview:device",
            match self.viewport.device {
                Device::Mac => "macos",
                Device::Windows => "windows",
                Device::Ios => "ios",
                Device::Android => "android",
                Device::Canvas => "canvas",
            },
        );
        self.model.set(
            "appearance",
            if self.theme == Theme::Light {
                "light"
            } else {
                "dark"
            },
        );
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }
    pub fn theme(&self) -> Theme {
        self.theme
    }
    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn model_mut(&mut self) -> &mut Model {
        self.invalidate();
        &mut self.model
    }

    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// Request a repaint, for example after a font or image becomes available.
    pub fn request_paint(&mut self) {
        self.redraw = true;
    }

    fn invalidate(&mut self) {
        self.tree = None;
        self.request_paint();
    }

    pub fn needs_paint(&mut self) -> bool {
        if self.scene.take_invalidation(&self.model, self.view.window) {
            self.invalidate();
        }
        self.redraw
    }

    /// Paint, then commit the effects of any newly mounted scene tree.
    pub fn paint(&mut self, canvas: &mut dyn Canvas) {
        let rebuild = self.tree.is_none();
        let tree = self.tree.get_or_insert_with(|| {
            let tree = self.model.render(&self.scene, &self.view);
            #[cfg(target_arch = "wasm32")]
            let tree = self.labels.apply(tree);
            tree
        });
        let area = self.viewport.content();
        self.ui
            .paint(tree, Size::new(area.width, area.height), canvas);
        self.redraw = false;
        let mut commands = std::mem::take(&mut self.deferred);
        if rebuild {
            self.scene.commit(&self.model, &self.view, &mut commands);
        }
        self.apply_commands(commands, true);
    }

    pub fn dispatch(&mut self, event: Event) -> UiResponse {
        let mut response = self.ui.event(event);
        self.apply_response(&mut response, false);
        response
    }

    fn apply_response(&mut self, response: &mut UiResponse, after_paint: bool) {
        self.redraw |= response.redraw;
        if !response.actions.is_empty() {
            let mut commands = Vec::new();
            for mut action in std::mem::take(&mut response.actions) {
                action.window = self.view.window;
                action.route.clone_from(&self.view.route);
                self.scene.update(&mut self.model, &action, &mut commands);
            }
            self.invalidate();
            if after_paint {
                self.deferred.extend(commands);
            } else {
                self.apply_commands(commands, false);
            }
        }
    }

    fn apply_commands(&mut self, commands: Vec<WindowCommand>, after_paint: bool) {
        for command in commands {
            match command {
                WindowCommand::FocusWidget {
                    window,
                    target,
                    select_all,
                } if window == self.view.window => {
                    if after_paint {
                        self.redraw |= self.ui.focus_widget(target, select_all);
                    } else {
                        self.deferred.push(command);
                        self.request_paint();
                    }
                }
                WindowCommand::Edit {
                    window,
                    target,
                    command,
                } if window == self.view.window => {
                    let mut response = self.ui.edit_rich(target, command);
                    // Edit-generated commands go to the next frame, including edits from effects.
                    self.apply_response(&mut response, true);
                }
                other => self.host_commands.push(other),
            }
        }
    }

    /// Drain operations that require services outside the canvas, such as opening another window.
    pub fn take_host_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.host_commands)
    }
}

impl<S: Scene> Drop for Preview<S> {
    fn drop(&mut self) {
        self.scene.unmount(&self.model, &self.view);
    }
}
