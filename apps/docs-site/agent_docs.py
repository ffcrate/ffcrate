"""Publish versioned agent context alongside the FFCrate guides."""
import json
import re
from pathlib import Path

from component_docs import DOCS
from component_examples import examples, functional_usage
from content import COMPONENTS, LIBRARIES
from guide_catalogue import COURSES, GUIDES
from library_examples import snippets
from module_docs import MODULE_DOCS
import hook_reference
import migrations


HERE = Path(__file__).resolve().parent


def section(heading, code_block, inline, version):
    base = f"/agents/{version}/"
    parts = [
        ("launch", "Запуск", "Соберите debug Storybook с фичей agent и выберите устройство. CLI вернёт идентификатор сессии.",
         "FFCRATE_MOBILE_AGENT=1 sh scripts/build-mobile-storybook.sh ios\n"
         "python3 tools/agent/ffcrate-agent launch ios --device DEVICE --artifact 'target/mobile/ios/debug/FFCrate Storybook.app'"),
        ("connect", "Локальное подключение", "CLI подключается к агентам по stdio MCP. Конфигурация доступна для Codex, Claude Code, Cursor и VS Code.",
         "python3 tools/agent/ffcrate-agent --session SESSION config codex\n"
         "python3 tools/agent/ffcrate-agent --session SESSION inspect --details"),
        ("verify", "Проверка интерфейса", "Сценарий Chat composer откроет историю, проверит клавиатуру и размер поля, отправит сообщение и сохранит PNG и трейс.",
         "python3 tools/agent/ffcrate-agent --session SESSION test chat-composer"),
        ("search", "Поиск по версии SDK", "Каталог содержит реальные компоненты, библиотеки, истории и примеры текущей версии SDK.",
         "python3 tools/agent/ffcrate-agent search keyboard\n"
         "python3 tools/agent/ffcrate-agent doc text-area --kind components"),
        ("ci", "Отчёт для CI", "Объедините протоколы прогона и хеши артефактов. При провале команда возвращает ненулевой код.",
         "python3 tools/agent/ffcrate-agent call ffcrate_verify --args '{\"output\":\"ci\",\"package\":\"ffcrate\"}'"),
    ]
    cards = "".join(f'<section id="{anchor}"><h2>{title}</h2><p>{inline(text)}</p>{code_block(code, "Shell")}</section>'
                    for anchor, title, text, code in parts)
    return ('<main id="main" class="container page">' +
            heading("Разработка с ИИ", "Запустите сцену, передайте агенту актуальный API и проверьте результат на устройстве.", "Инструменты разработки") +
            f'<nav class="component-outline" aria-label="Ресурсы для агентов"><a href="{base}index.md">FFCrate {version} · Markdown</a>'
            f'<a href="{base}catalog.json">Каталог</a><a href="/llms.txt">llms.txt</a></nav>' + cards + '</main>')


def library_markdown(library):
    doc = MODULE_DOCS[library.slug]
    _, jsx, usage = snippets(library.slug)
    sections = [f"# {library.title}", library.summary, f"Platforms — {library.platforms}.", *library.details,
                f"## Quick start\n\n{doc.start.environment}\n\n```sh\n{doc.start.command}\n```\n\n{doc.start.result}",
                f"## JSX\n\n```rust\n{jsx}\n```",
                f"## Usage\n\n```rust\n{usage}\n```"]
    if library.slug == "hooks":
        sections.append(hook_reference.markdown())
    else:
        sections.append("## Rust API")
        for group in doc.api:
            symbols = "\n".join(f"- [`{symbol.name}`](/api/rust/{symbol.target}) — {symbol.description}"
                                for symbol in group.symbols)
            sections.append(f"### {group.title}\n\n{symbols}")
    if doc.limits:
        sections.append("## Limitations\n\n" + "\n".join(f"- {limit}" for limit in doc.limits))
    return "\n\n".join(sections)


def write_index(output, base, manifest, site_url):
    version = manifest["version"]
    prefix = f"{site_url}/agents/{version}/"
    lines = ["# FFCrate", "",
             f"> FFCrate SDK {version}. A Rust application framework for macOS, Windows, iOS, Android and the web.",
             "", "Write interfaces in JSX with `ffcrate::view!`. Nest child tags and use literal classes for fixed styles. Use Rust for state, actions and host integration.",
             "", "Each Markdown page describes this version of the SDK and can be read on its own."]
    migration_guides = [item for item in manifest["migrations"] if item.get("agentInstructions")]
    if migration_guides:
        lines += ["", "## Migrate your existing app", "",
                  "Start here when the user asks you to port an application to FFCrate.", ""]
        for item in migration_guides:
            lines.append(f"- [{item['title']} migration instructions]({prefix}{item['markdown']}): "
                         "Start in the app's repository. Includes API mappings, examples and acceptance checks.")
    lines += ["", "## AI-assisted development", "",
              f"- [CLI and MCP quick start]({prefix}index.md) for running Storybook and verifying the interface.",
              f"- [Hook keys in generated code]({prefix}index.md#hook-keys-in-generated-code) for choosing and preserving explicit keys.",
              f"- [JSON catalogue]({prefix}catalog.json) with identifiers, platforms, routes and API links."]
    libraries = manifest["libraries"]
    groups = (
        ("Guides", manifest["guides"]),
        ("Migration to FFCrate", (item for item in manifest["migrations"] if not item.get("agentInstructions"))),
        ("Libraries", (item for item in libraries if "packageVersion" not in item)),
        ("Components", manifest["components"]),
        ("Cargo packages", (item for item in libraries if "packageVersion" in item)),
        ("Storybook", manifest["stories"]),
    )
    for heading, items in groups:
        lines += ["", f"## {heading}", ""]
        for item in items:
            title = re.sub(r"([\\\[\]])", r"\\\1", item["title"])
            summary = " ".join(item["summary"].split())
            lines.append(f"- [{title}]({prefix}{item['markdown']}): {summary}")
    index = "\n".join(lines) + "\n"
    (base / "llms.txt").write_text(index, encoding="utf-8")
    (output / "llms.txt").write_text(index, encoding="utf-8")


def export(output, packages, site_url="", *, catalog):
    source = json.loads((output / "playground/story-catalogue.json").read_text(encoding="utf-8"))
    version = source["version"]
    if source.get("schema") != 1 or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9.+-]{0,80}", version):
        raise ValueError("Invalid Storybook catalogue schema or SDK version")
    sdk = next(package for package in packages if package.name == "ffcrate")
    if sdk.version != version:
        raise ValueError(f"Storybook catalogue uses FFCrate {version}, while Cargo resolves {sdk.version}")
    base = output / "agents" / version
    base.mkdir(parents=True, exist_ok=True)
    manifest = {"schema": 1, "version": version, "components": [], "stories": [],
                "libraries": [], "guides": [], "migrations": [], "tokens": source["tokens"]}
    public_pages = {}

    def page(group, item, text, *, public=False):
        identifier = item["id"]
        if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", identifier):
            raise ValueError(f"Invalid catalogue identifier: {identifier}")
        folder = base / group
        folder.mkdir(exist_ok=True)
        path = folder / (identifier + ".md")
        markdown = catalog.markdown(text).rstrip() + "\n"
        path.write_text(markdown, encoding="utf-8")
        manifest[group].append({**catalog.metadata(item), "markdown": path.relative_to(base).as_posix()})
        if public:
            public_markdown(item["docs"], text)

    def public_markdown(route, markdown):
        public_pages[route] = markdown

    sample_code = examples()
    component_stories = {story["route"]: story for story in source["stories"] if story.get("componentDoc")}
    for component in COMPONENTS:
        detail = DOCS[component.slug]
        methods = [dict(name=method, type=kind, default=default, description=description)
                   for method, kind, default, description in detail.methods]
        signature = "\n".join(f"- `{item['name']}` (`{item['type']}`) — {item['description']}" for item in methods)
        behavior = "\n\n".join(f"### {heading}\n\n{description}" for heading, description in detail.sections)
        component_path = f"/components/{component.slug}/"
        component_story = component_stories[component_path]
        preview = f"/playground{component_path}"
        embed = f"/playground/embed{component_path}"
        used = component_story.get("libraries", [])
        page("components", {"id": component.slug, "title": component.title, "summary": component.summary,
             "library": component.library, "platforms": detail.platform, "methodSignatures": methods,
             "docs": component_path, "rustApi": "/api/rust/" + detail.rustdoc,
             "preview": preview, "embed": embed, "controls": component_story["controls"], "librariesUsed": used,
             "variants": [{"id": "example", "preview": component_path + "#sandbox"},
                          {"id": "functional", "preview": component_path + "#usage"}]},
             f"# {component.title}\n\n{component.summary}\n\nПлатформы — {detail.platform}.\n\n"
             f"[Storybook Controls]({preview}) · [Встроенный пример]({embed})\n\n"
             + (f"Используемые библиотеки — {', '.join(used)}.\n\n" if used else "") +
             f"## JSX\n\n```rust\n{functional_usage(component.slug)}\n```\n\n"
             f"## Пример\n\n```rust\n{sample_code[component.slug]}\n```\n\n"
             f"## Методы\n\n{signature}\n\n{behavior}\n\n[Rust API](/api/rust/{detail.rustdoc})", public=True)
    for library in LIBRARIES:
        page("libraries", {"id": library.slug, "title": library.title, "summary": library.summary,
             "platforms": library.platforms, "docs": f"/libraries/{library.slug}/", "api": library.api},
             library_markdown(library), public=True)
    for package in packages:
        docs = f"[Rust API]({package.rustdoc})" if package.rustdoc else f"[Cargo packages]({package.card})"
        page("libraries", {"id": package.name, "title": package.name, "summary": package.summary,
                            "docs": package.rustdoc or package.card, "api": package.name.replace("-", "_"),
                            "packageVersion": package.version, "manifest": package.manifest, "group": package.group},
             f"# {package.name}\n\n{package.summary}\n\nVersion `{package.version}`. Manifest `{package.manifest}`.\n\n{docs}")
    for guide in GUIDES:
        chapter = ({"course": guide.course, "lesson": COURSES[guide.course].index(guide) + 1}
                   if guide.course else {})
        page("guides", {"id": guide.slug, "title": guide.title, "summary": guide.summary,
             "docs": guide.path, **chapter}, guide.markdown(), public=True)
    def migration_metadata(item):
        score = migrations.popularity(item)
        return {"role": item.role, **({"popularity": score.manifest()} if score else {})}

    for framework in migrations.RANKED_FRAMEWORKS:
        article = migrations.framework_markdown(framework)
        instructions = migrations.framework_document(framework, "agent")
        agent_metadata = {"agentInstructions": True} if instructions else {}
        page("migrations", {"id": framework.id, "title": f"{framework.title} → FFCrate",
                            "summary": framework.summary, "docs": framework.route,
                            "category": "ecosystem", **agent_metadata, **migration_metadata(framework)},
             instructions or article, public=not instructions)
        if instructions:
            public_markdown(framework.route, article)
        for example in migrations.example_documents(framework):
            page("migrations", {"id": f"{framework.id}-{example.slug}", "title": example.title,
                                "summary": example.summary, "docs": example.route(framework),
                                "category": "example", "ecosystems": [framework.id]},
                 example.markdown(), public=True)
    page("migrations", {"id": "tool", "title": migrations.TOOL_TITLE, "summary": migrations.TOOL_SUMMARY,
                        "docs": migrations.TOOL_ROUTE, "role": "tool"}, migrations.tool_markdown(), public=True)
    for library in migrations.RANKED_LIBRARIES:
        owners = migrations.OWNERS[library.id]
        markdown = migrations.library_markdown(library)
        page("migrations", {"id": "library-" + library.id, "title": library.title,
                            "summary": library.limit, "docs": library.route(owners[0]),
                            "category": library.kind, "status": library.status,
                            "ecosystems": [item.id for item in owners], **migration_metadata(library)},
             markdown, public=True)
        for owner in owners[1:]:
            public_markdown(library.route(owner), markdown)
    public_markdown(migrations.ROOT, "# Migration to FFCrate\n\n[Migration CLI](/migrate/tool/index.md)\n\n"
                    + migrations.FRAMEWORK_RANK_NOTE + "\n\n" + "\n".join(
        f"- [{item.title}]({item.route}index.md)" for item in migrations.RANKED_FRAMEWORKS
    ))
    public_markdown(migrations.LIBRARY_INDEX, "# Libraries and tools\n\n" + migrations.LIBRARY_RANK_NOTE + "\n\n" + "\n".join(
        f"- [{item.title}]({item.route(migrations.OWNERS[item.id][0])}index.md)"
        for item in migrations.RANKED_LIBRARIES
    ))
    for former, destination in migrations.LEGACY_ROUTES.items():
        public_markdown(former, f"# Migration to FFCrate\n\n[Open the guide]({destination}index.md)")
    for retired in ("gaps", "gesture-handler"):
        (base / "migrations" / f"{retired}.md").unlink(missing_ok=True)
    for story in source["stories"]:
        route = story["route"]
        identifier = route.strip("/").replace("/", "-") or "overview"
        href = f"/playground{route}"
        preview = href if (output / href.strip("/") / "index.html").is_file() else None
        embed = f"/playground/{story['embed']}" if story.get("embed") else None
        if embed and not (output / embed.strip("/") / "index.html").is_file():
            raise FileNotFoundError(f"Missing story embed: {embed}")
        usage = f"[Web Storybook]({preview})" if preview else (
            "Open this story in a debug session with "
            f"`ffcrate_open_story` using the route `{route}`."
        )
        if embed:
            usage += f"\n\n[Inline preview]({embed})"
        if story.get("libraries"):
            usage += "\n\nLibraries used — " + ", ".join(story["libraries"]) + "."
        page("stories", {"id": identifier, **story, "docs": f"/agents/{version}/stories/{identifier}.md", "preview": preview, "embed": embed},
             f"# {story['title']}\n\n{story['summary']}\n\nRoute `{route}`. "
             f"Targets — {', '.join(story['platforms'])}.\n\n{usage}")
    quickstart = f"# FFCrate {version}\n\n" + (HERE / "agent-guide.md").read_text(encoding="utf-8")
    page("guides", {"id": "ai-development", "title": "Develop with the local FFCrate agent",
                     "summary": "Run, inspect, and verify FFCrate apps from CLI or MCP.", "docs": "/agents/"},
         quickstart, public=True)
    (base / "index.md").write_text(quickstart.rstrip() + "\n", encoding="utf-8")
    (base / "catalog.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    write_index(output, base, manifest, site_url)
    return version, public_pages
