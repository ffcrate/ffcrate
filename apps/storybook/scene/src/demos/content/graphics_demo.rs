use crate::{button, card, catalog::StoryView};
use ffcrate::{Action, ActionKind, Color, Model, Node, Semantic, Size, WindowCommand};
use ffcrate_graphics::{
    ControlPoint, GlFrame, GlProgram, GlView, GlassEffect, MeshGradient, Vertex,
};

const GEOMETRY: u64 = 287_150;
const ROTATE: u64 = GEOMETRY + 1;
const CLOSE: u64 = GEOMETRY + 2;

fn gl() -> GlView {
    GlView::new(GEOMETRY).unwrap()
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let colors = [
        Color::rgb(38, 63, 117),
        Color::rgb(66, 122, 172),
        Color::rgb(124, 99, 151),
        Color::rgb(150, 203, 184),
    ];
    let mesh = MeshGradient::new(
        2,
        2,
        vec![
            ControlPoint::new(0.0, 0.0, colors[0]),
            ControlPoint::new(1.0, 0.0, colors[1]),
            ControlPoint::new(0.0, 1.0, colors[2]),
            ControlPoint::new(1.0, 1.0, colors[3]),
        ],
    )
    .unwrap();
    let glass = GlassEffect::new(Color::rgba(28, 47, 69, 100))
        .view()
        .width(224.0)
        .padding(16.0)
        .child(
            Node::label()
                .text("Backdrop glass")
                .color(Color::rgb(255, 255, 255))
                .font_size(18.0),
        );
    vec![
        card(
            "Glass and color mesh",
            "A translucent panel over a four-point mesh.",
            Node::stack()
                .radius(12.0)
                .clip_children()
                .height(170.0)
                .child(mesh.view(Size::new(440.0, 170.0), 16))
                .child(Node::view().padding(20.0).child(glass)),
        ),
        card(
            "GL surface",
            "Upload and rotate a triangle. The drawing geometry stays on the GPU.",
            Node::view()
                .gap(8.0)
                .child(gl().view().height(176.0).background(Color::rgb(22, 32, 46)))
                .child(Node::row().gap(8.0).wrap(true).children([
                    button("Upload triangle", GEOMETRY, true),
                    button("Rotate", ROTATE, false),
                    button("Release surface", CLOSE, false),
                ]))
                .child(
                    Node::label()
                        .semantic(Semantic::Status)
                        .text(cx.model.get(&format!("gl-status:{}", cx.view.window))),
                ),
        ),
    ]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if !(GEOMETRY..=CLOSE).contains(&action.id) {
        return false;
    }
    let status = format!("gl-status:{}", action.window);
    if let Some(reply) = action.system_reply() {
        model.set(
            status,
            reply.message().unwrap_or(match action.id {
                GEOMETRY => "Triangle uploaded",
                ROTATE => "Transform applied",
                _ => "Surface released",
            }),
        );
        return true;
    }
    if action.kind != ActionKind::Press {
        return true;
    }
    let frame = GlFrame {
        clear: [0.09, 0.13, 0.19, 1.0],
        ..GlFrame::default()
    };
    match action.id {
        GEOMETRY => {
            let vertices = [
                Vertex {
                    position: [0.0, 0.8, 0.0],
                    color: [0.42, 0.73, 1.0, 1.0],
                },
                Vertex {
                    position: [-0.62, -0.65, 0.0],
                    color: [0.17, 0.51, 0.58, 1.0],
                },
                Vertex {
                    position: [0.62, -0.65, 0.0],
                    color: [0.71, 0.44, 0.83, 1.0],
                },
            ];
            commands.push(
                gl().upload(GEOMETRY, &vertices, GlProgram::default())
                    .unwrap()
                    .into(),
            );
        }
        ROTATE => {
            let key = format!("gl-angle:{}", action.window);
            let angle = model.get(&key).parse::<f32>().unwrap_or(0.0) + 0.52;
            model.set(key, angle.to_string());
            let (sine, cosine) = angle.sin_cos();
            let mut frame = frame;
            frame.transform[..6].copy_from_slice(&[cosine, sine, 0.0, 0.0, -sine, cosine]);
            commands.push(gl().draw(ROTATE, frame).unwrap().into());
        }
        CLOSE => commands.push(gl().close(CLOSE).into()),
        _ => {}
    }
    true
}
