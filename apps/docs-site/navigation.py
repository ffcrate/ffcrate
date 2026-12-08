"""Server-rendered documentation navigation shared by all locales."""
from dataclasses import dataclass
from html import escape

from content import COMPONENT_GROUPS, COMPONENTS, LIBRARIES, LIBRARY_GROUPS
from guide_catalogue import BY_SLUG, COURSES, GUIDE_GROUPS, GUIDES, LABELS as COURSE_LABELS
import migrations
from package_catalogue import GROUPS as PACKAGE_GROUPS


AREAS = (
    ("home", "Главная", "/", "nav-home"),
    ("guides", "Руководства", "/guides/", "nav-guides"),
    ("migrate", "Миграция", migrations.ROOT, "nav-migrate"),
    ("tools", "Инструменты", "/agents/", "nav-tools"),
    ("reference", "Справочник", "/libraries/", "nav-reference"),
    ("practice", "Практика", "/preview/", "nav-practice"),
)

GUIDE_LINKS = {guide.slug: (guide.title, guide.path) for guide in GUIDES}


@dataclass(frozen=True)
class Branch:
    key: str
    title: str
    children: tuple
    initially_open: bool = False


def grouped(section, groups, records):
    return tuple(Branch(f"{section}-{index}", group, tuple(
        (item.title, f"/{section}/{item.slug}/") for item in records if item.group == group
    )) for index, group in enumerate(groups))


def area_for(path):
    section = path.strip("/").split("/", 1)[0]
    if section == "guides":
        return "guides"
    if section == "migrate":
        return "migrate"
    if section in {"libraries", "components", "api", "ecosystem"}:
        return "reference"
    if section == "agents":
        return "tools"
    if section == "preview":
        return "practice"
    return "home"


def menus(version, expo_groups, packages):
    get_started = GUIDE_LINKS["start"]
    return {
        "home": (
            get_started,
            GUIDE_LINKS["downloads"],
            GUIDE_LINKS["architecture"],
            ("Миграция на FFCrate", migrations.ROOT),
            ("Библиотеки", "/libraries/"),
            ("Разработка с ИИ", "/agents/"),
            ("Превью устройств", "/preview/"),
        ),
        "guides": (
            ("Все руководства", "/guides/"),
            *(Branch(f"guide-{course}", COURSE_LABELS[course], (
                ("Course overview", BY_SLUG[course].path),
                *((f"{index}. {lesson.title}", lesson.path) for index, lesson in enumerate(lessons, 1)),
            ), initially_open=(course == "start")) for course, lessons in COURSES.items()),
            *(Branch(f"guide-{key}", title, tuple(GUIDE_LINKS[slug] for slug in slugs))
              for key, title, slugs in GUIDE_GROUPS),
        ),
        "tools": (
            ("Разработка с ИИ", "/agents/"),
            Branch("agents", "Работа с агентами", (
                ("Запуск", "/agents/#launch"), ("CLI и MCP", "/agents/#connect"),
                ("Проверка интерфейса", "/agents/#verify"), ("Поиск по версии SDK", "/agents/#search"),
                ("Отчёт для CI", "/agents/#ci"), ("Markdown для агентов", f"/agents/{version}/index.md"),
            ), initially_open=True),
            Branch("development", "Отладка и проверка", (
                ("DevTools", "/libraries/devtools/"), ("Fast Refresh", "/libraries/fast-refresh/"),
                ("FFCrate Testkit", "/api/#ffcrate-testkit"), GUIDE_LINKS["contribute"],
            )),
            Branch("delivery", "Сборка и выпуск", (
                ("Иконки и Icon Studio", "/libraries/icon-font/"), ("Упаковщик", "/libraries/pack/"),
                ("Обновления OTA", "/libraries/ota/"), GUIDE_LINKS["delivery"],
            )),
        ),
        "reference": (
            Branch("libraries", "Библиотеки", (
                ("Все библиотеки", "/libraries/"),
                *grouped("libraries", LIBRARY_GROUPS, LIBRARIES),
                ("Хранение данных", "/libraries/storage-options/"),
            )),
            Branch("components", "Компоненты", (
                ("Все компоненты", "/components/"), *grouped("components", COMPONENT_GROUPS, COMPONENTS),
            )),
            Branch("packages", "Пакеты и Rust API", (
                ("Пакеты Cargo", "/api/"),
                *((title, f"/api/#{slug}") for slug, title in PACKAGE_GROUPS if any(package.group == slug for package in packages)),
            )),
            Branch("ecosystem", "Экосистема", (
                ("Карта экосистемы", "/ecosystem/"), ("Сравнение модулей", "/ecosystem/#package-comparison"),
                ("Expo SDK", "/libraries/#sdk"),
                *((title, f"/libraries/#{slug}") for slug, title, _ in expo_groups),
            )),
        ),
        "practice": (
            ("Превью устройств", "/preview/"), ("Набросок iOS и Android", "/preview/sketch/"),
            ("Открыть Storybook ↗", "/playground/"), ("Истории и запуск Storybook", "/libraries/storybook/"),
        ),
    }


def render_items(items, active, icon):
    html = []
    for item in items:
        if isinstance(item, Branch):
            content = render_items(item.children, active, icon)
            expanded = item.initially_open or ' aria-current="page"' in content
            indicator = '<span data-ff-disclosure-indicator>' + icon("chevron-right") + '</span>'
            collapsed = ' data-ff-disclosure-collapsed' if not expanded else ""
            html.append(f'<details class="side-group" data-side-group="{item.key}" data-ff-disclosure{" open" if expanded else ""}>'
                        f'<summary data-ff-disclosure-trigger>{escape(item.title)}{indicator}</summary>'
                        f'<div data-ff-disclosure-panel{collapsed}><div><div class="side-children">{content}</div></div></div></details>')
        else:
            title, href = item
            current = ' aria-current="page"' if href == active else ""
            html.append(f'<a href="{escape(href, quote=True)}"{current}>{escape(title)}</a>')
    return "".join(html)


def render(path, menu, icon):
    area = area_for(path)
    active_label = next(label for key, label, _, _ in AREAS if key == area)
    primary = []
    for key, label, href, glyph in AREAS:
        current = (' aria-current="page"' if path == href else ' aria-current="location"') if key == area else ""
        primary.append(f'<a data-doc-area="{key}" href="{href}"{current}>'
                       f'<span class="nav-icon">{icon(glyph)}</span><span>{escape(label)}</span></a>')
    if area == "migrate":
        framework = migrations.active_framework(path)
        # The client keeps the sidebar when navigating within the same ecosystem.
        sidebar_key = f"migrate:{framework.id}" if framework else "migrate"
        lower = render_items(migrations.menu_items(path), path, icon)
        if framework:
            if examples := migrations.example_documents(framework):
                lower += f'<p class="migration-rail-label">{escape(migrations.EXAMPLES_TITLE)}</p>'
                example_links = ((example.title, example.route(framework)) for example in examples)
                lower += render_items(example_links, path, icon)
            lower += '<p class="migration-rail-label">Пакеты экосистемы</p>'
            lower += "".join(migrations.pill(item, href, href == path) for item, href in migrations.library_items(framework))
        sidebar = (f'<nav class="sidebar migration-rail" aria-label="Содержание раздела" data-sidebar="{sidebar_key}">'
                   f'{migrations.selector(path, icon)}'
                   f'<div class="docs-section-menu" data-sidebar-scroll>{lower}</div></nav>')
    else:
        lower = render_items(menu[area], path, icon)
        sidebar = f'<nav class="sidebar docs-section-menu" aria-label="Содержание раздела" data-sidebar="{area}">{lower}</nav>'
    return f'''<details class="docs-rail" data-docs-menu open>
  <summary class="docs-menu-toggle">{icon("nav-menu")}<span>Меню</span>
    <span class="docs-menu-current" data-docs-menu-current>{escape(active_label)}</span>{icon("chevron-down")}</summary>
  <div class="docs-rail-content">
    <div class="docs-rail-top">
      <button type="button" class="search-open rail-search" data-open-search aria-label="Поиск по документации">
        <span class="search-glyph" aria-hidden="true"></span><span>Поиск</span><kbd>⌘ K</kbd>
      </button>
      <nav class="docs-areas" aria-label="Разделы документации">{"".join(primary)}</nav>
    </div>
    {sidebar}
  </div>
</details>'''


def links(items):
    for item in items:
        if isinstance(item, Branch):
            yield from links(item.children)
        else:
            yield item[1]
