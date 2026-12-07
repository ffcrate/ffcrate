"use strict";

// Development-only AST reader. Source modules are parsed as text.
const fs = require("node:fs");
const path = require("node:path");
const ts = require(process.argv[2]);

const WEB_GROUPS = new Set(["main", "section", "article", "div", "header", "footer", "aside"]);
const WEB_TEXT = new Set(["p", "span", "h1", "h2", "h3", "h4", "h5", "h6"]);
const NATIVE_TAGS = new Set(["View", "Text", "Button", "TextInput", "ScrollView"]);
const SCALARS = new Set(["gap", "padding", "width", "height"]);
const ENTITIES = new Map([["amp", "&"], ["lt", "<"], ["gt", ">"], ["quot", '"'], ["apos", "'"], ["nbsp", "\u00a0"]]);

class Unsupported extends Error {
  constructor(node, message) {
    super(message);
    this.node = node;
  }
}

function unsupported(node, message) {
  throw new Unsupported(node, message);
}

function unparen(node) {
  while (node && ts.isParenthesizedExpression(node)) node = node.expression;
  return node;
}

function entities(text, node) {
  return text.replace(/&(#x[\da-f]+|#\d+|[\w]+);/gi, (whole, token) => {
    if (ENTITIES.has(token)) return ENTITIES.get(token);
    if (token[0] === "#") {
      const codepoint = token[1].toLowerCase() === "x" ? Number.parseInt(token.slice(2), 16) : Number(token.slice(1));
      if (codepoint > 0 && codepoint <= 0x10ffff && !(0xd800 <= codepoint && codepoint <= 0xdfff)) {
        return String.fromCodePoint(codepoint);
      }
    }
    unsupported(node, "JSX entity must be written as its Unicode character");
  });
}

function rustString(value) {
  const escaped = Array.from(value, char => {
    if (char === "\\") return "\\\\";
    if (char === '"') return '\\"';
    const cp = char.codePointAt(0);
    if (0xd800 <= cp && cp <= 0xdfff) throw new RangeError("Invalid Unicode scalar");
    if (cp < 32 || cp === 127) return "\\u{" + cp.toString(16) + "}";
    return char;
  }).join("");
  return '"' + escaped + '"';
}

function importedBindings(source) {
  const react = new Set();
  const native = new Map();
  const state = new Set();
  for (const statement of source.statements) {
    if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) continue;
    const module = statement.moduleSpecifier.text;
    const clause = statement.importClause;
    if (!clause || clause.isTypeOnly) continue;
    const names = clause.namedBindings;
    if (module === "react") {
      if (clause.name) react.add(clause.name.text);
      if (names && ts.isNamespaceImport(names)) react.add(names.name.text);
    }
    if (!names || !ts.isNamedImports(names)) continue;
    for (const item of names.elements) {
      if (item.isTypeOnly) continue;
      const original = (item.propertyName ?? item.name).text;
      if (module === "react" && original === "useState") state.add(item.name.text);
      if (module === "react-native" && NATIVE_TAGS.has(original)) native.set(item.name.text, original);
    }
  }
  return { react, native, state };
}

function exportedComponents(source) {
  const functions = new Map();
  const requested = new Set();
  const defaults = [];
  for (const statement of source.statements) {
    const modifiers = ts.getModifiers(statement) ?? [];
    const exported = modifiers.some(item => item.kind === ts.SyntaxKind.ExportKeyword);
    const primary = modifiers.some(item => item.kind === ts.SyntaxKind.DefaultKeyword);
    if (ts.isFunctionDeclaration(statement) && statement.body) {
      const name = statement.name?.text ?? "DefaultComponent";
      functions.set(name, statement);
      if (exported) requested.add(name);
    } else if (ts.isVariableStatement(statement)) {
      for (const declaration of statement.declarationList.declarations) {
        const value = unparen(declaration.initializer);
        if (!ts.isIdentifier(declaration.name) || !value) continue;
        if (ts.isArrowFunction(value) || ts.isFunctionExpression(value)) {
          functions.set(declaration.name.text, value);
          if (exported) requested.add(declaration.name.text);
        }
      }
    } else if (ts.isExportAssignment(statement) && !statement.isExportEquals) {
      const value = unparen(statement.expression);
      if (ts.isIdentifier(value)) requested.add(value.text);
      else if (ts.isArrowFunction(value) || ts.isFunctionExpression(value)) {
        defaults.push(["DefaultComponent", value]);
      } else {
        defaults.push(["DefaultComponent", null]);
      }
    } else if (ts.isExportDeclaration(statement) && statement.exportClause && ts.isNamedExports(statement.exportClause)) {
      for (const item of statement.exportClause.elements) {
        if (!item.isTypeOnly) requested.add((item.propertyName ?? item.name).text);
      }
    }
    if (primary && !ts.isFunctionDeclaration(statement)) {
      defaults.push([statement.name?.text ?? "DefaultComponent", null]);
    }
  }
  return [...defaults, ...Array.from(requested, name => [name, functions.get(name)])]
    .filter(([name]) => /^[A-Z]/.test(name));
}

function stateCall(expression, bindings) {
  if (!expression || !ts.isCallExpression(expression) || expression.arguments.length !== 1) return false;
  const callee = expression.expression;
  return (ts.isIdentifier(callee) && bindings.state.has(callee.text))
    || (ts.isPropertyAccessExpression(callee) && callee.name.text === "useState"
        && ts.isIdentifier(callee.expression) && bindings.react.has(callee.expression.text));
}

function propType(node) {
  const types = new Map([
    [ts.SyntaxKind.StringKeyword, "string"],
    [ts.SyntaxKind.BooleanKeyword, "bool"],
    [ts.SyntaxKind.NumberKeyword, "number"],
  ]);
  return types.get(node?.kind);
}

function localProperties(annotation, source) {
  if (!annotation) return [];
  if (ts.isTypeLiteralNode(annotation)) return annotation.members;
  if (ts.isTypeReferenceNode(annotation) && ts.isIdentifier(annotation.typeName) && !annotation.typeArguments?.length) {
    const name = annotation.typeName.text;
    for (const statement of source.statements) {
      if (ts.isTypeAliasDeclaration(statement) && statement.name.text === name
          && !statement.typeParameters?.length && ts.isTypeLiteralNode(statement.type)) {
        return statement.type.members;
      }
      if (ts.isInterfaceDeclaration(statement) && statement.name.text === name
          && !statement.typeParameters?.length && !statement.heritageClauses?.length) {
        return statement.members;
      }
    }
  }
  unsupported(annotation, "Only scalar props typed inline or in a same-file Props definition are supported");
}

function readProps(component, context) {
  if (!component.parameters.length) return [];
  const [parameter] = component.parameters;
  if (component.parameters.length !== 1 || !ts.isObjectBindingPattern(parameter.name)
      || parameter.initializer || parameter.dotDotDotToken) {
    unsupported(parameter, "Expected one destructured object of scalar props");
  }
  const properties = localProperties(parameter.type, component.getSourceFile());
  return parameter.name.elements.map(binding => {
    if (!ts.isIdentifier(binding.name) || binding.dotDotDotToken
        || (binding.propertyName && !ts.isIdentifier(binding.propertyName))) {
      unsupported(binding, "Nested, computed or rest props require a manual port");
    }
    const external = (binding.propertyName ?? binding.name).text;
    const property = properties.find(member => ts.isPropertySignature(member) && ts.isIdentifier(member.name) && member.name.text === external);
    const initial = binding.initializer ? literal(binding.initializer) : null;
    const type = propType(property?.type) ?? (parameter.type ? null : initial?.type);
    if (!type || (property?.questionToken && !initial)) {
      unsupported(binding, "Prop " + external + " needs a scalar type and a default when optional");
    }
    const rustType = { string: "String", bool: "bool", number: "f64", integer: "i64" }[type];
    const compatible = initial?.type === type || (type === "number" && initial?.type === "integer");
    if (initial && !compatible) unsupported(binding, "Prop default does not match the declared type");
    const index = context.properties.size;
    const field = "prop_" + index;
    const sample = initial
      ? initial.rust.replace(/_i64$/, type === "number" ? "_f64" : "_i64")
      : { string: "String::from(" + rustString(external) + ")", bool: "false", number: "0.0" }[type];
    const entry = { type, field, external, rustType, sample };
    context.properties.set(binding.name.text, entry);
    return entry;
  });
}

function literal(node) {
  node = unparen(node);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
    return { type: "string", rust: "String::from(" + rustString(node.text) + ")" };
  }
  if ([ts.SyntaxKind.TrueKeyword, ts.SyntaxKind.FalseKeyword].includes(node.kind)) {
    return { type: "bool", rust: node.kind === ts.SyntaxKind.TrueKeyword ? "true" : "false" };
  }
  if (ts.isNumericLiteral(node) && Number.isSafeInteger(Number(node.text))) {
    return { type: "integer", rust: String(Number(node.text)) + "_i64" };
  }
  unsupported(node, "Only string, boolean and safe integer literals are supported");
}

function makeState(statement, context) {
  if (!ts.isVariableStatement(statement) || !(statement.declarationList.flags & ts.NodeFlags.Const)) {
    unsupported(statement, "Move component statements, effects or early returns manually");
  }
  for (const declaration of statement.declarationList.declarations) {
    const init = unparen(declaration.initializer);
    if (!stateCall(init, context.bindings) || !ts.isArrayBindingPattern(declaration.name)
        || declaration.name.elements.length !== 2) {
      unsupported(declaration, "Expected const [value, setValue] = useState(literal)");
    }
    const names = declaration.name.elements;
    if (!names.every(item => ts.isBindingElement(item) && !item.dotDotDotToken
                             && !item.initializer && ts.isIdentifier(item.name))) {
      unsupported(declaration, "State destructuring has default, rest or nested bindings");
    }
    const [name, setter] = names.map(item => item.name.text);
    const initial = literal(init.arguments[0]);
    const state = { name, variable: "state_" + context.states.size, type: initial.type };
    context.states.set(name, state);
    context.setters.set(setter, state);
    context.statements.push("let " + state.variable + " = cx.use_state(" + rustString(name) + ", || " + initial.rust + ");");
  }
}

function props(open, allowed) {
  const values = new Map();
  for (const attribute of open.attributes.properties) {
    if (!ts.isJsxAttribute(attribute) || !ts.isIdentifier(attribute.name)) {
      unsupported(attribute, "Spread and namespaced JSX attributes require a manual port");
    }
    const name = attribute.name.text;
    if (!allowed.includes(name)) unsupported(attribute, "Prop " + name + " requires a manual port");
    if (values.has(name)) unsupported(attribute, "Duplicate JSX prop " + name);
    const value = attribute.initializer;
    if (!value) {
      values.set(name, attribute);
    } else if (ts.isJsxExpression(value) && value.expression) {
      values.set(name, unparen(value.expression));
    } else if (ts.isStringLiteral(value)) {
      values.set(name, value);
    } else {
      unsupported(attribute, "Unsupported JSX prop value");
    }
  }
  return values;
}

function value(node, context, type) {
  const state = ts.isIdentifier(node) && context.states.get(node.text);
  const property = ts.isIdentifier(node) && context.properties.get(node.text);
  let result;
  if (state) {
    result = { type: state.type, rust: state.type === "string" ? state.variable + ".get().clone()" : "*" + state.variable + ".get()" };
  } else if (property) {
    result = { type: property.type, rust: "props." + property.field + (property.type === "string" ? ".clone()" : "") };
  } else if (ts.isJsxAttribute(node)) {
    result = { type: "bool", rust: "true" };
  } else if (ts.isStringLiteral(node) && ts.isJsxAttribute(node.parent)) {
    result = { type: "string", rust: "String::from(" + rustString(entities(node.text, node)) + ")" };
  } else {
    result = literal(node);
  }
  if (type && result.type !== type) unsupported(node, "Expected a " + type + " value");
  return result.rust;
}

function textPart(node, context) {
  if (ts.isJsxText(node)) {
    const lines = node.getFullText().replace(/\r\n?/g, "\n").split("\n");
    const kept = lines.map((line, index) => {
      line = line.replace(/\t/g, " ");
      if (index > 0) line = line.replace(/^ +/, "");
      if (index < lines.length - 1) line = line.replace(/ +$/, "");
      return line;
    }).filter(Boolean);
    return kept.length ? "String::from(" + rustString(entities(kept.join(" "), node)) + ")" : null;
  }
  if (ts.isJsxExpression(node) && node.expression) {
    const expr = unparen(node.expression);
    const binding = ts.isIdentifier(expr) && (context.states.get(expr.text) ?? context.properties.get(expr.text));
    if (binding?.type === "bool" || expr.kind === ts.SyntaxKind.TrueKeyword || expr.kind === ts.SyntaxKind.FalseKeyword
        || expr.kind === ts.SyntaxKind.NullKeyword) return null;
    return "(" + value(expr, context) + ").to_string()";
  }
  if (ts.isJsxExpression(node)) return null;
  unsupported(node, "Nested markup in a text node needs a rich text port");
}

function contents(children, context) {
  const parts = children.map(node => textPart(node, context)).filter(Boolean);
  if (!parts.length) return '""';
  return parts.length === 1 ? parts[0] : "[" + parts.join(", ") + '].join("")';
}

function style(node, tag) {
  if (!node) return [];
  if (!ts.isObjectLiteralExpression(node)) unsupported(node, "Only literal inline layout styles can be converted");
  const seen = new Set();
  const classes = [];
  const attributes = [];
  for (const property of node.properties) {
    if (!ts.isPropertyAssignment(property) || !(ts.isIdentifier(property.name) || ts.isStringLiteral(property.name))) {
      unsupported(property, "Style spreads, expressions and computed keys require a manual port");
    }
    const name = property.name.text;
    if (seen.has(name)) unsupported(property, "Duplicate layout style " + name);
    seen.add(name);
    const expr = unparen(property.initializer);
    if (name === "flexDirection" && ts.isStringLiteral(expr) && ["row", "column"].includes(expr.text)
        && tag === "View") {
      classes.push("flex-" + (expr.text === "column" ? "col" : "row"));
    } else if (SCALARS.has(name) && ts.isNumericLiteral(expr) && Number.isFinite(Number(expr.text))
        && Number(expr.text) >= 0 && Number(expr.text) <= 100_000) {
      const pixels = Number(expr.text);
      if ((name === "gap" || name === "padding") && pixels % 4 === 0 && pixels / 4 <= 4096) {
        classes.push((name === "padding" ? "p" : "gap") + "-" + pixels / 4);
      } else {
        attributes.push(name + "={" + pixels + "_f32}");
      }
    } else {
      unsupported(property, "Layout style " + name + " requires a manual port");
    }
  }
  if (classes.length) attributes.unshift("class=" + rustString(classes.join(" ")));
  return attributes;
}

function setterCall(closure, context, parameterCount) {
  if (!ts.isArrowFunction(closure) || closure.parameters.length !== parameterCount
      || (ts.getModifiers(closure) ?? []).length) {
    unsupported(closure, "Expected a synchronous inline setter handler");
  }
  let body = unparen(closure.body);
  if (ts.isBlock(body) && body.statements.length === 1) {
    const statement = body.statements[0];
    if (ts.isExpressionStatement(statement) || ts.isReturnStatement(statement)) body = unparen(statement.expression);
  }
  if (!body || !ts.isCallExpression(body) || !ts.isIdentifier(body.expression) || body.arguments.length !== 1) {
    unsupported(closure, "Only one call to the component's state setter is supported");
  }
  const state = context.setters.get(body.expression.text);
  if (!state) unsupported(body, "Handler does not call a known local state setter");
  return [state, unparen(body.arguments[0])];
}

function updateExpression(node, state, parameter, current, context) {
  if (state.type === "bool" && ts.isPrefixUnaryExpression(node)
      && node.operator === ts.SyntaxKind.ExclamationToken && ts.isIdentifier(node.operand)
      && node.operand.text === parameter) {
    return "!*" + current;
  }
  if (state.type === "integer" && ts.isBinaryExpression(node) && ts.isIdentifier(node.left)
      && node.left.text === parameter && ts.isNumericLiteral(node.right)) {
    const right = literal(node.right).rust;
    const operator = node.operatorToken.kind;
    if (operator === ts.SyntaxKind.PlusToken) return current + ".saturating_add(" + right + ")";
    if (operator === ts.SyntaxKind.MinusToken) return current + ".saturating_sub(" + right + ")";
  }
  if (ts.isIdentifier(node) && node.text === parameter) {
    return state.type === "string" ? current + ".clone()" : "*" + current;
  }
  return value(node, context, state.type);
}

function bindPress(handler, identifier, context) {
  const [state, next] = setterCall(handler, context, 0);
  if (ts.isArrowFunction(next)) {
    const [param] = next.parameters;
    if (next.parameters.length !== 1 || !ts.isIdentifier(param.name) || param.initializer || param.dotDotDotToken
        || ts.isBlock(next.body) || (ts.getModifiers(next) ?? []).length) {
      unsupported(next, "Complex state updater requires a manual port");
    }
    const rust = updateExpression(unparen(next.body), state, param.name.text, "current", context);
    return "cx.on_press(" + identifier + ", |event| " + state.variable + ".update(event, |current| " + rust + "))";
  }
  const rust = updateExpression(next, state, state.name, state.variable + ".get()", context);
  return "cx.on_press(" + identifier + ", |event| " + state.variable + ".set(event, " + rust + "))";
}

function bindInput(handler, identifier, inputValue, native, context) {
  const [state, next] = setterCall(handler, context, 1);
  const param = handler.parameters[0];
  if (param.initializer || param.dotDotDotToken || !ts.isIdentifier(param.name)) {
    unsupported(param, "Input handler needs one plain parameter");
  }
  let name = native ? next : null;
  if (!native && ts.isPropertyAccessExpression(next) && next.name.text === "value") {
    const target = next.expression;
    if (ts.isPropertyAccessExpression(target) && ["target", "currentTarget"].includes(target.name.text)) name = target.expression;
  }
  if (!name || !ts.isIdentifier(name) || name.text !== param.name.text || state.type !== "string"
      || !ts.isIdentifier(inputValue) || context.states.get(inputValue.text) !== state) {
    unsupported(handler, "Expected a controlled text value updated from the corresponding change event");
  }
  return "cx.on(" + identifier + ", ActionKind::Change, |event| "
    + state.variable + ".set(event, event.action.value.clone()))";
}

function indent(code) {
  return code.split("\n").map(line => "    " + line).join("\n");
}

function markup(tag, attributes = [], children = []) {
  const opening = "<" + [tag, ...attributes].join(" ");
  if (!children.length) return opening + " />";
  return opening + ">\n" + children.map(indent).join("\n") + "\n</" + tag + ">";
}

function childMarkup(children, context) {
  return children.flatMap(child => {
    if (ts.isJsxElement(child) || ts.isJsxSelfClosingElement(child) || ts.isJsxFragment(child)) {
      return [jsx(child, context)];
    }
    const text = textPart(child, context);
    return text ? [markup("Text", ["text={" + text + "}"])] : [];
  });
}

function jsx(node, context) {
  node = unparen(node);
  if (ts.isJsxFragment(node)) return markup("View", [], childMarkup(node.children, context));
  if (!(ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node))) unsupported(node, "Component does not return simple JSX");
  const open = ts.isJsxElement(node) ? node.openingElement : node;
  if (!ts.isIdentifier(open.tagName)) unsupported(open.tagName, "Qualified or custom component requires a manual port");
  const tag = open.tagName.text;
  const native = context.bindings.native.get(tag);
  const children = ts.isJsxElement(node) ? node.children : [];
  if (WEB_GROUPS.has(tag) || native === "View" || native === "ScrollView") {
    const fields = props(open, ["style"]);
    const component = native === "ScrollView" ? "ScrollView" : "View";
    const attributes = style(fields.get("style"), component);
    if (component === "ScrollView") attributes.push("key={cx.action(" + rustString("scroll-" + context.next++) + ")}");
    return markup(component, attributes, childMarkup(children, context));
  }
  if (WEB_TEXT.has(tag) || native === "Text") {
    const fields = props(open, ["style"]);
    const heading = /^h[1-6]$/.test(tag);
    const component = heading ? "Heading" : "Text";
    const attributes = style(fields.get("style"), component);
    attributes.push(heading ? "level={" + tag[1] + "}" : "wrap", "text={" + contents(children, context) + "}");
    return markup(component, attributes);
  }
  if (tag === "button" || native === "Button") {
    const fields = props(open, native ? ["title", "onPress", "disabled"] : ["onClick", "disabled", "type"]);
    if (fields.has("type") && (!ts.isStringLiteral(fields.get("type")) || fields.get("type").text !== "button")) {
      unsupported(fields.get("type"), "Submit and reset buttons need their surrounding form ported");
    }
    if (native && (!fields.has("title") || children.length)) unsupported(open, "A React Native Button needs an explicit title");
    const id = "action_" + context.next++;
    const key = rustString(id);
    const handler = fields.get(native ? "onPress" : "onClick");
    const callback = handler ? bindPress(handler, key, context) : "cx.action(" + key + ")";
    context.statements.push("let " + id + " = " + callback + ";");
    const label = native ? value(fields.get("title"), context, "string") : contents(children, context);
    const attributes = ["key={" + id + "}", "action={" + id + "}", "label={" + label + "}"];
    if (fields.has("disabled")) attributes.push("enabled={!(" + value(fields.get("disabled"), context, "bool") + ")}");
    return markup("Button", attributes);
  }
  if (tag === "input" || native === "TextInput") {
    const fields = props(open, native
      ? ["value", "onChangeText", "placeholder", "accessibilityLabel"]
      : ["value", "onChange", "placeholder", "aria-label", "type"]);
    if (fields.has("type") && (!ts.isStringLiteral(fields.get("type")) || fields.get("type").text !== "text")) {
      unsupported(fields.get("type"), "Only text inputs are supported");
    }
    const handler = fields.get(native ? "onChangeText" : "onChange");
    const controlled = fields.get("value");
    const label = fields.get(native ? "accessibilityLabel" : "aria-label");
    if (!handler || !controlled || !label || children.length) {
      unsupported(open, "Text input needs a controlled value, a change handler and an accessible name");
    }
    const id = "action_" + context.next++;
    context.statements.push("let " + id + " = " + bindInput(handler, rustString(id), controlled, native, context) + ";");
    context.uses.add("ActionKind");
    const attributes = ["key={" + id + "}", "action={" + id + "}",
      "label={" + value(label, context, "string") + "}", "value={" + value(controlled, context, "string") + "}"];
    if (fields.has("placeholder")) attributes.push("placeholder={" + value(fields.get("placeholder"), context, "string") + "}");
    return markup("Field", attributes);
  }
  unsupported(open.tagName, "JSX element " + tag + " needs a manual port");
}

function lower(component, bindings) {
  if (component.asteriskToken
      || (ts.getModifiers(component) ?? []).some(item => item.kind === ts.SyntaxKind.AsyncKeyword)) {
    unsupported(component, "Async and generator components require a manual port");
  }
  const context = { bindings, properties: new Map(), states: new Map(), setters: new Map(), statements: [], uses: new Set(), next: 0 };
  const inputs = readProps(component, context);
  let result = component.body;
  if (ts.isBlock(result)) {
    const last = result.statements.at(-1);
    if (!last || !ts.isReturnStatement(last) || !last.expression) {
      unsupported(result, "Expected one final return containing JSX");
    }
    for (const statement of result.statements.slice(0, -1)) makeState(statement, context);
    result = last.expression;
  }
  const tree = jsx(result, context);
  const imports = ["Node", "hooks::Scope", "view", ...context.uses].join(", ");
  const body = [...context.statements, "view! {\n" + indent(tree) + "\n}"].map(indent).join("\n");
  const scope = context.statements.length || tree.includes("cx.") ? "cx" : "_cx";
  const define = "use ffcrate::{" + imports + "};\n\n";
  if (!inputs.length) {
    return define + "pub(super) fn view(" + scope + ": &mut Scope<'_>) -> Node {\n" + body + "\n}\n";
  }
  const fields = inputs.map(item => "    // JSX prop: " + item.external + "\n    pub " + item.field + ": " + item.rustType + ",");
  const samples = inputs.map(item => "        " + item.field + ": " + item.sample + ",");
  const props = tree.includes("props.") || context.statements.some(statement => statement.includes("props.")) ? "props" : "_props";
  return define + "pub(super) struct Props {\n" + fields.join("\n") + "\n}\n\n"
    + "pub(super) fn view(cx: &mut Scope<'_>) -> Node {\n    view_with_props(cx, &Props {\n"
    + samples.join("\n") + "\n    })\n}\n\n"
    + "pub(super) fn view_with_props(" + scope + ": &mut Scope<'_>, " + props + ": &Props) -> Node {\n"
    + body + "\n}\n";
}

const { root, files } = JSON.parse(fs.readFileSync(0, "utf8"));
const converted = [];
const manual = [];
for (const file of files) {
  const filename = path.resolve(root, file.path);
  const source = ts.createSourceFile(file.path, fs.readFileSync(filename, "utf8"), ts.ScriptTarget.Latest, true,
    filename.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.JSX);
  if (source.parseDiagnostics.length) {
    const issue = source.parseDiagnostics[0];
    const line = source.getLineAndCharacterOfPosition(issue.start ?? 0).line + 1;
    manual.push({ ...file, line, reason: ts.flattenDiagnosticMessageText(issue.messageText, " ") });
    continue;
  }
  const bindings = importedBindings(source);
  for (const [name, component] of exportedComponents(source)) {
    const line = component ? source.getLineAndCharacterOfPosition(component.getStart(source)).line + 1 : 1;
    const item = { ...file, name, line };
    if (!component) {
      manual.push({ ...item, reason: "Export or wrapper needs a manual port" });
      continue;
    }
    try {
      converted.push({ ...item, rust: lower(component, bindings) });
    } catch (error) {
      if (error instanceof RangeError && error.message === "Invalid Unicode scalar") {
        manual.push({ ...item, reason: error.message });
        continue;
      }
      if (!(error instanceof Unsupported)) throw error;
      const issue = source.getLineAndCharacterOfPosition(error.node.getStart(source));
      manual.push({ ...item, issueLine: issue.line + 1, reason: error.message });
    }
  }
}
process.stdout.write(JSON.stringify({ converted, manual }));
