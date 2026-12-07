use ffcrate::{
    Action, ActionKind, GlobalId, Model, NavigationStack, Node, Scene, View, WindowCommand,
    component, hooks::Scope, view,
};

const COUNTER_KEY: u64 = 10;
const HOME: u64 = 11;
const DETAILS: u64 = 12;
const CONFIRM: u64 = 13;
const DISMISS: u64 = 14;

fn navigation(model: &Model, window: u64) -> NavigationStack {
    NavigationStack::load(model, window, "application", Surface::Home.id())
}

fn surface_key(window: u64) -> String {
    format!("surface:{window}")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Surface {
    Home,
    Details,
    Confirm,
    Loading,
    Empty,
    Error,
}

impl Surface {
    pub const ALL: [Self; 6] = [
        Self::Home,
        Self::Details,
        Self::Confirm,
        Self::Loading,
        Self::Empty,
        Self::Error,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "/",
            Self::Details => "/details/",
            Self::Confirm => "confirm",
            Self::Loading => "loading",
            Self::Empty => "empty",
            Self::Error => "error",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Details => "Details",
            Self::Confirm => "Confirmation",
            Self::Loading => "Loading",
            Self::Empty => "Empty",
            Self::Error => "Error",
        }
    }

    pub fn selected(model: &Model, window: u64) -> Self {
        let overlay = model.get(&surface_key(window));
        let stack = navigation(model, window);
        let id = if overlay.is_empty() {
            stack.current().route()
        } else {
            overlay
        };
        Self::ALL
            .into_iter()
            .find(|surface| surface.id() == id)
            .unwrap_or(Self::Home)
    }

    pub fn select(self, model: &mut Model, window: u64) {
        let key = surface_key(window);
        match self {
            Self::Home => {
                model.set(key, "");
                navigation(model, window).pop_to_root(model);
            }
            Self::Details => {
                model.set(key, "");
                let mut stack = navigation(model, window);
                if stack.current().route() != self.id() {
                    stack.push(model, self.id());
                }
            }
            _ => model.set(key, self.id()),
        }
    }
}

pub struct App;

impl Scene for App {
    fn view(&self, model: &Model, view: &View) -> Node {
        view! {
            <View class="p-5 gap-3 bg-canvas">
                {surface(model, view)}
                {developer_button()}
            </View>
        }
        .component_type::<App>()
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if Scope::dispatch(model, action, commands, COUNTER_KEY, counter)
            || action.kind != ActionKind::Press
        {
            return;
        }
        match action.id {
            HOME => Surface::Home.select(model, action.window),
            DETAILS => Surface::Details.select(model, action.window),
            CONFIRM => Surface::Confirm.select(model, action.window),
            DISMISS => model.set(surface_key(action.window), ""),
            _ => {}
        }
    }
}

pub fn surface(model: &Model, view: &View) -> Node {
    let active = Surface::selected(model, view.window);
    match active {
        Surface::Home | Surface::Details => screen(model, view),
        Surface::Confirm => view! {
            <View>
                {screen(model, view)}
                <Dialog id={GlobalId::new(300)} title="Confirmation" on_dismiss={DISMISS}>
                    <View gap={8.0}>
                        <Text text="Continue with this change?" />
                        <Button key={DISMISS} action={DISMISS} label="Close confirmation" />
                    </View>
                </Dialog>
            </View>
        },
        Surface::Loading | Surface::Empty | Surface::Error => {
            let message = match active {
                Surface::Loading => "Loading records…",
                Surface::Empty => "No records yet.",
                _ => "The request failed.",
            };
            let retry = (active == Surface::Error).then(|| {
                view! {
                    <Button key={DISMISS} action={DISMISS} label="Try again" />
                }
            });
            view! {
                <View class="gap-3">
                    <Heading level={1} text={active.title()} />
                    <Text text={message} />
                    {retry}
                </View>
            }
        }
    }
}

fn screen(model: &Model, view: &View) -> Node {
    navigation(model, view.window).render(|screen| {
        if screen.route() == Surface::Details.id() {
            view! {
                <View gap={12.0}>
                    <Heading level={1} text={Surface::Details.title()} />
                    <Text text="The second screen uses the same scene." />
                    <Button key={HOME} action={HOME} label="Go home" />
                    <Button key={CONFIRM} action={CONFIRM} label="Open confirmation" />
                </View>
            }
        } else {
            view! {
                <View gap={12.0}>
                    <Heading level={1} text={Surface::Home.title()} />
                    {Scope::render(model, view, COUNTER_KEY, counter)}
                    <Button key={DETAILS} action={DETAILS} label="Open details" />
                    <Button key={CONFIRM} action={CONFIRM} label="Open confirmation" />
                </View>
            }
        }
    })
}

pub fn developer_button() -> Option<Node> {
    #[cfg(debug_assertions)]
    return Some(view! {
        <Button key={ffcrate::devtools::TOGGLE_DEV_MENU} action={ffcrate::devtools::TOGGLE_DEV_MENU} label="DevTools" />
    });
    #[cfg(not(debug_assertions))]
    None
}

#[component]
fn counter() -> Node {
    let count = use_state(|| 0u32);
    let increment = on_press(|event| count.update(event, |value| value.saturating_add(1)));
    let label = format!("Count {}", count.get());
    view! {
        <View class="p-4 gap-3 bg-surface rounded-lg">
            <Text class="text-xl text-primary">{label}</Text>
            <Pressable class="p-3 bg-accent rounded-lg" key={increment} action={increment}>
                <Text class="text-on-accent">Increment</Text>
            </Pressable>
        </View>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_survives_opening_and_dismissing_a_modal() {
        let mut model = Model::default();
        let mut commands = Vec::new();
        App.update(
            &mut model,
            &Action::new(DETAILS, DETAILS, ActionKind::Press),
            &mut commands,
        );
        assert_eq!(Surface::selected(&model, 0), Surface::Details);
        App.update(
            &mut model,
            &Action::new(CONFIRM, CONFIRM, ActionKind::Press),
            &mut commands,
        );
        assert_eq!(Surface::selected(&model, 0), Surface::Confirm);
        App.update(
            &mut model,
            &Action::new(DISMISS, DISMISS, ActionKind::Press),
            &mut commands,
        );
        assert_eq!(
            navigation(&model, 0).current().route(),
            Surface::Details.id()
        );
        assert_eq!(Surface::selected(&model, 0), Surface::Details);
    }
}
