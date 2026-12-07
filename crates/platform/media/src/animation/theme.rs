//! Translate declared dotLottie theme rules into per-composition property overrides.
use alloc::{string::ToString, vec, vec::Vec};

use super::{Error, json::Json};

pub(super) fn overrides(theme: &Json, animation: &str) -> Result<Json, Error> {
    let Json::Array(rules) = theme.field("rules") else {
        return Err(Error::Format);
    };
    if rules.len() > 4096 {
        return Err(Error::Limit);
    }
    let mut slots = Vec::new();
    for rule in rules {
        let animations = rule.field("animations").array();
        if !animations.is_empty() && !animations.iter().any(|id| id.text() == Some(animation)) {
            continue;
        }
        let id = rule
            .field("id")
            .text()
            .filter(|id| !id.is_empty())
            .ok_or(Error::Format)?;
        let kind = rule.field("type").text().ok_or(Error::Format)?;
        let frames = rule.field("keyframes").array();
        let value = match kind {
            "Image" => image(rule.field("value"))?,
            "Text" => text(rule.field("value"), frames)?,
            "Color" | "Scalar" | "Position" | "Vector" | "Gradient" => {
                property(kind, rule.field("value"), frames)?
            }
            _ => return Err(Error::Format),
        };
        slots.push((id.to_string(), value));
    }
    Ok(Json::Object(slots))
}

fn prop<const N: usize>(entries: [(&str, Json); N]) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn property(kind: &str, value: &Json, frames: &[Json]) -> Result<Json, Error> {
    if frames.is_empty() {
        return Ok(prop([
            ("a", Json::Number(0.0)),
            ("k", value_of(kind, value)?),
        ]));
    }
    let mut result = Vec::new();
    let mut previous = f64::NEG_INFINITY;
    let mut stops = None;
    for frame in frames {
        let time = frame
            .field("frame")
            .number()
            .filter(|time| *time > previous)
            .ok_or(Error::Format)?;
        previous = time;
        let value = value_of(kind, frame.field("value"))?;
        if kind == "Gradient" {
            let count = value.array().len();
            if stops.replace(count).is_some_and(|last| last != count) {
                return Err(Error::Format);
            }
        }
        let sample = if matches!(value, Json::Number(_)) {
            Json::Array(vec![value])
        } else {
            value
        };
        result.push(prop([
            ("t", Json::Number(time)),
            ("s", sample),
            ("h", Json::Bool(frame.field("hold").truth())),
            ("i", frame.field("inTangent").clone()),
            ("o", frame.field("outTangent").clone()),
            ("ti", frame.field("valueInTangent").clone()),
            ("to", frame.field("valueOutTangent").clone()),
        ]));
    }
    Ok(prop([("a", Json::Number(1.0)), ("k", Json::Array(result))]))
}

fn value_of(kind: &str, value: &Json) -> Result<Json, Error> {
    match kind {
        "Scalar" => value.number().map(Json::Number).ok_or(Error::Format),
        "Color" if numeric_vector(value, 3, 4) => Ok(value.clone()),
        "Position" | "Vector" if numeric_vector(value, 2, 3) => Ok(value.clone()),
        "Gradient" => gradient(value),
        _ => Err(Error::Format),
    }
}

fn numeric_vector(value: &Json, min: usize, max: usize) -> bool {
    let values = value.array();
    (min..=max).contains(&values.len()) && values.iter().all(|value| value.number().is_some())
}

fn gradient(value: &Json) -> Result<Json, Error> {
    let stops = value.array();
    if stops.is_empty() || stops.len() > 256 {
        return Err(Error::Format);
    }
    let mut colors = Vec::with_capacity(stops.len() * 6);
    let mut alpha = Vec::with_capacity(stops.len() * 2);
    for stop in stops {
        let offset = stop
            .field("offset")
            .number()
            .filter(|at| (0.0..=1.0).contains(at))
            .ok_or(Error::Format)?;
        let color = stop.field("color");
        if !numeric_vector(color, 3, 4) {
            return Err(Error::Format);
        }
        colors.push(Json::Number(offset));
        colors.extend_from_slice(&color.array()[..3]);
        alpha.extend([
            Json::Number(offset),
            color.array().get(3).cloned().unwrap_or(Json::Number(1.0)),
        ]);
    }
    colors.extend(alpha);
    Ok(Json::Array(colors))
}

fn image(value: &Json) -> Result<Json, Error> {
    let src = value.field("src").text().ok_or(Error::Format)?;
    let mut fields = vec![
        ("u".to_string(), Json::Text("".into())),
        ("p".to_string(), Json::Text(src.into())),
    ];
    for (from, to) in [("width", "w"), ("height", "h")] {
        if let Some(size) = value.field(from).number() {
            fields.push((to.to_string(), Json::Number(size)));
        }
    }
    Ok(Json::Object(fields))
}

fn text(value: &Json, frames: &[Json]) -> Result<Json, Error> {
    fn document(value: &Json) -> Result<Json, Error> {
        let Json::Object(_) = value else {
            return Err(Error::Format);
        };
        let mut fields = Vec::new();
        for (from, to) in [
            ("text", "t"),
            ("fontName", "f"),
            ("fontSize", "s"),
            ("fillColor", "fc"),
            ("strokeColor", "sc"),
            ("strokeWidth", "sw"),
            ("strokeOverFill", "of"),
            ("tracking", "tr"),
            ("baselineShift", "ls"),
            ("wrapSize", "sz"),
            ("wrapPosition", "ps"),
        ] {
            let field = value.field(from);
            if !matches!(field, Json::Empty) {
                fields.push((to.to_string(), field.clone()));
            }
        }
        if let Some(justify) = value.field("justify").text() {
            let alignment = match justify {
                "Right" => 1.0,
                "Center" => 2.0,
                _ => 0.0,
            };
            fields.push(("j".into(), Json::Number(alignment)));
        }
        if let Some(height) = value.field("lineHeight").number() {
            fields.push((
                "lh".into(),
                Json::Number(height * value.field("fontSize").number().unwrap_or(1.0)),
            ));
        }
        Ok(Json::Object(fields))
    }
    let samples = if frames.is_empty() {
        vec![prop([("t", Json::Number(0.0)), ("s", document(value)?)])]
    } else {
        let mut samples = Vec::new();
        let mut previous = f64::NEG_INFINITY;
        for frame in frames {
            let time = frame
                .field("frame")
                .number()
                .filter(|time| *time > previous)
                .ok_or(Error::Format)?;
            previous = time;
            samples.push(prop([
                ("t", Json::Number(time)),
                ("s", document(frame.field("value"))?),
            ]));
        }
        samples
    };
    Ok(prop([("k", Json::Array(samples))]))
}
