#!/usr/bin/env python3
"""Build the FFCrate docs and embed the same Rust/Wasm stories used by Storybook."""
import argparse
from collections import Counter
from hashlib import sha256
from html import escape
import json
import os
from pathlib import Path
import re
from shutil import copy2, copytree, ignore_patterns
from urllib.parse import urlsplit
import agent_docs
import hook_reference
import migrations
import navigation

from component_docs import DOCS
from component_examples import examples, functional_usage
from content import COMPONENT_GROUPS, COMPONENTS, LIBRARIES, LIBRARY_GROUPS
from guide_catalogue import BY_SLUG, GUIDE_REDIRECTS, GUIDES
from guide_pages import guide_index, guide_page, inline
from highlight import lines as highlighted_lines
from coverage import matching
from device_pages import device_page, library_sandbox, sandbox
from doc_sections import DocSection, outline, page_pager, render_section
from library_examples import EXAMPLES as LIBRARY_EXAMPLES, snippets as library_snippets
from localization import CYRILLIC, Catalog, Document, LOCALES, page_url, preview_messages
from module_docs import MODULE_DOCS
from package_catalogue import GROUPS as PACKAGE_GROUPS, load_packages
from sdk_catalogue import IMPLEMENTATION_CANDIDATES, sdk_groups
from storage_catalogue import CACHE_EXAMPLE, MMKV, STORAGE_GROUPS, STORAGE_MODULES

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
MARK = "/assets/mark.svg"
SOURCES = {"ffcrate": "FFCrate", "expo": "Expo", "flutter": "Flutter", "swm": "Software Mansion",
           "external": "Внешние проекты"}
STATUSES = {"built": "Реализовано", "partial": "Частично", "reference": "Референс"}
STORAGE_URL = "/libraries/storage-options/"
SECTION_LABELS = {"guides": "Руководства", "libraries": "Библиотеки", "components": "Компоненты"}
LIBRARIES_BY_ID = {item.slug: item for item in LIBRARIES}
LIBRARY_ORDER = tuple(item for group in LIBRARY_GROUPS for item in LIBRARIES if item.group == group)
COMPONENTS_BY_ID = {item.slug: item for item in COMPONENTS}
PACKAGE_SUMMARIES = (
    ("ffcrate", "Ядро, компоненты, хосты и публичные модули"),
    ("ffcrate_macros", "Разметка, классы, хуки и файловые маршруты"),
    ("ffcrate_table", "Колонки, таблица и календарные даты"),
    ("ffcrate_icon_font", "Чтение SVG, генерация шрифтов и объявления глифов"),
    ("ffcrate_pack", "Поставка приложения и конфигурация установщика"),
    ("ffcrate_i18n", "Локали, каталоги сообщений и форматирование"),
    ("ffcrate_gallery_scene", "Общие сценарии Storybook"),
    ("ffcrate_web_storybook", "HTML, ресурсы и экспорт веб-каталога"),
    ("ffcrate_preview", "Canvas-хост сцен и профили устройств"),
    ("ffcrate_files", "Файлы, каталоги и пути приложения"),
    ("ffcrate_storage", "Синхронное mmap-хранилище ключей и значений"),
    ("ffcrate_db", "Составные запросы и драйвер SQLite"),
    ("ffcrate_secrets", "Учётные данные в системном хранилище"),
    ("ffcrate_local_auth", "Системная проверка пользователя"),
    ("ffcrate_assets", "Локальные и удалённые ресурсы"),
    ("ffcrate_cache", "Дисковый и декодированный LRU-кеш"),
    ("ffcrate_pickers", "Пикеры документов и фото"),
    ("ffcrate_media_library", "Локальные альбомы и системная медиатека"),
    ("ffcrate_charts", "Графики, серии данных и интерактивные подсказки"),
    ("ffcrate_dnd", "Перемещение и обмен элементов по стабильным ключам"),
    ("ffcrate_html", "Разбор HTML и проекция документа в дерево FFCrate"),
    ("ffcrate_http", "Системный HTTP-транспорт и потоковая загрузка"),
    ("ffcrate_dimensions", "Размеры окна и снимки рабочей области"),
    ("ffcrate_orientation", "Ориентация экрана и устройства"),
    ("ffcrate_safe_area", "Безопасные области окна и вложенные отступы"),
    ("ffcrate_notifications", "Системные уведомления и Web Push"),
    ("ffcrate_webview", "Встроенные веб-страницы и сообщения"),
    ("ffcrate_shaders", "Материалы и нативный Metal-рендерер"),
    ("ffcrate_mask", "Маски и форматирование пользовательского ввода"),
    ("ffcrate_phone", "Данные стран и форматирование телефонных номеров"),
    ("ffcrate_temporal", "Типизированные даты, время и диапазоны"),
    ("ffcrate_system", "Состояние устройства, системные запросы и разрешения"),
    ("ffcrate_media", "Камера, Live Photos и преобразования изображений"),
    ("ffcrate_audio", "Воспроизведение и запись аудио"),
    ("ffcrate_video", "Воспроизведение видео и снимки кадров"),
    ("ffcrate_network", "Состояние сети и проверка конечных точек"),
    ("ffcrate_auth_session", "Авторизация через браузер"),
    ("ffcrate_application", "Идентификатор приложения, версия и сборка"),
    ("ffcrate_constants", "Константы приложения при сборке"),
    ("ffcrate_blob", "Бинарные данные и срезы"),
    ("ffcrate_build_properties", "Параметры нативной сборки"),
    ("ffcrate_brownfield", "Встраивание в другое приложение"),
    ("ffcrate_pdf", "Чтение и отрисовка страниц PDF"),
    ("ffcrate_print", "Системная печать"),
    ("ffcrate_snapshot", "Снимок компонента"),
    ("ffcrate_image", "Преобразования пикселей и экспорт PNG"),
    ("ffcrate_crypto", "SHA-256, HMAC, HKDF и случайные байты ОС"),
    ("ffcrate_fingerprint", "Отпечаток входов сборки и список изменений"),
    ("ffcrate_maps", "Проекция, тайлы и маркеры карты"),
    ("ffcrate_speech", "Системный синтез и распознавание речи"),
    ("ffcrate_live_transcription", "Живая расшифровка во время записи"),
    ("ffcrate_share", "Системное меню и входящие данные общего доступа"),
    ("ffcrate_graphics", "Рисование и графические примитивы"),
    ("ffcrate_widgets", "Системные виджеты и их данные"),
    ("ffcrate_app_intents", "Действия приложения из системных интерфейсов"),
    ("ffcrate_android_bridge", "Внутренний мост системных служб Android"),
    ("ffcrate_playback", "Общий протокол воспроизведения аудио и видео"),
    ("ffcrate_diagnostics", "Локальные журналы и отчёты о завершении приложения"),
    ("ffcrate_transfer", "Возобновляемые загрузки с проверкой целостности"),
    ("ffcrate_gallery", "Нативное приложение Storybook для desktop"),
    ("ffcrate_gallery_live_scene", "Загружаемая сцена Storybook для Fast Refresh"),
    ("ffcrate_mobile_storybook", "Нативный Storybook для iOS и Android"),
    ("ffcrate_testkit", "Детерминированные тесты сцен, ввода и дерева доступности"),
)


def e(text):
    return escape(str(text), quote=True)


def local(section, slug=""):
    return f"/{section}/{slug}/" if slug else f"/{section}/"


def coverage_link(key, package_docs):
    if not key:
        return ""
    library = LIBRARIES_BY_ID.get(key)
    if library:
        destination, label = local("libraries", key), library.title
    elif key == "agents":
        destination, label = "/agents/", "Разработка с ИИ"
    else:
        destination, label = package_docs[key], key
    return f'<a class="coverage-link" href="{e(destination)}">{e(label)} →</a>'


def heading(title, desc="", eyebrow=""):
    overline = f'<p class="eyebrow">{e(eyebrow)}</p>' if eyebrow else ""
    body = f'<p class="lede">{inline(desc)}</p>' if desc else ""
    return f'<header class="page-heading">{overline}<h1>{e(title)}</h1>{body}</header>'


ICON_OUTLINES = dict(
    line.split("\t", 1)
    for line in (REPO / "assets/icons/docs.tsv").read_text(encoding="utf-8").splitlines()
)


def ui_icon(name, modifier=""):
    css = "ui-icon" + (" " + modifier if modifier else "")
    return (f'<svg class="{css}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" '
            'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">'
            f'<path d="{ICON_OUTLINES[name]}"/></svg>')


def copy_icons():
    return ui_icon("copy", "copy-default") + ui_icon("check", "copy-done")


def code_block(code, lang="Rust", filename=None, wide=False):
    filename = filename or ("example.rs" if lang == "Rust" else "Терминал")
    lines = "\n".join(f'<span class="code-line" data-line="{i}">{line}</span>'
                      for i, line in enumerate(highlighted_lines(code, lang), 1))
    return (f'<div class="code-block{" code-wide" if wide else ""}" data-filename="{e(filename)}" data-language="{e(lang)}">'
            '<div class="code-pane"><div class="code-top"><span class="code-dots" aria-hidden="true"><i></i><i></i><i></i></span>'
            f'<span class="code-filename">{e(filename)}</span><div class="code-actions"><span>{e(lang)}</span>'
            f'<button class="copy icon-only" type="button" data-copy title="Скопировать код" aria-label="Скопировать код">{copy_icons()}</button>'
            f'<button class="copy icon-only" type="button" data-code-snapshot title="Скачать снимок кода (PNG)" aria-label="Скачать снимок кода (PNG)">{ui_icon("download")}</button>'
            f'</div></div><pre tabindex="0" aria-label="{e(filename)}"><code>{lines}</code></pre></div></div>')


def counter_code():
    code = (REPO / "examples/counter.rs").read_text(encoding="utf-8").split("\n\nfn main()", 1)[0]
    return code_block(code, filename="counter.rs", wide=True)


def toolbar():
    return '''<dialog id="site-search" class="search-dialog" aria-label="Поиск по документации">
  <form method="dialog" class="search-head">
    <label class="sr-only" for="site-query">Поиск по документации</label>
    <input id="site-query" type="search" autocomplete="off" placeholder="Компонент, библиотека или метод…" data-site-query>
    <button value="close" class="quiet" aria-label="Закрыть поиск">Esc</button>
  </form>
  <div class="search-results" data-search-results><p>Введите название или ключевое слово.</p></div>
</dialog><output class="sr-only" aria-live="polite" id="notification"></output>'''


def shell(title, body, path, menu, description, markdown, preview_revision):
    page_title = "FFCrate · Документация" if path == "/" else f"{title} · FFCrate"
    alternate = f'\n<link rel="alternate" type="text/markdown" href="{e(markdown)}">' if markdown else ""
    migration_current = ' aria-current="location"' if path.startswith(migrations.ROOT) else ""
    return f'''<!doctype html>
<html lang="en" data-theme="light" data-preview-revision="{preview_revision}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="description" content="{e(description or 'Документация, библиотеки и компоненты FFCrate.')}">
<title>{e(page_title)}</title>
<link rel="icon" href="{MARK}" type="image/svg+xml">
<link rel="describedby" href="/llms.txt">{alternate}
<link rel="stylesheet" href="/assets/site.css">
<link rel="stylesheet" href="/assets/disclosure.css">
<script src="/assets/theme.js"></script>
<script type="module" src="/assets/site.js?v={preview_revision}"></script>
</head>
<body>
<a class="skip" href="#main">К содержимому</a>
<header class="site-header">
  <div class="topbar">
    <a class="brand" href="/" aria-label="FFCrate, главная"><img src="{MARK}" width="30" height="30" alt="">FFCrate<span>docs</span></a>
    <div class="top-actions">
      <a class="top-migration" data-header-migration href="/migrate/"{migration_current}>Миграция</a>
      <a class="top-storybook" href="/playground/">Storybook {ui_icon("external")}</a>
      <details class="language-picker" data-language-menu></details>
      <button type="button" class="search-open mobile-search" data-open-search aria-label="Поиск по документации"><span class="search-glyph" aria-hidden="true"></span></button>
      <button type="button" class="theme-toggle" data-toggle-theme aria-label="Переключить тему">{ui_icon("theme")}</button>
    </div>
  </div>
</header>
<div class="docs-shell">
  {navigation.render(path, menu, ui_icon)}
  <div class="docs-body">
    <div id="docs-outlet">{body}</div>
    <footer class="site-footer"><div class="footer-inner"><a class="footer-brand" href="/"><img src="{MARK}" width="23" height="23" alt="">FFCrate</a>
      <span>Документация проекта</span><a href="/api/">Rust API</a><a href="/playground/">Открыть Storybook ↗</a><a href="/llms.txt">llms.txt</a></div></footer>
  </div>
</div>
{toolbar()}
</body></html>
'''


def diagram(labels):
    return '<ol class="flow">' + "".join(f'<li>{e(item)}</li>' for item in labels) + '</ol>'


def art(item):
    kind = item.art
    if kind == "table":
        view = '''<div class="tile-table"><div><span>Date</span><span>Project</span><span>Tasks</span></div>
        <div><span>Nov 22</span><span>Atlas</span><b>1 148</b></div>
        <div><span>Nov 23</span><span>Nova</span><b>1 177</b></div></div>'''
    elif kind == "layers":
        view = f'''<div class="tile-layer"><div class="tile-field">Project editor</div><span class="tile-connector">{ui_icon("down-right")}</span>
        <div class="tile-popup"><b>Черновик</b><span>Project Atlas</span></div></div>'''
    elif kind == "controls":
        view = f'''<div class="tile-controls"><div class="tile-field"><span>Машина</span>{ui_icon("chevron-down")}</div>
        <div class="tile-control-row"><i></i><span>Проверено</span><b></b></div><div class="tile-progress"></div></div>'''
    elif kind == "colors":
        view = '<div class="tile-colors"><i></i><i></i><i></i><i></i><i></i><i></i></div>'
    elif kind in {"threads", "chart"}:
        bars = (32, 44, 57, 42, 59, 56, 28, 38, 65, 61, 51, 69, 65, 48, 59, 74)
        view = ('<div class="tile-chart"><span>' + ("UI и worklets" if kind == "threads" else "Переход") + '</span><div>'
                + "".join(f'<i style="--bar:{value}%"></i>' for value in bars) + '</div></div>')
    elif kind == "rich":
        view = '''<div class="tile-paper"><b>Project summary</b><span><strong>Project Atlas</strong> is ready for review.</span><i></i><i></i></div>'''
    elif kind == "layout":
        view = '<div class="tile-grid"><i></i><i></i><i></i><i></i><i></i></div>'
    elif kind == "icons":
        view = '<div class="tile-icons">' + "".join(f"<i>{ui_icon(name)}</i>" for name in ("left", "check", "theme", "right")) + "</div>"
    elif kind == "code":
        view = '<div class="tile-code"><span>view! {</span><span>&nbsp;&nbsp;&lt;Column gap={12.0}&gt;</span><span>&nbsp;&nbsp;&nbsp;&nbsp;&lt;Text /&gt;</span><span>}</span></div>'
    elif kind in {"browser", "desktop"}:
        view = '<div class="tile-window"><i></i><div><span></span><span></span><span></span></div></div>'
    else:
        view = diagram(item.diagram)
    return f'<div class="module-art art-{e(kind)}" aria-hidden="true"><div class="paper-grid"></div>{view}</div>'


def module_card(item):
    return f'''<a class="module-card" href="{local("libraries", item.slug)}" data-item data-status="built" data-category="{e(item.group)}"
       data-search="{e(" ".join((item.title, item.api, item.summary, item.group)))}">
    {art(item)}
    <div class="module-body"><span class="module-api">{e(item.api)}</span>
    <h3>{e(item.title)}<span aria-hidden="true">↗</span></h3>
    <p>{e(item.summary)}</p></div></a>'''


def home(reference_count, sdk_count):
    selected = [LIBRARIES_BY_ID[key] for key in ("core", "controls", "table", "web", "preview", "ota")]
    command = 'cargo run --locked --offline --example counter'
    start = BY_SLUG["start"]
    return f'''<main id="main" class="container home">
  <section class="hero">
    <div class="hero-copy">
      <p class="eyebrow"><i></i> Документация FFCrate</p>
      <h1>Интерфейсы <br>на Rust</h1>
      <p class="hero-lede">Write the interface in JSX and handle actions in Rust. Run the same scene in a native window, on a phone or in the browser.</p>
      <div class="hero-actions"><a class="button primary" href="/libraries/">Библиотеки <span aria-hidden="true">→</span></a>
      <a class="button secondary" href="/components/">Компоненты</a></div>
      <div class="quick-command"><code>{e(command)}</code><button class="icon-only" data-copy type="button" aria-label="Скопировать команду">{copy_icons()}</button></div>
    </div>
    <div class="hero-figure"><img src="/assets/hero.jpg" alt="Иллюстрация общего ядра, компонентов и трёх окон" width="1440" height="1080" fetchpriority="high"></div>
  </section>
  {migrations.home_banners()}
  <section class="home-modules" aria-labelledby="home-libraries">
    <div class="section-heading"><h2 id="home-libraries">Библиотеки и модули</h2>
    <a class="text-link" href="/libraries/">Все модули <span aria-hidden="true">→</span></a></div>
    <div class="module-grid">{"".join(module_card(item) for item in selected)}</div>
  </section>
  <section class="home-index" aria-label="Руководства и референсы">
    <a href="{start.path}"><span class="module-api">Quick start</span><h2>{e(start.title)}</h2><p>{e(start.summary)}</p></a>
    <a href="/components/select/"><span class="module-api">Компоненты</span><h2>Try Select</h2><p>Search the options and select more than one item.</p></a>
    <a href="/libraries/#sdk"><span class="module-api">Expo SDK</span><h2>Каталог модулей</h2><p>{sdk_count} позиций SDK и {reference_count} внешних референсов в общей карте. <span aria-hidden="true">→</span></p></a>
  </section>
  <section class="home-code" aria-labelledby="home-code"><div class="section-heading"><h2 id="home-code">Счётчик на Rust</h2>
    <a class="text-link" href="/playground/counter/">Запустить пример →</a></div>{counter_code()}</section>
</main>'''


def filter_bar(categories, label):
    filters = ['<button class="pill" type="button" data-category-pick="" aria-pressed="true">Все</button>']
    filters += [f'<button class="pill" type="button" data-category-pick="{e(cat)}" aria-pressed="false">{e(cat)}</button>'
                for cat in categories]
    return f'''<div class="filter-bar">
      <div class="pills" role="group" aria-label="Группа">{"".join(filters)}</div>
      <label class="filter-query"><span class="sr-only">{e(label)}</span><span class="search-glyph" aria-hidden="true"></span>
      <input type="search" data-filter-query placeholder="{e(label)}"></label>
    </div>'''


def reference_card(item, group, package_docs, level=4):
    status, lib = item["status"], item["library"]
    source = "Expo SDK" if item["source"] == "expo" else SOURCES[item["source"]]
    terms = " ".join((item["title"], item["package"], item["summary"], item["note"], group, source, STATUSES[status]))
    mapping = coverage_link(lib, package_docs)
    note = f'<p class="sdk-note">{e(item["note"])}</p>' if item["note"] else ""
    return f"""<article class="sdk-card" id="{e(ref_id(item))}" data-item data-status="{e(status)}" data-search="{e(terms)}">
      <div class="sdk-card-head"><code>{e(item["package"] or source)}</code>
      <span class="status status-{e(status)}"><i></i>{e(STATUSES[status])}</span></div>
      <h{level}><a href="{e(item["url"])}" translate="no">{e(item["title"])} <span aria-hidden="true">↗</span></a></h{level}>
      <p>{e(item["summary"])}</p>{note}{mapping}</article>"""


def libraries_index(sdk, mmkv, package_docs):
    title = heading("Библиотеки и модули", "Модули FFCrate, Expo SDK и внешние референсы. В карточках указано покрытие и доступна ссылка на документацию.")
    featured = ("preview", "controls", "web", "ota")
    cards = "".join(module_card(item) for item in LIBRARY_ORDER)
    sdk_sections = []
    for slug, group, rows in sdk:
        sdk_sections.append(f'<section class="sdk-section" id="{e(slug)}" data-group><h3>{e(group)} <small>{len(rows)}</small></h3>'
                            f'<div class="sdk-grid">{"".join(reference_card(item, group, package_docs) for item in rows)}</div></section>')
    options = '<option value="">Все статусы</option>' + "".join(f'<option value="{key}">{e(label)}</option>' for key, label in STATUSES.items())
    shortcuts = "".join(f'<a href="{local("libraries", key)}"><span>{e(LIBRARIES_BY_ID[key].title)}</span> <span aria-hidden="true">→</span></a>' for key in featured)
    total = len(LIBRARIES) + sum(len(rows) for _, _, rows in sdk) + 1
    return f"""<main id="main" class="container docs-layout catalogue-layout" data-catalogue>{title}
  <div class="library-shortcuts" aria-label="Популярные модули">{shortcuts}</div>
  <div class="ecosystem-toolbar library-toolbar">
    <label class="filter-query"><span class="sr-only">Найти модуль</span><span class="search-glyph" aria-hidden="true"></span>
    <input type="search" data-filter-query placeholder="Название, пакет или возможность"></label>
    <label><span class="sr-only">Статус FFCrate</span><select data-status-pick>{options}</select></label>
    <output data-result-count aria-live="polite">{total} из {total}</output>
  </div>
  <section id="ffcrate" data-group class="library-first-party" aria-labelledby="ffcrate-libraries">
    <div class="section-heading"><h2 id="ffcrate-libraries">FFCrate</h2><a class="text-link" href="/api/">Rust API →</a></div>
    <div class="module-grid">{cards}</div>
  </section>
  <section id="storage" class="sdk-catalogue" data-group aria-labelledby="storage-libraries">
    <div class="section-heading"><h2 id="storage-libraries">Хранение данных</h2>
    <a class="text-link" href="{STORAGE_URL}">Сравнить хранилища →</a></div>
    {reference_card(mmkv, mmkv["group"], package_docs, level=3)}
  </section>
  <section id="sdk" class="sdk-catalogue" data-group aria-labelledby="expo-libraries">
    <div class="section-heading"><h2 id="expo-libraries">Expo SDK</h2><a class="text-link" href="https://docs.expo.dev/versions/latest/">Официальный каталог ↗</a></div>
    <p class="section-intro">Модули справочника SDK, Expo Router, Expo UI и перечисленные в нём сторонние пакеты. Статус «Референс» отмечает внешний модуль, который пока отсутствует в FFCrate.</p>
    {"".join(sdk_sections)}
  </section>
  <p class="empty" data-empty hidden>Модули по этому запросу не найдены.</p>
  <p class="catalogue-more"><a class="text-link" href="/ecosystem/">Карта экосистемы →</a></p>
</main>"""


def breadcrumbs(section, item):
    label = SECTION_LABELS[section]
    return f'''<nav class="breadcrumbs" aria-label="Breadcrumbs"><a href="/">Документация</a><span aria-hidden="true">/</span>
<a href="{local(section)}">{e(label)}</a><span aria-hidden="true">/</span><span aria-current="page">{e(item.title)}</span></nav>'''


def detail(section, item, body):
    return f'''<main id="main" class="container docs-layout doc-main">{breadcrumbs(section, item)}{body}</main>'''


def story_path(route):
    path = route.strip("/")
    return f"{path}/" if path and path != "." else ""


def start_box(start):
    link = (f'<a class="button primary" href="{e(start.href)}">{e(start.link)} <span aria-hidden="true">→</span></a>'
            if start.href else "")
    return f'''<div class="terminal-box">
      <div class="terminal-head"><span>Терминал</span><small>{e(start.environment)}</small>
      <button type="button" class="terminal-copy" data-copy aria-label="Скопировать команду запуска">Копировать</button></div>
      <pre tabindex="0" aria-label="Команда запуска"><code>{e(start.command)}</code></pre>
    </div><div class="start-result"><p>{inline(start.result)}</p>{link}</div>'''


def live_example(story, title, resizable=False):
    path = story_path(story)
    widths = ""
    if resizable:
        widths = '''<div role="group" aria-label="Ширина примера" class="example-widths" data-example-controls hidden>
          <button type="button" data-example-width="100%" aria-pressed="true">По ширине</button>
          <button type="button" data-example-width="520px" aria-pressed="false">520 px</button>
          <button type="button" data-example-width="360px" aria-pressed="false">360 px</button></div>'''
    return f'''<div class="reference-preview" data-reference-preview>
      <div class="example-toolbar">{widths}<a class="text-link" href="/playground/{e(path)}">В Storybook ↗</a></div>
      <div class="example-viewport"><iframe data-story-embed src="/playground/embed/{e(path)}" title="{e(title)}" loading="lazy"></iframe></div>
    </div>'''


def module_demos(doc, library):
    sections = []
    for index, demo in enumerate(doc.demo, 1):
        content = f'<p>{inline(demo.description)}</p>'
        if demo.story:
            content += live_example(demo.story, demo.title, demo.resizable)
        elif demo.image:
            scene = demo.image
            if not (HERE / "assets" / scene.file).is_file():
                raise FileNotFoundError(f"{library.slug}: missing demonstration image {scene.file}")
            path = f'/assets/{e(scene.file)}'
            content += (f'<figure class="reference-image"><img src="{path}" alt="{e(scene.description)}" '
                        f'width="{scene.width}" height="{scene.height}" loading="lazy" decoding="async">'
                        f'<figcaption>{e(scene.caption)} <a href="{path}">Полный размер ↗</a></figcaption></figure>')
        elif demo.href:
            content += f'<a class="text-link" href="{e(demo.href)}">{e(demo.link)} →</a>'
        else:
            content += f'<div class="wide-flow">{diagram(library.diagram)}</div>'
        sections.append(DocSection(f"demo-{index}", demo.title, content, css="reference-demo"))
    return tuple(sections)


def example_section(example):
    content = f'<p>{inline(example.description)}</p>'
    if example.code:
        sample = example.code
        content += code_block(sample.text, sample.language, sample.file, wide=sample.file == "counter.rs")
    return DocSection(example.slug, example.title, content, css="reference-example")


def symbol_anchor(group, symbol):
    slug = re.sub(r"[^a-z0-9]+", "-", symbol.name.casefold()).strip("-")
    return f"api-{group.slug}-{slug}"


def api_section(module):
    groups = []
    for group in module.api:
        entries = tuple(DocSection(symbol_anchor(group, symbol), symbol.name, f'<p>{inline(symbol.description)}</p>',
                                   css="api-symbol", href=f"/api/rust/{symbol.target}") for symbol in group.symbols)
        groups.append(DocSection(f"api-{group.slug}", group.title, children=entries, css="api-group"))
    return DocSection("api", "API", '<p>Откройте символ, чтобы посмотреть сигнатуру и поля в Rustdoc.</p>', tuple(groups))


def module_neighbors(item):
    index = LIBRARY_ORDER.index(item)
    def neighbor(offset):
        position = index + offset
        if 0 <= position < len(LIBRARY_ORDER):
            entry = LIBRARY_ORDER[position]
            return local("libraries", entry.slug), entry.title
        return None

    return page_pager(neighbor(-1), neighbor(1), "Library navigation")


def example_styles(slug, node, jsx):
    if "view!" not in jsx:
        raise ValueError(f"{slug} must provide a JSX example")
    tabs = (("jsx", "JSX", jsx), ("node", "Rust · Node", node))
    buttons = "".join(f'<button type="button" role="tab" id="{slug}-{mode}-tab" '
                      f'aria-controls="{slug}-{mode}-code">{name}</button>' for mode, name, _ in tabs)
    panels = "".join(f'<div data-code-panel id="{slug}-{mode}-code">'
                     f'<p class="code-style-label">{name}</p>{code_block(code, filename=f"{slug}_{mode}.rs")}</div>'
                     for mode, name, code in tabs)
    return (f'<div class="library-code" data-code-tabs>'
            f'<div role="tablist" aria-label="Стили разметки" class="code-style-tabs" hidden>{buttons}</div>{panels}</div>')


def library_detail(item):
    doc = MODULE_DOCS[item.slug]
    example = LIBRARY_EXAMPLES[item.slug]
    node, jsx, usage = library_snippets(item.slug)
    note = f'<p class="sandbox-note">{inline(example.note)}</p>' if example.note else ""
    sections = [
        DocSection("start", "Быстрый старт", start_box(doc.start)),
        DocSection("preview", "Интерактивное превью",
                   f'<p>{inline(example.instruction)}</p>{library_sandbox(item.slug, example.title)}{note}'),
        DocSection("authoring", "Разметка JSX",
                   '<p>Пишите интерфейс через <code>view!</code>. Для запуска в приложении передайте функцию в '
                   '<code>ComponentScene::new(1, example)</code>.</p>'
                   + example_styles(item.slug, node, jsx)),
        DocSection("usage", "Использование", children=(
            DocSection("quick-example", example.usage,
                       code_block(usage, filename=f"{item.slug}_usage.rs")
                       + library_sandbox(item.slug, example.usage, usage=True), css="reference-example"),
        )),
    ]
    if doc.configuration:
        sections.append(DocSection("configuration", "Конфигурация", children=tuple(map(example_section, doc.configuration))))
    details = "".join(f'<p>{inline(text)}</p>' for text in item.details)
    sections.append(DocSection("recipes", "Другие сценарии", details, tuple(map(example_section, doc.examples))))
    if doc.demo:
        sections.append(DocSection("demos", "Развёрнутые демонстрации", children=module_demos(doc, item)))
    sections.append(hook_reference.render(code_block, inline) if item.slug == "hooks" else api_section(doc))
    if doc.limits:
        limits = "".join(f'<li>{inline(text)}</li>' for text in doc.limits)
        sections.append(DocSection("limits", "Ограничения", f'<ul class="reference-notes">{limits}</ul>'))
    related = [comp for comp in COMPONENTS if comp.library == item.slug]
    if related:
        links = "".join(f'<a href="{local("components", comp.slug)}">{e(comp.title)} <span aria-hidden="true">→</span></a>'
                        for comp in related)
        sections.append(DocSection("components", "Компоненты", f'<div class="related">{links}</div>'))
    status = f'<span class="platforms reference-status">{e(doc.status)}</span>' if doc.status else ""
    body = "".join(render_section(section) for section in sections)
    return f'''<main id="main" class="container docs-layout reference-layout doc-main reference-main" tabindex="-1">
    <div class="reference-intro">{breadcrumbs("libraries", item)}{heading(item.title, item.summary, item.api)}
    <div class="reference-meta"><span class="platforms">{e(item.platforms)}</span>{status}</div></div>
    {outline(sections)}
    <div class="reference-article">{body}<p class="doc-source">Исходник <code>{e(item.source)}</code></p>{module_neighbors(item)}</div>
  </main>'''


def components_index():
    title = heading("Компоненты", "Найдите компонент, проверьте его в живом примере и откройте API.")
    groups = []
    for group in COMPONENT_GROUPS:
        cards = []
        for comp in (item for item in COMPONENTS if item.group == group):
            methods = " ".join(method for method, *_ in DOCS[comp.slug].methods)
            cards.append(f'''<a href="{local("components", comp.slug)}" class="component-card" data-item
                data-category="{e(group)}" data-search="{e(f"{comp.title} {comp.summary} {methods}")}">
                <span class="component-example" aria-hidden="true">{component_sample(comp)}</span>
                <h3>{e(comp.title)}<span aria-hidden="true">→</span></h3><p>{e(comp.summary)}</p></a>''')
        groups.append(f'<section class="component-section" data-group><h2>{e(group)}</h2><div class="component-grid">{"".join(cards)}</div></section>')
    return f'''<main id="main" class="container docs-layout catalogue-layout" data-catalogue>{title}
     {filter_bar(COMPONENT_GROUPS, "Найти компонент")}{"".join(groups)}
     <p class="empty" data-empty hidden>Компоненты по этому запросу не найдены.</p></main>'''


COMPONENT_SAMPLES = {
    "button": '<span class="sample-button">Применить</span>',
    "pressable": '<span class="sample-button">Нажать</span>',
    "button-group": '<span class="sample-button-group"><i>←</i><i>→</i></span>',
    "checkbox": f'<span class="sample-choice"><i>{ui_icon("check")}</i> Проверено</span>',
    "radio": '<span class="sample-choice"><i class="sample-radio"></i> Вариант</span>',
    "radio-group": '<span class="sample-choice"><i class="sample-radio"></i> Вариант</span>',
    "switch": '<span class="sample-switch"></span>',
    "select": f'<span class="sample-field">Машина {ui_icon("chevron-down")}</span>',
    "progress": '<span class="sample-progress"></span>',
    "skeleton": '<span class="sample-progress"></span>',
    "icon": f'<span class="sample-symbol">{ui_icon("check")}</span>',
}
FIELD_SAMPLE = '<span class="sample-field">Значение</span>'


def component_sample(comp):
    if comp.slug in {"input", "text-area", "field", "form"}:
        return FIELD_SAMPLE
    return COMPONENT_SAMPLES.get(comp.slug, f'<span class="sample-type">{e(comp.title)}</span>')


def component_detail(item, story):
    lib = LIBRARIES_BY_ID[item.library]
    doc = DOCS[item.slug]
    rust = f'/api/rust/{e(doc.rustdoc)}'
    def signature_cell(value):
        # ASCII values in these two columns are Rust types, parameters or enums.
        literal = ' translate="no"' if value.replace("→", "").isascii() else ""
        return f'<td{literal}>{e(value)}</td>'

    methods = "".join(
        f'<tr><th scope="row"><code>{e(method)}</code></th>{signature_cell(argument)}{signature_cell(default)}<td>{inline(description)}</td></tr>'
        for method, argument, default, description in doc.methods
    )
    behavior = "".join(f'<div><h3>{e(title)}</h3><p>{inline(description)}</p></div>'
                       for title, description in doc.sections)
    related = "".join(f'<a href="{local("components", slug)}">{e(COMPONENTS_BY_ID[slug].title)} →</a>'
                      for slug in doc.related)
    extra_code = code_block(doc.extra_code) if doc.extra_code else ""
    authoring = example_styles(item.slug, item.code, functional_usage(item.slug))
    preview = live_example(story["route"], item.title)
    packages = story.get("libraries", [])
    packages_html = ""
    if packages:
        links = " ".join(
            f'<a href="/api/rust/{e(package.replace("-", "_"))}/index.html"><code>{e(package)}</code></a>'
            for package in packages
        )
        packages_html = f'<div class="component-meta"><span>Используемые библиотеки</span>{links}</div>'
    example_code = code_block(examples()[item.slug], filename=f'{item.slug.replace("-", "_")}.rs')
    index = COMPONENTS.index(item)
    previous = COMPONENTS[index - 1] if index else None
    following = COMPONENTS[index + 1] if index + 1 < len(COMPONENTS) else None
    pager = page_pager(
        (local("components", previous.slug), previous.title) if previous else ("/components/", "All components"),
        (local("components", following.slug), following.title) if following else None,
        "Component navigation",
    )
    body = (heading(item.title, item.summary, item.group) + f'''
    <div class="component-meta"><span>{e(doc.platform)}</span><a class="text-link" href="{rust}">Rust API ↗</a></div>
    <nav class="component-outline" aria-label="На этой странице">
      <a href="#example">Превью</a><a href="#usage">Использование</a><a href="#sandbox">Пример</a><a href="#behavior">Сценарии</a><a href="#api">API</a>
    </nav>
    {packages_html}
    <section id="example"><h2>Интерактивный пример</h2>{preview}</section>
    <section id="usage" class="component-usage"><h2>Использование в JSX</h2>{authoring}</section>
    <section id="sandbox"><h2>Пример</h2>{example_code}{sandbox(item)}</section>
    <section id="behavior" class="component-behavior"><h2>Сценарии и поведение</h2>{behavior}{extra_code}</section>
    <section id="api"><h2>Параметры и методы</h2>
      <div class="component-api" role="region" aria-label="Таблица методов" tabindex="0">
        <table><thead><tr><th scope="col">Метод</th><th scope="col">Аргумент</th><th scope="col">По умолчанию</th><th scope="col">Поведение</th></tr></thead>
        <tbody>{methods}</tbody></table>
      </div><p><a class="text-link" href="{rust}">Полные сигнатуры в Rust API ↗</a></p>
    </section>
    <section aria-labelledby="related"><h2 id="related">Связанные компоненты</h2><div class="related">{related}
      <a href="{local("libraries", lib.slug)}">{e(lib.title)} →</a>
    </div></section>
    {pager}''')
    return detail("components", item, body)


def api_index(packages, version):
    title = heading("Пакеты и Rust API", "Пакеты Cargo и сгенерированный справочник текущей сборки.")
    groups = []
    for slug, label in PACKAGE_GROUPS:
        cards = []
        for package in (item for item in packages if item.group == slug):
            name = f'<code>{e(package.name)}</code>'
            if package.rustdoc:
                name = f'<a href="{package.rustdoc}">{name} {ui_icon("external")}</a>'
            cards.append(f'<article class="package-card" id="{e(package.name)}" data-item '
                         f'data-search="{e(f"{package.name} {package.summary} {package.manifest}")}">'
                         f'<h3>{name}</h3><p>{e(package.summary)}</p>'
                         f'<div class="package-meta"><code>{e(package.version)}</code><code>{e(package.manifest)}</code></div></article>')
        if cards:
            groups.append(f'<section class="package-section" id="{slug}" data-group><h2>{e(label)}</h2>'
                          f'<div class="package-grid">{"".join(cards)}</div></section>')
    toolbar = f'''<div class="filter-bar package-toolbar">
    <label class="filter-query"><span class="sr-only">Найти пакет</span><span class="search-glyph" aria-hidden="true"></span>
      <input type="search" data-filter-query placeholder="Название, пакет или возможность"></label>
    <output data-result-count aria-live="polite">{len(packages)} из {len(packages)}</output>
    <span class="platforms">FFCrate {e(version)}</span>
  </div>'''
    return (f'<main id="main" class="container page" data-catalogue>{title}{toolbar}{"".join(groups)}'
            '<p class="empty" data-empty hidden>Совпадений нет.</p></main>')


def ref_id(item):
    key = item["key"].casefold().replace("/", "--")
    return f'{item["source"]}-' + re.sub(r"[^a-z0-9_-]+", "-", key).strip("-")


def comparison_rows(refs, packages):
    rows = [dict(source="ffcrate", key=lib.slug, title=lib.title, group=lib.group,
                 url=local("libraries", lib.slug), package=lib.api,
                 status="built", library=lib.slug, note=lib.summary) for lib in LIBRARIES]
    documented = {lib.api for lib in LIBRARIES}
    for package in packages:
        if package.name not in documented:
            rows.append(dict(source="ffcrate", key=f"package/{package.name}", title=package.name, group="Rust API",
                             url=package.rustdoc or package.card, package=package.name, status="built",
                             library=package.name, note=package.summary))
    for item in refs:
        status, library, note = matching(item)
        rows.append(dict(item, status=status, library=library, note=note))
    return sorted(rows, key=lambda item: (list(SOURCES).index(item["source"]), item["group"], item["title"].casefold()))


def reference_row(item, package_docs):
    source = SOURCES[item["source"]]
    title, category = item["title"], item["group"]
    status, lib = item["status"], item["library"]
    package = f'<code>{e(item["package"])}</code>' if item["package"] and item["package"] != title else ""
    link = coverage_link(lib, package_docs) if item["source"] != "ffcrate" else ""
    description = item["note"] or item.get("summary", "")
    note = f'<p>{e(description)}</p>' if description else '<span class="ref-dash">—</span>'
    terms = " ".join((source, title, category, item["package"], description, STATUSES[status]))
    external = " ↗" if item["source"] != "ffcrate" else " →"
    return f'''<tr id="{e(ref_id(item))}" data-item data-source="{e(item["source"])}" data-status="{e(status)}" data-search="{e(terms)}">
        <td><span class="source-name">{e(source)}</span><span class="row-category">{e(category)}</span></td>
        <th scope="row"><a class="ref-link" href="{e(item["url"])}" translate="no">{e(title)}<span aria-hidden="true">{external}</span></a>{package}</th>
        <td><span class="status status-{e(status)}"><i></i>{e(STATUSES[status])}</span></td>
        <td class="reference-note">{note}{link}</td></tr>'''


def implementation_candidates(sdk):
    references = {item["key"]: item for _, _, entries in sdk for item in entries if item["status"] == "reference"}
    candidates = [references[key] for key in IMPLEMENTATION_CANDIDATES if key in references]
    if not candidates:
        return ""
    items = "".join(
        f'<li><a href="{e(item["url"])}" translate="no"><code>{e(item["package"])}</code> '
        f'<span aria-hidden="true">↗</span></a><p>{e(item["summary"])}</p></li>'
        for item in candidates
    )
    return f'''<section id="implementation-candidates" class="implementation-candidates" aria-labelledby="implementation-title">
    <div class="section-heading"><h2 id="implementation-title">Кандидаты на реализацию</h2>
      <a class="text-link" href="#package-comparison">Сравнение модулей →</a></div>
    <p class="section-intro">Выбранные возможности, для которых пока нет сопоставимого пакета FFCrate.</p>
    <ul class="candidate-grid">{items}</ul>
    </section>'''


def ecosystem(rows, snapshot, sdk, package_docs):
    scope = (
        f'Expo SDK {e(snapshot["expo"])} и каталог Expo Services. Flutter API, '
        'библиотеки SDK и официальный репозиторий пакетов. Software Mansion Products, '
        'основная организация и Labs. Отдельно добавлены внешние референсы, выбранные для FFCrate.'
    )
    totals = Counter(item["source"] for item in rows)
    pills = ['<button type="button" class="pill" data-source-pick="" aria-pressed="true">Все <b>' + str(len(rows)) + '</b></button>']
    pills += [
        f'<button type="button" class="pill" data-source-pick="{key}" aria-pressed="false">{e(name)} <b>{totals[key]}</b></button>'
        for key, name in SOURCES.items()
    ]
    options = '<option value="">Все статусы</option>' + "".join(f'<option value="{key}">{e(label)}</option>' for key, label in STATUSES.items())
    return f'''<main id="main" class="container page" data-ecosystem data-catalogue>
    {heading("Карта экосистемы", "Модули FFCrate, официальные каталоги Expo, Flutter и Software Mansion и выбранные внешние проекты.")}
    <p class="section-intro">Системные модули FFCrate доступны в сцене <a href="/playground/system-services/">System services</a>.
    Контракты хостов описаны в <a href="/api/rust/ffcrate_system/">ffcrate-system</a>, медиаоперации в
    <a href="/api/rust/ffcrate_media/">ffcrate-media</a>, звук в <a href="/api/rust/ffcrate_audio/">ffcrate-audio</a>,
    видео в <a href="/api/rust/ffcrate_video/">ffcrate-video</a>, карты в <a href="/api/rust/ffcrate_maps/">ffcrate-maps</a>.</p>
    {implementation_candidates(sdk)}
    <div id="package-comparison" class="source-tabs pills" role="group" aria-label="Экосистема">{"".join(pills)}</div>
    <div class="ecosystem-toolbar">
      <label class="filter-query"><span class="sr-only">Поиск в экосистеме</span><span class="search-glyph" aria-hidden="true"></span><input type="search" data-filter-query placeholder="Название, пакет или возможность"></label>
      <label><span class="sr-only">Статус FFCrate</span><select data-status-pick>{options}</select></label>
      <output data-result-count aria-live="polite">{len(rows)} из {len(rows)}</output>
    </div>
    <details class="catalog-scope"><summary>Состав каталога и значения статусов</summary>
      <p>{scope}</p>
      <p><b>Реализовано</b> — доступна сопоставимая возможность. <b>Частично</b> — покрыта часть сценария. <b>Референс</b> — возможность пока представлена внешним источником.</p>
      <p>Снимок от <time datetime="{e(snapshot["date"])}">{e(snapshot["date"])}</time>.
        <a href="https://docs.expo.dev/versions/latest/">Expo SDK</a> ·
        <a href="https://api.flutter.dev/">Flutter API</a> ·
        <a href="https://github.com/flutter/packages/tree/{e(snapshot["flutter_commit"])}/packages">Flutter packages</a> ·
        <a href="https://swmansion.com/products/">Software Mansion Products</a> ·
        <a href="https://github.com/software-mansion">Software Mansion</a> ·
        <a href="https://github.com/software-mansion-labs">Software Mansion Labs</a>.
      </p>
    </details>
    <div class="matrix"><table aria-label="Сравнение модулей"><thead><tr><th>Экосистема</th><th>Модуль или библиотека</th><th>Статус FFCrate</th><th>Соответствие</th></tr></thead>
    <tbody>{"".join(reference_row(row, package_docs) for row in rows)}</tbody></table></div>
    <p class="empty" data-empty hidden>Совпадений нет. Измените запрос, экосистему или статус.</p>
    </main>'''


def storage_comparison(rows):
    by_key = {(item["source"], item["key"]): item for item in rows}
    tables = []
    for slug, title, choices in STORAGE_GROUPS:
        lines = []
        for choice in choices:
            links = "".join(f'<a href="{e(by_key[source, key]["url"])}">{e(name)} <span aria-hidden="true">↗</span></a>'
                            for source, key, name in choice.references)
            lines.append(f'<tr><th scope="row" class="storage-links">{links}</th>'
                         f'<td>{inline(choice.use)}</td><td>{inline(choice.proposal)}</td></tr>')
        tables.append(f'''<section id="{slug}" class="storage-section" aria-labelledby="{slug}-title">
          <h2 id="{slug}-title">{e(title)}</h2>
          <div class="matrix storage-matrix" role="region" tabindex="0" aria-labelledby="{slug}-title">
            <table><thead><tr><th scope="col">Референс</th><th scope="col">Для чего подходит</th><th scope="col">FFCrate</th></tr></thead>
            <tbody>{"".join(lines)}</tbody></table>
          </div></section>''')
    modules = "".join(
        f'<div id="{e(package)}"><dt><a href="/api/rust/{package.replace("-", "_")}/"><code>{e(package)}</code></a>'
        f'<strong>{e(purpose)}</strong></dt><dd>{inline(description)}'
        + (f' Feature <code>{e(feature)}</code>.' if feature else '') + '</dd></div>'
        for package, feature, purpose, description in STORAGE_MODULES
    )
    return f'''<main id="main" class="container docs-layout storage-report" tabindex="-1">
      <nav class="breadcrumbs" aria-label="Breadcrumbs"><a href="/libraries/#storage">Библиотеки</a>
        <span aria-hidden="true">/</span><span aria-current="page">Хранение данных</span></nav>
      {heading("Хранение данных", "Локальные записи, секреты, файловые пикеры, ресурсы и отдельные политики кеширования.")}
      <nav class="related storage-outline" aria-label="На этой странице">
        <a href="#storage-modules">Пакеты FFCrate</a><a href="#cache-configuration">Кеш фотографий</a>
        <a href="#data-stores">Сравнение хранилищ</a><a href="#file-apis">Сравнение файловых API</a>
      </nav>
      <section id="storage-modules" class="storage-section" aria-labelledby="storage-modules-title">
        <h2 id="storage-modules-title">Пакеты FFCrate</h2>
        <dl class="storage-plan-list">{modules}</dl>
      </section>
      <section id="cache-configuration" class="storage-section" aria-labelledby="cache-title">
        <h2 id="cache-title">Кеш фотографий и файлов</h2>
        <p>Feature <code>cache</code> подключает общий кеш к существующим узлам <code>Image</code>.
          Настройте его перед запуском <code>Application</code>. Для своего интерфейса используйте
          <code>images::active()</code> и методы <code>disk().stats()</code>, <code>disk().entries(group)</code>, <code>disk().clear(group)</code>.</p>
        {code_block(CACHE_EXAMPLE, filename="cache.rs")}
        <div class="notice storage-demo" data-cache-demo>
          <h3>Демо кеша в браузере</h3>
          <div class="preview-presets" role="group" aria-label="Заполнить или очистить демо">
            <button type="button" class="quiet" data-cache-action="photo">Загрузить фото</button>
            <button type="button" class="quiet" data-cache-action="report">Добавить отчёт</button>
            <button type="button" class="quiet" data-cache-action="clear-photo">Очистить фото</button>
            <button type="button" class="quiet" data-cache-action="clear-all">Очистить демо</button>
          </div>
          <output class="demo-cache-usage" aria-live="polite">Открывается кеш…</output>
          <img data-cache-sample hidden alt="Иллюстрация печатного оборудования" width="320">
        </div>
      </section>
      {"".join(tables)}
      <p class="storage-note">Нативное ядро MMKV доступно и на desktop. React Native-обёртка использует в браузере <code>localStorage</code>, а при его недоступности хранит данные в памяти до перезагрузки. <a href="https://github.com/margelo/react-native-mmkv#localstorage-and-in-memory-storage-web">Документация обёртки ↗</a></p>
      <p class="storage-note">У Flutter одна строка описывает общий пакет и его платформенные реализации.</p>
      <section id="storage-plan" class="storage-section" aria-labelledby="storage-plan-title">
        <h2 id="storage-plan-title">Измерить скорость KV</h2>
        <p>Бенчмарк измеряет чтение из mmap, запись в буфер, повторное открытие до и после уплотнения и запись с синхронизацией.</p>
        <p>Время открытия зависит от длины журнала. <code>Store::compact()</code> сохраняет актуальные значения и убирает предыдущие записи.</p>
        {code_block("cargo run --locked --offline --release -p ffcrate-storage --example benchmark", "Shell", "Терминал")}
      </section>
    </main>'''


def indexes(rows, sdk, mmkv, packages):
    items = []
    for section, category, records in (("guides", "Руководство", GUIDES),
                                        ("libraries", "Библиотека", LIBRARIES),
                                        ("components", "Компонент", COMPONENTS)):
        for item in records:
            keywords = " ".join((getattr(item, "api", ""), getattr(item, "code", "")))
            items.append((item.title, item.path if section == "guides" else local(section, item.slug),
                          category, item.summary, keywords))
    for library in LIBRARY_ORDER:
        for group in MODULE_DOCS[library.slug].api:
            for symbol in group.symbols:
                anchor = symbol_anchor(group, symbol)
                items.append((symbol.name, f'{local("libraries", library.slug)}#{anchor}', "Rust API",
                              symbol.description, f"{library.title} {library.api} {group.title}"))
    items.append(("Карта экосистемы", "/ecosystem/", "Экосистема", "Expo, Flutter и Software Mansion", "сравнение статусы"))
    items.append(("Rust API", "/api/", "Справочник", "Публичные модули и типы Cargo-пакетов", "rustdoc сигнатуры методы справочник"))
    items.extend((package.name, package.card, "Пакет Cargo", package.summary, package.manifest) for package in packages)
    items.append(("Хранение данных", STORAGE_URL, "Библиотеки", "Пакеты хранения данных и сравнение с референсами", "storage KV SQLite AsyncStorage файлы"))
    for package, _, purpose, description in STORAGE_MODULES:
        items.append((package, STORAGE_URL + "#" + package, "Библиотека", purpose, description))
    mmkv_id = ref_id(mmkv)
    items.append((mmkv["title"], f"/libraries/#{mmkv_id}", "Референс", mmkv["summary"],
                  f'{mmkv["package"]} react-native-mmkv хранение настроек'))
    catalogue_ids = {ref_id(item) for _, _, entries in sdk for item in entries}
    catalogue_ids.add(mmkv_id)
    items.extend((item["title"], f'/libraries/#{ref_id(item)}', "Expo SDK", item["summary"], item["package"])
                 for _, _, entries in sdk for item in entries)
    items.extend((item["title"], f'/ecosystem/#{ref_id(item)}', SOURCES[item["source"]],
                  item["note"] or item["group"], item["package"])
                 for item in rows if item["source"] != "ffcrate" and ref_id(item) not in catalogue_ids)
    return items


def write_page(output, path, html):
    folder = output / path.strip("/")
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "index.html").write_text(html, encoding="utf-8")

def write_redirects(output, pages):
    def redirect(path, destination, language):
        target = e(destination)
        write_page(output, path, f'''<!doctype html>
<html lang="{language}"><head><meta charset="utf-8"><meta name="robots" content="noindex">
<meta http-equiv="refresh" content="0;url={target}"><link rel="canonical" href="{target}">
<title>FFCrate</title></head><body><a href="{target}">FFCrate ↗</a></body></html>''')

    redirects = {**migrations.LEGACY_ROUTES, **GUIDE_REDIRECTS}
    for old, destination in redirects.items():
        if old in pages or destination not in pages:
            raise ValueError(f"Invalid documentation redirect {old} → {destination}")
        for language, *_ in LOCALES:
            redirect(page_url(language, old), page_url(language, destination), language)
    for path, target in {**dict.fromkeys(pages), **redirects}.items():
        redirect("/en" + path, target or path, "en")


def prepare_previews(output):
    playground = output / "playground"
    routes = {item.route for item in COMPONENTS if item.route}
    routes.update(f"components/{item.slug}" for item in COMPONENTS)
    routes.update(demo.story for doc in MODULE_DOCS.values() for demo in doc.demo if demo.story)
    for route in sorted(routes):
        path = story_path(route)
        original = playground / "embed" / path / "index.html"
        if not original.is_file():
            raise FileNotFoundError(f"Storybook embed missing: {route} ({original})")
        write_page(playground / "_preview", path, original.read_text(encoding="utf-8"))


def validate_module_api(rustdoc):
    if set(MODULE_DOCS) != set(LIBRARIES_BY_ID) or set(LIBRARY_EXAMPLES) != set(LIBRARIES_BY_ID):
        raise ValueError("Module documentation and library examples must match the first-party library catalogue")
    anchors = {}
    for module, doc in MODULE_DOCS.items():
        for group in doc.api:
            for symbol in group.symbols:
                target = urlsplit(symbol.target)
                path = rustdoc / target.path
                if not path.is_file():
                    raise FileNotFoundError(f"{module}: missing API page for {symbol.name}: {path}")
                if target.fragment:
                    if path not in anchors:
                        anchors[path] = set(re.findall(r'\bid="([^"]+)"', path.read_text(encoding="utf-8")))
                    if target.fragment not in anchors[path]:
                        raise ValueError(f"{module}: missing Rustdoc anchor for {symbol.name}: {symbol.target}")


def validate_menu(menu, pages, output):
    links = {href for items in menu.values() for href in navigation.links(items)}
    links.update(href for _, _, href, _ in navigation.AREAS)
    for href in sorted(links):
        path, _, anchor = href.partition("#")
        if path in pages:
            if anchor and f'id="{anchor}"' not in pages[path]:
                raise ValueError(f"Navigation anchor is missing: {href}")
            continue
        destination = output / path.lstrip("/")
        if not (destination.is_file() or (destination / "index.html").is_file()):
            raise ValueError(f"Navigation page is missing: {href}")


def docs_origin(value):
    url = urlsplit(value)
    if (url.scheme not in {"http", "https"} or not url.hostname or url.username is not None
            or url.port == 0 or url.path not in {"", "/"} or url.query or url.fragment or re.search(r"[\s\\()]", value)):
        raise argparse.ArgumentTypeError("Expected the HTTP(S) origin hosting the docs at its root")
    return f"{url.scheme}://{url.netloc}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Output directory with Storybook already exported under playground/")
    parser.add_argument("--rustdoc", type=Path, required=True, help="Directory generated by cargo doc")
    parser.add_argument("--preview-wasm", type=Path, required=True, help="Compiled ffcrate-preview with the gallery feature")
    parser.add_argument("--site-url", type=docs_origin, default=os.environ.get("FFCRATE_DOCS_SITE_URL") or None,
                        help="Public site origin used for absolute links in llms.txt")
    parser.add_argument("--message-report", type=Path, help="Write source messages and untranslated strings as JSON")
    args = parser.parse_args()
    output = args.output.resolve()
    summaries = {name.replace("_", "-"): description for name, description in PACKAGE_SUMMARIES}
    packages = load_packages(REPO, args.rustdoc, summaries)
    package_docs = {package.name: package.rustdoc or package.card for package in packages}
    package_docs.update({package: f"{STORAGE_URL}#{package}" for package, *_ in STORAGE_MODULES})
    english = Catalog("en")
    catalogs = [english if tag == "en" else Catalog(tag, english=english) for tag, *_ in LOCALES]
    sdk_version, markdown_pages = agent_docs.export(output, packages, args.site_url or "", catalog=english)
    if set(examples()) != set(COMPONENTS_BY_ID):
        raise ValueError("Sandbox scenes must match the component catalogue")
    prepare_previews(output)
    validate_module_api(args.rustdoc)
    copytree(args.rustdoc, output / "api/rust", dirs_exist_ok=True, ignore=ignore_patterns(".lock"))
    assets = output / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    copytree(HERE / "assets", assets, dirs_exist_ok=True)
    copytree(REPO / "examples/night-signal/assets", assets / "night-signal", dirs_exist_ok=True)
    copytree(REPO / "examples/field-notes/assets", assets / "field-notes", dirs_exist_ok=True)
    copytree(REPO / "crates/platform/system/web", assets / "system", dirs_exist_ok=True)
    for name in ("disclosure.css", "disclosure.js"):
        copy2(REPO / "crates/ffcrate/src/render/dom" / name, assets / name)
    copy2(REPO / "assets/brand/ffcrate.svg", assets / "mark.svg")
    copy2(REPO / "assets/readme/counter.png", assets / "counter.png")
    device_assets = assets / "preview"
    device_assets.mkdir(exist_ok=True)
    copy2(args.preview_wasm, device_assets / "app.wasm")
    copy2(REPO / "tools/preview/browser.mjs", device_assets / "browser.mjs")
    copy2(REPO / "tools/preview/image-cache.mjs", device_assets / "image-cache.mjs")
    for name in ("press.png", "ffcrate-display.ttf", "ffcrate-controls.ttf", "ffcrate-nav.ttf"):
        copy2(REPO / "apps/storybook/assets" / name, device_assets / name)
    preview_digest = sha256()
    for path in ("site.js", "router.js", "i18n.js", "device.js", "course-audio.js", "course-files.js", "preview/browser.mjs",
                 "preview/image-cache.mjs", "preview/app.wasm"):
        preview_digest.update((assets / path).read_bytes())
    preview_revision = preview_digest.hexdigest()[:16]

    snapshot = json.loads((HERE / "data/references.json").read_text(encoding="utf-8"))
    references = [*snapshot["entries"], MMKV]
    for item in references:
        if urlsplit(item["url"]).scheme != "https":
            raise ValueError(f"Invalid source URL: {item['url']}")
    rows = comparison_rows(references, packages)
    sdk = sdk_groups(snapshot["entries"])
    if len({ref_id(item) for item in rows}) != len(rows):
        raise ValueError("Comparison rows have duplicate anchor IDs")
    mmkv = next(item for item in rows if ref_id(item) == ref_id(MMKV))
    menu = navigation.menus(sdk_version, sdk, packages)
    pages = {}

    def save(path, title, body, description=""):
        markdown = path + "index.md" if path in markdown_pages else None
        pages[path] = shell(title, body, path, menu, description, markdown, preview_revision)

    save("/", "Документация", home(len(references), sum(len(group) for _, _, group in sdk)))
    save("/libraries/", "Библиотеки", libraries_index(sdk, mmkv, package_docs))
    save(STORAGE_URL, "Хранение данных", storage_comparison(rows))
    save("/components/", "Компоненты", components_index())
    save("/guides/", "Руководства", guide_index(heading))
    for path, title, body, description in migrations.pages(filter_bar, code_block, inline):
        save(path, title, body, description)
    save("/agents/", "Разработка с ИИ", agent_docs.section(heading, code_block, inline, sdk_version))
    save("/api/", "Пакеты и Rust API", api_index(packages, sdk_version))
    save("/ecosystem/", "Карта экосистемы", ecosystem(rows, snapshot, sdk, package_docs))
    device_title = heading("Превью устройств", "Откройте сцену FFCrate в профиле macOS, Windows, iOS или Android. Проверьте раскладку, жесты, ввод и переходы.")
    mount_code = '''use ffcrate::{Action, Model, Node, Scene, View, WindowCommand};
use ffcrate_preview::browser_preview;

struct MyScene;

impl Scene for MyScene {
    fn view(&self, model: &Model, _: &View) -> Node {
        Node::column().padding(16.0).child(
            Node::label().text(format!("{} px", model.get("preview:width"))),
        )
    }

    fn update(&self, _: &mut Model, _: &Action, _: &mut Vec<WindowCommand>) {}
}

fn mount(route: &str) -> (MyScene, Model, String) {
    (MyScene, Model::default(), route.to_owned())
}

browser_preview!(MyScene, mount);'''
    save("/preview/", "Превью устройств", device_page(device_title, code_block(mount_code, filename="lib.rs")))
    sketch = (HERE / "device-sketch.html").read_text(encoding="utf-8")
    sketch_title = heading("Набросок iOS и Android", "A project dashboard in two mobile profiles. Try the same scene in the Canvas preview.")
    save("/preview/sketch/", "Набросок iOS и Android", f'<main id="main" class="container page preview-page">{sketch_title}{sketch}'
         '<a class="button primary" href="/preview/">Открыть интерактивное превью →</a></main>')
    story_catalogue = json.loads((output / "playground/story-catalogue.json").read_text(encoding="utf-8"))
    stories_by_route = {story["route"]: story for story in story_catalogue["stories"]}
    for lib in LIBRARIES:
        save(local("libraries", lib.slug), lib.title, library_detail(lib), lib.summary)
    for comp in COMPONENTS:
        story = stories_by_route[local("components", comp.slug)]
        if not story.get("controls", {}).get("fields"):
            raise ValueError(f"{comp.slug}: the component story must expose Controls")
        save(local("components", comp.slug), comp.title, component_detail(comp, story), comp.summary)
    for guide in GUIDES:
        save(guide.path, guide.title, guide_page(guide, heading, breadcrumbs, code_block), guide.summary)
    validate_menu(menu, pages, output)
    migrations.validate_links(pages, output, assets / "migration-icons")
    raw_index = [*indexes(rows, sdk, mmkv, packages), *migrations.search_items(), ("Разработка с ИИ", "/agents/", "Инструменты",
                 "Локальный MCP, CLI, каталог Storybook и проверка интерфейса.", "agent mcp cli devtools")]
    for path, html in pages.items():
        root = Document(html).root
        for catalog in catalogs:
            write_page(output, page_url(catalog.locale, path), catalog.render(root, path))
    write_redirects(output, pages)
    demo_labels = sorted(set(preview_messages()))
    for catalog in catalogs:
        tag = catalog.locale
        for path, markdown in markdown_pages.items():
            destination = output / page_url(tag, path + "index.md").lstrip("/")
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(catalog.markdown(markdown).rstrip() + "\n", encoding="utf-8")
        entries = []
        for title, url, category, description, keywords in raw_index:
            title = catalog.translate(title)
            terms = " ".join(term for term in keywords.split() if tag == "ru" or not CYRILLIC.search(term))
            entries.append((title, page_url(tag, url), catalog.translate(category), catalog.translate(description),
                            f"{title} {terms}"))
        (assets / f"search-{tag.lower()}.json").write_text(
            json.dumps(entries, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
        labels = {source: value for source in demo_labels if (value := catalog.translate(source)) != source}
        (assets / f"preview-copy-{tag.lower()}.json").write_text(
            json.dumps(labels, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    if args.message_report:
        report = {"messages": sorted(set().union(*(catalog.seen for catalog in catalogs))),
                  "missing": {catalog.locale: sorted(catalog.missing) for catalog in catalogs}}
        args.message_report.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Documentation in {output} ({len(catalogs)} languages, {len(packages)} Cargo packages, {len(LIBRARIES)} modules, "
          f"{len(COMPONENTS)} components, {len(GUIDES)} guides, {len(references)} references, "
          f"{len(migrations.FRAMEWORKS)} ecosystems and {len(migrations.LIBRARIES)} migration entries)")


if __name__ == "__main__":
    main()
