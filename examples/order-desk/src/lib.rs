//! One scene at each checkpoint in the Order Desk tutorial.
use ffcrate::{Action, Model, Node, Scene, View, WindowCommand};

mod details;
mod orders;
mod search;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lesson {
    FirstWindow,
    Components,
    Actions,
    Search,
    Navigation,
    Forms,
}

impl Lesson {
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "first-window" => Some(Self::FirstWindow),
            "components" => Some(Self::Components),
            "actions" => Some(Self::Actions),
            "search" => Some(Self::Search),
            "navigation" => Some(Self::Navigation),
            "forms" => Some(Self::Forms),
            _ => None,
        }
    }
}

pub struct OrderDesk {
    lesson: Lesson,
}

impl OrderDesk {
    pub const fn new(lesson: Lesson) -> Self {
        Self { lesson }
    }
}

impl Scene for OrderDesk {
    fn view(&self, model: &Model, view: &View) -> Node {
        let page = if self.lesson >= Lesson::Navigation {
            let stack = details::stack(model, view.window);
            stack.render(|entry| {
                if let Some(order) = details::order_at(entry) {
                    details::screen(model, view, entry, order, self.lesson == Lesson::Forms)
                } else {
                    search::screen(model, view, entry.key(1), true)
                }
            })
        } else if self.lesson == Lesson::Search {
            search::screen(model, view, search::ROOT, false)
        } else if self.lesson >= Lesson::Components {
            orders::screen(model, view, self.lesson == Lesson::Actions)
        } else {
            first_window()
        };
        Node::scroll_view()
            .key(1)
            .flex(1.0)
            .padding(20.0)
            .background_role(ffcrate::ColorRole::Background)
            .child(page)
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if self.lesson >= Lesson::Navigation {
            let mut stack = details::stack(model, action.window);
            if let Some(order) = details::order_at(stack.current()) {
                details::update(
                    model,
                    action,
                    &mut stack,
                    order,
                    self.lesson == Lesson::Forms,
                );
                return;
            }
            if search::dispatch(model, action, commands, stack.current().key(1), true) {
                return;
            }
            details::open_order(model, action, &mut stack);
        } else if self.lesson == Lesson::Search {
            search::dispatch(model, action, commands, search::ROOT, false);
        }
        if self.lesson >= Lesson::Actions {
            orders::update_filter(model, action);
        }
    }
}

// docs:first-window
fn first_window() -> Node {
    Node::column()
        .gap(8.0)
        .child(Node::heading(1).text("Order Desk"))
        .child(Node::label().text("Track print orders and handoff notes."))
}
// docs:end
