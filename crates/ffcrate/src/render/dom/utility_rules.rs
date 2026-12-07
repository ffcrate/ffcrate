use super::*;

const TESTS: [(When, &str); 4] = [
    (
        When::HOVER,
        ":hover:not(:where([data-ff-hover-blocked], [data-ff-hover-blocked] *))",
    ),
    (When::FOCUS, ":focus"),
    (When::PRESSED, ":active"),
    (When::DISABLED, ":is(:disabled,[data-ff-disabled])"),
];

#[derive(Clone, Copy)]
struct Band {
    start: u32,
    end: Option<u32>,
}

fn bands(mut limits: Vec<u32>) -> impl Iterator<Item = Band> {
    limits.push(0);
    limits.sort_unstable();
    limits.dedup();
    (0..limits.len()).map(move |index| Band {
        start: limits[index],
        end: limits.get(index + 1).copied(),
    })
}

fn condition_header(css: &mut String, kind: &str, band: Band) -> bool {
    if band.start == 0 && band.end.is_none() {
        return false;
    }
    write!(css, "@{kind} ").unwrap();
    if band.start != 0 {
        write!(css, "(width >= {}px)", band.start).unwrap();
    }
    if let Some(end) = band.end {
        if band.start != 0 {
            css.push_str(" and ");
        }
        write!(css, "(width < {end}px)").unwrap();
    }
    css.push('{');
    true
}

fn resolved(
    node: &Node,
    theme: Theme,
    state: When,
    view: u32,
    container: Option<u32>,
    rtl: bool,
) -> Style {
    let mut style = node.style.clone();
    style.resolve(
        theme,
        state,
        view as f32,
        container.map(|width| width as f32),
        rtl,
    );
    style
}

type Properties = BTreeMap<&'static str, String>;

fn difference(before: &Properties, after: &Properties) -> Properties {
    let changed = after
        .iter()
        .filter(|(key, value)| before.get(*key) != Some(*value));
    let removed = before.keys().filter(|key| !after.contains_key(*key));
    changed
        .map(|(&key, value)| (key, value.clone()))
        .chain(removed.map(|&key| (key, "initial".into())))
        .collect()
}

fn emit(css: &mut String, id: &str, changed: &Properties, tests: u8, mask: When, rtl: bool) {
    if changed.is_empty() {
        return;
    }
    write!(css, "[data-ff-id=\"{id}\"]").unwrap();
    if rtl {
        css.push_str(":dir(rtl)");
    }
    for (state, pseudo) in TESTS {
        if tests & state.0 == 0 {
            continue;
        }
        if mask.0 & state.0 != 0 {
            css.push_str(pseudo);
        } else {
            write!(css, ":not({pseudo})").unwrap();
        }
    }
    css.push('{');
    declarations(css, changed, "!important");
    css.push_str("}\n");
}

pub(super) fn project_style(
    node: &Node,
    id: &str,
    theme: Theme,
    css: &mut String,
) -> (Style, Properties) {
    let base_state = match theme {
        Theme::Dark => When::DARK,
        Theme::Light => When::LIGHT,
    };
    let default = resolved(node, theme, base_state, 0, None, false);
    let base = style_properties(node, &default);
    let rules = &node.style.rules;
    if rules.is_empty() {
        return (default, base);
    }
    let viewport: Vec<_> = rules
        .iter()
        .flat_map(|rule| [rule.query.viewport_min, rule.query.viewport_max])
        .collect();
    let container: Vec<_> = rules
        .iter()
        .flat_map(|rule| [rule.query.container_min, rule.query.container_max])
        .collect();
    let has_viewport = viewport.iter().any(|&width| width != 0);
    let has_container = container.iter().any(|&width| width != 0);
    let rtl = rules.iter().any(|rule| {
        matches!(
            rule.property,
            crate::Property::PaddingStart | crate::Property::PaddingEnd
        )
    });
    let active = rules.iter().fold(0, |mask, rule| mask | rule.when.0) & 0b111100;
    if active == 0 && !has_viewport && !has_container && !rtl {
        return (default, base);
    }

    let states = (0_u8..64).filter(|mask| mask & !active == 0);
    let container_bands: Vec<_> = if has_container {
        bands(container).collect()
    } else {
        Vec::new()
    };
    for window in bands(viewport) {
        let mut page_rules = String::new();
        for interaction in states.clone() {
            let state = base_state.and(When(interaction));
            let fallback = style_properties(
                node,
                &resolved(node, theme, state, window.start, None, false),
            );
            emit(
                &mut page_rules,
                id,
                &difference(&base, &fallback),
                active,
                state,
                false,
            );

            // Direction and container bands override only declarations that change.
            // Bands are disjoint, including at the breakpoint itself.
            if rtl {
                let rtl_fallback = style_properties(
                    node,
                    &resolved(node, theme, state, window.start, None, true),
                );
                emit(
                    &mut page_rules,
                    id,
                    &difference(&fallback, &rtl_fallback),
                    active,
                    state,
                    true,
                );
            }
            for &band in &container_bands {
                let mut container_rules = String::new();
                let container = Some(band.start);
                let layout = style_properties(
                    node,
                    &resolved(node, theme, state, window.start, container, false),
                );
                emit(
                    &mut container_rules,
                    id,
                    &difference(&fallback, &layout),
                    active,
                    state,
                    false,
                );
                if rtl {
                    let rtl_fallback = style_properties(
                        node,
                        &resolved(node, theme, state, window.start, None, true),
                    );
                    let rtl_layout = style_properties(
                        node,
                        &resolved(node, theme, state, window.start, container, true),
                    );
                    // Emit the full affected properties at this specificity, even if a
                    // container rule restores the unqualified direction.
                    let mut diff = difference(&layout, &rtl_layout);
                    diff.extend(difference(&rtl_fallback, &rtl_layout));
                    emit(&mut container_rules, id, &diff, active, state, true);
                }
                if !container_rules.is_empty() {
                    let wrapped = condition_header(&mut page_rules, "container", band);
                    page_rules.push_str(&container_rules);
                    if wrapped {
                        page_rules.push_str("}\n");
                    }
                }
            }
        }
        if !page_rules.is_empty() {
            let wrapped = condition_header(css, "media", window);
            css.push_str(&page_rules);
            if wrapped {
                css.push_str("}\n");
            }
        }
    }
    (default, base)
}
