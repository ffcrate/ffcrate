use ffcrate::{
    Action, ActionKind, Model, Node, Scene, View, WindowCommand, WindowSpec, desktop::Application,
    hooks::Scope, view,
};

type Screen = for<'a> fn(&mut Scope<'a>) -> Node;

const SCREENS: &[(&str, Screen)] = &[
    // generated scenes
];

const CHOOSE: u64 = 10;
const SCOPE: u64 = 10_000;

struct App;

fn selection(model: &Model, window: u64) -> usize {
    model
        .get(&format!("pilot:{window}:screen"))
        .parse::<usize>()
        .ok()
        .filter(|index| *index < SCREENS.len())
        .unwrap_or_default()
}

impl Scene for App {
    fn view(&self, model: &Model, view: &View) -> Node {
        let current = selection(model, view.window);
        let links: Vec<_> = SCREENS
            .iter()
            .enumerate()
            .map(|(index, (title, _))| {
                let id = CHOOSE + index as u64;
                view! { <Button key={id} action={id} label={*title} enabled={index != current} /> }
            })
            .collect();
        let screen = Scope::render(model, view, SCOPE + current as u64, SCREENS[current].1);
        view! {
            <View class="p-4 gap-3 bg-canvas">
                <Heading level={1} text="FFCrate migration pilot" />
                <ScrollView class="gap-1" key={1} height={125.0}>{links}</ScrollView>
                {screen}
            </View>
        }
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if action.kind == ActionKind::Press {
            if let Some(index) = action
                .id
                .checked_sub(CHOOSE)
                .filter(|id| *id < SCREENS.len() as u64)
            {
                model.set(format!("pilot:{}:screen", action.window), index.to_string());
                return;
            }
        }
        let current = selection(model, action.window);
        Scope::dispatch(
            model,
            action,
            commands,
            SCOPE + current as u64,
            SCREENS[current].1,
        );
    }
}

fn main() -> Result<(), String> {
    Application::new(App).run(WindowSpec::new("FFCrate migration pilot", "/", 760, 600))
}
