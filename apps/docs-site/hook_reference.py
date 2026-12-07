"""Usage and API links for the public hooks on Scope."""

from dataclasses import dataclass
from html import escape
from pathlib import Path
import re

from doc_examples import regions
from doc_sections import DocSection


TITLE = "Справочник хуков"
MODULE = "ffcrate/hooks/struct.Scope.html"
HOOKS = Path(__file__).resolve().parents[2] / "crates/ffcrate/src/runtime/hooks"
INTRO = ("Start with the short forms inside `#[component]`. Bind values and actions with "
         "`let name = hook(...)` at the top level. The binding supplies the key. Write "
         "`use_effect`, `use_imperative_handle` and `use_debug_value` as top-level statements. "
         "Each effect and imperative handle has its own slot at its call site. Use the named `cx` "
         "methods in ordinary helpers, for stable item keys in a loop, or when a key must survive "
         "a code rename or be shared with another caller. Mount a root component with "
         "`ComponentScene::new(1, component)`.")


@dataclass(frozen=True)
class Hook:
    name: str
    when: str
    behavior: str
    example: str = ""
    named_when: str = ""
    named_code: str = ""

    @property
    def url(self):
        return f"/api/rust/{MODULE}#method.{self.name}"

    @property
    def code(self):
        return regions("hooks.rs")[self.example or self.name]


GROUPS = (
    ("hook-state", "Состояние и вычисления", (
        Hook("use_state", "Keep a value such as a counter or a draft for this component instance.",
             "Provide an initializer and read the value with `get`. Use `update` in an event to base "
             "the change on the latest stored value.", "counter",
             named_when="Keep the existing slot key when renaming a binding that already holds state.",
             named_code='let filter = cx.use_state("query", String::new);'),
        Hook("use_derived", "Calculate a value for the current render, such as a cart total.",
             "The closure runs every time the component is evaluated. Use it for pure calculations with no cached "
             "result."),
        Hook("use_memo", "Reuse a costly result, such as a filtered list, while its inputs stay the same.",
             "Pass every changing input as a dependency. Dependencies are compared with `PartialEq`. For search, "
             "include the query and a revision of the records.", "search",
             named_when="Give each calculation its own key when a helper caches previews for several records in one scope.",
             named_code='let preview = cx.use_memo(&format!("preview-{id}"), revision, build_preview);'),
    )),
    ("hook-effects", "Эффекты и диагностика", (
        Hook("use_effect", "Set up an external subscription or send a window command when the component mounts.",
             "Setup runs after commit and again when dependencies change. Pass `()` to tie it to the mount. Return a "
             "cleanup closure to release the subscription before setup runs again and when the component unmounts. "
             "SSR skips setup.",
             named_when="Use an explicit key when an ordinary helper owns an effect. Give repeated calls from that "
                        "helper distinct keys so each setup has its own cleanup.",
             named_code='cx.use_effect("focus-draft", (), move |commands| {\n    field.focus(commands);\n    None\n});'),
        Hook("use_debug_value", "Show a value such as a connection state in the component inspector.",
             "Pass a closure that formats the value. Only a debug build calls the formatter.",
             named_when="Supply a label when several debug values need distinct names in the inspector.",
             named_code='cx.use_debug_value("Task filter", || status.to_owned());'),
    )),
    ("hook-refs", "Ссылки на значения и элементы", (
        Hook("use_ref", "Keep mutable data that the view does not display, such as a request token.",
             "The same component and slot return the same `Rc<RefCell<T>>`. Writing through the ref schedules no "
             "render. Drop the borrow before the next event.",
             named_when="Give each row an explicit key when an ordinary helper keeps a separate ref per row.",
             named_code='let attempts = cx.use_ref(&format!("attempts-{row_id}"), || 0_u32);'),
        Hook("use_element_ref", "Focus an input or select part of its text from another control.",
             "Attach the ref with the JSX `reference` prop. Send a command from a handler or from an effect after "
             "commit. The referenced node must support the action and be mounted in the same window.",
             named_when="Use a stable item key when a loop creates a focus target for each row in the same scope.",
             named_code='let field = cx.use_element_ref(&format!("order-code-{row_id}"));'),
        Hook("use_imperative_ref", "Create a typed reference in the parent for commands a child exposes.",
             "Pass the reference to the child. `current()` returns `None` before the child publishes its handle and "
             "after it unmounts.", "imperative",
             named_when="Name the reference when a parent helper creates handles for several child instances in one scope.",
             named_code='let editor_ref = cx.use_imperative_ref::<EditorCommands>(&format!("editor-{row_id}"));'),
        Hook("use_imperative_handle", "Expose specific operations from a child, such as focusing its editor.",
             "The child creates the handle after commit. Changing a dependency replaces the old handle. Unmounting "
             "clears it.", "imperative",
             named_when="Use an explicit publication key when creating the handle in a helper without `#[component]`.",
             named_code='cx.use_imperative_handle("editor-commands", output, input, move || EditorCommands { input });'),
    )),
    ("hook-actions", "События", (
        Hook("on_press", "Handle a button or pressable activation.",
             "Pass the returned ID as the control's `action`. During dispatch, the handler receives a "
             "`HookEvent` with the action, model and host commands.", "counter",
             named_when="Keep a known action key when another caller already uses it to address this handler.",
             named_code='let add = cx.on_press("increment", |event| count.update(event, |n| n.saturating_add(1)));'),
        Hook("on", "Handle a specific event kind, such as changes from an input.",
             "Pass the returned ID as the control's `action`. The handler runs when the ID and `ActionKind` match.",
             "search",
             named_when="Use the same explicit action key when one control sends several event kinds to different handlers.",
             named_code='let edit = cx.on("search", ActionKind::Change, update_query);\n'
                        'cx.on("search", ActionKind::Submit, submit_query);'),
    )),
    ("hook-context", "Контекст, сервисы и хранилища", (
        Hook("use_context", "Read a shared value such as screen settings inside a subtree.",
             "`Context<T>` defines the name, type and default value. The closest provider supplies the value for its "
             "descendants.",
             "context"),
        Hook("provide_context", "Set a context value for a screen or a smaller subtree.",
             "Build the children inside the provider closure. Use the same nesting when dispatching events so "
             "handlers see the same context.", "context"),
        Hook("use_service", "Resolve a dependency by type, such as the data source for a screen.",
             "The nearest override takes precedence over the app binding. Handle `MissingService` at the screen "
             "boundary so the user can see what failed.", "services"),
        Hook("provide_services", "Supply a local implementation, such as a fake data source to a screen under test.",
             "Register the override with `Services::insert` and build descendants inside the service scope. Other "
             "bindings still resolve from the parent scope.", "services"),
        Hook("use_sync_external_store", "Keep a component in sync with a store that can change outside the scene.",
             "Provide the store identity, a cancellable subscription and functions that read its client and server "
             "snapshots. Call `StoreSignal::notify` after a write. Hydration uses the server snapshot for its initial "
             "render.",
             named_when="Use a slot key for each subscription created from a helper. Use the separate store identity "
                        "to replace the subscription when its source changes.",
             named_code='let revision = cx.use_sync_external_store(\n    "orders-feed", store_id, subscribe, snapshot, server_snapshot,\n);'),
    )),
    ("hook-window", "Метрики окна", (
        Hook("use_safe_area", "Read the remaining insets around content, such as the space reserved around a phone's notch. Enable the "
             "`safe-area` feature.",
             "Before the first measurement the value can be `None`. Apply the remaining insets once. The host "
             "measures keyboard overlap separately."),
        Hook("use_dimensions", "Choose a layout from the measured window size, such as a compact layout below 700 px.",
             "Use `content()` for the area available to the scene and `window()` for the whole window. The `viewport` "
             "feature includes the dimensions and orientation APIs."),
        Hook("use_orientation", "Read the orientation of the interface and the physical device.",
             "A rotation lock can keep `screen` in portrait while `device` is in landscape. Handle `None` before the "
             "first measurement."),
        Hook("use_viewport", "Read window dimensions, orientation and safe insets from one host measurement.",
             "Use the snapshot when layout depends on several values during rotation. `snapshot.safe_area()` reads "
             "the insets from that same revision."),
    )),
    ("hook-workers", "Фоновые задачи", (
        Hook("use_worklet", "Bind a component to a named background program registered with the host.",
             "The hook returns a handle for the program. In an event handler, call `spawn` to create a worker and "
             "`run` to submit work. [Register the background program](/libraries/worklets/) before running the example.",
             "worklets",
             named_when="Pass a descriptive thread name to identify the worker in diagnostics or keep its lane ID "
                        "independent of the local variable name.",
             named_code='let worker = cx.use_worklet("Order export", PROGRAM);'),
        Hook("on_worklet", "Update the view when a worker reports progress, completion or failure.",
             "Read the status from `event.action.kind` and the payload from `event.action.value`. Handle cancellation "
             "and failure. If tasks overlap, include a job ID in their messages.", "worklets"),
    )),
)


def validate():
    hooks = {hook.name: hook for _, _, group in GROUPS for hook in group}
    public = {
        name: signature
        for path in (HOOKS / "mod.rs", HOOKS / "interop.rs")
        for name, signature in re.findall(
            r"^    pub fn (use_\w+|on|on_press|on_worklet)\b([^{]+)\{",
            path.read_text(encoding="utf-8"), re.M)
    }
    documented = hooks.keys() - {"provide_context", "provide_services"}
    if documented != public.keys():
        raise ValueError(f"Scope hooks and reference differ for {sorted(documented ^ public.keys())}")
    for name, signature in public.items():
        takes_name = "name: &str" in signature
        hook = hooks[name]
        if bool(hook.named_when) != takes_name or bool(hook.named_code) != takes_name:
            raise ValueError(f"{name} must document its explicit name when applicable")


def render(code_block, inline):
    validate()
    groups = []
    for anchor, label, hooks in GROUPS:
        entries = []
        for hook in hooks:
            content = (f"<p>{inline(hook.when)}</p><p>{inline(hook.behavior)}</p>"
                       + code_block(hook.code, filename=f"{hook.name}.rs"))
            if hook.named_code:
                content += f"<p>{inline(hook.named_when)}</p>" + code_block(hook.named_code)
            content += f'<p class="reference-source"><a href="{escape(hook.url)}">Сигнатура в Rustdoc ↗</a></p>'
            entries.append(DocSection(hook.name, hook.name, content, css="hook-example"))
        groups.append(DocSection(anchor, label, children=tuple(entries), css="hook-group"))
    return DocSection("api", TITLE, f"<p>{inline(INTRO)}</p>", tuple(groups))


def markdown():
    validate()
    sections = [f"## {TITLE}", INTRO]
    for _, label, hooks in GROUPS:
        sections.append(f"### {label}")
        for hook in hooks:
            sections.extend((f"#### `{hook.name}`", hook.when, hook.behavior, f"```rust\n{hook.code}\n```"))
            if hook.named_code:
                sections.extend((hook.named_when, f"```rust\n{hook.named_code}\n```"))
            sections.append(f"[Сигнатура в Rustdoc]({hook.url})")
    return "\n\n".join(sections)
