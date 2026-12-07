"""Copyable snippets cut from the Rust functions used by the device previews."""

from dataclasses import dataclass
from pathlib import Path
import re
from textwrap import dedent, indent

from component_examples import add_imports, import_groups


SOURCE = Path(__file__).resolve().parents[2] / "tools/preview/src/library_examples"
PART = re.compile(r"^[ \t]*// docs:(\w+)\n(.*?)^[ \t]*// docs:end\s*$", re.MULTILINE | re.DOTALL)


@dataclass(frozen=True)
class Example:
    title: str
    instruction: str
    usage: str
    note: str = ""


EXAMPLES = {
    "core": Example("Completed task counter", "Choose `Complete task` a few times and change the device profile. The scene model keeps the count.",
                    "Записать изменение в Model"),
    "macros": Example("Switch checked classes", "Press the card. Its label and classes change together when the report becomes ready.",
                      "Применить динамический класс"),
    "layout": Example("Grid column widths", "Choose `Change column count`. Compare the fixed-width column and the space that the other columns share.",
                      "Разместить план в двух колонках"),
    "controls": Example("Project checklist", "Check a task. The example also shows mixed and disabled checkboxes.",
                        "Показать статус после выбора"),
    "theme": Example("Color roles across themes", "Choose `Switch panel theme`. The panel and status text look up their colors in the selected theme.",
                     "Переоформить акцентную карточку"),
    "layers": Example("Move a draft into a portal", "Type a note and choose `Move draft`. The input moves to the anchored layer with its text intact.",
                      "Переместить поле к якорю"),
    "table": Example("Project activity by date", "Switch between one day and three days. The table counts entries on both endpoints of the date range.",
                     "Показать число строк в фильтре"),
    "rich-document": Example("Preview a Markdown document", "Edit the Markdown. The preview below the field renders the updated document.",
                             "Получить обычный текст из Markdown"),
    "gestures": Example("Set a drag threshold", "Drag across the surface. The handler receives `PanMove` after a movement of 12 logical pixels.",
                        "Подключить обработчик PanMove"),
    "animation": Example("Reverse a width transition", "Choose `Expand / collapse` twice while the bar is moving. It reverses from its current width.",
                          "Анимировать размер по ключу"),
    "hooks": Example("Items and groups", "Choose `Add 40 items`. The state holds the item count, and `use_memo` recalculates how many groups of 40 it fills.",
                     "Собрать производную подпись"),
    "routing": Example("Keep a draft when going back", "Type a draft, open a record and go back. The draft stays with the list's stack entry.",
                       "Перейти на маршрут и вернуться"),
    "worklets": Example("Count items on a worker", "Start the count and change the device profile. The Web Worker sends progress and the final total to the scene.",
                        "Подписаться на результат worklet",
                        "В превью зарегистрирован браузерный обработчик программы 1. В нативном приложении обработчик регистрируется в хосте."),
    "desktop": Example("Preview a window specification", "Choose `Show window` and switch between the macOS and Windows profiles. The preview draws the requested window inside the scene.",
                        "Показать параметры WindowSpec",
                        "Canvas показывает параметры окна в слое сцены. Системные окна открывает нативное приложение."),
    "web": Example("Escape a heading in HTML", "Type `<`, `>` or `&`. `Dom::html` escapes those characters in the generated heading.",
                    "Получить HTML при вводе"),
    "devtools": Example("Inspect a text patch", "Choose `Update one node`. The preview shows the DOM patch for the changed text node.",
                         "Вывести значение и патч",
                         "Сценарий использует DOM-патчи и регистрирует debug value. Полный инспектор и профайлер доступны в debug Storybook."),
    "fast-refresh": Example("Keep text across a view change", "Type a draft, then choose `Switch view version`. The field changes its label and keeps the text under the same key.",
                             "Сохранить черновик при изменении вида",
                             "Переключатель моделирует замену вида. Наблюдение за Rust-файлами и загрузка модуля выполняются в нативной debug-сборке."),
    "icon-font": Example("Render a typed glyph", "Choose `Change glyph` to show another symbol from the same font with a different color role.",
                          "Добавить типизированную иконку к кнопке"),
    "ota": Example("Choose a release from two mirrors", "Choose `Compare versions`. The primary source is unavailable. The newest compatible fixture is 1.10.0.",
                   "Отобразить выбранную версию",
                   "В примере фиксированные версии. Проверка цифровой подписи и установка выполняются в нативной истории Updates."),
    "pack": Example("Compare package contents", "Choose `Next format` to see which files Portable, Online and Offline include.",
                    "Сравнить содержимое выпусков",
                    "В превью показан состав выпусков. Файлы собирает командный упаковщик."),
    "storybook": Example("Filter stories by host", "Switch between Web and Desktop. The window story appears in the desktop catalogue.",
                           "Отфильтровать истории по хосту"),
    "preview": Example("Measure a phone viewport", "Choose `Change orientation`. `Device::viewport` reports the new dimensions and safe-area insets.",
                         "Измерить рабочую область"),
}


def source_for(slug):
    return SOURCE / f"{slug.replace('-', '_')}.rs"


def snippets(slug):
    path = source_for(slug)
    parts = PART.findall(path.read_text(encoding="utf-8"))
    regions = {name: dedent(body).strip("\n") for name, body in parts}
    if len(parts) != 5 or set(regions) != {"imports", "state", "node", "jsx", "usage"}:
        raise ValueError(f"{path}: expected imports, state, node, jsx and usage regions")
    imports = import_groups(regions["imports"])
    prefix = "#[component]\nfn example(cx: &mut Scope<'_>) -> Node {\n"
    return tuple(add_imports(prefix + indent(f"{regions['state']}\n\n{regions[style]}", "    ") + "\n}", imports)
                 for style in ("node", "jsx", "usage"))
