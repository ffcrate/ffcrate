import re
from .common import AgentError, ROOT, local_file, read_json


def rust_string(value):
    escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t"}
    return '"' + "".join(escapes.get(ch, ch if ord(ch) >= 32 else rf"\u{{{ord(ch):x}}}") for ch in value) + '"'


def scaffold(kind, title):
    if not re.fullmatch(r"[A-Z][A-Za-z0-9]{0,59}", title):
        raise AgentError("Use a Rust type name such as HandoffForm")
    if kind == "story":
        return f'''use ffcrate::{{Node, View, view}};

pub fn {snake(title)}(view: &View) -> Node {{
    let title = format!("{title} · {{}}", view.route);
    view! {{
        <View class="p-4 gap-2 bg-canvas">
            <Text class="text-xl" text={{title}} />
        </View>
    }}
}}
'''
    if kind == "form":
        view = '''        view! {
            <View class="p-4 gap-2 bg-canvas">
                <Field key={1} action={1} label="Note" value={model.get("note")} />
                <Button key={2} action={2} label="Save" />
                <Text text={model.get("status")} />
            </View>
        }'''
        update = '''        match action.kind {
            ActionKind::Change if action.id == 1 => model.set("note", &action.value),
            ActionKind::Press if action.id == 2 => model.set("status", "Saved"),
            _ => {}
        }'''
        imports = "ActionKind, "
        model = "model"
    elif kind == "screen":
        view = f'''        view! {{
            <View class="p-4 bg-canvas">
                <Heading level={{1}} text="{title}" />
            </View>
        }}'''
        update = ""
        imports = ""
        model = "_"
    else:
        raise AgentError("Use screen, story or form")
    action = "action" if update else "_"
    state = "model" if update else "_"
    return f'''use ffcrate::{{Action, {imports}Model, Node, Scene, View, WindowCommand, view}};

pub struct {title};

impl Scene for {title} {{
    fn view(&self, {model}: &Model, _: &View) -> Node {{
{view}
    }}

    fn update(&self, {state}: &mut Model, {action}: &Action, _: &mut Vec<WindowCommand>) {{
{update}
    }}
}}
'''


def snake(title):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", title).lower()


def map_design(input_path, mapping_path, token_catalogue):
    document = read_json(local_file(ROOT, input_path))
    mapping = read_json(local_file(ROOT, mapping_path))
    token_roles = {key: token["rust"] for token in token_catalogue
                   for key in (token["id"], token["rust"], token["rust"].split("::")[-1])}
    if not isinstance(document, dict) or not isinstance(mapping, dict):
        raise AgentError("Supply JSON objects for the design and its mapping")
    components = mapping.get("components", {})
    if not isinstance(components, dict) or not isinstance(mapping.get("tokens", {}), dict):
        raise AgentError("Component and token mappings must be JSON objects")
    source_components = document.get("components", {})
    source_variables = document.get("meta", {}).get("variables", document.get("variables", {}))
    if isinstance(source_variables, list):
        source_variables = {row.get("id", row["name"]): row for row in source_variables}
    if not isinstance(source_components, dict) or not isinstance(source_variables, dict):
        raise AgentError("Supply valid Figma component and variable exports")
    unmatched = set()
    palette = {key: token_roles[role] for key, role in mapping.get("tokens", {}).items()
               if isinstance(role, str) and role in token_roles}
    unmatched.update(set(mapping.get("tokens", {})) - set(palette))
    actions = set()

    def color_role(reference):
        if not isinstance(reference, str) or not reference:
            return None
        variable = source_variables.get(reference, {})
        role = palette.get(reference) or palette.get(variable.get("name")) or palette.get(variable.get("key"))
        if role is None:
            unmatched.add(reference)
        return role

    def view(node, depth=0):
        if not isinstance(node, dict) or depth > 30:
            raise AgentError("The design tree exceeds 30 levels")
        source_id = node.get("componentId") or (node.get("id") if node.get("type") == "COMPONENT" else None)
        metadata = source_components.get(source_id, {})
        key = node.get("componentKey") or metadata.get("key") or source_id
        mapped = components.get(key, components.get(source_id, {}))
        spec = mapped if isinstance(mapped, dict) else {"type": mapped}
        component = spec.get("type")
        text = rust_string(str(spec.get("label", node.get("name", ""))))
        if component in ("Button", "Input", "TextArea", "Checkbox", "Switch", "Radio"):
            action = spec.get("action", node.get("action"))
            if type(action) is not int or not 1 <= action <= 2**64 - 1 or action in actions:
                raise AgentError(f"Map interactive elements to distinct nonzero action IDs: {node.get('name', '')}")
            actions.add(action)
            if component in ("Input", "TextArea"):
                return f"<{component} key={{{action}}} action={{{action}}} accessible_name={text} placeholder={text} />"
            if component in ("Checkbox", "Switch", "Radio"):
                checked = "true" if spec.get("checked") is True else "false"
                attribute = "state" if component == "Checkbox" else "checked"
                return f"<{component} key={{{action}}} action={{{action}}} label={text} {attribute}={{{checked}}} />"
            return f"<Button key={{{action}}} action={{{action}}} label={text} />"
        if node.get("type") == "TEXT":
            expression = f'<Text text={rust_string(node.get("characters", node.get("name", "")))}'
            fills = node.get("boundVariables", {}).get("fills") or []
            color = color_role(fills[0].get("id")) if fills else None
            return expression + (f" color_role={{{color}}}" if color else "") + " />"
        if key and component != "View":
            unmatched.add(key)
        tag = "Row" if node.get("layoutMode") == "HORIZONTAL" else "View"
        expression = f"<{tag}"
        gap = node.get("itemSpacing")
        if type(gap) in (float, int) and 0 <= gap <= 1_000:
            expression += f" gap={{{float(gap)}}}"
        fills = node.get("boundVariables", {}).get("fills") or []
        role = color_role(node.get("backgroundToken") or (fills[0].get("id") if fills else None))
        if role:
            expression += f" background_role={{{role}}}"
        children = node.get("children", [])
        if not children:
            return expression + " />"
        content = "".join("\n" + "    " * (depth + 1) + view(child, depth + 1) for child in children)
        return expression + ">" + content + "\n" + "    " * depth + f"</{tag}>"

    code = view(document.get("document", document))
    unmatched.discard(None)
    role_import = "ColorRole, " if "ColorRole::" in code else ""
    return {"rust": f"use ffcrate::{{{role_import}Node, view}};\n\npub fn design() -> Node {{\n    view! {{\n        "
            + code.replace("\n", "\n        ") + "\n    }\n}\n", "tokenRoles": palette, "unmapped": sorted(unmatched)}


def audit_accessibility(snapshot):
    issues = []
    seen = set()
    for element in snapshot["elements"]:
        element_id = element["id"]
        if element_id in seen:
            issues.append({"id": element_id, "rule": "duplicate-semantic-id"})
        seen.add(element_id)
        if (element["editable"] or element["activatable"]) and not element["name"].strip():
            issues.append({"id": element_id, "rule": "missing-accessible-name"})
        if element["focused"] and not element["enabled"]:
            issues.append({"id": element_id, "rule": "disabled-focused-element"})
        if element["enabled"] and element["activatable"] and element.get("presented", True):
            _, _, width, height = element["frame"]
            if 0 < min(width, height) < 24:
                issues.append({"id": element_id, "rule": "review-small-target", "width": width, "height": height,
                               "severity": "review"})
    return {"passed": all(issue.get("severity") == "review" for issue in issues), "issues": issues,
            "nodes": len(snapshot["elements"])}
