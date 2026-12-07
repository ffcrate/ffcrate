"""Migration catalogue shared by the website, search and Markdown export."""
import csv
from dataclasses import dataclass
from functools import lru_cache
from html import escape
from pathlib import Path
import re
from urllib.parse import urlsplit

import migration_popularity
import migration_lessons as lessons
from doc_sections import DocSection, outline, render_section
from guide_pages import sections as markdown_sections


ROOT = "/migrate/"
LIBRARY_INDEX = ROOT + "libraries/"
TOOL_ROUTE = ROOT + "tool/"
TOOL_TITLE = "Утилита переноса"
TOOL_SUMMARY = "Составьте план по исходному workspace и соберите пилот из поддерживаемых JSX-компонентов."
DATA = Path(__file__).with_name("data")
GUIDE_EXAMPLE = re.compile(r"^\{\{example ((?:recipe|tutorial|comparison):[a-z0-9-]+)\}\}$", re.M)
EXAMPLES_TITLE = "Migration examples"
AGENT_LINK = "Give your coding agent [llms.txt](/llms.txt) to start the port from your app's repository."
LEGACY_ROUTES = {
    ROOT + "gesture-handler/": ROOT + "react-native/gesture-handler/",
    ROOT + "gesture-handler/gesture-handler/": ROOT + "react-native/gesture-handler/",
    ROOT + "gesture-handler/reanimated/": ROOT + "react-native/reanimated/",
    ROOT + "gesture-handler/worklets/": ROOT + "react-native/worklets/",
    ROOT + "gesture-handler/keyboard-controller/": ROOT + "react-native/keyboard-controller/",
    ROOT + "gaps/": ROOT,
}
STATUSES = {
    "direct": "Можно перенести",
    "partial": "Частичное покрытие",
    "bridge": "Нужен адаптер",
    "gap": "Нужно добавить",
}
KINDS = {
    "ui": "Интерфейс",
    "routing": "Навигация",
    "data": "Данные",
    "forms": "Формы",
    "motion": "Движение и жесты",
    "device": "Платформа",
    "testing": "Проверка и диагностика",
    "build": "Сборка и выпуск",
}
ROLES = {
    "framework": "Фреймворк",
    "library": "Библиотека",
    "toolkit": "UI-тулкит",
    "native-stack": "Нативный стек",
    "platform": "Платформа",
    "sdk": "SDK",
    "api": "API и стандарты",
    "service": "Сервис",
    "tool": "Инструмент",
}
COMPARISON_TITLE = "Сравнение с FFCrate"
FRAMEWORK_RANK_NOTE = ("Порядок по звёздам GitHub. Для языковых и системных стеков указан репозиторий "
                       "или проект, по которому снят показатель. Строки без счётчика идут далее по алфавиту.")
LIBRARY_RANK_NOTE = ("Звёзды GitHub и загрузки npm за семь дней ранжируются отдельно. "
                     "Записи без отдельного счётчика идут далее по алфавиту.")
POPULARITY_GROUPS = (
    ("stars", "Звёзды GitHub"),
    ("npm", "Загрузки npm за семь дней"),
    (None, "Без отдельного счётчика"),
)
CORE_SECTIONS = (
    ("baseline", "Инвентаризация", "audit"),
    ("scene", "Сцена и компоненты", "tree"),
    ("data", "Данные и хост", "data"),
    ("verification", "Проверка переноса", "verify"),
)


@dataclass(frozen=True)
class Framework:
    id: str
    title: str
    icon: str
    palette: str
    summary: str
    audit: str
    tree: str
    data: str
    verify: str
    libraries: str
    source: str
    role: str

    @property
    def route(self):
        return f"{ROOT}{self.id}/"

    @property
    def library_ids(self):
        return self.libraries.split(",")


@dataclass(frozen=True)
class Library:
    id: str
    title: str
    icon: str
    kind: str
    status: str
    target: str
    plan: str
    verify: str
    limit: str
    source: str
    role: str

    def route(self, framework):
        return f"{framework.route}{self.id}/"


@dataclass(frozen=True)
class Comparison:
    framework: str
    topic: str
    upstream: str
    ffcrate: str
    target: str
    source: str


@dataclass(frozen=True)
class MigrationExample:
    slug: str
    title: str
    summary: str
    body: str

    def route(self, framework):
        return f"{framework.route}{self.slug}/"

    def markdown(self):
        return f"# {self.title}\n\n{self.summary}\n\n{self.body}"


def load_rows(filename, kind):
    with (DATA / filename).open(encoding="utf-8", newline="") as file:
        rows = [kind(**row) for row in csv.DictReader(file, delimiter="\t")]
    if any(not all(vars(row).values()) or urlsplit(row.source).scheme != "https" for row in rows):
        raise ValueError(f"Missing field or invalid source in {filename}")
    return rows


def load_records(filename, kind):
    rows = load_rows(filename, kind)
    ids = {row.id for row in rows}
    if len(ids) != len(rows) or any(not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", key) for key in ids):
        raise ValueError(f"Invalid or duplicate migration slug in {filename}")
    return {row.id: row for row in rows}


FRAMEWORKS = load_records("migration-frameworks.tsv", Framework)
LIBRARIES = load_records("migration-libraries.tsv", Library)
POPULARITY = migration_popularity.load(DATA / "migration-popularity.tsv")
COMPARISONS = {}
for entry in load_rows("migration-comparisons.tsv", Comparison):
    COMPARISONS.setdefault(entry.framework, []).append(entry)


def popularity(item):
    scope = "framework" if isinstance(item, Framework) else "library"
    return POPULARITY.get((scope, item.id))


def rank(items):
    return sorted(items, key=lambda item: migration_popularity.order(popularity(item), item.title))


RANKED_FRAMEWORKS = rank(FRAMEWORKS.values())
RANKED_LIBRARIES = rank(LIBRARIES.values())

# The first listed ecosystem is the preferred entry point from search and the global library catalogue.
OWNERS = {}
for framework in FRAMEWORKS.values():
    if framework.id in {"gaps", "libraries", "tool"} or len(framework.library_ids) != len(set(framework.library_ids)):
        raise ValueError(f"Invalid framework or repeated library for {framework.id}")
    if framework.role not in ROLES or not any(LIBRARIES[key].role == "library" for key in framework.library_ids):
        raise ValueError(f"Expected a source type and an actual library for {framework.id}")
    for identifier in framework.library_ids:
        OWNERS.setdefault(identifier, []).append(framework)
if set(OWNERS) != set(LIBRARIES) or any(
    library.kind not in KINDS or library.status not in STATUSES or library.role not in ROLES
    for library in LIBRARIES.values()
):
    raise ValueError("Check migration library ownership, category and status")
if set(COMPARISONS) != set(FRAMEWORKS) or any(
    len({row.topic for row in entries}) < 2 for entries in COMPARISONS.values()
):
    raise ValueError("Expected distinct comparisons for every migration ecosystem")
if set(POPULARITY) - ({("framework", key) for key in FRAMEWORKS} | {("library", key) for key in LIBRARIES}):
    raise ValueError("Popularity entry does not match a migration source")


def active_framework(path):
    return FRAMEWORKS.get(path.removeprefix(ROOT).split("/", 1)[0]) if path.startswith(ROOT) else None


def logo(item, modifier=""):
    return (f'<span class="migration-icon {modifier}" aria-hidden="true">'
            f'<img src="/assets/migration-icons/{escape(item.icon)}.svg" alt="" width="17" height="17"></span>')


def pill(item, route, current=False):
    active = ' aria-current="page"' if current else ""
    return f'<a class="migration-pill" href="{route}"{active}>{logo(item)}<bdi translate="no">{escape(item.title)}</bdi></a>'


def popularity_badge(item, show_sample=False):
    score = popularity(item)
    if not score:
        return ""
    unit = ('<span aria-hidden="true">★</span><span class="sr-only">Звёзды GitHub</span>'
            if score.metric == "stars" else "<span>npm за семь дней</span>")
    sample = f'<bdi class="migration-rank-sample" translate="no">{escape(score.sample)}</bdi>' if show_sample and score.sample else ""
    return (f'<span class="migration-rank" data-metric="{score.metric}" data-rank-value="{score.value}">'
            f'<bdi translate="no" class="migration-rank-number">{score.amount}</bdi>{unit}{sample}</span>')


def popularity_details(item):
    score = popularity(item)
    if not score:
        return ""
    period = (f'<bdi translate="no">{score.start} – {score.end}</bdi>' if score.metric == "npm"
              else f'<time datetime="{score.observed}">{score.observed}</time>')
    return (f'<p class="migration-rank-details">{popularity_badge(item, True)} {period} '
            f'<a href="{escape(score.source)}">Источник показателя ↗</a></p>')


def banner(title, subtitle, links, href, action, artwork, anchor=None):
    anchor = anchor or "migration-" + artwork
    return f'''<section class="migration-banner migration-banner-{artwork}" aria-labelledby="{anchor}">
  <div class="migration-banner-art" aria-hidden="true"></div>
  <div class="migration-banner-inner">
    <h2 id="{anchor}">{title}</h2><p>{subtitle}</p>
    <div class="migration-pills">{links}</div>
    <a class="migration-banner-action" href="{href}">{action} <span aria-hidden="true">→</span></a>
  </div>
</section>'''


def home_banners():
    frameworks = "".join(pill(item, item.route) for item in RANKED_FRAMEWORKS)
    front = ("react-router", "tanstack-query", "tailwind", "gesture-handler", "reanimated",
             "expo-router", "go-router", "pinia", "room", "ktor", "swiftdata", "lottie")
    libraries = "".join(pill(item, item.route(OWNERS[item.id][0])) for item in rank(LIBRARIES[key] for key in front))
    return '<div class="migration-banners">' + banner(
        "Перейдите на FFCrate", "Выберите стек, с которого переносите приложение.",
        frameworks, ROOT, "Все руководства по миграции", "frameworks",
    ) + banner(
        "Перенос библиотек и инструментов", "Найдите замену маршрутизатору, хранилищу, жестам и другим модулям.",
        libraries, LIBRARY_INDEX, "Найти библиотеку", "libraries",
    ) + "</div>"


def selector(path, icon):
    framework = active_framework(path)
    choices = []
    for item in RANKED_FRAMEWORKS:
        current = ' aria-current="location"' if item == framework else ""
        choices.append(f'<a href="{item.route}"{current}>{logo(item)}<bdi translate="no">{escape(item.title)}</bdi></a>')
    selected = (logo(framework) + f'<bdi translate="no">{escape(framework.title)}</bdi>'
                if framework else '<span>Выбрать экосистему</span>')
    return f'''<div class="migration-rail-fixed">
  <details class="migration-picker" data-migration-picker>
    <summary>{selected}{icon("chevron-down")}</summary>
    <div class="migration-picker-links">{"".join(choices)}</div>
  </details>
</div>'''


def menu_items(path):
    if framework := active_framework(path):
        return (("Обзор миграции", framework.route),)
    return (("Обзор миграции", ROOT), ("Библиотеки и инструменты", LIBRARY_INDEX),
            (TOOL_TITLE, TOOL_ROUTE),
            ("Организация проекта", "/guides/project-structure/"))


def library_items(framework):
    return ((library, library.route(framework)) for library in rank(LIBRARIES[key] for key in framework.library_ids))


def quick_links():
    return (f'<nav class="migration-quick" aria-label="Разделы миграции">'
            f'<a href="{ROOT}">Экосистемы</a><a href="{LIBRARY_INDEX}">Библиотеки и инструменты</a>'
            f'<a href="{TOOL_ROUTE}">{TOOL_TITLE}</a>'
            '<a href="/guides/project-structure/">Организация проекта</a></nav>')


def heading(title, summary, category=None, item=None):
    category_tag = f'<p class="eyebrow">{category}</p>' if category else ""
    brand = logo(item, "migration-icon-heading") if item else ""
    title_attrs = ' translate="no"' if item else ""
    description = f'<p class="lede">{escape(summary)}</p>' if summary else ""
    return f'<header class="migration-heading">{category_tag}<h1{title_attrs}>{brand}{escape(title)}</h1>{description}</header>'


def landing():
    cards = []
    for framework in RANKED_FRAMEWORKS:
        leading = [(item, href) for item, href in library_items(framework) if item.role == "library"][:4]
        links = "".join(pill(library, href) for library, href in leading)
        cards.append(f'''<article class="migration-card" data-palette="{framework.palette}">
  <div class="migration-card-art" aria-hidden="true">{logo(framework)}</div>
  <h2><a href="{framework.route}">{logo(framework)}<bdi translate="no">{escape(framework.title)}</bdi><span aria-hidden="true">↗</span></a></h2>
  <div class="migration-card-meta"><span>{ROLES[framework.role]}</span>{popularity_badge(framework, True)}</div>
  <p>{escape(framework.summary)}</p>
  <div class="migration-pills">{links}</div>
  <a class="migration-card-more" href="{framework.route}#libraries">Библиотеки и инструменты <span aria-hidden="true">→</span></a>
</article>''')
    return ('<main id="main" class="container page migration-page">'
            + heading("Миграция на FFCrate", "Выберите свою экосистему и сравните, как ваш сценарий устроен в FFCrate.")
            + quick_links() + f'<p class="migration-rank-note">{FRAMEWORK_RANK_NOTE}</p>'
            + '<div class="migration-grid">' + "".join(cards) + "</div></main>")


def render_comparison(framework):
    rows = []
    for row in COMPARISONS[framework.id]:
        rows.append(f'''<article class="migration-compare-row">
  <h3>{escape(row.topic)}</h3>
  <div class="migration-compare-pair">
    <div><h4 translate="no">{escape(framework.title)}</h4><p>{escape(row.upstream)}</p>
      <a href="{escape(row.source)}">Документация проекта ↗</a></div>
    <div class="migration-compare-destination"><h4>FFCrate</h4><p>{escape(row.ffcrate)}</p>
      <a href="{escape(row.target)}">Открыть документацию FFCrate</a></div>
  </div>
</article>''')
    return "".join(rows)


def article_page(intro, sections):
    sections = [section for section in sections if section is not None]
    return ('<main id="main" class="container docs-layout reference-layout reference-main migration-page migration-guide" tabindex="-1">'
            f'<div class="reference-intro">{intro}</div>{outline(sections)}'
            f'<div class="reference-article">{"".join(render_section(section) for section in sections)}</div></main>')


@lru_cache(maxsize=None)
def framework_document(framework, name):
    source = DATA / "migration-guides" / framework.id / f"{name}.md"
    return source.read_text(encoding="utf-8").strip() if source.is_file() else ""


def expand_examples(body):
    def example(match):
        code, filename, _ = lessons.example(match[1])
        return f"```rust {filename}\n{code}\n```"

    return GUIDE_EXAMPLE.sub(example, body)


@lru_cache(maxsize=None)
def walkthrough(framework):
    return expand_examples(framework_document(framework, "guide"))


@lru_cache(maxsize=None)
def example_documents(framework):
    folder = DATA / "migration-guides" / framework.id / "examples"
    examples = []
    for path in sorted(folder.glob("*.md")):
        slug = path.stem
        if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", slug) or slug in framework.library_ids:
            raise ValueError(f"Invalid migration example route {path}")
        title, summary, body = path.read_text(encoding="utf-8").strip().split("\n\n", 2)
        if not title.startswith("# ") or "\n" in title or "\n" in summary:
            raise ValueError(f"Expected a title and one summary paragraph in {path}")
        examples.append(MigrationExample(slug, title[2:], summary, expand_examples(body)))
    return tuple(examples)


def framework_page(framework, code_block, inline):
    related = ('<p><a href="/guides/migrate-react/">Пример переноса экрана React с кодом</a></p>'
               if framework.id == "react" else "")
    intro = heading(framework.title, framework.summary, ROLES[framework.role], framework)
    intro += popularity_details(framework) + quick_links()
    guide = f"framework/{framework.id}"
    rows = "".join(library_card(library, href) for library, href in library_items(framework))
    libraries = DocSection("libraries", "Библиотеки и инструменты", f'<div class="migration-library-grid">{rows}</div>')
    sections = []
    if examples := example_documents(framework):
        cards = "".join(
            f'<a class="guide-card" href="{example.route(framework)}">'
            f'<h3>{escape(example.title)}</h3>'
            f'<p>{escape(example.summary)}</p></a>' for example in examples
        )
        sections.append(DocSection("examples", EXAMPLES_TITLE,
                                   f'<div class="guide-grid migration-examples">{cards}</div>'))
    if body := walkthrough(framework):
        intro = heading(f"{framework.title} → FFCrate", framework.summary, item=framework) + quick_links()
        if framework_document(framework, "agent"):
            intro += f'<p class="migration-agent-link">{inline(AGENT_LINK)}</p>'
        sections.extend(markdown_sections(framework.id, body, code_block))
        return article_page(intro, (*sections, libraries))
    before, tree, data, verify = (DocSection(anchor, title, f'<p>{inline(getattr(framework, field))}</p>')
                                  for anchor, title, field in CORE_SECTIONS)
    return article_page(intro, (
        *sections,
        lessons.map_section(guide),
        before,
        lessons.plan_section(guide, "Перенесите один проверяемый экран и используйте следующие шаги для его компонентов и данных.",
                             code_block, inline),
        tree,
        data,
        verify,
        DocSection("comparison", COMPARISON_TITLE, render_comparison(framework), css="migration-comparison"),
        libraries,
        DocSection("references", "Ссылки", f'<p><a href="{escape(framework.source)}">Документация исходного проекта ↗</a></p>{related}'),
    ))


def example_page(framework, example, code_block):
    intro = (f'<nav class="migration-quick" aria-label="Разделы миграции">'
             f'<a href="{framework.route}#examples">{EXAMPLES_TITLE}</a></nav>'
             + heading(example.title, example.summary))
    return article_page(intro, markdown_sections(example.slug, example.body, code_block))


def library_card(library, href):
    return (f'<a class="migration-library-card" href="{href}">{logo(library)}'
            f'<bdi translate="no">{escape(library.title)}</bdi><div class="migration-library-meta">'
            f'<span>{ROLES[library.role]}</span>{popularity_badge(library, True)}'
            f'<span class="migration-library-status">{STATUSES[library.status]}</span></div></a>')


def library_page(framework, library, code_block, inline):
    related = "".join(pill(item, library.route(item)) for item in rank(OWNERS[library.id]) if item != framework)
    intro = (f'{heading(library.title, "", ROLES[library.role], library)}{popularity_details(library)}'
             f'<nav class="migration-quick" aria-label="Разделы миграции">'
             f'<a href="{framework.route}"><bdi translate="no">{escape(framework.title)}</bdi></a>'
             f'<a href="{LIBRARY_INDEX}">Библиотеки и инструменты</a></nav>'
             f'<p class="migration-status" data-status="{library.status}">{STATUSES[library.status]}</p>')
    guide = f"library/{library.id}"
    sections = [
        lessons.map_section(guide),
        lessons.plan_section(guide, library.plan, code_block, inline),
        DocSection("verification", "Как проверить", f"<p>{inline(library.verify)}</p>"),
        DocSection("limits", "Покрытие в FFCrate", f"<p>{inline(library.limit)}</p>"),
        DocSection("references", "Ссылки",
                   f'<p class="migration-refs"><a href="{escape(library.target)}">Открыть документацию FFCrate</a>'
                   f'<a href="{escape(library.source)}">Документация исходной библиотеки ↗</a></p>'),
    ]
    if related:
        sections.append(DocSection("alternatives", "Другие экосистемы", f'<div class="migration-pills">{related}</div>'))
    return article_page(intro, sections)


def catalogue(filter_bar):
    controls = filter_bar(KINDS.values(), "Найти библиотеку")
    types = '''<div class="pills migration-source-filters" role="group" aria-label="Тип записи">
      <button class="pill" data-source-pick="" aria-pressed="true" type="button">Все записи</button>
      <button class="pill" data-source-pick="library" aria-pressed="false" type="button">Библиотеки</button>
      <button class="pill" data-source-pick="related" aria-pressed="false" type="button">Инструменты, SDK и API</button>
    </div>'''
    groups = {metric: [] for metric, _ in POPULARITY_GROUPS}
    for library in RANKED_LIBRARIES:
        owners = OWNERS[library.id]
        score = popularity(library)
        names = " ".join(framework.title for framework in owners)
        terms = escape(" ".join((library.title, names, library.plan, library.limit, score.sample if score else "")))
        source = "library" if library.role == "library" else "related"
        groups[score.metric if score else None].append(
            f'<div data-item data-source="{source}" data-category="{escape(KINDS[library.kind])}" data-search="{terms}">'
            f'{library_card(library, library.route(owners[0]))}</div>'
        )
    sections = "".join(
        f'<section class="migration-category" data-group><h2>{title}</h2>'
        f'<div class="migration-library-grid">{"".join(groups[metric])}</div></section>'
        for metric, title in POPULARITY_GROUPS if groups[metric]
    )
    return ('<main id="main" class="container page migration-page" data-catalogue>'
            + heading("Библиотеки и инструменты", "Найдите знакомый пакет по названию или выберите раздел по задаче.")
            + quick_links() + f'<p class="migration-rank-note">{LIBRARY_RANK_NOTE}</p>'
            + f'{types}{controls}{sections}<p data-empty hidden>Совпадений нет.</p></main>')


TOOL_SECTIONS = (
    ("inventory", "Инвентаризация репозитория",
     "Запустите команду из корня SDK. Она выводит JSON с пакетами, экосистемами и ссылками на миграции обнаруженных зависимостей. "
     "Для монорепозитория передайте корневую папку. Нужный пакет можно выбрать относительным путём.",
     "tools/agent/ffcrate-agent migrate ../orders\ntools/agent/ffcrate-agent migrate ../orders --package apps/mobile"),
    ("generate", "Генерация пилота",
     "Для чтения JSX нужен TypeScript и Node.js. Утилита берёт установленный TypeScript из workspace или принимает путь через `--typescript`. "
     "Команда создаёт новый Cargo workspace вне исходной папки, с отдельным приложением для каждого пакета с перенесёнными компонентами.",
     "tools/agent/ffcrate-agent migrate ../orders --out ../orders-ffcrate\ncd ../orders-ffcrate\ncargo check --offline --workspace"),
    ("coverage", "Что переносится автоматически",
     "Переносятся простые экспортированные компоненты React, React Native, Next.js и Expo. "
     "Скалярные props из деструктурированного аргумента становятся полями Rust-структуры, пилот показывает их с тестовыми значениями. "
     "Поддерживаются текст, заголовки, контейнеры, простые числовые отступы и размеры, кнопки и управляемые текстовые поля. "
     "`useState` переносится для строк, логических значений и целых чисел. Действия должны менять один локальный state. "
     "Нажатие и ввод сохраняют соответствующие операции, а доступное имя поля становится его подписью.",
     ""),
    ("handoff", "Что переносить по отчёту",
     "В `migration-report.json` для перенесённого компонента указаны исходный и сгенерированный файлы. "
     "В `manual` перечислены обнаруженные неподдерживаемые экспорты и причины. "
     "Продолжайте по соответствующим гайдам для маршрутов, CSS, серверного кода, эффектов и пользовательских компонентов. "
     "Перед переключением маршрута сравните одну сцену в исходном приложении и в пилоте на одинаковых входных данных.",
     ""),
)


def tool_page(code_block, inline):
    sections = tuple(DocSection(anchor, title, f"<p>{inline(body)}</p>"
                                + (code_block(command, "Shell", "Терминал") if command else ""))
                     for anchor, title, body, command in TOOL_SECTIONS)
    return article_page(heading(TOOL_TITLE, TOOL_SUMMARY) + quick_links(), sections)


def tool_markdown():
    return "\n\n".join([f"# {TOOL_TITLE}", TOOL_SUMMARY, *(
        f"## {title}\n\n{body}" + (f"\n\n```sh\n{command}\n```" if command else "")
        for _, title, body, command in TOOL_SECTIONS
    )])


def pages(filter_bar, code_block, inline):
    lessons.validate(FRAMEWORKS, LIBRARIES)
    yield ROOT, "Миграция на FFCrate", landing(), "Руководства по переходу на FFCrate."
    yield LIBRARY_INDEX, "Библиотеки и инструменты", catalogue(filter_bar), "Примеры переноса популярных библиотек."
    yield TOOL_ROUTE, TOOL_TITLE, tool_page(code_block, inline), TOOL_SUMMARY
    for framework in RANKED_FRAMEWORKS:
        yield framework.route, framework.title, framework_page(framework, code_block, inline), framework.summary
        for example in example_documents(framework):
            yield (example.route(framework), example.title,
                   example_page(framework, example, code_block), example.summary)
        for library, route in library_items(framework):
            yield route, f"{library.title} · {framework.title}", library_page(framework, library, code_block, inline), library.limit


def search_items():
    yield ("Миграция на FFCrate", ROOT, "Миграция", "Руководства по переходу на FFCrate.", "migrate migration")
    yield ("Библиотеки и инструменты", LIBRARY_INDEX, "Миграция", "Примеры переноса популярных библиотек.", "migrate libraries")
    yield (TOOL_TITLE, TOOL_ROUTE, "Миграция", TOOL_SUMMARY, "migrate CLI workspace monorepo codemod")
    for framework in RANKED_FRAMEWORKS:
        yield (framework.title, framework.route, "Миграция", framework.summary, f"migrate {framework.id}")
        for example in example_documents(framework):
            yield (example.title, example.route(framework), "Миграция", example.summary,
                   f"migrate {framework.id} {example.slug}")
    for library in RANKED_LIBRARIES:
        owners = OWNERS[library.id]
        yield (library.title, library.route(owners[0]), "Миграция библиотеки", library.limit,
               " ".join(framework.title for framework in owners) + " " + library.id)


def framework_markdown(framework):
    libraries = "## Библиотеки и инструменты\n\n" + "\n".join(
        f"- [{library.title}]({route}index.md)" for library, route in library_items(framework)
    )
    pieces = [f"# {framework.title} → FFCrate", framework.summary]
    if framework_document(framework, "agent"):
        pieces.append(AGENT_LINK)
    if examples := example_documents(framework):
        links = "\n".join(
            f"- [{example.title}]({example.route(framework)}index.md)" for example in examples
        )
        pieces.append(f"## {EXAMPLES_TITLE}\n\n{links}")
    if body := walkthrough(framework):
        return "\n\n".join((*pieces, body, libraries))
    pieces.append(lessons.markdown(f"framework/{framework.id}", "Перенесите один экран на тех же входных данных."))
    if note := popularity_markdown(framework):
        pieces.append(note)
    comparisons = "\n\n".join(
        f"### {row.topic}\n\n#### `{framework.title}`\n\n{row.upstream}\n\n[Документация проекта]({row.source})\n\n"
        f"#### FFCrate\n\n{row.ffcrate}\n\n[Документация FFCrate]({row.target})"
        for row in COMPARISONS[framework.id]
    )
    pieces.append(f"## {COMPARISON_TITLE}\n\n{comparisons}")
    pieces.extend(f"## {title}\n\n{getattr(framework, field)}" for _, title, field in CORE_SECTIONS)
    if framework.id == "react":
        pieces.append("[Пример переноса экрана React с кодом](/guides/migrate-react/)")
    pieces.append(f"[Документация проекта]({framework.source})")
    pieces.append(libraries)
    return "\n\n".join(pieces)


def library_markdown(library):
    metric = popularity_markdown(library)
    score = f"{metric}\n\n" if metric else ""
    return (f"# {library.title} → FFCrate\n\n{ROLES[library.role]} · {STATUSES[library.status]}\n\n{score}"
            f"{lessons.markdown(f'library/{library.id}', library.plan)}\n\n## Как проверить\n\n{library.verify}\n\n"
            f"## Покрытие в FFCrate\n\n{library.limit}\n\n"
            f"[Документация FFCrate]({library.target}) · [Первоисточник]({library.source})")


def popularity_markdown(item):
    score = popularity(item)
    if not score:
        return ""
    sample = f" · {score.sample}" if score.sample else ""
    if score.metric == "npm":
        detail = f"{score.amount} загрузок npm{sample} за {score.start} – {score.end}."
    else:
        detail = f"{score.amount} звёзд GitHub{sample} на {score.observed}."
    return f"{detail} [Источник показателя]({score.source})"


def validate_links(pages, output, icons):
    for item in (*FRAMEWORKS.values(), *LIBRARIES.values()):
        if not (icons / (item.icon + ".svg")).is_file():
            raise FileNotFoundError(f"Missing migration icon: {item.icon}")
    comparisons = (row for rows in COMPARISONS.values() for row in rows)
    for target in {item.target for item in (*LIBRARIES.values(), *comparisons)}:
        path, _, anchor = target.partition("#")
        exists = path in pages or (output / path.strip("/") / "index.html").is_file()
        if not exists or (anchor and path in pages and f'id="{anchor}"' not in pages[path]):
            raise ValueError(f"Missing FFCrate migration target {target}")
