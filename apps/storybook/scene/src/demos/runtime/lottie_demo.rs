use std::sync::OnceLock;

use ffcrate::{
    Action, ActionKind, AnimationOptions, AnimationOutcome, AnimationPhase, Entering, Keyframe,
    Model, Node, ReduceMotion, Semantic,
    media::animation::{DotLottie, Lottie, Palette},
};

use crate::{button, card, catalog::StoryView};

const PLAY: u64 = 64_201;
const STEP: u64 = 64_202;
const RESET: u64 = 64_203;
const TICK: u64 = 64_204;
const TIMELINE: u64 = 64_205;
const PALETTE: u64 = 64_260;

fn composition(cool: bool) -> &'static Lottie {
    static CLIP: OnceLock<Lottie> = OnceLock::new();
    static COOL: OnceLock<Lottie> = OnceLock::new();
    let cache = if cool { &COOL } else { &CLIP };
    cache.get_or_init(|| {
        DotLottie::parse(include_bytes!("../../../../assets/orbit.lottie"))
            .and_then(|archive| {
                if cool {
                    archive.animation_with_theme("orbit", "cool")
                } else {
                    archive.animation("orbit")
                }
            })
            .expect("valid Storybook Lottie bundle")
    })
}

fn key(window: u64, field: &str) -> String {
    format!("lottie:{window}:{field}")
}

fn frame(window: u64, model: &Model) -> u32 {
    model.get(&key(window, "frame")).parse::<u32>().unwrap_or(0) % composition(false).frame_count()
}

pub(super) fn story(cx: &StoryView<'_>) -> Node {
    let window = cx.view.window;
    let cool = cx.model.get(&key(window, "palette")) == "cool";
    let clip = composition(cool);
    let frame = frame(window, cx.model);
    let running = cx.model.get(&key(window, "playing")) == "yes";
    let art = Node::lottie_frame(clip, f64::from(frame), [100, 100], Palette::default())
        .unwrap_or_else(|_| Node::label().text("Could not render the animation"))
        .key(TIMELINE)
        .accessible_name("Orbit animation")
        .width(144.0)
        .height(144.0);
    let timer = if running {
        let frame_ms = (1000.0 / clip.frames_per_second()).round() as u32;
        Some(
            Node::spacer()
                .key(TIMELINE + 1 + u64::from(frame))
                .width(1.0)
                .height(1.0)
                .entering(Entering::keyframes(
                    AnimationOptions::new(frame_ms)
                        .reduce_motion(ReduceMotion::Never)
                        .on_finish(TICK),
                    [Keyframe::new(0.0), Keyframe::new(1.0)],
                )),
        )
    } else {
        None
    };
    card(
        "Lottie playback",
        "Play a dotLottie composition with a bundled image. Switch themes without moving the playhead.",
        Node::column()
            .gap(10.0)
            .child(art)
            .children(timer)
            .child(Node::row().gap(8.0).children([
                button(if running { "Pause" } else { "Play" }, PLAY, true),
                button("Step", STEP, false),
                button("Reset", RESET, false),
            ]))
            .child(button(
                if cool {
                    "Original palette"
                } else {
                    "Cool palette"
                },
                PALETTE,
                false,
            ))
            .child(Node::label().semantic(Semantic::Status).text(format!(
                "Frame {} of {}",
                frame + 1,
                clip.frame_count()
            ))),
    )
}

pub(super) fn update(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    let playing = key(window, "playing");
    let position = key(window, "frame");
    match (action.kind, action.id) {
        (ActionKind::Press, PLAY) => {
            let value = if model.get(&playing) == "yes" {
                "no"
            } else {
                "yes"
            };
            model.set(playing, value);
        }
        (ActionKind::Press, RESET) => {
            model.set(playing, "no");
            model.set(position, "0");
        }
        (ActionKind::Press, STEP) => {
            model.set(playing, "no");
            model.set(
                position,
                ((frame(window, model) + 1) % composition(false).frame_count()).to_string(),
            );
        }
        (ActionKind::Press, PALETTE) => {
            let palette = key(window, "palette");
            let value = if model.get(&palette) == "cool" {
                ""
            } else {
                "cool"
            };
            model.set(palette, value);
        }
        (ActionKind::AnimationEnd, TICK) => {
            if model.get(&playing) == "yes"
                && action.animation_outcome()
                    == Some((AnimationPhase::Entering, AnimationOutcome::Finished))
            {
                model.set(
                    position,
                    ((frame(window, model) + 1) % composition(false).frame_count()).to_string(),
                );
            }
        }
        _ => return false,
    }
    true
}
