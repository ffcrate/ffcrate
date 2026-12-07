use super::Style;

// docs:imports
use ffcrate::{Button, ColorRole, Node, Track, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let wide = use_state(|| true);
    let toggle = on_press(|e| wide.update(e, |value| !value));
    let columns = if *wide.get() {
        vec![Track::Pixels(108.0), Track::Fr(1.0)]
    } else {
        vec![Track::Fr(1.0)]
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let cell = |label| {
                Node::label()
                    .text(label)
                    .padding(9.0)
                    .radius(6.0)
                    .background_role(ColorRole::Control)
            };
            Node::column()
                .gap(12.0)
                .child(Node::grid().columns(columns).gap(8.0).children([
                    cell("Project Atlas"),
                    cell("Design"),
                    cell("Project Nova"),
                    cell("Research"),
                ]))
                .child(Button::new(toggle, toggle, "Change column count"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={12.0}>
                    <Grid columns={columns} gap={8.0}>

                        <Text text="Project Atlas" padding={9.0} radius={6.0} background_role={ColorRole::Control}/>
                        <Text text="Design" padding={9.0} radius={6.0} background_role={ColorRole::Control}/>
                        <Text text="Project Nova" padding={9.0} radius={6.0} background_role={ColorRole::Control}/>
                        <Text text="Research" padding={9.0} radius={6.0} background_role={ColorRole::Control}/>
                    </Grid>
                    <Button key={toggle} action={toggle} label="Change column count"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={8.0}>
                    <Grid columns={columns} gap={6.0}>
                        <Text text="Plan" padding={9.0} radius={6.0} background_role={ColorRole::Control}/>
                        <Text text="1,200 items" padding={9.0} radius={6.0} background_role={ColorRole::Control}/>
                    </Grid>
                    <Button key={toggle} action={toggle} label="Rebuild grid"/>
                </Column>
            }
            // docs:end
        }
    }
}
