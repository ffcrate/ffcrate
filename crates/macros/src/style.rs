use proc_macro::{TokenStream, TokenTree};

pub(crate) fn literal(input: &str) -> Option<&str> {
    if let Some(value) = input
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    {
        return Some(value);
    }
    let raw = input.strip_prefix('r')?;
    let start = raw.find('"')?;
    let hashes = &raw[..start];
    if hashes.bytes().all(|value| value == b'#') {
        return raw[start + 1..].strip_suffix(hashes)?.strip_suffix('"');
    }
    None
}

pub(crate) fn expand(input: TokenStream) -> Result<TokenStream, String> {
    let mut input = input.into_iter();
    let Some(TokenTree::Literal(text)) = input.next() else {
        return Err("classes! takes a string literal".into());
    };
    if input.next().is_some() {
        return Err("classes! takes one string literal".into());
    }
    let text = text.to_string();
    let text = literal(&text).ok_or("classes! expects a string literal")?;
    let values = text
        .split_ascii_whitespace()
        .map(rule)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("[{}]", values.join(",")).parse().unwrap())
}

fn parts(token: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0_usize;
    for (index, ch) in token.char_indices() {
        match ch {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                parts.push(&token[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&token[start..]);
    parts
}

fn length(value: &str) -> Option<f32> {
    let value = value.strip_prefix("length:").unwrap_or(value);
    let (value, units) = value
        .strip_suffix("rem")
        .map(|v| (v, 16.0))
        .or_else(|| value.strip_suffix("px").map(|v| (v, 1.0)))
        .unwrap_or((value, 1.0));
    let value = value.parse::<f32>().ok()? * units;
    (0.0..=65535.0).contains(&value).then_some(value)
}

fn box_length(value: &str, scale: f32) -> Option<f32> {
    if value == "px" {
        return Some(1.0);
    }
    if let Some(value) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return length(value);
    }
    let value = value.parse::<f32>().ok()?;
    (0.0..=4096.0).contains(&value).then_some(value * scale)
}

fn responsive(value: &str) -> Option<(usize, u32)> {
    let (container, value) = value
        .strip_prefix('@')
        .map_or((false, value), |value| (true, value));
    let (maximum, value) = if let Some(value) = value.strip_prefix("max-") {
        (true, value)
    } else {
        (false, value.strip_prefix("min-").unwrap_or(value))
    };
    let width = match (container, value) {
        (false, "sm") => 640,
        (false, "md") => 768,
        (false, "lg") => 1024,
        (false, "xl") => 1280,
        (false, "2xl") => 1536,
        (true, "3xs") => 256,
        (true, "2xs") => 288,
        (true, "xs") => 320,
        (true, "sm") => 384,
        (true, "md") => 448,
        (true, "lg") => 512,
        (true, "xl") => 576,
        (true, "2xl") => 672,
        (true, "3xl") => 768,
        (true, "4xl") => 896,
        (true, "5xl") => 1024,
        (true, "6xl") => 1152,
        (true, "7xl") => 1280,
        (_, value) => {
            let width = length(value.strip_prefix('[')?.strip_suffix(']')?)?;
            // Use an inclusive integer threshold when the host reports logical points.
            width.ceil() as u32
        }
    };
    Some((usize::from(container) * 2 + usize::from(maximum), width))
}

fn rule(token: &str) -> Result<String, String> {
    let parts = parts(token);
    let (&utility, variants) = parts.split_last().expect("utility token");
    let mut when = "::ffcrate::When::ALWAYS".to_owned();
    let mut widths = [0_u32; 4];
    for &value in variants {
        if let Some((index, width)) = responsive(value) {
            let bound = &mut widths[index];
            *bound = if index % 2 == 0 {
                (*bound).max(width)
            } else if *bound == 0 {
                width
            } else {
                (*bound).min(width)
            };
            continue;
        }
        let state = match value {
            "light" => "LIGHT",
            "dark" => "DARK",
            "hover" => "HOVER",
            "focus" => "FOCUS",
            "pressed" | "active" => "PRESSED",
            "disabled" => "DISABLED",
            _ => return Err(format!("unknown class condition `{value}` in `{token}`")),
        };
        when.push_str(&format!(".and(::ffcrate::When::{state})"));
    }
    let [min, max, container_min, container_max] = widths;
    let query = if widths == [0; 4] {
        String::new()
    } else {
        format!(".responsive({min}, {max}, {container_min}, {container_max})")
    };
    let number = |property, value: f32| {
        format!(
            "::ffcrate::StyleRule::number({when}, ::ffcrate::Property::{property}, {value:?}){query}"
        )
    };
    let paint = |property, color: String| {
        format!(
            "::ffcrate::StyleRule::paint({when}, ::ffcrate::Property::{property}, {color}){query}"
        )
    };
    let resolved = match utility {
        "flex" => number("Layout", 0.0),
        "grid" => number("Layout", 1.0),
        "flex-col" => number("Axis", 0.0),
        "flex-row" => number("Axis", 1.0),
        "flex-col-reverse" => number("Axis", 2.0),
        "flex-row-reverse" => number("Axis", 3.0),
        "flex-nowrap" => number("FlexWrap", 0.0),
        "flex-wrap" => number("FlexWrap", 1.0),
        "flex-wrap-reverse" => number("FlexWrap", 2.0),
        "flex-1" => number("Flex", 1.0),
        "flex-none" => number("Flex", 0.0),
        "flex-auto" => number("Flex", -1.0),
        "flex-initial" => number("Flex", -2.0),
        "grow" => number("Grow", 1.0),
        "shrink" => number("Shrink", 1.0),
        "basis-auto" => number("Basis", -1.0),
        "basis-full" => number("BasisPercent", 100.0),
        "rounded" => number("Radius", 4.0),
        "rounded-md" => number("Radius", 6.0),
        "rounded-lg" => number("Radius", 8.0),
        "rounded-xl" => number("Radius", 12.0),
        "rounded-full" => number("Radius", 999.0),
        "font-normal" => number("Bold", 0.0),
        "font-medium" | "font-semibold" | "font-bold" => number("Bold", 1.0),
        "border" => number("BorderWidth", 1.0),
        "ring" => number("RingWidth", 1.0),
        "ring-inset" => number("RingInset", 1.0),
        "shadow" => number("Shadow", 3.0),
        "shadow-none" => number("Shadow", 0.0),
        "shadow-2xs" => number("Shadow", 1.0),
        "shadow-xs" => number("Shadow", 2.0),
        "shadow-sm" => number("Shadow", 3.0),
        "shadow-md" => number("Shadow", 4.0),
        "shadow-lg" => number("Shadow", 5.0),
        "shadow-xl" => number("Shadow", 6.0),
        "shadow-2xl" => number("Shadow", 7.0),
        "shadow-inner" | "inset-shadow-sm" => number("Shadow", 8.0),
        "@container" => number("Container", 1.0),
        "@container-normal" => number("Container", 0.0),
        "object-contain" => number("ObjectFit", 0.0),
        "object-cover" => number("ObjectFit", 1.0),
        "object-fill" => number("ObjectFit", 2.0),
        "object-none" => number("ObjectFit", 3.0),
        "object-scale-down" => number("ObjectFit", 4.0),
        "ripple" => paint(
            "Ripple",
            "::ffcrate::ColorToken::Role(::ffcrate::ColorRole::Ripple)".into(),
        ),
        "text-xs" => number("FontSize", 12.0),
        "text-sm" => number("FontSize", 14.0),
        "text-base" => number("FontSize", 16.0),
        "text-lg" => number("FontSize", 18.0),
        "text-xl" => number("FontSize", 20.0),
        "text-2xl" => number("FontSize", 24.0),
        "text-3xl" => number("FontSize", 30.0),
        _ => {
            if let Some(value) = utility.strip_prefix("cursor-") {
                let cursor = match value {
                    "auto" => "Auto",
                    "default" => "Default",
                    "pointer" => "Pointer",
                    "text" => "Text",
                    "crosshair" => "Crosshair",
                    "move" => "Move",
                    "grab" => "Grab",
                    "grabbing" => "Grabbing",
                    "not-allowed" => "NotAllowed",
                    "ew-resize" => "ResizeHorizontal",
                    "ns-resize" => "ResizeVertical",
                    _ => return Err(format!("unknown cursor in `{token}`")),
                };
                return Ok(format!(
                    "::ffcrate::StyleRule::cursor({when}, ::ffcrate::Cursor::{cursor}){query}"
                ));
            }
            for (prefix, property) in [("grid-cols-", "GridColumns"), ("grid-rows-", "GridRows")] {
                if let Some(count) = utility.strip_prefix(prefix) {
                    if count == "none" {
                        return Ok(number(property, -1.0));
                    }
                    if let Ok(count) = count.parse::<u8>()
                        && count > 0
                    {
                        return Ok(number(property, f32::from(count)));
                    }
                }
            }
            for (prefix, property) in [
                ("col-span-", "GridColumnSpan"),
                ("row-span-", "GridRowSpan"),
                ("col-start-", "GridColumnStart"),
                ("row-start-", "GridRowStart"),
                ("col-end-", "GridColumnEnd"),
                ("row-end-", "GridRowEnd"),
                ("col-", "GridColumnLine"),
                ("row-", "GridRowLine"),
            ] {
                let (negative, name) = utility
                    .strip_prefix('-')
                    .map_or((false, utility), |name| (true, name));
                if let Some(value) = name.strip_prefix(prefix) {
                    let is_span = property.ends_with("Span");
                    let value = value
                        .strip_prefix('[')
                        .and_then(|v| v.strip_suffix(']'))
                        .unwrap_or(value);
                    let value = match value {
                        "full" if is_span && !negative => Some(-1.0),
                        "auto" if !negative => Some(0.0),
                        raw => raw
                            .parse::<i16>()
                            .ok()
                            .filter(|value| {
                                *value != 0
                                    && value.unsigned_abs() <= 4096
                                    && (!is_span || *value > 0 && !negative)
                            })
                            .map(|value| {
                                if negative {
                                    -f32::from(value)
                                } else {
                                    f32::from(value)
                                }
                            }),
                    };
                    if let Some(value) = value {
                        return Ok(number(property, value));
                    }
                }
            }
            for (prefix, property) in [
                ("overflow-x-", "OverflowX"),
                ("overflow-y-", "OverflowY"),
                ("overflow-", "OverflowBoth"),
            ] {
                if let Some(value) = utility.strip_prefix(prefix) {
                    let value = match value {
                        "visible" => 1.0,
                        "hidden" => 2.0,
                        "clip" => 3.0,
                        "auto" => 4.0,
                        "scroll" => 5.0,
                        _ => return Err(format!("unknown overflow in `{token}`")),
                    };
                    return Ok(number(property, value));
                }
            }
            for (prefix, property) in [
                ("items-", "Align"),
                ("self-", "AlignSelf"),
                ("justify-items-", "JustifyItems"),
                ("justify-self-", "JustifySelf"),
            ] {
                if let Some(value) = utility.strip_prefix(prefix) {
                    let alignment = match value {
                        "start" => 0.0,
                        "center" => 1.0,
                        "end" => 2.0,
                        "stretch" => 3.0,
                        "normal" => 4.0,
                        "center-safe" => 5.0,
                        "end-safe" => 6.0,
                        "baseline" => 7.0,
                        "baseline-last" => 8.0,
                        "auto" if matches!(property, "AlignSelf" | "JustifySelf") => -1.0,
                        _ => return Err(format!("unknown alignment in `{token}`")),
                    };
                    return Ok(number(property, alignment));
                }
            }
            for (prefix, property) in [("justify-", "Justify"), ("content-", "AlignContent")] {
                if let Some(value) = utility.strip_prefix(prefix) {
                    let distribution = match value {
                        "start" => 0.0,
                        "center" => 1.0,
                        "end" => 2.0,
                        "between" => 3.0,
                        "around" => 4.0,
                        "evenly" => 5.0,
                        "stretch" => 6.0,
                        "normal" => 7.0,
                        "center-safe" => 8.0,
                        "end-safe" => 9.0,
                        "baseline" => 10.0,
                        _ => return Err(format!("unknown distribution in `{token}`")),
                    };
                    return Ok(number(property, distribution));
                }
            }
            if let Some((part, total)) = utility
                .strip_prefix("basis-")
                .and_then(|value| value.split_once('/'))
                && let (Ok(part), Ok(total)) = (part.parse::<u16>(), total.parse::<u16>())
                && total != 0
                && part <= total
            {
                return Ok(number(
                    "BasisPercent",
                    100.0 * f32::from(part) / f32::from(total),
                ));
            }
            for (prefix, property) in [
                ("border-", "BorderWidth"),
                ("ring-offset-", "RingOffsetWidth"),
                ("ring-", "RingWidth"),
            ] {
                if let Some(value) = utility.strip_prefix(prefix)
                    && let Some(width) = box_length(value, 1.0)
                {
                    return Ok(number(property, width));
                }
            }
            for (prefix, property) in [
                ("ring-offset-", "RingOffsetColor"),
                ("ring-", "RingColor"),
                ("shadow-", "ShadowColor"),
                ("bg-", "Background"),
                ("text-", "Foreground"),
                ("border-", "Border"),
            ] {
                if let Some(color) = utility.strip_prefix(prefix) {
                    let (name, alpha) =
                        color
                            .rsplit_once('/')
                            .map_or((color, None), |(name, alpha)| {
                                let alpha = alpha
                                    .strip_prefix('[')
                                    .and_then(|v| v.strip_suffix(']'))
                                    .and_then(|v| v.parse::<f32>().ok())
                                    .or_else(|| alpha.parse::<f32>().ok().map(|v| v / 100.0));
                                (name, alpha.filter(|value| (0.0..=1.0).contains(value)))
                            });
                    if name != color && alpha.is_none() {
                        return Err(format!("invalid opacity in `{token}`"));
                    }
                    let color = color_token(name)
                        .ok_or_else(|| format!("unknown color in utility `{token}`"))?;
                    let rule = paint(property, color);
                    return Ok(
                        alpha.map_or(rule.clone(), |value| format!("{rule}.alpha({value:?})"))
                    );
                }
            }
            for (prefix, property, scale) in [
                ("gap-", "Gap", 4.0),
                ("gap-x-", "ColumnGap", 4.0),
                ("gap-y-", "RowGap", 4.0),
                ("grow-", "Grow", 1.0),
                ("shrink-", "Shrink", 1.0),
                ("basis-", "Basis", 4.0),
                ("p-", "Padding", 4.0),
                ("px-", "PaddingX", 4.0),
                ("py-", "PaddingY", 4.0),
                ("pt-", "PaddingTop", 4.0),
                ("pr-", "PaddingRight", 4.0),
                ("pb-", "PaddingBottom", 4.0),
                ("pl-", "PaddingLeft", 4.0),
                ("ps-", "PaddingStart", 4.0),
                ("pe-", "PaddingEnd", 4.0),
                ("w-", "Width", 4.0),
                ("h-", "Height", 4.0),
                ("opacity-", "Opacity", 0.01),
            ] {
                if let Some(value) = utility.strip_prefix(prefix)
                    && let Some(value) = box_length(value, scale)
                {
                    return Ok(number(property, value));
                }
            }
            return Err(format!("unknown utility class `{token}`"));
        }
    };
    Ok(resolved)
}

fn color_token(name: &str) -> Option<String> {
    if let Some(value) = name
        .strip_prefix("[#")
        .and_then(|value| value.strip_suffix(']'))
    {
        let color = u32::from_str_radix(value, 16).ok()?;
        let [red, green, blue, alpha] = match value.len() {
            3 => [
                ((color >> 8) * 17) as u8,
                (((color >> 4) & 15) * 17) as u8,
                ((color & 15) * 17) as u8,
                255,
            ],
            4 => [
                ((color >> 12) * 17) as u8,
                (((color >> 8) & 15) * 17) as u8,
                (((color >> 4) & 15) * 17) as u8,
                ((color & 15) * 17) as u8,
            ],
            6 => [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255],
            8 => color.to_be_bytes(),
            _ => return None,
        };
        return Some(format!(
            "::ffcrate::ColorToken::Solid(::ffcrate::Color::rgba({red},{green},{blue},{alpha}))"
        ));
    }
    let role = match name {
        "canvas" | "background" => "Background",
        "sidebar" => "Sidebar",
        "surface" => "Surface",
        "field" => "Field",
        "border" => "Border",
        "primary" => "Text",
        "secondary" => "Secondary",
        "muted" => "Muted",
        "accent" => "Accent",
        "accent-hover" => "AccentHover",
        "accent-soft" => "AccentSoft",
        "on-accent" => "OnAccent",
        "positive" => "Positive",
        "control" => "Control",
        "control-hover" => "ControlHover",
        "selection" => "Selection",
        "focus" => "Focus",
        "info" => "Info",
        "danger" => "Danger",
        "positive-soft" => "PositiveSoft",
        "ripple" => "Ripple",
        "progress-stripe" => "ProgressStripe",
        "shadow" => "Shadow",
        "window-close" => "WindowClose",
        "window-minimize" => "WindowMinimize",
        "window-maximize" => "WindowMaximize",
        "inspect-outline" => "InspectOutline",
        "inspect-tint" => "InspectTint",
        "white" => return color_token("neutral-0"),
        "black" => return color_token("neutral-1000"),
        "transparent" => {
            return Some("::ffcrate::ColorToken::Solid(::ffcrate::Color::TRANSPARENT)".into());
        }
        _ => {
            let (hue, step) = name.rsplit_once('-')?;
            let step = step.parse::<u16>().ok()?;
            let supported_step = matches!(
                step,
                50 | 100 | 200 | 300 | 400 | 500 | 600 | 700 | 800 | 900 | 950
            ) || (hue == "neutral" && matches!(step, 0 | 1000));
            if !supported_step
                || ![
                    "slate", "gray", "zinc", "neutral", "stone", "red", "orange", "amber",
                    "yellow", "lime", "green", "emerald", "teal", "cyan", "sky", "blue", "indigo",
                    "violet", "purple", "fuchsia", "pink", "rose", "graphite", "steel", "copper",
                ]
                .contains(&hue)
            {
                return None;
            }
            let hue = hue[0..1].to_ascii_uppercase() + &hue[1..];
            return Some(format!(
                "::ffcrate::ColorToken::Shade(::ffcrate::Hue::{hue}, {step})"
            ));
        }
    };
    Some(format!(
        "::ffcrate::ColorToken::Role(::ffcrate::ColorRole::{role})"
    ))
}
