"""Course and guide pages using the documentation site's shared outline."""

from dataclasses import dataclass, field
from html import escape
import re

from device_pages import platform_tabs, stage
from doc_sections import DocSection, outline, page_pager, render_section
from highlight import ALIASES as FENCE_LANGUAGES
from guide_catalogue import BY_SLUG, COURSES, GUIDE_GROUPS, LABELS, READING_ORDER


INLINE = re.compile(r"`([^`]+)`|\*\*([^*\n]+)\*\*|\[([^\]\n]+)\]\(((?:https?://|/(?!/)|#)[^\s)]+)\)")
HEADING = re.compile(r"(#{2,3}) (.+?)(?: \{#([a-z0-9-]+)\})?")
FENCE = re.compile(r"(^```[^\n]*\n.*?^```$)", re.M | re.S)


def inline(text):
    result, start = [], 0
    for token in INLINE.finditer(text):
        result.append(escape(text[start:token.start()]))
        code, strong, label, href = token.groups()
        if code:
            result.append(f"<code>{escape(code)}</code>")
        elif strong:
            result.append(f"<strong>{escape(strong)}</strong>")
        else:
            result.append(f'<a href="{escape(href)}">{escape(label)}</a>')
        start = token.end()
    return "".join(result) + escape(text[start:])


def paragraph(block):
    lines = block.splitlines()
    if all(line.startswith("- ") for line in lines):
        return "<ul>" + "".join(f"<li>{inline(line[2:])}</li>" for line in lines) + "</ul>"
    if all(re.match(r"\d+\. ", line) for line in lines):
        return "<ol>" + "".join(f"<li>{inline(line.split('. ', 1)[1])}</li>" for line in lines) + "</ol>"
    if len(lines) > 2 and all(line.startswith("|") for line in lines):
        rows = [[inline(cell.strip()) for cell in line.strip("|").split("|")] for line in lines]
        head = "".join(f'<th scope="col">{cell}</th>' for cell in rows[0])
        body = "".join("<tr>" + "".join(f"<td>{cell}</td>" for cell in row) + "</tr>" for row in rows[2:])
        return f'<div class="component-api"><table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'
    return f"<p>{inline(' '.join(lines))}</p>"


@dataclass
class SectionDraft:
    anchor: str
    title: str
    content: list = field(default_factory=list)
    children: list = field(default_factory=list)

    def finish(self):
        return DocSection(self.anchor, self.title, "".join(self.content),
                          tuple(child.finish() for child in self.children))


def sections(slug, markdown_body, code_block):
    drafts, anchors = [], set()
    current = None
    for index, chunk in enumerate(FENCE.split(markdown_body)):
        if index % 2:
            fence, code = chunk.split("\n", 1)
            lang, _, name = fence[3:].partition(" ")
            if current is None or lang.lower() not in FENCE_LANGUAGES:
                raise ValueError(f"{slug}: code outside a section or unsupported language {lang}")
            current.content.append(code_block(code.removesuffix("\n```"), FENCE_LANGUAGES[lang.lower()], name or None))
            continue
        for block in filter(None, chunk.strip().split("\n\n")):
            if match := HEADING.fullmatch(block):
                level, title, explicit = match.groups()
                anchor = explicit or re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-")
                if not anchor or anchor in anchors or (level == "###" and not drafts):
                    raise ValueError(f"{slug}: invalid heading {block}")
                anchors.add(anchor)
                current = SectionDraft(anchor, title)
                (drafts if level == "##" else drafts[-1].children).append(current)
            elif current is None:
                raise ValueError(f"{slug}: content must follow a heading")
            else:
                current.content.append(paragraph(block))
    return tuple(draft.finish() for draft in drafts)


def preview(app, checkpoint, title, *, show_profiles=True):
    profile_tabs = platform_tabs() if show_profiles else ""
    return (f'<div class="live-preview configurable library-sandbox course-preview" '
            f'data-preview="{app}:{escape(checkpoint)}" data-preview-defer>'
            f'<form class="library-sandbox-tools" aria-label="Preview settings" data-preview-options>{profile_tabs}'
            '<button type="button" class="quiet" data-preview-reset>Reset preview</button></form>'
            f'{stage(title, identity=app)}</div>')


def lesson_list(course):
    return '<ol class="course-lessons">' + "".join(
        f'<li><a href="{lesson.path}"><strong>{escape(lesson.title)}</strong>'
        f'<span>{inline(lesson.summary)}</span></a></li>' for lesson in COURSES[course]
    ) + '</ol>'


def course_button(course):
    first = COURSES[course][0]
    return f'<a class="button primary" href="{first.path}">Start the first lesson <span aria-hidden="true">→</span></a>'


def guide_index(heading):
    first = BY_SLUG["start"]
    groups = []
    for key, title, slugs in GUIDE_GROUPS:
        cards = "".join(
            f'<a class="guide-card" href="{guide.path}"><h3>{escape(guide.title)} <span aria-hidden="true">→</span></h3>'
            f'<p>{inline(guide.summary)}</p></a>' for guide in (BY_SLUG[slug] for slug in slugs)
        )
        if key == "ports":
            cards += '<a class="guide-card" href="/migrate/"><h3>Migration catalogue <span aria-hidden="true">→</span></h3><p>Find the framework or library you are moving from.</p></a>'
        groups.append(f'<section class="guide-group" id="{key}"><h2>{title}</h2><div class="guide-grid">{cards}</div></section>')
    courses = "".join(
        f'<section class="guide-group" aria-labelledby="{course}-title">'
        f'<div class="guide-group-heading"><h2 id="{course}-title">{escape(guide.title)}</h2>'
        f'<a class="text-link" href="{guide.path}">Course overview <span aria-hidden="true">→</span></a></div>'
        f'<p>{inline(guide.summary)}</p>{lesson_list(course)}</section>'
        for course in COURSES if course != "start" for guide in (BY_SLUG[course],)
    )
    return f'''<main id="main" class="container page guides-landing">
      {heading("Guides", "Start with Night Signal to build a desktop app. Use the other guides to add storage, test a scene or port an existing screen.")}
      <section class="course-feature" aria-labelledby="course-feature-title">
        <div class="course-feature-copy">
          <a class="course-label" href="{first.path}">{LABELS["start"]}</a>
          <h2 id="course-feature-title">{escape(first.title)}</h2><p>{inline(first.summary)}</p>
          {course_button("start")}
          <a class="text-link" href="{first.path}#lessons">View the lesson plan <span aria-hidden="true">→</span></a>
        </div>
        {preview("night-signal", "playback", "Night Signal listening room")}
      </section>
      {courses}
      {"".join(groups)}
      {page_pager(("/", "Documentation home"), (first.path, first.title), "Guide navigation")}
    </main>'''


def pager(guide):
    index = READING_ORDER.index(guide)
    previous = READING_ORDER[index - 1] if index else None
    following = READING_ORDER[index + 1] if index + 1 < len(READING_ORDER) else None
    return page_pager(
        (previous.path, previous.title) if previous else ("/guides/", "All guides"),
        (following.path, following.title) if following else ("/migrate/", "Migration catalogue"),
        "Guide navigation",
    )


def guide_page(guide, heading, breadcrumbs, code_block):
    content = list(sections(guide.slug, guide.markdown_body, code_block))
    intro = breadcrumbs("guides", guide)
    if guide.slug in COURSES:
        content.insert(0, DocSection("lessons", "Lessons", lesson_list(guide.slug)))
        if guide.slug == "start":
            content.insert(0, DocSection("preview", "Try Night Signal",
                                         preview("night-signal", "playback", "Night Signal listening room")))
        intro += heading(guide.title, guide.summary, LABELS[guide.slug]) + course_button(guide.slug)
    elif guide.course:
        lessons = COURSES[guide.course]
        index = lessons.index(guide) + 1
        stage_name = f"Lesson {index} of {len(lessons)}"
        intro += (f'<a class="course-label" href="/guides/{guide.course}/">{LABELS[guide.course]}</a>'
                  f'<p class="course-position">{stage_name}</p>{heading(guide.title, guide.summary)}')
        if guide.checkpoint:
            app, checkpoint = guide.checkpoint
            name = "Night Signal" if app == "night-signal" else "Field Notes"
            content.insert(0, DocSection("preview", "Try this checkpoint",
                                         preview(app, checkpoint, f"{name} — {guide.title}",
                                                 show_profiles=app == "night-signal")))
    else:
        intro += heading(guide.title, guide.summary)
    return (f'<main id="main" class="container docs-layout reference-layout reference-main guide-page" tabindex="-1">'
            f'<div class="reference-intro">{intro}</div>{outline(content)}'
            f'<article class="reference-article guide-article">{"".join(render_section(item) for item in content)}'
            f'{pager(guide)}</article></main>')
