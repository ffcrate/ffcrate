use ffcrate::{Action, Model, Node, View, WindowCommand, hooks::Scope};

const EXAMPLE_KEY: u64 = 65_081;

#[derive(Clone, Copy)]
enum Style {
    Node,
    Jsx,
    Usage,
}

type Example = fn(&mut Scope<'_>, Style) -> Node;

macro_rules! examples {
    ($($slug:literal => $module:ident),+ $(,)?) => {
        $(mod $module;)+

        #[cfg(test)]
        const SLUGS: &[&str] = &[$($slug),+];

        fn find(route: &str) -> Option<(Example, Style)> {
            let (slug, style) = route.split_once(':')?;
            let example: Example = match slug {
                $($slug => $module::example,)+
                _ => return None,
            };
            let style = match style {
                "node" => Style::Node,
                "jsx" => Style::Jsx,
                "usage" => Style::Usage,
                _ => return None,
            };
            Some((example, style))
        }
    };
}

examples! {
    "core" => core,
    "macros" => macros,
    "layout" => layout,
    "controls" => controls,
    "theme" => theme,
    "layers" => layers,
    "table" => table,
    "rich-document" => rich_document,
    "gestures" => gestures,
    "animation" => animation,
    "hooks" => hooks,
    "routing" => routing,
    "worklets" => worklets,
    "desktop" => desktop,
    "web" => web,
    "devtools" => devtools,
    "fast-refresh" => fast_refresh,
    "icon-font" => icon_font,
    "ota" => ota,
    "pack" => pack,
    "storybook" => storybook,
    "preview" => preview,
}

pub(crate) fn render(model: &Model, view: &View, route: &str) -> Node {
    let Some((example, style)) = find(route) else {
        return Node::label().text("Example unavailable");
    };
    Scope::render(model, view, EXAMPLE_KEY, |cx| example(cx, style))
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    route: &str,
) {
    if let Some((example, style)) = find(route) {
        Scope::dispatch(model, action, commands, EXAMPLE_KEY, |cx| {
            example(cx, style)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffcrate::web::Dom;

    #[test]
    fn both_authoring_styles_build_the_same_scene() {
        let view = View {
            window: 1,
            route: String::new(),
        };
        for slug in SLUGS {
            let snapshot = |style| {
                let model = Model::default();
                Dom::new(&render(&model, &view, &format!("{slug}:{style}"))).html()
            };
            assert_eq!(snapshot("node"), snapshot("jsx"), "{slug}");
            assert_ne!(snapshot("usage"), snapshot("invalid"), "{slug}");
        }
    }
}
