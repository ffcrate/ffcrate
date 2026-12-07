use super::Style;

// docs:imports
use ffcrate::{ActionKind, ColorRole, Gesture, GestureConfig, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let distance = use_state(|| 0_i32);
    let drag = on(ActionKind::PanMove, |e| {
        distance.set(e, e.action.delta.x.round() as i32)
    });
    let config = GestureConfig {
        pan_distance: 12.0,
        ..GestureConfig::default()
    };
    let label = format!("Horizontal offset: {} px", distance.get());
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::detector()
                .key(drag)
                .action(drag)
                .gestures(Gesture::PAN)
                .gesture_config(config)
                .height(98.0)
                .padding(14.0)
                .radius(10.0)
                .background_role(ColorRole::AccentSoft)
                .child(Node::label().wrap(true).text(label))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <GestureDetector key={drag} action={drag} gestures={Gesture::PAN} gesture_config={config}
                                 height={98.0} padding={14.0} radius={10.0}
                                 background_role={ColorRole::AccentSoft}>
                    <Text wrap={true} text={label}/>
                </GestureDetector>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <GestureDetector key={drag} action={drag} gestures={Gesture::PAN} gesture_config={config}
                                 class="p-3 bg-accent-soft rounded-lg" height={80.0}>
                    <Text text={label}/>
                </GestureDetector>
            }
            // docs:end
        }
    }
}
