"""Syntax colours for fenced examples in the offline documentation build."""

from functools import lru_cache
from html import escape
import re


ALIASES = {
    "bash": "Shell", "sh": "Shell", "shell": "Shell",
    "rs": "Rust", "rust": "Rust",
    "js": "JavaScript", "javascript": "JavaScript", "jsx": "JSX",
    "ts": "TypeScript", "typescript": "TypeScript", "tsx": "TSX",
    "dart": "Dart", "kotlin": "Kotlin", "kt": "Kotlin", "swift": "Swift",
    "java": "Java", "objc": "Objective-C", "objective-c": "Objective-C",
    "html": "HTML", "xml": "XML", "xaml": "XAML", "vue": "Vue",
    "svelte": "Svelte", "qml": "QML", "slint": "Slint",
    "css": "CSS", "json": "JSON", "toml": "TOML", "python": "Python", "py": "Python",
    "text": "Text", "txt": "Text",
}

CONTROL = "as break case continue default else false for if in is match null return switch throw true try while"
JS = ("async await class const delete export extends function get import instanceof let new of set "
      "static super this typeof undefined var void yield")
TS = "abstract any boolean declare enum implements infer interface keyof never number private protected public readonly string type unknown"
C_STYLE = "abstract boolean class const enum extends final implements import interface new private protected public static super this var void"
KEYWORDS = {
    "Rust": "async await const crate dyn enum extern fn impl let loop mod move mut pub ref self static struct super trait type unsafe use where",
    "Dart": "async await build class const dynamic enum export extends factory final import mixin new required set super throw var",
    "Kotlin": "actual class companion data enum expect fun import init internal object open override package private public suspend val var when",
    "Swift": "actor async await class enum extension func guard import init let nil private protocol public some struct var weak",
    "Java": C_STYLE,
    "Objective-C": C_STYLE + " id nil self BOOL YES NO",
    "Python": "and assert async await class def del elif except from global import lambda None nonlocal not or pass raise True False with yield",
    "Shell": "cd do done elif esac export fi function local then",
    "JSON": "true false null",
    "TOML": "true false",
}
SCRIPT = {"JavaScript", "TypeScript", "TSX", "JSX", "Vue", "Svelte", "QML", "Slint"}
MARKUP = {"HTML", "XML", "XAML", "Vue", "Svelte", "TSX", "JSX"}
PLAIN_MARKUP = {"HTML", "XML", "XAML"}
IDENTIFIER = r"[A-Za-z_$][\w$-]*"
NUMBER = r"(?<![\w$])(?:0[xX][\da-fA-F_]+|0[bB][01_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?)(?![\w$])"
DOUBLE = r'"(?:\\[^\n]|[^"\\\n])*"'
SINGLE = r"'(?:\\[^\n]|[^'\\\n])*'"


@lru_cache(maxsize=None)
def pattern(language):
    if language is None or language == "Text":
        return None

    comments = []
    if language in MARKUP:
        comments.append(r"<!--[\s\S]*?(?:-->|\Z)")
    if language in {"Python", "Shell", "TOML"}:
        comments.append(r"#.*")
    elif language not in PLAIN_MARKUP | {"JSON"}:
        comments.extend((r"//.*", r"/\*[\s\S]*?(?:\*/|\Z)"))

    strings = [DOUBLE]
    if language == "Rust":
        strings[:0] = [r'\b(?:br|r)(?P<raw_hash>\#*)"[^\0]*?"(?P=raw_hash)',
                       r"'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|[^\n]))'"]
    elif language != "JSON":
        strings.append(SINGLE)
    if language in {"Dart", "Kotlin", "Python", "Swift", "TOML"}:
        strings[:0] = ['"""[\\s\\S]*?"""', "'''[\\s\\S]*?'''"]
    if language in SCRIPT | {"Shell"}:
        strings.insert(0, r"`(?:\\[\s\S]|[^`\\])*`")

    special = {
        "Rust": r"#\[[^\]\n]+\]",
        "Shell": r"\$\{[^}\n]+\}|\$[A-Za-z_]\w*",
        "Objective-C": r"@[A-Za-z_]\w*",
        "Swift": r"@[A-Za-z_]\w*",
    }
    words = KEYWORDS.get(language, "")
    if language in SCRIPT:
        words = JS + " " + TS + " signal computed component property import let"
    if language not in PLAIN_MARKUP | {"CSS", "TOML", "JSON"}:
        words = CONTROL + " " + words
    keywords = []
    if marker := special.get(language):
        keywords.append(marker)
    if words:
        alternation = "|".join(sorted(set(words.split())))
        keywords.append(rf"\b(?:{alternation})\b")
    kinds = {"comment": comments, "string": strings, "keyword": keywords, "number": [NUMBER]}
    if language in MARKUP | {"Rust"}:
        tag = r"</?[A-Z][\w.:]*" if language == "Rust" else r"</?[A-Za-z][\w.:-]*"
        kinds["type"] = [rf"{tag}(?=[\s/>]|$)", r"\b[A-Z]\w*\b"]
        kinds["function"] = [rf"(?<![\w:-]){IDENTIFIER}(?=\s*=)"]
    else:
        kinds["type"] = [r"\b[A-Z][A-Za-z_0-9]*\b"]
        kinds["function"] = []
    kinds["function"].append(rf"\b{IDENTIFIER}(?=\s*[!(])")
    if language == "Shell":
        kinds["function"].append(r"^[ \t]*[/\w.-]+(?=\s|$)")
    return re.compile("|".join(f"(?P<{kind}>{'|'.join(values)})" for kind, values in kinds.items() if values), re.M)


def lines(code, language):
    """Return one escaped HTML fragment per source line, preserving every character."""
    lexer = pattern(ALIASES.get(language.lower()))
    if lexer is None:
        return [escape(line) for line in code.split("\n")]

    rendered = [""]

    def append(fragment, kind=None):
        for index, line in enumerate(fragment.split("\n")):
            if index:
                rendered.append("")
            if line:
                text = escape(line)
                rendered[-1] += f'<span class="code-{kind}">{text}</span>' if kind else text

    end = 0
    for token in lexer.finditer(code):
        append(code[end:token.start()])
        append(token[0], token.lastgroup)
        end = token.end()
    append(code[end:])
    return rendered
