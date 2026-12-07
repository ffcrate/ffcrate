"""Capability-by-capability guides shared by HTML and the agent catalogue."""

import csv
from dataclasses import dataclass
from functools import lru_cache
from html import escape
from pathlib import Path
import re

from component_examples import examples as component_examples
from doc_examples import regions
from doc_sections import DocSection
from hook_reference import GROUPS as HOOK_GROUPS
from library_examples import snippets


MAP_TITLE = "Что чем заменить"
PLAN_TITLE = "План переноса"
CHECK_TITLE = "Check your changes"
ROOT = Path(__file__).parent
PROSE = re.compile(r"[А-Яа-яЁё]")


@dataclass(frozen=True)
class Lesson:
    guide: str
    slug: str
    title: str
    source: str
    target: str
    example: str
    behavior: str
    check: str

    @property
    def anchor(self):
        return "move-" + self.slug


def load():
    with (ROOT / "data/migration-steps.tsv").open(encoding="utf-8", newline="") as file:
        rows = [Lesson(**{key: value.strip() for key, value in row.items()}) for row in csv.DictReader(file, delimiter="\t")]
    groups = {}
    seen = set()
    for row in rows:
        key = (row.guide, row.slug)
        if (key in seen or not all(vars(row).values())
                or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", row.slug)):
            raise ValueError(f"Invalid migration lesson {key}")
        seen.add(key)
        groups.setdefault(row.guide, []).append(row)
    return groups


LESSONS = load()
HOOKS = {hook.name: hook for _, _, group in HOOK_GROUPS for hook in group}


@lru_cache(maxsize=1)
def components():
    return component_examples()


@lru_cache(maxsize=None)
def example(reference):
    family, name = reference.split(":", 1)
    if family == "component":
        return components()[name], name.replace("-", "_") + ".rs", f"/components/{name}/"
    if family == "module":
        return snippets(name)[1], name.replace("-", "_") + ".rs", f"/libraries/{name}/"
    if family == "hook":
        hook = HOOKS.get(name)
        code = hook.code if hook else regions("hooks.rs")[name]
        return code, name + ".rs", "/libraries/hooks/#api"
    if family == "recipe":
        return regions("migration.rs")[name], name.replace("-", "_") + ".rs", ""
    if family in {"tutorial", "comparison"}:
        return regions(f"{family}_ports.rs")[name], name.replace("-", "_") + ".rs", ""
    raise ValueError(f"Unknown code source {reference}")


def validate(frameworks, libraries):
    expected = {**{f"framework/{key}": 4 for key in frameworks},
                **{f"library/{key}": 2 for key in libraries}}
    if unknown := set(LESSONS) - set(expected):
        raise ValueError(f"Migration lessons reference unknown guides: {unknown}")
    for rows in LESSONS.values():
        for row in rows:
            example(row.example)


def reference_html(value):
    text = escape(value)
    return text if PROSE.search(value) else f"<code>{text}</code>"


def reference_markdown(value):
    return value if PROSE.search(value) else f"`{value}`"


def map_section(guide):
    if not (lessons := LESSONS.get(guide)):
        return None
    rows = "".join(
        f'<tr><th scope="row"><a href="#{row.anchor}">{reference_html(row.source)}</a></th>'
        f'<td>{reference_html(row.target)}</td></tr>' for row in lessons)
    return DocSection("replacement-map", MAP_TITLE,
                      '<div class="migration-map"><table><thead><tr><th scope="col">В исходном проекте</th>'
                      '<th scope="col">В FFCrate</th></tr></thead><tbody>'
                      + rows + '</tbody></table></div>')


def plan_section(guide, overview, code_block, inline):
    entries = []
    examples_shown = {}
    for row in LESSONS.get(guide, ()):
        code, name, url = example(row.example)
        source = before(guide, row.slug)
        upstream = ""
        if source:
            source_code, language, filename, reference_only = source
            if reference_only:
                upstream = '<p class="code-style-label">Исходная интеграция</p>'
            upstream += code_block(source_code, language, filename)
        if row.example in examples_shown:
            anchor, title = examples_shown[row.example]
            sample = f'<p><a href="#{anchor}">Пример FFCrate — {escape(title)}</a></p>'
        else:
            sample = code_block(code, filename=name)
            if source and source[3]:
                sample = '<p class="code-style-label">API FFCrate для переноса</p>' + sample
            examples_shown[row.example] = (row.anchor, row.title)
        docs = f'<p class="reference-source"><a href="{url}">Описание примера</a></p>' if url else ""
        content = (f'<div class="migration-replacement"><span>{reference_html(row.source)}</span> '
                   f'<span aria-hidden="true">→</span> <span>{reference_html(row.target)}</span></div>'
                   f'<p>{inline(row.behavior)}</p>{upstream}{sample}'
                   f'<p><strong>{CHECK_TITLE}</strong></p><p>{inline(row.check)}</p>{docs}')
        entries.append(DocSection(row.anchor, row.title, content, css="migration-lesson"))
    return DocSection("plan", PLAN_TITLE, f"<p>{inline(overview)}</p>", tuple(entries))


def markdown(guide, overview):
    rows = LESSONS.get(guide, ())
    if not rows:
        return f"## {PLAN_TITLE}\n\n{overview}"
    shortcuts = ["| В исходном проекте | В FFCrate |", "| --- | --- |"]
    shortcuts.extend(f"| {reference_markdown(row.source)} | {reference_markdown(row.target)} |"
                     for row in rows)
    parts = [f"## {MAP_TITLE}\n\n" + "\n".join(shortcuts), f"## {PLAN_TITLE}\n\n{overview}"]
    shown = set()
    for row in rows:
        code, filename, url = example(row.example)
        section = f"### {row.title}\n\n{row.behavior}"
        source = before(guide, row.slug)
        if source:
            source_code, language, _, reference_only = source
            if reference_only:
                section += "\n\n**Исходная интеграция**"
            section += f"\n\n```{language.lower()}\n{source_code}\n```"
        if row.example not in shown:
            shown.add(row.example)
            if source and source[3]:
                section += "\n\n**API FFCrate для переноса**"
            section += f"\n\n`{filename}`\n\n```rust\n{code}\n```"
        section += f"\n\n**{CHECK_TITLE}**\n\n{row.check}"
        if url:
            section += f"\n\n[Описание примера]({url})"
        parts.append(section)
    return "\n\n".join(parts)


@lru_cache(maxsize=1)
def upstream_examples():
    source = ROOT / "data/migration-upstream.md"
    if not source.is_file():
        return {}
    text = source.read_text(encoding="utf-8")
    parts = re.findall(r"^## (\S+) (\S+)( reference)?\n```(\S+) (\S+)\n(.*?)^```$", text, flags=re.M | re.S)
    examples = {(guide, slug): (body.rstrip(), language, name, bool(reference))
                for guide, slug, reference, language, name, body in parts}
    lesson_keys = {(key, row.slug) for key, rows in LESSONS.items() for row in rows}
    if not examples or len(parts) != len(examples) or set(examples) - lesson_keys:
        raise ValueError("Invalid source migration example")
    return examples


def before(guide, slug):
    return upstream_examples().get((guide, slug))
