use ffcrate::{Node, component, view};

#[component]
fn counter() -> Node {
    let count = use_state(|| 0_u32);
    let next = use_derived(|| count.get().saturating_add(1));
    let increment = on_press(|event| {
        count.update(event, |value| value.saturating_add(1));
    });
    let label = format!("Count {}", count.get());
    let button = format!("Increment to {next}");

    view! {
        <View class="p-6 gap-4 bg-canvas">
            <Text class="text-primary text-2xl">{label}</Text>
            <Pressable key={increment} action={increment}
                       class="p-3 bg-accent rounded-lg">
                <Text class="text-on-accent">{button}</Text>
            </Pressable>
        </View>
    }
}

fn main() -> Result<(), String> {
    use ffcrate::{WindowSpec, desktop::Application, hooks::ComponentScene};

    Application::new(ComponentScene::new(1, counter)).run(WindowSpec::new(
        "FFCrate counter",
        "main",
        440,
        245,
    ))
}
