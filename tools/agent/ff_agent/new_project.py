"""Create a local FFCrate application with a separately built Storybook."""

import json
import os
from pathlib import Path
import re

from .common import AgentError, ROOT, run


TEMPLATES = Path(__file__).resolve().parents[1] / "templates" / "project"


def manifest(name, sdk, storybook):
    default = '["storybook"]' if storybook else '[]'
    library = 'storybook = []\n' if storybook else ''
    story = '''
[[bin]]
name = "storybook"
path = "src/bin/storybook.rs"
required-features = ["storybook"]
''' if storybook else ''
    return f'''[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
default-run = "{name}"
autobins = false

[workspace]

[lib]
name = "app_ui"

[dependencies]
ffcrate = {{ path = {json.dumps(sdk, ensure_ascii=False)} }}

[features]
default = {default}
agent = ["ffcrate/agent"]
{library}
[[bin]]
name = "{name}"
path = "src/main.rs"
{story}'''


def agent_instructions(storybook):
    introduction = '''# Application workspace

Write screens, components, stories and documentation UI examples in JSX with `ffcrate::view!`. Use Rust for state, actions and host integration. Put optional builder examples after the JSX version.

Follow the counter in `src/lib.rs`. Nest tags and insert optional elements or lists with `{child}` and `{rows}` between the tags. Use literal classes for fixed layout and semantic colors. Use typed props for computed values and behavior.

Use short hook forms inside `#[component]` in examples for readers. In app code, preserve existing explicit keys. Use named `cx` methods in helpers without `#[component]` and for repeated calls in one scope. Preserve state slot names across binding renames, and pass the same key to `on` and `on_press` when handlers share an action ID. Give separate effect, ref and subscription calls distinct keys. A worklet name also identifies its thread in diagnostics. The name on `use_debug_value` is an inspector label.

'''
    if not storybook:
        return introduction + '''This project was created with Storybook explicitly disabled. Keep the application build and checks working. Add a Storybook only when the project owner enables it.
'''
    return introduction + '''Storybook is enabled when the default Cargo features include `storybook`. Keep it enabled unless the project owner requests an opt-out.

- Render stories with the same screens and components as the application. For each page, modal and route, register a story in `src/stories.rs` and a matching surface in `src/lib.rs`.
- Give loading, empty, error, permission and other important states repeatable local fixtures. Use sample data and stable keys. Keep production credentials and live services out of fixtures.
- Add a story for every surface affected by a UI change. Include how to reach the state and what to verify. Use the debug DevTools button to inspect hooks and temporarily edit appearance.
- Run `cargo test --locked --offline` and `cargo build --locked --offline --bins` before delivery. Pass `--no-default-features` for an application-only build.
'''


def new_project(name, directory=None, storybook=True):
    if not re.fullmatch(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*", name) or len(name) > 60 or name in {"ffcrate", "storybook"}:
        raise AgentError("Use a project name such as inventory-app")
    target = Path(directory or name).resolve()
    try:
        sdk = Path(os.path.relpath(ROOT, target)).as_posix()
    except ValueError:
        sdk = ROOT.as_posix()
    app = (TEMPLATES / "app.rs").read_text(encoding="utf-8").rstrip() + "\n"
    readme = f'''# {name}

Run the app with `cargo run --locked --offline`. On macOS and Windows the debug app has a DevTools button. Inspect hooks and test appearance overrides from that menu.

Write your UI in JSX with `view!`. Start with the counter in `src/lib.rs` and use short hook forms in `#[component]`. Nest child tags and use literal classes for fixed styles and typed props for values from the app.
'''
    if storybook:
        app += '\n#[cfg(feature = "storybook")]\npub mod stories;\n'
        readme += '''
Run `cargo run --locked --offline --bin storybook` to open the story catalogue. It renders the same app surfaces with local fixtures. `cargo build --locked --offline --bins` builds the app and Storybook as separate executables. `cargo test --locked --offline` checks that every registered application surface has a story.

Build just the app with `cargo build --locked --offline --no-default-features`. To disable Storybook by default for this project, set `default = []` under `[features]` in `Cargo.toml`.
'''
    files = {
        "Cargo.toml": manifest(name, sdk, storybook), "src/lib.rs": app,
        "src/main.rs": (TEMPLATES / "main.rs").read_text(encoding="utf-8"),
        "AGENTS.md": agent_instructions(storybook), "README.md": readme,
        ".gitignore": "/target/\n",
    }
    if storybook:
        files.update({"src/stories.rs": (TEMPLATES / "stories.rs").read_text(encoding="utf-8"),
                      "src/bin/storybook.rs": (TEMPLATES / "storybook.rs").read_text(encoding="utf-8")})
    target.mkdir(parents=True, exist_ok=False)
    for path, content in files.items():
        file = target / path
        file.parent.mkdir(parents=True, exist_ok=True)
        with file.open("x", encoding="utf-8") as stream:
            stream.write(content)
    run(["cargo", "generate-lockfile", "--offline"], cwd=target)
    return {"directory": str(target), "app": name, "storybook": storybook,
            "binaries": [name, "storybook"] if storybook else [name]}
