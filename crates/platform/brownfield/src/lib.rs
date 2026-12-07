//! Embed a scene in a native canvas owned by another application.
use ffcrate::{Action, Canvas, Event, Model, Node, Scene, Size, Ui, View, WindowCommand};

/// An independent embedded scene. The native owner supplies its drawing surface
/// and forwards input on its UI thread. Commands remain owned by the embedder.
pub struct Embedded<S: Scene> {
    scene: S,
    model: Model,
    view: View,
    ui: Ui,
    tree: Option<Node>,
    commands: Vec<WindowCommand>,
}

impl<S: Scene> Embedded<S> {
    pub fn new(scene: S, model: Model, view: View) -> Self {
        Self {
            scene,
            model,
            view,
            ui: Ui::new(),
            tree: None,
            commands: Vec::new(),
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn navigate(&mut self, route: impl Into<String>) {
        self.view.route = route.into();
        self.tree = None;
    }

    pub fn frame(&mut self, dimensions: Size, canvas: &mut dyn Canvas) {
        let changed = self.tree.is_none();
        let tree = self
            .tree
            .get_or_insert_with(|| self.model.render(&self.scene, &self.view));
        self.ui.paint(tree, dimensions, canvas);
        if changed {
            self.scene
                .commit(&self.model, &self.view, &mut self.commands);
        }
    }

    pub fn event(&mut self, event: Event) -> bool {
        let response = self.ui.event(event);
        let changed = !response.actions.is_empty();
        for action in response.actions {
            self.deliver(action);
        }
        if let Some(value) = response.clipboard {
            self.commands.push(WindowCommand::CopyText(value));
        }
        response.redraw || changed
    }

    /// Return a system result or custom message from the owner.
    pub fn deliver(&mut self, mut action: Action) {
        action.window = self.view.window;
        action.route.clone_from(&self.view.route);
        self.scene
            .update(&mut self.model, &action, &mut self.commands);
        self.tree = None;
    }

    pub fn take_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.commands)
    }
}

impl<S: Scene> Drop for Embedded<S> {
    fn drop(&mut self) {
        self.model.unmount_view(self.view.window);
    }
}
