use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, TokenStream, TokenTree};

pub(crate) fn expand(attribute: TokenStream, input: TokenStream) -> Result<TokenStream, String> {
    let scope_argument = attribute.to_string();
    if !scope_argument
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_')
    {
        return Err("use #[component] or #[component(scope_parameter)]".into());
    }
    let mut item: Vec<_> = input.into_iter().collect();
    let Some(TokenTree::Group(body)) = item.pop() else {
        return Err("component must be a function with a body".into());
    };
    if body.delimiter() != Delimiter::Brace {
        return Err("component must be a function with a body".into());
    }
    let (name_index, name) = item
        .windows(2)
        .enumerate()
        .find_map(|(index, tokens)| match tokens {
            [TokenTree::Ident(keyword), TokenTree::Ident(name)] if keyword.to_string() == "fn" => {
                Some((index + 1, name.to_string()))
            }
            _ => None,
        })
        .ok_or("component must be a function")?;
    let name = name.strip_prefix("r#").unwrap_or(&name);
    let after_name = &item[name_index + 1..];
    let mut params_at = name_index + 1;
    if punct(after_name.first(), '<') {
        params_at += type_arguments(after_name).ok_or("invalid component generics")?;
    }
    let Some(TokenTree::Group(params)) = item.get(params_at) else {
        return Err("component must have function parameters".into());
    };
    if params.delimiter() != Delimiter::Parenthesis {
        return Err("component must have function parameters".into());
    }
    let params = params.clone();
    let parameters: Vec<_> = params.stream().into_iter().collect();
    let (scope, explicit_scope) = if !scope_argument.is_empty() {
        (scope_argument.as_str(), true)
    } else if parameters
        .split(|token| punct(Some(token), ','))
        .any(|parameter| {
            matches!(parameter.first(), Some(TokenTree::Ident(name)) if name.to_string() == "cx")
                && parameter
                    .iter()
                    .skip(1)
                    .any(|token| matches!(token, TokenTree::Ident(ty) if ty.to_string() == "Scope"))
        })
    {
        ("cx", true)
    } else {
        ("__ffcrate_scope", false)
    };

    let tokens: Vec<_> = body.stream().into_iter().collect();
    let receiver: TokenStream = format!("{scope}.").parse().map_err(|_| "invalid scope")?;
    let mut uses_scope = explicit_scope;
    let mut translated = TokenStream::new();
    let mut at = 0;
    while at < tokens.len() {
        let binding = let_binding(&tokens[at..]);
        let (start, binding_name) =
            binding.map_or((at, None), |(offset, ident)| (at + offset, Some(ident)));
        if (binding.is_some() || starts_statement(&tokens, at))
            && let Some((arguments_at, arguments)) =
                hook_arguments(&tokens[start..], binding_name, name, start)
        {
            uses_scope = true;
            let arguments_at = start + arguments_at;
            translated.extend(tokens[at..start].iter().cloned());
            translated.extend(receiver.clone());
            translated.extend(tokens[start..arguments_at].iter().cloned());
            translated.extend([TokenTree::Group(arguments)]);
            at = arguments_at + 1;
            continue;
        }
        translated.extend([tokens[at].clone()]);
        at += 1;
    }
    let translated = bind_view_scope(translated, scope, &mut uses_scope);
    if !uses_scope {
        let mut closure: TokenStream = "||".parse().unwrap();
        closure.extend([TokenTree::Group(body)]);
        let mut result = TokenStream::from(TokenTree::Group(Group::new(
            Delimiter::Parenthesis,
            closure,
        )));
        result.extend(
            format!("().named_component({name:?})")
                .parse::<TokenStream>()
                .unwrap(),
        );
        item.push(TokenTree::Group(Group::new(Delimiter::Brace, result)));
        return Ok(item.into_iter().collect());
    }
    if !explicit_scope {
        item[params_at] = TokenTree::Group(with_scope_parameter(&params, &parameters, scope));
    }
    let mut scoped: TokenStream = format!("{scope}.component_name({name:?});")
        .parse()
        .map_err(|_| "invalid component name")?;
    scoped.extend(translated);
    let mut translated_body = Group::new(Delimiter::Brace, scoped);
    translated_body.set_span(body.span());
    item.push(TokenTree::Group(translated_body));
    Ok(item.into_iter().collect())
}

fn with_scope_parameter(params: &Group, tokens: &[TokenTree], scope: &str) -> Group {
    let is_method = tokens
        .iter()
        .take_while(|token| !punct(Some(token), ':') && !punct(Some(token), ','))
        .any(|token| matches!(token, TokenTree::Ident(name) if name.to_string() == "self"));
    let mut at = 0;
    if is_method {
        // A method's receiver must come first, even when it has a generic type.
        while let Some(token) = tokens.get(at) {
            if punct(Some(token), ',') {
                at += 1;
                break;
            }
            at += if punct(Some(token), '<') {
                type_arguments(&tokens[at..]).unwrap_or(1)
            } else {
                1
            };
        }
    }
    let mut output: TokenStream = tokens[..at].iter().cloned().collect();
    if at > 0 && !punct(tokens.get(at - 1), ',') {
        output.extend([TokenTree::Punct(Punct::new(',', Spacing::Alone))]);
    }
    output.extend(
        format!("{scope}: &mut ::ffcrate::hooks::Scope<'_>")
            .parse::<TokenStream>()
            .unwrap(),
    );
    if at < tokens.len() {
        output.extend([TokenTree::Punct(Punct::new(',', Spacing::Alone))]);
        output.extend(tokens[at..].iter().cloned());
    }
    let mut group = Group::new(Delimiter::Parenthesis, output);
    group.set_span(params.span());
    group
}

fn punct(token: Option<&TokenTree>, character: char) -> bool {
    matches!(token, Some(TokenTree::Punct(value)) if value.as_char() == character)
}

fn bind_view_scope(input: TokenStream, scope: &str, uses_scope: &mut bool) -> TokenStream {
    let tokens: Vec<_> = input.into_iter().collect();
    tokens
        .iter()
        .enumerate()
        .map(|(index, token)| {
            let TokenTree::Group(group) = token else {
                return token.clone();
            };
            let input = group.stream();
            let bind = is_view_invocation(&tokens[..index])
                && punct(input.clone().into_iter().next().as_ref(), '<')
                && contains_suspense(input.clone());
            let mut output = if bind {
                *uses_scope = true;
                format!("scope = {scope};").parse::<TokenStream>().unwrap()
            } else {
                TokenStream::new()
            };
            output.extend(bind_view_scope(input, scope, uses_scope));
            let mut expanded = Group::new(group.delimiter(), output);
            expanded.set_span(group.span());
            TokenTree::Group(expanded)
        })
        .collect()
}

fn is_view_invocation(tokens: &[TokenTree]) -> bool {
    let [path @ .., TokenTree::Ident(name), TokenTree::Punct(bang)] = tokens else {
        return false;
    };
    if name.to_string() != "view" || bang.as_char() != '!' {
        return false;
    }
    match path {
        [
            ..,
            TokenTree::Ident(module),
            TokenTree::Punct(a),
            TokenTree::Punct(b),
        ] if a.as_char() == ':' && b.as_char() == ':' => module.to_string() == "ffcrate",
        _ => true,
    }
}

fn contains_suspense(input: TokenStream) -> bool {
    let mut tokens = input.into_iter().peekable();
    while let Some(token) = tokens.next() {
        if punct(Some(&token), '<')
            && matches!(tokens.peek(), Some(TokenTree::Ident(name)) if name.to_string() == "Suspense")
        {
            return true;
        }
        if let TokenTree::Group(group) = token
            && contains_suspense(group.stream())
        {
            return true;
        }
    }
    false
}

fn starts_statement(tokens: &[TokenTree], at: usize) -> bool {
    let preceding = &tokens[..at];
    match preceding {
        [] => true,
        [.., TokenTree::Punct(end)] => end.as_char() == ';',
        [.., TokenTree::Group(group)] if group.delimiter() == Delimiter::Brace => true,
        [.., TokenTree::Punct(hash), TokenTree::Group(attribute)]
            if hash.as_char() == '#' && attribute.delimiter() == Delimiter::Bracket =>
        {
            starts_statement(tokens, at - 2)
        }
        _ => false,
    }
}

fn type_arguments(tokens: &[TokenTree]) -> Option<usize> {
    let mut depth = 1;
    for (index, token) in tokens.iter().enumerate().skip(1) {
        if punct(Some(token), '<') {
            depth += 1;
        } else if punct(Some(token), '>') && !punct(tokens.get(index - 1), '-') {
            depth -= 1;
            if depth == 0 {
                return Some(index + 1);
            }
        }
    }
    None
}

fn let_binding(tokens: &[TokenTree]) -> Option<(usize, &Ident)> {
    let [TokenTree::Ident(keyword), binding @ ..] = tokens else {
        return None;
    };
    if keyword.to_string() != "let" {
        return None;
    }
    let name_at = if matches!(binding.first(), Some(TokenTree::Ident(keyword)) if keyword.to_string() == "mut")
    {
        2
    } else {
        1
    };
    let TokenTree::Ident(name) = tokens.get(name_at)? else {
        return None;
    };
    let mut at = name_at + 1;
    if punct(tokens.get(at), ':') {
        at += 1;
        while let Some(token) = tokens.get(at) {
            if punct(Some(token), '=') || punct(Some(token), ';') {
                break;
            }
            at += if punct(Some(token), '<') {
                type_arguments(&tokens[at..])?
            } else {
                1
            };
        }
    }
    punct(tokens.get(at), '=').then_some((at + 1, name))
}

fn hook_arguments(
    tokens: &[TokenTree],
    binding: Option<&Ident>,
    component: &str,
    site: usize,
) -> Option<(usize, Group)> {
    let TokenTree::Ident(hook) = tokens.first()? else {
        return None;
    };
    let arguments_at =
        if punct(tokens.get(1), ':') && punct(tokens.get(2), ':') && punct(tokens.get(3), '<') {
            3 + type_arguments(&tokens[3..])?
        } else {
            1
        };
    let TokenTree::Group(arguments) = tokens.get(arguments_at)? else {
        return None;
    };
    if arguments.delimiter() != Delimiter::Parenthesis {
        return None;
    }
    let original = arguments.stream();
    let hook_name = hook.to_string();
    let key: TokenStream = match hook_name.as_str() {
        "use_derived" | "use_context" if binding.is_some() => {
            return Some((arguments_at, arguments.clone()));
        }
        "use_element_ref" | "use_imperative_ref" if !original.is_empty() => return None,
        "use_state"
        | "use_worklet"
        | "use_memo"
        | "use_ref"
        | "use_sync_external_store"
        | "use_element_ref"
        | "use_imperative_ref"
        | "on"
        | "on_press" => TokenTree::Literal(Literal::string(&binding?.to_string())).into(),
        "use_effect" | "use_imperative_handle" => {
            // The token offset also distinguishes calls produced with identical macro spans.
            let span = hook.span();
            let suffix = format!(
                "::{component}::{hook_name}@{}:{}#{site}",
                span.line(),
                span.column()
            );
            format!("::core::concat!(::core::module_path!(), {suffix:?})")
                .parse()
                .expect("generated hook key")
        }
        "use_debug_value" => TokenTree::Literal(Literal::string("")).into(),
        _ => return None,
    };
    let mut expanded = key;
    if !original.is_empty() {
        expanded.extend([TokenTree::Punct(Punct::new(',', Spacing::Alone))]);
        expanded.extend(original);
    }
    let mut group = Group::new(Delimiter::Parenthesis, expanded);
    group.set_span(arguments.span());
    Some((arguments_at, group))
}
