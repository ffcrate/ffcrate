"""The ordered courses and task guides shared by navigation, HTML and Markdown."""

from dataclasses import dataclass
from pathlib import Path
import re

from doc_examples import read_regions


REPO = Path(__file__).resolve().parents[2]
EXAMPLES = {"start": "night-signal", "ship": "night-signal", "field-notes": "field-notes"}
LABELS = {"start": "Quick start", "ship": "Verify and ship", "field-notes": "Network, files and local access"}
COURSE_ORDER = {
    "start": ("first-window", "components", "actions", "search", "navigation", "playback"),
    "ship": ("verify", "desktop-release", "web-host", "mobile-host"),
    "field-notes": ("network-request", "session-files", "local-access"),
}
GUIDE_GROUPS = (
    ("foundation", "Framework fundamentals", ("architecture", "styling", "hooks")),
    ("workflow", "Project workflow", ("project-structure", "sqlite-queries", "contribute")),
    ("platforms", "Platforms and distribution", ("downloads", "web", "delivery")),
    ("ports", "Bring an existing app", ("migrate-react",)),
)

SOURCE = re.compile(r"^\{\{source ((?:src|tests)/[a-z_]+\.rs)(?:#([a-z-]+))?\}\}$", re.M)


def expand_source(match, example):
    filename, region = match.groups()
    path = REPO / "examples" / example / filename
    code = read_regions(path)[region] if region else path.read_text(encoding="utf-8").strip()
    return f"```rust {filename}\n{code}\n```"


@dataclass(frozen=True)
class Guide:
    slug: str
    title: str
    summary: str
    markdown_body: str
    course: str = ""

    @classmethod
    def load(cls, slug, course=""):
        path = REPO / "docs" / "guides" / course / f"{slug}.md"
        title, summary, body = path.read_text(encoding="utf-8").strip().split("\n\n", 2)
        if not title.startswith("# ") or "\n" in title or "\n" in summary:
            raise ValueError(f"Expected a title and one summary paragraph in {path}")
        example = EXAMPLES.get(course or slug, "night-signal")
        return cls(slug, title[2:], summary, SOURCE.sub(lambda match: expand_source(match, example), body), course)

    @property
    def path(self):
        prefix = self.course + "/" if self.course else ""
        return f"/guides/{prefix}{self.slug}/"

    @property
    def checkpoint(self):
        if self.course in {"start", "field-notes"}:
            return EXAMPLES[self.course], self.slug
        return None

    def markdown(self):
        content = [f"# {self.title}", self.summary]
        if self.slug in COURSES:
            content.append("## Lessons\n\n" + "\n\n".join(
                f"{index}. [{lesson.title}]({lesson.path}index.md)\n\n   {lesson.summary}"
                for index, lesson in enumerate(COURSES[self.slug], 1)
            ))
        if self.course:
            content.append(f"[{LABELS[self.course]} overview](/guides/{self.course}/index.md)")
        content.append(self.markdown_body)
        return "\n\n".join(content)


COURSES = {course: tuple(Guide.load(slug, course) for slug in slugs) for course, slugs in COURSE_ORDER.items()}
GUIDES = (
    *(Guide.load(course) for course in COURSES),
    *(guide for lessons in COURSES.values() for guide in lessons),
    *(Guide.load(slug) for _, _, group in GUIDE_GROUPS for slug in group),
)
BY_SLUG = {guide.slug: guide for guide in GUIDES}
if len(BY_SLUG) != len(GUIDES):
    raise ValueError("Guide slugs must be unique in the agent catalogue")

READING_ORDER = (
    *(guide for course, lessons in COURSES.items() for guide in (BY_SLUG[course], *lessons)),
    *(BY_SLUG[slug] for _, _, group in GUIDE_GROUPS for slug in group),
)
GUIDE_REDIRECTS = {"/guides/start/forms/": BY_SLUG["playback"].path}
