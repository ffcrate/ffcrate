use crate::{App, Surface, developer_button, surface};
use ffcrate::{Action, ActionKind, Model, Node, Scene, View, WindowCommand, view};

const STORY: u64 = 100;

pub struct Story {
    pub surface: Surface,
    pub category: &'static str,
    pub description: &'static str,
}

pub const STORIES: &[Story] = &[
    Story {
        surface: Surface::Home,
        category: "Page",
        description: "Default screen with an editable counter.",
    },
    Story {
        surface: Surface::Details,
        category: "Route",
        description: "The /details/ route with a return action.",
    },
    Story {
        surface: Surface::Confirm,
        category: "Modal",
        description: "Confirmation layered over the app.",
    },
    Story {
        surface: Surface::Loading,
        category: "Fixture",
        description: "The screen uses an in-memory loading state.",
    },
    Story {
        surface: Surface::Empty,
        category: "Fixture",
        description: "An empty collection.",
    },
    Story {
        surface: Surface::Error,
        category: "Fixture",
        description: "A failed request and retry action.",
    },
];

pub struct Storybook;

impl Scene for Storybook {
    fn view(&self, model: &Model, view: &View) -> Node {
        let current = Surface::selected(model, view.window);
        let story = STORIES.iter().find(|story| story.surface == current);
        let links: Vec<_> = STORIES
            .iter()
            .enumerate()
            .map(|(index, story)| {
                let id = STORY + index as u64;
                view! {
                    <Button key={id} action={id} selected={story.surface == current}
                        label={format!("{} · {}", story.category, story.surface.title())} />
                }
            })
            .collect();
        let catalogue = view! {
            <View class="bg-sidebar" width={205.0} padding={14.0} gap={7.0}>
                <Heading level={2} text="Storybook" />
                {links}
            </View>
        };
        let main = view! {
            <View class="flex-1 p-5 gap-3">
                <Text text={story.map_or("", |story| story.description)} />
                {surface(model, view)}
                {developer_button()}
            </View>
        };
        view! { <Row class="bg-canvas">{catalogue}{main}</Row> }
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if action.kind == ActionKind::Press
            && let Some(index) = action.id.checked_sub(STORY)
            && let Some(story) = STORIES.get(index as usize)
        {
            if !matches!(story.surface, Surface::Home | Surface::Details) {
                Surface::Home.select(model, action.window);
            }
            story.surface.select(model, action.window);
            return;
        }
        App.update(model, action, commands);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_application_surface_has_a_story() {
        for surface in Surface::ALL {
            assert_eq!(
                STORIES
                    .iter()
                    .filter(|story| story.surface == surface)
                    .count(),
                1,
                "{surface:?}"
            );
        }
    }
}
