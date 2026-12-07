"""Shared section renderer and table of contents for reference and migration pages."""

from dataclasses import dataclass
from html import escape as e


@dataclass(frozen=True)
class DocSection:
    anchor: str
    title: str
    content: str = ""
    children: tuple["DocSection", ...] = ()
    css: str = ""
    href: str = ""


def render_section(section, level=2):
    title = e(section.title)
    if section.href:
        title = f'<a href="{e(section.href)}"><code>{title}</code> <span aria-hidden="true">↗</span></a>'
    heading = f'<h{level}>{title}</h{level}>'
    if not section.href and (level <= 3 or section.css == "hook-example"):
        heading = (f'<div class="reference-heading">{heading}'
                   f'<a class="section-permalink" href="#{e(section.anchor)}" '
                   f'aria-label="Ссылка на раздел {title}">#</a></div>')
    children = "".join(render_section(child, level + 1) for child in section.children)
    css = f' class="{e(section.css)}"' if section.css else ""
    return (f'<section id="{e(section.anchor)}"{css}>{heading}'
            f'{section.content}{children}</section>')


def outline_entry(section):
    link = f'<a href="#{e(section.anchor)}" data-toc-link>{e(section.title)}</a>'
    if not section.children:
        return f'<li>{link}</li>'
    children = "".join(outline_entry(child) for child in section.children)
    if section.css == "api-group":
        return (f'<li class="toc-branch">{link}<details data-toc-group>'
                f'<summary aria-label="Раздел {e(section.title)} в оглавлении"><span aria-hidden="true">›</span></summary>'
                f'<ul>{children}</ul></details></li>')
    return f'<li>{link}<ul>{children}</ul></li>'


def outline(sections):
    return ('<aside class="reference-toc" data-reference-toc><details class="toc-panel" open>'
            '<summary>На этой странице</summary><nav aria-label="На этой странице"><ul>'
            + "".join(outline_entry(section) for section in sections)
            + '</ul></nav><a href="#main" class="toc-top">К началу <span aria-hidden="true">↑</span></a></details></aside>')


def page_pager(previous, following, label="Page navigation"):
    links = []
    for relation, side, item, direction, arrow in (
        ("prev", "previous", previous, "Previous", "←"),
        ("next", "next", following, "Next", "→"),
    ):
        if item is None:
            continue
        path, title = item
        links.append(f'<a class="module-{side}" rel="{relation}" href="{e(path)}">'
                     f'<span class="module-pager-copy"><small>{direction}</small><strong>{e(title)}</strong></span>'
                     f'<span class="pager-arrow" aria-hidden="true">{arrow}</span></a>')
    return f'<nav class="module-pager" aria-label="{e(label)}">{"".join(links)}</nav>' if links else ""
