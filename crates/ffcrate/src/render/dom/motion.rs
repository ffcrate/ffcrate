use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

use crate::{
    AnimationOptions, Motion, Node, Pose, PresenceMode, Theme, Timing, Vector,
    animation::{PhaseClip, RingSpec, layout_input},
};

use super::{Element, color, easing, json_string};

pub(super) const CSS: &str = r#"
[data-ff-animated], [data-ff-clip] {
    --ff-layout:matrix(1,0,0,1,0,0); --ff-enter:matrix(1,0,0,1,0,0);
    --ff-layout-alpha:1; --ff-enter-alpha:1;
}
[data-ff-measuring] :is([data-ff-animated],[data-ff-clip]) {
    transform:translate(var(--ff-motion-x),var(--ff-motion-y)) !important;
    transition:none !important;
}
[data-ff-presence-waiting] { visibility:hidden !important; }
[data-ff-exit-ghost], [data-ff-exit-ghost] * { pointer-events:none !important; }
[data-ff-ring-arc] { transform-origin:50% 50%; transform:rotate(-90deg); }
[data-ff-ring-spin="system"]>[data-ff-ring-arc],
[data-ff-ring-spin="never"]>[data-ff-ring-arc] { animation:ff-ring-spin 1250ms linear infinite; }
@keyframes ff-ring-spin { to { transform:rotate(270deg); } }
@media(prefers-reduced-motion:reduce) {
    [data-ff-ring-spin="system"]>[data-ff-ring-arc] { animation:none; }
}
"#;

const TRANSFORMS: &str = "translate(var(--ff-motion-x),var(--ff-motion-y)) var(--ff-layout,matrix(1,0,0,1,0,0)) var(--ff-enter,matrix(1,0,0,1,0,0))";
const ALPHA: &str = "var(--ff-motion-alpha,1)*var(--ff-layout-alpha,1)*var(--ff-enter-alpha,1)";

fn playback(name: &str, timing: Timing) -> String {
    let count = timing
        .iterations()
        .map_or_else(|| "infinite".into(), |count| count.to_string());
    let direction = if timing.alternate {
        "alternate"
    } else {
        "normal"
    };
    format!(
        "{name} {}ms {} {}ms {count} {direction} both",
        timing.milliseconds,
        easing(timing.easing),
        timing.delay_ms
    )
}

fn frame(out: &mut String, pose: Pose, priority: &str) {
    let [a, b, c, d] = pose.basis();
    let (x, y) = (pose.origin.x * 100.0, pose.origin.y * 100.0);
    write!(out, "opacity:calc({ALPHA}*{}){priority};transform-origin:0 0{priority};transform:{TRANSFORMS} translate(calc({}px + {}%),calc({}px + {}%)) translate({x}%,{y}%) matrix({a},{b},{c},{d},0,0) translate({}%,{}%){priority};",
        pose.opacity, pose.translation.x, pose.relative.x * 100.0, pose.translation.y,
        pose.relative.y * 100.0, -x, -y).unwrap();
}

pub(super) fn component(motion: &Motion, id: &str, inline: &mut String, css: &mut String) {
    let timing = motion.timing;
    let end = motion.sample(timing.end()).pose;
    if timing.milliseconds == 0 {
        frame(inline, end, "");
        return;
    }
    let name = format!("ff-motion-{:x}", motion.signature());
    write!(inline, "animation:{};", playback(&name, timing)).unwrap();
    write!(css, "@keyframes {name}{{").unwrap();
    // Sample the same curve as Canvas so segmented easing, turns past 180
    // degrees and projected flips also follow the authored keyframes in CSS.
    for at in sample_offsets(32, motion.frames.iter().map(|frame| frame.at)) {
        write!(css, "{}%{{animation-timing-function:linear;", at * 100.0).unwrap();
        frame(css, motion.sample(at).pose, "");
        css.push('}');
    }
    css.push('}');
    write!(
        css,
        "@media(prefers-reduced-motion:reduce){{[data-ff-id=\"{id}\"]{{animation:none!important;"
    )
    .unwrap();
    frame(css, end, "!important");
    css.push_str("}}");
}

pub(super) fn attributes(
    node: &Node,
    id: &str,
    attrs: &mut BTreeMap<&'static str, String>,
    inline: &mut String,
) {
    if let Some(spec) = node.presence {
        attrs.insert(
            "data-ff-presence",
            match spec.mode {
                PresenceMode::Sync => "sync",
                PresenceMode::Wait => "wait",
            }
            .into(),
        );
        if !spec.initial {
            attrs.insert("data-ff-skip-initial", String::new());
        }
    }
    let seed = node.global.map_or(node.key, crate::GlobalId::key);
    let seed = if seed == 0 {
        crate::animation::fingerprint(id.bytes().map(u64::from))
    } else {
        seed
    };
    if let Some(entering) = &node.entering {
        attrs.insert("data-ff-entering", phase(&entering.0, seed));
    }
    if let Some(exiting) = &node.exiting {
        attrs.insert("data-ff-exiting", phase(&exiting.0, seed));
    }
    if let Some(layout) = &node.layout_motion {
        let settings = options(layout.options, seed);
        let mut data = format!("[{settings},[");
        let switch = layout
            .switch_at()
            .into_iter()
            .flat_map(|at| [(at - 0.00001).max(0.0), at]);
        for at in sample_offsets(24, switch) {
            let frame = layout.sample(at);
            let [x, y, width, height] = frame.axes;
            write!(
                data,
                "[{at},{x:.5},{y:.5},{width:.5},{height:.5},{:.5},",
                frame.lift
            )
            .unwrap();
            pose_values(&mut data, frame.pose);
            data.push_str("],");
        }
        data.pop();
        data.push_str("]]");
        attrs.insert("data-ff-layout-motion", data);
        if layout.viewport_relative {
            attrs.insert("data-ff-layout-viewport", String::new());
        }
        attrs.insert(
            "data-ff-layout-self",
            format!("{:x}", layout_input::node(node)),
        );
    }
    if node
        .children
        .iter()
        .any(|child| child.layout_motion.is_some())
    {
        attrs.insert(
            "data-ff-layout-input",
            format!("{:x}", layout_input::container(node)),
        );
    }
    if node.entering.is_some() || node.exiting.is_some() || node.layout_motion.is_some() {
        attrs.insert("data-ff-animated", String::new());
        write!(
            inline,
            "transform-origin:0 0;transform:{TRANSFORMS};opacity:calc({ALPHA});"
        )
        .unwrap();
    }
    if let Some(number) = &node.number_motion {
        let style = &number.format;
        let from = number
            .from
            .map_or_else(|| "null".into(), |value| value.to_string());
        let mut data = format!(
            "[{},{},{from},{},",
            scalar_options(number.options, seed),
            number.value,
            style.decimals
        );
        json_string(
            &mut data,
            style.group.map(|c| c.to_string()).as_deref().unwrap_or(""),
        );
        for token in [&style.decimal.to_string(), &style.prefix, &style.suffix] {
            data.push(',');
            json_string(&mut data, token);
        }
        data.push(',');
        json_string(&mut data, &node.text);
        data.push(']');
        attrs.insert("data-ff-number", data);
        inline.push_str("font-variant-numeric:tabular-nums;");
    }
    if let Some(ring) = node.ring {
        let style = &node.style;
        if let Some(value) = style.progress {
            attrs.insert(
                "data-ff-ring",
                format!("[{},{}]", scalar_options(ring.options, seed), value),
            );
        } else {
            let policy = if ring.options.duration_ms() == 0 {
                "always"
            } else {
                policy(ring.options)
            };
            attrs.insert("data-ff-ring-spin", policy.into());
        }
    }
}

fn policy(options: AnimationOptions) -> &'static str {
    match options.reduce {
        crate::ReduceMotion::System => "system",
        crate::ReduceMotion::Always => "always",
        crate::ReduceMotion::Never => "never",
    }
}

fn options(options: AnimationOptions, seed: u64) -> String {
    format!(
        "[{},{},\"{}\",\"{}\"]",
        options.duration_ms(),
        options.delay_for(seed),
        policy(options),
        options.finish
    )
}

fn scalar_options(config: AnimationOptions, seed: u64) -> String {
    let mut data = format!("[{},[", options(config, seed));
    for at in 0..=24 {
        write!(data, "{:.5},", config.ease(at as f32 / 24.0)).unwrap();
    }
    data.pop();
    data.push_str("]]");
    data
}

fn sample_offsets(count: u32, special: impl IntoIterator<Item = f32>) -> Vec<f32> {
    let mut offsets: Vec<_> = (0..=count)
        .map(|tick| tick as f32 / count as f32)
        .chain(special)
        .collect();
    offsets.sort_by(f32::total_cmp);
    offsets.dedup();
    offsets
}

fn phase(clip: &PhaseClip, seed: u64) -> String {
    let mut data = format!("[{},[", options(clip.options, seed));
    let mut exact = clip.motion.frames.iter().map(|frame| frame.at);
    let keyframes = sample_offsets(
        if clip.options.spring.is_some() {
            48
        } else {
            24
        },
        &mut exact,
    );
    for at in keyframes {
        write!(data, "[{at},").unwrap();
        pose_values(&mut data, clip.sample(at, None));
        data.push_str("],");
    }
    data.pop();
    data.push_str("]]");
    data
}

pub(super) fn pose_values(out: &mut String, pose: Pose) {
    let [a, b, c, d] = pose.basis();
    let (x, y) = (pose.translation, pose.relative);
    let (ox, oy) = (pose.origin.x, pose.origin.y);
    write!(
        out,
        "[{:.5},{a:.5},{b:.5},{c:.5},{d:.5},{:.5},{:.5},{:.5},{:.5},{ox:.5},{oy:.5}]",
        pose.opacity, x.x, x.y, y.x, y.y
    )
    .unwrap();
}

pub(super) fn ring(
    id: &str,
    attrs: &mut BTreeMap<&'static str, String>,
    style: &crate::style::Style,
    ring: RingSpec,
    theme: Theme,
) -> Vec<Element> {
    let diameter = style
        .width
        .unwrap_or(46.0)
        .min(style.height.unwrap_or(46.0))
        .max(1.0);
    let stroke = ring.stroke.min(diameter * 0.5);
    let center = diameter / 2.0;
    let radius = (diameter - stroke) / 2.0;
    let value = style.progress.unwrap_or(0.26);
    attrs.insert("viewBox", format!("0 0 {diameter} {diameter}"));
    attrs.insert("role", "progressbar".into());
    attrs.insert("aria-valuemin", "0".into());
    attrs.insert("aria-valuemax", "100".into());
    if let Some(value) = style.progress {
        attrs.insert("aria-valuenow", format!("{:.2}", value * 100.0));
    }
    let circle = |name, ink, arc| {
        let mut attrs = BTreeMap::from([
            ("cx", center.to_string()),
            ("cy", center.to_string()),
            ("r", radius.to_string()),
            ("fill", "none".into()),
            ("stroke", ink),
            ("stroke-width", stroke.to_string()),
        ]);
        if arc {
            attrs.insert("data-ff-ring-arc", String::new());
            attrs.insert("pathLength", "1".into());
            attrs.insert("stroke-linecap", "round".into());
            attrs.insert("stroke-dasharray", format!("{value} 1"));
            if value == 0.0 {
                attrs.insert("opacity", "0".into());
            }
        }
        Element {
            id: format!("{id}.{name}"),
            tag: "circle",
            attrs,
            text: String::new(),
            children: Vec::new(),
        }
    };
    alloc::vec![
        circle("track", color(ring.track.resolve(theme)), false),
        circle("arc", "currentColor".into(), true)
    ]
}

pub(super) fn vector(vector: &Vector, id: &str, css: &mut String) -> Vec<Element> {
    let end = vector.timing.map_or(0.0, |timing| 1.0 - timing.end());
    let mut style = format!("stroke-dashoffset:{end};");
    if let Some(timing) = vector.timing.filter(|timing| timing.milliseconds != 0) {
        let name = format!("ff-stroke-{:x}", vector.signature(timing));
        write!(style, "animation:{};", playback(&name, timing)).unwrap();
        write!(
            css,
            "@keyframes {name}{{from{{stroke-dashoffset:1}}to{{stroke-dashoffset:0}}}}"
        )
        .unwrap();
        write!(css, "@media(prefers-reduced-motion:reduce){{[data-ff-id=\"{id}\"]>[data-ff-vector-path]{{animation:none!important;stroke-dashoffset:{end}!important}}}}").unwrap();
    }
    vector
        .paths
        .iter()
        .enumerate()
        .filter(|(_, path)| path.points.len() > 1)
        .map(|(index, path)| {
            let mut data = String::new();
            for (index, point) in path.points.iter().enumerate() {
                let command = if index == 0 { 'M' } else { 'L' };
                write!(data, "{command}{} {}", point.x, point.y).unwrap();
            }
            let mut attrs = BTreeMap::from([("d", data), ("data-ff-vector-path", String::new())]);
            if vector.timing.is_some() {
                attrs.insert("pathLength", "1".into());
                attrs.insert("stroke-dasharray", "1 1".into());
                attrs.insert("style", style.clone());
            }
            Element {
                id: format!("{id}.path{index}"),
                tag: "path",
                attrs,
                text: String::new(),
                children: Vec::new(),
            }
        })
        .collect()
}
