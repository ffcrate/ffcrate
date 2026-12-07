"""Localize static documentation without executing or rewriting its examples."""
from dataclasses import dataclass, field
from html import escape
from html.parser import HTMLParser
import json
from pathlib import Path
import re
from urllib.parse import urlsplit, urlunsplit

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
CATALOGS = HERE / "locales"
REGISTRY = REPO / "crates/foundation/i18n/locales.tsv"
LOCALES = tuple(tuple(line.split("\t")[1:]) for line in REGISTRY.read_text(encoding="utf-8").splitlines())
PREFIX = {tag: "" if tag == "en" else f"/{route or tag}" for tag, route, _, _ in LOCALES}
NAMES = {tag: name for tag, _, name, _ in LOCALES}
DIRECTION = {tag: direction.lower() for tag, _, _, direction in LOCALES}
LANGUAGE = re.compile(r"[A-Za-zА-Яа-яЁё\u4e00-\u9fffÀ-ÖØ-öø-ÿ]")
CYRILLIC = re.compile(r"[А-Яа-яЁё]")
MARKER = re.compile(r"⟦(\d+)⟧")
DOC_PATH = re.compile(r"^/(?:|(?:components|libraries|preview|ecosystem|agents)(?:/[a-z0-9-]+)?/|(?:guides|migrate)(?:/[a-z0-9-]+){0,2}/|api/)$")

VOID = set("area base br col embed hr img input link meta param source track wbr".split())
LITERAL = {"code", "kbd", "pre", "script", "style", "svg", "samp"}
COMPOSITE = {"p", "h1", "h2", "h3", "h4", "li", "td", "th", "label", "legend", "summary"}
INLINE = {"a", "b", "br", "code", "em", "i", "kbd", "small", "span", "strong"}
LABEL_ATTRIBUTES = {"aria-label", "aria-description", "aria-roledescription", "aria-valuetext", "alt", "placeholder", "title"}
LABEL_ATTRIBUTES.update(("data-category", "data-category-pick", "data-filename"))
INVARIANTS = set("FFCrate Storybook Rust JavaScript TypeScript WebAssembly Wasm JSX HTML CSS Flexbox Grid Linux macOS Windows Android iOS Expo Flutter WGPU Metal AppKit Win32 Canvas DOM SSR SPA PWA OTA TCP HTTP HTTPS JSON SVG PNG ICO ICNS SDK API URL URI ID ARM WASI WebMCP Fast_Refresh Cargo Action Node Scene Model View Slot Popup Dialog Popover Tooltip Portal Pressable Button Checkbox Radio Switch Select Markdown RichDocument ScrollView FlashList VirtualRows TextArea Icon Image StickySidebar NavigationStack ContextMenu MenuBarExtra WindowButton TitleBar FlexWrap".split())
INVARIANTS.update(("Rust API", "Rust API ↗", "Fast Refresh", "Expo SDK", "React Native", "Software Mansion", "Icon Studio", "FFCrate docs", "Tailwind CSS", "Web Storybook", "AppLink", "Column", "Row", "Stack", "Spacer", "ButtonGroup", "FileRoute", "GestureDetector", "Input", "Field", "Checkbox", "RadioGroup", "Form", "Link", "Table", "Text", "Palette", "Skeleton", "Progress", "Backdrop blur", "DevTools", "Esc", "true", "false", "true / false", "None"))
INVARIANTS.update(("Expo Asset", "Expo Blob", "Expo DocumentPicker", "Expo FileSystem", "Expo Image", "Expo MediaLibrary",
                   "Expo Router", "Expo SecureStore", "Expo UI", "FFCrate / 0.1.0", "FFCrate Controls", "FFCrate Navigation",
                   "FFCrate Storybook", "Flutter API", "IndexedDB", "Software Mansion Labs", "Software Mansion Products",
                   "ColorRole", "Theme", "RichCommand", "Worklet", "Worker", "Web", "Blob",
                   "Expo ImagePicker", "Expo LocalAuthentication", "Flutter local_auth", "FFCrate 0123456789", "ffcrate", "FFCrate Testkit"))
SYMBOL = re.compile(r"(?:[a-zA-Z0-9._/@-]+::[a-zA-Z0-9_:]+|[a-z]+(?:[-_][a-z0-9]+)+|[\w.-]+\.(?:rs|toml|wasm|json|txt)|[a-z][a-z0-9_]*!|@[^ ]+)")
TYPE_NAME = re.compile(r"(?:[A-Z][a-zA-Z0-9]*[A-Z][a-zA-Z0-9]+|[A-Z][A-Z0-9]{0,6}|<[/]?[A-Z][^<>]*>)")
SIGNATURE = re.compile(r"(?:&(?:mut )?[a-zA-Z_][\w:<>&, ]*|\([a-zA-Z0-9_:<>&, ()]*\)|\d+ px)(?: → [a-zA-Z_][\w<>]*)?")
RUST_LITERAL = re.compile(r'"(?:[^"\\\n]|\\.)*"')
RUST_ARGUMENT = re.compile(r"\{[a-zA-Z_0-9]*(?::[a-zA-Z_0-9.]+)?\}")
MARKDOWN_INLINE = re.compile(r"(`[^`]+`|\[[^\]]+\]\([^)]*\)|\*\*[^*]+\*\*)")
MARKDOWN_LINK = re.compile(r"\[([^\]]+)\]\(([^)]*)\)")
MARKDOWN_ANCHOR = re.compile(r" \{#[a-z0-9-]+\}$")
INTERFACE_ORDER = ("ru", "en", "zh-Hans", "de", "es")
RTL_ORDER = ("ar", "he")
TEMPLATES = (
    (re.compile(r"Ссылка на раздел (.+)"), ("Ссылка на раздел {}", "Link to {}", "指向“{}”的链接", "Link zum Abschnitt {}", "Enlace a {}", "رابط إلى قسم {}", "קישור לסעיף {}")),
    (re.compile(r"Раздел (.+) в оглавлении"), ("Раздел {} в оглавлении", "{} in the table of contents", "目录中的“{}”", "{} im Inhaltsverzeichnis", "{} en el índice", "قسم {} في جدول المحتويات", "{} בתוכן העניינים")),
    (re.compile(r"Управление превью (.+)"), ("Управление превью {}", "{} preview controls", "{} 预览设置", "Vorschaueinstellungen für {}", "Controles de vista previa de {}", "إعدادات معاينة {}", "הגדרות התצוגה המקדימה של {}")),
    (re.compile(r"Пример кода (.+)"), ("Пример кода {}", "{} code example", "{} 代码示例", "Codebeispiel für {}", "Ejemplo de código de {}", "مثال على استخدام {}", "דוגמת קוד עבור {}")),
    (re.compile(r"Пример FFCrate — (.+)"), ("Пример FFCrate — {}", "FFCrate example — {}", "FFCrate 示例 · {}", "FFCrate-Beispiel · {}", "Ejemplo de FFCrate · {}", "مثال FFCrate · {}", "דוגמת FFCrate · {}")),
)
FILTER_COUNT = re.compile(r"([0-9]+) из ([0-9]+)")
FILTER_FORMAT = ("{} из {}", "{} of {}", "显示 {} 项，共 {} 项", "{} von {}", "{} de {}", "{} من {}", "{} מתוך {}")
LESSON_LABEL = re.compile(r"([1-9][0-9]?)\. (.+)")
CHECKPOINT_LABEL = re.compile(r"(Night Signal|Field Notes) — (.+)")
SDK_COUNT = re.compile(r"(\d+) позиций SDK и (\d+) внешних референсов в общей карте\. (⟦\d+⟧)")
SDK_FORMAT = ("В общей карте есть модули SDK ({}) и внешние проекты ({}). {}",
              "{} SDK modules and {} external entries in one ecosystem map. {}",
              "生态系统图谱收录了 {} 个 SDK 模块和 {} 个外部条目。{}",
              "{} SDK-Module und {} externe Einträge in einer Übersicht. {}",
              "{} módulos del SDK y {} referencias externas en un solo mapa. {}",
              "تضم خريطة المنظومة {} من وحدات SDK و{} من المشاريع الخارجية. {}",
              "מפת המערכת כוללת {} מודולים של SDK ו־{} פרויקטים חיצוניים. {}")
DIGITS_AR = str.maketrans("0123456789", "٠١٢٣٤٥٦٧٨٩")
LINK_ARROW = str.maketrans("→←", "←→")


def key(text):
    return " ".join(text.split())


def translatable(text):
    value = key(text)
    label = MARKER.sub("", value).strip().removesuffix(" ↗").removesuffix(" →").removesuffix(" · FFCrate")
    if not LANGUAGE.search(label) or SIGNATURE.fullmatch(label):
        return False
    return any(term not in INVARIANTS and not SYMBOL.fullmatch(term) and not TYPE_NAME.fullmatch(term)
               for term in label.split(" · "))


def interface_messages():
    messages = {tag: {} for tag, _, _, _ in LOCALES}
    for name, columns in (("interface.tsv", INTERFACE_ORDER), ("rtl-interface.tsv", RTL_ORDER)):
        for line in (CATALOGS / name).read_text(encoding="utf-8").splitlines():
            source, *values = line.split("\t")
            if len(values) != len(columns) or source in messages[columns[0]]:
                raise ValueError(f"Invalid interface entry {source!r}")
            for tag, value in zip(columns, values):
                if not value or sorted(MARKER.findall(source)) != sorted(MARKER.findall(value)):
                    raise ValueError(f"Invalid {tag} interface translation for {source!r}")
                messages[tag][source] = value
    return messages


INTERFACE = interface_messages()


def preview_messages():
    """Source copy for the site's built-in scenes. Custom Wasm keeps its own catalog."""
    files = tuple((REPO / "tools/preview/src").glob("*.rs")) + tuple((REPO / "apps/storybook/scene/src").rglob("*.rs"))
    authored = set().union(*(catalog.keys() for catalog in INTERFACE.values()))
    for path in files:
        for match in RUST_LITERAL.finditer(path.read_text(encoding="utf-8")):
            try:
                text = json.loads(match[0])
            except json.JSONDecodeError:
                continue
            if (not text or len(text) > 420 or "\0" in text or not (text[0].isalnum() or text.startswith(("{", "●")))
                    or (text not in authored and not CYRILLIC.search(text)
                        and not (text[0].isupper() and (" " in text or text.isalpha())))):
                continue
            if "{" in text or "}" in text:
                if len(RUST_ARGUMENT.findall(text)) != 1:
                    continue
                text = RUST_ARGUMENT.sub("⟦0⟧", text)
            if translatable(text):
                yield text


def page_url(tag, href):
    parsed = urlsplit(href)
    route = parsed.path.removesuffix("index.md")
    if not parsed.scheme and not parsed.netloc and DOC_PATH.fullmatch(route):
        return urlunsplit(("", "", PREFIX[tag] + parsed.path, parsed.query, parsed.fragment))
    return href


@dataclass
class Node:
    name: str
    attributes: list = field(default_factory=list)
    children: list = field(default_factory=list)
    raw: str = ""


class Document(HTMLParser):
    def __init__(self, source):
        super().__init__(convert_charrefs=True)
        self.root = Node("")
        self.stack = [self.root]
        self.feed(source)
        self.close()

    def handle_starttag(self, tag, attributes):
        node = Node(tag, attributes)
        self.stack[-1].children.append(node)
        if tag not in VOID:
            self.stack.append(node)

    def handle_startendtag(self, tag, attributes):
        self.stack[-1].children.append(Node(tag, attributes))

    def handle_endtag(self, tag):
        for index in range(len(self.stack) - 1, 0, -1):
            if self.stack[index].name == tag:
                del self.stack[index:]
                break

    def handle_data(self, text):
        self.stack[-1].children.append(text)

    def handle_decl(self, decl):
        self.stack[-1].children.append(Node("", raw=f"<!{decl}>"))

    def handle_comment(self, text):
        self.stack[-1].children.append(Node("", raw=f"<!--{text}-->"))


class Catalog:
    def __init__(self, locale, *, english=None):
        self.locale = locale
        self.english = english
        path = CATALOGS / (locale + ".json")
        self.messages = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
        self.messages.update(INTERFACE[locale])
        self.seen = set()
        self.missing = set()

    def translate(self, source):
        message = key(source)
        if not translatable(message):
            return source
        self.seen.add(message)
        value = self.interface_phrase(message)
        if value is None:
            value = self.messages.get(message)
        if value is None:
            for suffix in (" · FFCrate", " →", " ↗"):
                if message.endswith(suffix) and (base := self.messages.get(message.removesuffix(suffix))):
                    value = base + suffix
                    break
        if value is None:
            source_locale = "ru" if CYRILLIC.search(message) else "en"
            if self.locale != source_locale:
                self.missing.add(message)
                if self.english:
                    return self.english.translate(source)
            return source
        first = source[:len(source) - len(source.lstrip())]
        last = source[len(source.rstrip()):]
        return first + value + last

    def interface_phrase(self, message):
        index = (INTERFACE_ORDER + RTL_ORDER).index(self.locale)
        if lesson := LESSON_LABEL.fullmatch(message):
            number, title = lesson.groups()
            return f"{self.numerals(number)}. {self.translate(title)}"
        if checkpoint := CHECKPOINT_LABEL.fullmatch(message):
            name, title = checkpoint.groups()
            return f"{name} — {self.translate(title)}"
        if count := FILTER_COUNT.fullmatch(message):
            return FILTER_FORMAT[index].format(*map(self.numerals, count.groups()))
        if count := SDK_COUNT.fullmatch(message):
            sdk, total, link = count.groups()
            return SDK_FORMAT[index].format(self.numerals(sdk), self.numerals(total), link)
        for pattern, formats in TEMPLATES:
            if match := pattern.fullmatch(message):
                return formats[index].format(self.translate(match[1]))
        return None

    def numerals(self, value):
        return value.translate(DIGITS_AR) if self.locale == "ar" else value

    def metadata(self, value):
        if isinstance(value, dict):
            return {key: self.metadata(item) for key, item in value.items()}
        if isinstance(value, list):
            return [self.metadata(item) for item in value]
        return self.markdown(value) if isinstance(value, str) and CYRILLIC.search(value) else value

    def code(self, text):
        if not CYRILLIC.search(text):
            return text
        if self.english:
            return self.english.code(text)

        def literal(match):
            value = match[0][1:-1]
            if not CYRILLIC.search(value):
                return match[0]
            translated = self.translate(value)
            return '"' + translated.replace('"', r'\"') + '"'

        result = RUST_LITERAL.sub(literal, text)
        if not CYRILLIC.search(result):
            return result
        prefix = re.match(r"\s*(?://[/!]?[ \t]*)?", result)[0]
        return prefix + self.translate(result[len(prefix):])

    def markdown(self, text):
        def inline(text):
            fragments = MARKDOWN_INLINE.split(text)
            template = "".join(fragment if not index % 2 else f"⟦{index // 2}⟧"
                               for index, fragment in enumerate(fragments))
            translation = self.translate(template)
            if translation != template and sorted(map(int, MARKER.findall(translation))) == list(range(len(fragments) // 2)):
                return MARKER.sub(lambda match: span(fragments[2 * int(match[1]) + 1]), translation)
            return "".join((span if index % 2 else self.translate)(part) for index, part in enumerate(fragments))

        def span(text):
            if link := MARKDOWN_LINK.fullmatch(text):
                return f"[{inline(link[1])}]({page_url(self.locale, link[2])})"
            if text.startswith("**"):
                return f"**{inline(text[2:-2])}**"
            if text.startswith("`"):
                return f"`{self.code(text[1:-1])}`"
            return text

        def line(text):
            if text.startswith("|"):
                return "|".join(inline(cell) for cell in text.split("|"))
            prefix = re.match(r"\s*(?:#{1,6} |[-*] |\d+\. |> )?", text)[0]
            if prefix.lstrip().startswith("#") and (anchor := MARKDOWN_ANCHOR.search(text)):
                return prefix + inline(text[len(prefix):anchor.start()]) + anchor[0]
            return prefix + inline(text[len(prefix):])

        fenced = False
        lines = []
        for source in text.split("\n"):
            if source.lstrip().startswith("```"):
                fenced = not fenced
                lines.append(source)
            else:
                lines.append(self.code(source) if fenced else line(source))
        return "\n".join(lines)

    def language_menu(self, page):
        label = self.translate("Язык")
        name = escape(NAMES[self.locale])
        links = []
        for tag, _, option, direction in LOCALES:
            current = ' aria-current="true"' if tag == self.locale else ""
            url = escape(page_url(tag, page), quote=True)
            name_label = escape(option, quote=True)
            links.append(f'<a href="{url}" lang="{tag}" dir="{direction.lower()}" '
                         f'hreflang="{tag}" aria-label="{name_label}"{current}><bdi>{escape(option)}</bdi></a>')
        return (f'<details class="language-picker" data-language-menu>'
                f'<summary aria-label="{escape(label, quote=True)} · {name}">'
                f'<span class="language-name"><bdi>{name}</bdi></span>'
                f'<span class="language-code" aria-hidden="true">{self.locale.split("-")[0].upper()}</span>'
                f'</summary><div class="language-options">{"".join(links)}</div></details>')

    def render(self, node, page="/", *, translate=True):
        if isinstance(node, str):
            return escape(self.translate(node) if translate else self.code(node), quote=False)
        if node.raw:
            return node.raw
        if not node.name:
            return "".join(self.render(child, page, translate=translate) for child in node.children)
        text_enabled = translate and node.name not in LITERAL and ("translate", "no") not in node.attributes
        attributes = dict(node.attributes)
        if node.name == "details" and "data-language-menu" in attributes:
            return self.language_menu(page)
        if node.name == "html":
            route = PREFIX[self.locale]
            attributes.update({
                "lang": self.locale,
                "dir": DIRECTION[self.locale],
                "data-docs-prefix": route,
                "data-search-index": f"/assets/search-{self.locale.lower()}.json",
            })
        if "href" in attributes and (node.name == "a" or attributes.get("type") == "text/markdown"):
            attributes["href"] = page_url(self.locale, attributes["href"])
        if node.name in {"code", "pre", "kbd", "samp"} or ("translate", "no") in node.attributes:
            attributes.setdefault("dir", "ltr")
        if node.name == "textarea" or (node.name == "input" and attributes.get("type") in {"text", "search"}):
            attributes.setdefault("dir", "auto")
        if node.name == "meta" and attributes.get("name") == "description":
            attributes["content"] = self.translate(attributes["content"])
        for name in LABEL_ATTRIBUTES.intersection(attributes):
            if attributes[name]:
                attributes[name] = self.translate(attributes[name])
        if node.name == "input" and attributes.get("type") == "text" and attributes.get("value"):
            attributes["value"] = self.translate(attributes["value"])
        if "data-preview-preset" in attributes:
            preset = json.loads(attributes["data-preview-preset"])
            if "label" in preset:
                preset["label"] = self.translate(preset["label"])
                attributes["data-preview-preset"] = json.dumps(preset, ensure_ascii=False)
        if attributes.get("data-search"):
            terms = (word for word in attributes["data-search"].split()
                     if self.locale == "ru" or not CYRILLIC.search(word))
            attributes["data-search"] = self.search_terms(node) + " " + " ".join(terms)
        start = "<" + node.name + "".join(
            f' {name}="{escape(value, quote=True)}"' if value is not None else " " + name
            for name, value in attributes.items()
        ) + ">"
        if node.name in VOID:
            return start
        if node.name in {"script", "style"}:
            body = "".join(child for child in node.children if isinstance(child, str))
        else:
            body = self.inner(node, page, text_enabled)
        if node.name == "head":
            for tag in (*NAMES, "x-default"):
                url = escape(page_url("en" if tag == "x-default" else tag, page), quote=True)
                body += f'\n<link rel="alternate" hreflang="{tag}" href="{url}">'
        if DIRECTION[self.locale] == "rtl" and (node.name == "a" or attributes.get("aria-hidden") == "true"):
            body = re.sub(r"[→←](?=\s*$)", lambda match: match[0].translate(LINK_ARROW), body)
        return f"{start}{body}</{node.name}>"

    def inner(self, node, page, enabled):
        parts = node.children
        if (enabled and node.name in COMPOSITE and any(isinstance(part, Node) for part in parts)
                and all(isinstance(part, str) or part.name in INLINE for part in parts)):
            inline = []
            text = []
            for part in parts:
                if isinstance(part, str):
                    text.append(part)
                else:
                    text.append(f"⟦{len(inline)}⟧")
                    inline.append(part)
            template = "".join(text)
            if translatable(template):
                localized = self.translate(template)
                slots = MARKER.split(localized)
                if sorted(map(int, slots[1::2])) == list(range(len(inline))) and localized != template:
                    return "".join(escape(part, quote=False) if index % 2 == 0
                                   else self.render(inline[int(part)], page)
                                   for index, part in enumerate(slots))
        return "".join(self.render(part, page, translate=enabled) for part in parts)

    def search_terms(self, node):
        def content(child):
            if isinstance(child, str):
                return self.translate(child).strip()
            if child.name in LITERAL:
                return ""
            if ("translate", "no") in child.attributes:
                return " ".join(self.code(item) for item in child.children if isinstance(item, str))
            return " ".join(content(item) for item in child.children).strip()
        return " ".join(content(node).split())

if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description="Extract documentation messages from a static build")
    parser.add_argument("site", type=Path)
    args = parser.parse_args()
    catalog = Catalog("en")
    for file in args.site.rglob("index.html"):
        suffix = file.parent.relative_to(args.site).as_posix()
        path = "/" if suffix == "." else f"/{suffix}/"
        if DOC_PATH.fullmatch(path):
            catalog.render(Document(file.read_text(encoding="utf-8")).root, path)
    index = args.site / "assets/search.json"
    if index.exists():
        for title, _, category, description, _ in json.loads(index.read_text(encoding="utf-8")):
            for text in (title, category, description):
                catalog.translate(text)
    print(json.dumps(sorted(catalog.seen), ensure_ascii=False, indent=2))
