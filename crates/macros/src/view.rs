use crate::style;
use proc_macro::{Delimiter, Group, Span, TokenStream, TokenTree};
use std::iter::Peekable;

type Tokens = Peekable<proc_macro::token_stream::IntoIter>;
type Properties = Vec<(String, String)>;

struct Element {
    code: String,
    tag: Option<Span>,
}

impl Element {
    fn node(&self) -> String {
        let Some(tag) = self.tag else {
            return self.code.clone();
        };
        let node = as_node(&self.code);
        format!(
            "{node}.__view_source({:?}, {}, {})",
            tag.file(),
            tag.line(),
            tag.column()
        )
    }
}

const EXPRESSION_PREFIX: &str = "__ffcrate_view_expression_";

#[derive(Default)]
struct Context {
    scope: Option<String>,
    expressions: Vec<TokenStream>,
}

impl Context {
    fn expression(&mut self, stream: TokenStream) -> String {
        let index = self.expressions.len();
        self.expressions.push(stream);
        format!("{EXPRESSION_PREFIX}{index}")
    }

    fn restore_expressions(&self, tokens: TokenStream) -> TokenStream {
        let mut output = TokenStream::new();
        for token in tokens {
            match token {
                TokenTree::Group(group) => {
                    let mut restored =
                        Group::new(group.delimiter(), self.restore_expressions(group.stream()));
                    restored.set_span(group.span());
                    output.extend([TokenTree::Group(restored)]);
                }
                TokenTree::Ident(ref name) => {
                    let expression = name
                        .to_string()
                        .strip_prefix(EXPRESSION_PREFIX)
                        .and_then(|index| index.parse::<usize>().ok())
                        .and_then(|index| self.expressions.get(index));
                    if let Some(expression) = expression {
                        output.extend(expression.clone());
                    } else {
                        output.extend([token]);
                    }
                }
                _ => output.extend([token]),
            }
        }
        output
    }
}

pub(crate) fn expand(input: TokenStream) -> Result<TokenStream, String> {
    let mut tokens = input.into_iter().peekable();
    let mut context = Context::default();
    if matches!(tokens.peek(), Some(TokenTree::Ident(name)) if name.to_string() == "scope") {
        tokens.next();
        expect(&mut tokens, '=')?;
        context.scope = Some(ident(&mut tokens)?);
        expect(&mut tokens, ';')?;
    }
    let output = expand_root(&mut tokens, &mut context)?
        .parse()
        .map_err(|_| "invalid view expression".to_owned())?;
    // Keep Rust tokens intact, including the spans of nested view! calls.
    Ok(context.restore_expressions(output))
}

fn expand_root(tokens: &mut Tokens, context: &mut Context) -> Result<String, String> {
    expect(tokens, '<')?;
    let root = element(tokens, context)?;
    if tokens.peek().is_some() {
        return Err("view! takes one root element".to_owned());
    }
    Ok(root.node())
}

fn take(tokens: &mut Tokens, c: char) -> bool {
    if matches!(tokens.peek(), Some(TokenTree::Punct(token)) if token.as_char() == c) {
        tokens.next();
        true
    } else {
        false
    }
}

fn expect(tokens: &mut Tokens, c: char) -> Result<(), String> {
    take(tokens, c)
        .then_some(())
        .ok_or_else(|| format!("expected `{c}`"))
}

fn ident(tokens: &mut Tokens) -> Result<String, String> {
    match tokens.next() {
        Some(TokenTree::Ident(value)) => Ok(value.to_string()),
        _ => Err("expected a component or attribute name".to_owned()),
    }
}

fn expression(tokens: &mut Tokens, context: &mut Context) -> Result<String, String> {
    match tokens.next() {
        Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
            let stream = group.stream();
            let mut input = stream.clone().into_iter().peekable();
            match input.peek() {
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    if let Ok(node) = expand_root(&mut input, context) {
                        return Ok(node);
                    }
                }
                Some(TokenTree::Literal(_)) => {
                    let literal = input.next().unwrap();
                    if input.peek().is_none() {
                        return Ok(literal.to_string());
                    }
                }
                _ => {}
            }
            Ok(context.expression(stream))
        }
        Some(TokenTree::Literal(value)) => Ok(value.to_string()),
        _ => Err("expected a literal, tag or Rust expression in braces".to_owned()),
    }
}

fn child_expression(stream: TokenStream, context: &mut Context) -> Result<String, String> {
    let tokens: Vec<_> = stream.clone().into_iter().collect();
    if matches!(tokens.first(), Some(TokenTree::Punct(token)) if token.as_char() == '<') {
        return expand_root(&mut stream.into_iter().peekable(), context);
    }
    if let Some((condition, _)) = child_condition(&tokens, context)? {
        return Ok(condition);
    }
    Ok(context.expression(stream))
}

fn child_condition(
    tokens: &[TokenTree],
    context: &mut Context,
) -> Result<Option<(String, bool)>, String> {
    if !matches!(tokens.first(), Some(TokenTree::Ident(token)) if token.to_string() == "if") {
        return Ok(None);
    }
    for (index, token) in tokens.iter().enumerate().skip(2) {
        let TokenTree::Group(branch) = token else {
            continue;
        };
        if branch.delimiter() != Delimiter::Brace {
            continue;
        }
        let rest = &tokens[index + 1..];
        let condition = tokens[1..index].iter().cloned().collect::<TokenStream>();
        let (other, optional) = match rest {
            [] => ("{ None }".to_owned(), true),
            [TokenTree::Ident(otherwise), TokenTree::Group(branch)]
                if otherwise.to_string() == "else" && branch.delimiter() == Delimiter::Brace =>
            {
                (
                    format!("{{ {} }}", child_expression(branch.stream(), context)?),
                    false,
                )
            }
            [TokenTree::Ident(otherwise), tail @ ..] if otherwise.to_string() == "else" => {
                let Some(tail) = child_condition(tail, context)? else {
                    continue;
                };
                tail
            }
            _ => continue,
        };
        let condition = context.expression(condition);
        let child = child_expression(branch.stream(), context)?;
        let child = if optional {
            format!("Some({{ {child} }})")
        } else {
            child
        };
        return Ok(Some((
            format!("if {condition} {{ {child} }} else {other}"),
            optional,
        )));
    }
    Ok(None)
}

fn element(tokens: &mut Tokens, context: &mut Context) -> Result<Element, String> {
    let Some(TokenTree::Ident(tag)) = tokens.next() else {
        return Err("expected a component name".to_owned());
    };
    let name = tag.to_string();
    let mut properties = Properties::new();
    let children = loop {
        if take(tokens, '/') {
            expect(tokens, '>')?;
            break Vec::new();
        }
        if take(tokens, '>') {
            if matches!(name.as_str(), "Text" | "Heading") {
                if let Some(property) = read_text(tokens, &name, context)? {
                    if properties.iter().any(|(key, _)| key == "text") {
                        return Err(format!(
                            "<{name}> accepts text as children or a `text` prop"
                        ));
                    }
                    properties.push(property);
                }
                break Vec::new();
            }
            break read_children(tokens, &name, context)?;
        }
        let property = ident(tokens)?;
        let value = if take(tokens, '=') {
            expression(tokens, context)?
        } else {
            "true".to_owned()
        };
        properties.push((property, value));
    };
    if name == "Suspense" {
        return Ok(Element {
            code: render_suspense(context.scope.as_deref(), properties, children)?,
            tag: None,
        });
    }
    Ok(Element {
        code: render(&name, properties, children)?,
        tag: Some(tag.span()),
    })
}

fn read_children(
    tokens: &mut Tokens,
    name: &str,
    context: &mut Context,
) -> Result<Vec<Element>, String> {
    let mut children = Vec::new();
    loop {
        if take(tokens, '<') {
            if take(tokens, '/') {
                close_tag(tokens, name)?;
                return Ok(children);
            }
            children.push(element(tokens, context)?);
        } else {
            let child = match tokens.peek() {
                Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
                    let stream = group.stream();
                    tokens.next();
                    child_expression(stream, context)?
                }
                _ => expression(tokens, context)?,
            };
            children.push(Element {
                code: format!("({child})"),
                tag: None,
            });
        }
    }
}

fn close_tag(tokens: &mut Tokens, name: &str) -> Result<(), String> {
    let closing = ident(tokens)?;
    if closing != name {
        return Err(format!("expected `</{name}>`, found `</{closing}>`"));
    }
    expect(tokens, '>')
}

fn read_text(
    tokens: &mut Tokens,
    name: &str,
    context: &mut Context,
) -> Result<Option<(String, String)>, String> {
    let mut literal = String::new();
    let mut parts = Vec::new();
    let mut previous = None;
    loop {
        if take(tokens, '<') {
            if !take(tokens, '/') {
                return Err(format!("<{name}> takes text and Rust values in braces"));
            }
            close_tag(tokens, name)?;
            break;
        }
        let token = tokens
            .next()
            .ok_or_else(|| format!("expected `</{name}>`"))?;
        if let Some(previous) = &previous {
            literal.extend(std::iter::repeat_n(' ', text_gap(previous, &token)));
        }
        match &token {
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                if !literal.is_empty() {
                    parts.push(format!("{:?}", std::mem::take(&mut literal)));
                }
                parts.push(format!("({})", context.expression(group.stream())));
            }
            _ => literal.push_str(&token.to_string()),
        }
        previous = Some(token);
    }

    if parts.is_empty() {
        return Ok((!literal.is_empty()).then(|| ("text".into(), format!("{literal:?}"))));
    }
    if !literal.is_empty() {
        parts.push(format!("{literal:?}"));
    }
    let placeholders = "{}".repeat(parts.len());
    Ok(Some((
        "__view_text".into(),
        format!(
            "::core::format_args!({placeholders:?}, {})",
            parts.join(", ")
        ),
    )))
}

fn text_gap(previous: &TokenTree, next: &TokenTree) -> usize {
    let end = previous.span().end();
    let start = next.span().start();
    if end.file() == start.file() {
        if end.line() == start.line() && end.column() <= start.column() {
            return start.column() - end.column();
        }
        if end.line() < start.line() {
            return 1;
        }
    }
    // Generated tokens can share a span. Keep adjacent words separate in that case.
    let word = |token: &TokenTree| matches!(token, TokenTree::Ident(_) | TokenTree::Literal(_));
    usize::from(word(previous) && word(next))
}

fn pop_property(properties: &mut Properties, key: &str) -> Option<String> {
    let index = properties.iter().position(|(name, _)| name == key)?;
    Some(properties.remove(index).1)
}

fn required(properties: &mut Properties, name: &str, key: &str) -> Result<String, String> {
    pop_property(properties, key).ok_or_else(|| format!("<{name}> requires property `{key}`"))
}

fn render_suspense(
    scope: Option<&str>,
    mut properties: Properties,
    children: Vec<Element>,
) -> Result<String, String> {
    let scope =
        scope.ok_or("<Suspense> needs a Scope: use #[component] or view! { scope = cx; ... }")?;
    let fallback = as_node(&required(&mut properties, "Suspense", "fallback")?);
    if let Some((property, _)) = properties.first() {
        return Err(format!("<Suspense> does not take property `{property}`"));
    }
    let [content] = children.as_slice() else {
        return Err("<Suspense> expects one child view".to_owned());
    };
    let content = as_node(&content.node());
    Ok(format!(
        "{scope}.suspense(|{scope}| {fallback}, |{scope}| ::core::result::Result::Ok({content}))"
    ))
}

fn infer_key(properties: &mut Properties) -> Option<String> {
    if properties.iter().any(|(key, _)| key == "key") {
        return None;
    }
    let action = properties.iter_mut().find(|(key, _)| key == "action")?;
    let expression = core::mem::replace(&mut action.1, "__ffcrate_action".to_owned());
    properties.push(("key".to_owned(), "__ffcrate_action".to_owned()));
    Some(expression)
}

fn bind_inferred_key(node: String, action: Option<String>) -> String {
    match action {
        Some(action) => format!("{{ let __ffcrate_action = ({action}); {node} }}"),
        None => node,
    }
}

fn as_node(output: &str) -> String {
    format!("::ffcrate::Node::from({output})")
}

fn apply_node_property(output: &mut String, key: &str, value: &str) -> Result<(), String> {
    match key {
        "class" if style::literal(value).is_some() => {
            let rules = style::expand(value.parse().map_err(|_| "invalid class list")?)?;
            output.push_str(&format!(".classes({rules})"));
        }
        "class" => output.push_str(&format!(".classes({value})")),
        "clip_children" => {
            *output = format!(
                "(match ({output}, ({value})) {{ (node, true) => node.clip_children(), (node, false) => node }})"
            );
        }
        "translate" | "padding_xy" => *output = call_tuple(output, key, value, "__first, __second"),
        "on_gesture" => *output = call_tuple(output, key, value, "__first, __second, __third"),
        "grid_cell" => {
            *output = call_tuple(output, key, value, "__column, __row, __span_x, __span_y")
        }
        _ => output.push_str(&format!(".{key}(({value}))")),
    }
    Ok(())
}

fn call_tuple(output: &str, method: &str, value: &str, arguments: &str) -> String {
    format!(
        "(match ({output}, ({value})) {{ (__widget, ({arguments})) => __widget.{method}({arguments}) }})"
    )
}

fn render(
    name: &str,
    mut properties: Properties,
    children: Vec<Element>,
) -> Result<String, String> {
    let node = match name {
        "View" | "Container" | "Column" => "view",
        "Row" => "row",
        "Grid" => "grid",
        "Stack" => "stack",
        "TitleBar" => "title_bar",
        "Icon" | "Text" => "label",
        "Heading" => "heading",
        "Link" => "link",
        "AppLink" => "app_link",
        "WindowButton" => "window_button",
        "Form" => "form",
        "Pressable" => "pressable",
        "GestureDetector" => "detector",
        "ScrollView" => "scroll_view",
        "LinearGradient" => "view",
        "FlashList" => "flash_list",
        "VirtualRows" => "virtual_rows",
        "Input" => "input",
        "TextArea" => "text_area",
        "Image" => "picture",
        "Spacer" => "spacer",
        "Skeleton" => "skeleton",
        _ => return render_widget(name, properties, children),
    };
    let argument = match name {
        "Heading" => required(&mut properties, name, "level")?,
        "AppLink" => required(&mut properties, name, "link")?,
        "WindowButton" => required(&mut properties, name, "control")?,
        _ => String::new(),
    };
    let mut output = format!("::ffcrate::Node::{node}({argument})");
    if name == "LinearGradient" {
        let colors = required(&mut properties, name, "colors")?;
        let mut gradient = format!("::ffcrate::LinearGradient::new({colors})");
        for property in ["start", "end", "locations"] {
            if let Some(index) = properties.iter().position(|(key, _)| key == property) {
                let (_, value) = properties.remove(index);
                gradient.push_str(&format!(".{property}({value})"));
            }
        }
        output.push_str(&format!(".gradient({gradient})"));
    }
    let inferred_key = match name {
        "Pressable" | "GestureDetector" | "Input" | "TextArea" | "FlashList" | "VirtualRows"
        | "Link" | "WindowButton" => infer_key(&mut properties),
        _ => None,
    };
    for (key, value) in properties {
        apply_node_property(&mut output, &key, &value)?;
    }
    for child in children {
        let child = child.node();
        output.push_str(&format!(".__view_child({child})"));
    }
    Ok(bind_inferred_key(output, inferred_key))
}

enum Content {
    None,
    Child,
    List(&'static str),
}

struct Widget {
    params: &'static [&'static str],
    props: &'static [&'static str],
    content: Content,
}

fn widget(name: &str) -> Option<Widget> {
    let (params, props, content): (&[&str], &[&str], Content) = match name {
        "Button" => (
            &["key", "action", "label"],
            &[
                "size",
                "variant",
                "shape",
                "enabled",
                "loading",
                "selected",
                "leading",
                "trailing",
                "touch_target",
                "align_content",
            ],
            Content::None,
        ),
        "ButtonGroup" => (&[], &[], Content::List("buttons")),
        "Field" => (
            &["key", "action", "label"],
            &[
                "value",
                "placeholder",
                "multiline",
                "auto_grow",
                "document",
                "kind",
                "cursor",
                "required",
                "read_only",
                "enabled",
                "help",
                "error",
            ],
            Content::None,
        ),
        "Checkbox" => (
            &["key", "action", "label", "state"],
            &["enabled"],
            Content::None,
        ),
        "Radio" | "Switch" => (
            &["key", "action", "label", "checked"],
            &["enabled"],
            Content::None,
        ),
        "RadioGroup" => (&["key", "label"], &[], Content::List("options")),
        "InputGroup" => (&["label"], &["width"], Content::List("controls")),
        "SegmentedRadioGroup" => (
            &["key", "action", "label"],
            &["selected", "width", "size", "enabled"],
            Content::List("options"),
        ),
        "SegmentedOption" => (
            &["key", "value", "label"],
            &["enabled", "icon"],
            Content::None,
        ),
        "PinInput" => (
            &["key", "action", "label", "length"],
            &["value", "enabled", "masked"],
            Content::None,
        ),
        "Disclosure" | "AccordionItem" => (
            &["key", "panel", "action", "label"],
            &["open", "enabled", "duration_ms"],
            Content::Child,
        ),
        "Accordion" => (&["label"], &[], Content::List("items")),
        "Tabs" => (
            &["key", "action", "label"],
            &["selected", "width"],
            Content::List("tabs"),
        ),
        "Tab" => (
            &["key", "panel", "value", "label"],
            &["icon", "enabled"],
            Content::Child,
        ),
        "Label" => (
            &["text"],
            &[
                "value",
                "tone",
                "variant",
                "size",
                "bullet",
                "icon",
                "enabled",
                "loading",
                "on_press",
                "trailing_action",
                "dismiss",
            ],
            Content::None,
        ),
        "FileDropZone" => (
            &["key", "action", "label"],
            &["description", "extensions", "multiple", "enabled"],
            Content::None,
        ),
        "FilePreview" => (&["file"], &["thumbnail", "remove"], Content::None),
        "Progress" => (
            &["key"],
            &[
                "value",
                "loading",
                "label",
                "text",
                "size",
                "color",
                "fill_color",
            ],
            Content::None,
        ),
        "Portal" => (&["id"], &["layer"], Content::Child),
        "Popup" => (
            &["id", "anchor"],
            &["placement", "on_dismiss", "pass_through_on_outside"],
            Content::Child,
        ),
        "Popover" => (
            &["id", "anchor", "label"],
            &["placement", "on_dismiss"],
            Content::Child,
        ),
        "Dialog" => (
            &["id", "title"],
            &["on_dismiss", "dismiss_on_outside"],
            Content::Child,
        ),
        "Tooltip" => (&["id", "anchor", "text"], &[], Content::None),
        "StickySidebar" => (&["key"], &["spacing"], Content::Child),
        "Table" => (
            &["key", "label", "columns", "rows", "row_id"],
            &["sort", "period", "selection", "height"],
            Content::None,
        ),
        "Select" => (&["control", "state"], &[], Content::None),
        "DatePicker"
        | "TimePicker"
        | "DateTimePicker"
        | "DateRangePicker"
        | "TimeRangePicker"
        | "DateTimeRangePicker" => (&["control", "state"], &[], Content::None),
        "DateText" | "TimeText" | "DateTimeText" | "TemporalRangeText" => {
            (&["value"], &["format"], Content::None)
        }
        "Vector" => (
            &["size"],
            &["paths", "stroke", "draw", "replay"],
            Content::None,
        ),
        "Presence" => (&["key"], &["mode", "initial"], Content::List("children")),
        "AnimatedNumber" => (
            &["key", "value"],
            &["from", "format", "options"],
            Content::None,
        ),
        "ProgressRing" => (
            &["key"],
            &[
                "value", "size", "stroke", "label", "color", "track", "options",
            ],
            Content::None,
        ),
        _ => return None,
    };
    Some(Widget {
        params,
        props,
        content,
    })
}

fn render_widget(
    name: &str,
    mut properties: Properties,
    children: Vec<Element>,
) -> Result<String, String> {
    let Widget {
        params,
        props,
        content,
    } = widget(name).ok_or_else(|| format!("unknown FFCrate component `{name}`"))?;
    let inferred_key = if params.contains(&"key") && params.contains(&"action") {
        infer_key(&mut properties)
    } else {
        None
    };
    let mut arguments = params
        .iter()
        .map(|key| required(&mut properties, name, key))
        .collect::<Result<Vec<_>, _>>()?;
    let icon = if name == "Button" {
        pop_property(&mut properties, "icon")
            .map(|value| arguments.push(value))
            .is_some()
    } else {
        false
    };
    match content {
        Content::None if !children.is_empty() => {
            return Err(format!("<{name}> does not take children"));
        }
        Content::Child if children.len() != 1 => return Err(format!("<{name}> expects one child")),
        Content::Child => arguments.extend(children.iter().map(Element::node)),
        Content::List(property) => {
            if let Some(list) = pop_property(&mut properties, property) {
                if !children.is_empty() {
                    return Err(format!(
                        "<{name}> accepts children or `{property}`, choose one"
                    ));
                }
                arguments.push(list);
            } else {
                let children = if matches!(name, "InputGroup" | "Presence") {
                    children
                        .iter()
                        .map(|child| {
                            if name == "InputGroup" {
                                as_node(&child.node())
                            } else {
                                child.node()
                            }
                        })
                        .collect::<Vec<_>>()
                } else {
                    children.into_iter().map(|child| child.code).collect()
                };
                arguments.push(format!("[{}]", children.join(",")));
            }
        }
        Content::None => {}
    }
    let mut output = if name == "InputGroup" {
        format!(
            "::ffcrate::InputGroup::new(({})).children(({}))",
            arguments[0], arguments[1]
        )
    } else if matches!(
        name,
        "Select"
            | "DatePicker"
            | "TimePicker"
            | "DateTimePicker"
            | "DateRangePicker"
            | "TimeRangePicker"
            | "DateTimeRangePicker"
    ) {
        format!("({}).render(({}))", arguments[0], arguments[1])
    } else {
        let constructor = match name {
            "Table" => "Table::new".to_owned(),
            "Button" if icon => "::ffcrate::Button::icon".to_owned(),
            "Presence" => "::ffcrate::Presence::with_children".to_owned(),
            _ => format!("::ffcrate::{name}::new"),
        };
        let args = arguments
            .iter()
            .map(|value| format!("({value})"))
            .collect::<Vec<_>>()
            .join(",");
        format!("{constructor}({args})")
    };
    let mut node_props = Vec::new();
    for (key, value) in properties {
        if !props.contains(&key.as_str()) {
            node_props.push((key, value));
            continue;
        }
        match (name, key.as_str()) {
            ("Field", "multiline") => {
                output = format!(
                    "(match ({output}, ({value})) {{ (__widget, true) => __widget.multiline(), (__widget, false) => __widget }})"
                );
            }
            ("Table", "period") => output.push_str(&format!(".with_period(({value}))")),
            ("StickySidebar", "spacing") | ("Table", "selection") | ("Label", "on_press") => {
                output = call_tuple(&output, &key, &value, "__first, __second");
            }
            ("Label", "dismiss") | ("FilePreview", "remove") => {
                output = call_tuple(&output, &key, &value, "__first, __second, __third");
            }
            ("Label", "trailing_action") => {
                output = call_tuple(
                    &output,
                    &key,
                    &value,
                    "__first, __second, __third, __fourth",
                );
            }
            _ => output.push_str(&format!(".{key}(({value}))")),
        }
    }
    if !node_props.is_empty() {
        output = as_node(&output);
        for (key, value) in node_props {
            apply_node_property(&mut output, &key, &value)?;
        }
    }
    Ok(bind_inferred_key(output, inferred_key))
}
