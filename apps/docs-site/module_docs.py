"""Start commands, runnable examples and Rust API links for first-party modules."""

from dataclasses import dataclass
from pathlib import Path
from typing import Optional


@dataclass(frozen=True)
class Code:
    text: str
    file: str = "example.rs"
    language: str = "Rust"


@dataclass(frozen=True)
class Start:
    command: str
    result: str
    href: str = ""
    link: str = "Открыть пример"
    environment: str = "Из корня репозитория"


@dataclass(frozen=True)
class Example:
    slug: str
    title: str
    description: str
    code: Optional[Code] = None


@dataclass(frozen=True)
class Image:
    file: str
    description: str
    caption: str
    width: int
    height: int


@dataclass(frozen=True)
class Demo:
    title: str
    description: str
    story: str = ""
    href: str = ""
    link: str = "Открыть пример"
    resizable: bool = False
    image: Optional[Image] = None


@dataclass(frozen=True)
class Symbol:
    name: str
    target: str
    description: str


@dataclass(frozen=True)
class ApiGroup:
    slug: str
    title: str
    symbols: tuple[Symbol, ...]


@dataclass(frozen=True)
class ModuleDoc:
    start: Start
    examples: tuple[Example, ...]
    api: tuple[ApiGroup, ...]
    demo: tuple[Demo, ...] = ()
    configuration: tuple[Example, ...] = ()
    limits: tuple[str, ...] = ()
    status: str = ""


def group(slug, title, *symbols):
    return ApiGroup(slug, title, tuple(Symbol(*symbol) for symbol in symbols))


GALLERY = "cargo run --locked --offline -p ffcrate-gallery"
COUNTER = "cargo run --locked --offline -p ffcrate --example counter"
WEB = """./scripts/build-web-storybook.sh
./target/release/ffcrate-web-storybook serve target/storybook-web 127.0.0.1:4387"""

FULL_COUNTER = (Path(__file__).resolve().parents[2] / "examples/counter.rs").read_text(encoding="utf-8")
COUNTER_SOURCE = FULL_COUNTER.split("\n\nfn main()", 1)[0]


MODULE_DOCS = {
    "core": ModuleDoc(
        Start(COUNTER,
              "В открывшемся окне нажмите Increment. Значение меняется в сцене, и хост отображает новое дерево.",
              "/playground/counter/", "Открыть веб-счётчик", "macOS или Windows · из корня репозитория"),
        (
            Example("scene", "Передать действие в Scene",
                    "Кнопка отправляет действие 1, а сцена записывает счётчик в Model. Ключ 10 сохраняет экземпляр кнопки между обновлениями.",
                    Code('''use ffcrate::{Action, ActionKind, Model, Node, Scene, View, WindowCommand, view};

struct Counter;

impl Scene for Counter {
    fn view(&self, model: &Model, _: &View) -> Node {
        let label = format!("Счёт: {}", model.number("count"));
        view! {
            <Column padding={16.0}>
                <Button key={10} action={1} label={label}/>
            </Column>
        }
    }

    fn update(&self, model: &mut Model, action: &Action, _: &mut Vec<WindowCommand>) {
        if action.id == 1 && action.kind == ActionKind::Press {
            let count = model.number("count").saturating_add(1);
            model.set("count", count.to_string());
        }
    }
}''')),
        ),
        (
            group("scene", "Сцена и состояние",
                  ("Scene", "ffcrate/trait.Scene.html", "Строит дерево, применяет действия и получает события жизненного цикла."),
                  ("Model", "ffcrate/struct.Model.html", "Хранит значения и состояние смонтированных компонентов."),
                  ("View", "ffcrate/struct.View.html", "Определяет окно и маршрут, для которых строится дерево."),
                  ("Action", "ffcrate/struct.Action.html", "Доставляет тип события, ключ цели, значение и координаты.")),
            group("drawing", "Узлы и отрисовка",
                  ("Node", "ffcrate/struct.Node.html", "Узел текста, контейнера или интерактивного элемента."),
                  ("Ui", "ffcrate/struct.Ui.html", "Измеряет дерево, обрабатывает ввод и рисует через Canvas."),
                  ("Canvas", "ffcrate/trait.Canvas.html", "Контракт отрисовки, который реализует хост.")),
        ),
        demo=(Demo("Счётчик в двух хостах", "Нажмите Increment и Reset. Веб-версия использует то же состояние сцены.", story="counter"),),
        configuration=(Example("cargo", "Подключение ядра", "Укажите путь к checkout в Cargo.toml. Для браузера добавьте feature web. Для собственного хоста базовое дерево доступно без desktop.", Code('''[dependencies]
ffcrate = { path = "../ffcrate", default-features = false }''', "Cargo.toml", "TOML")),),
        limits=("При своих ключах выбирайте уникальные значения внутри окна. Ключ и идентификатор действия имеют разные назначения.",),
    ),
    "macros": ModuleDoc(
        Start(COUNTER, "Готовый пример из examples/counter.rs собирает JSX-подобную разметку и показывает живое состояние.",
              "/playground/counter/", "Попробовать счётчик", "macOS или Windows · из корня репозитория"),
        (
            Example("counter", "Разметка счётчика",
                    "Rust внутри фигурных скобок вычисляет подпись и действие. Макрос проверяет свойства и классы во время сборки.",
                    Code(COUNTER_SOURCE, "counter.rs")),
            Example("styles", "Условное оформление",
                    "Проверяемые наборы классов можно выбирать в Rust во время построения дерева.",
                    Code('''use ffcrate::{Node, classes, view};

fn status(ready: bool) -> Node {
    let style = if ready {
        classes!("p-3 bg-accent text-on-accent")
    } else {
        classes!("p-3 bg-control text-primary")
    };
    view! { <Text text="Project" class={style}/> }
}''')),
        ),
        (
            group("markup", "Разметка и стиль",
                  ("view!", "ffcrate/macro.view.html", "Собирает контейнеры, встроенные контролы и слои из типизированных JSX-тегов."),
                  ("classes!", "ffcrate/macro.classes.html", "Проверяет утилиты и возвращает набор правил.")),
            group("compilation", "Компоненты и маршруты",
                  ("component", "ffcrate_macros/attr.component.html", "Привязывает хуки к именам слотов и регистрирует имя для DevTools."),
                  ("file_routes!", "ffcrate/macro.file_routes.html", "Создаёт таблицу маршрутов из файлов на этапе сборки.")),
        ),
        demo=(Demo("Изменение состояния в разметке", "Откройте счётчик и сопоставьте надпись в окне с Rust-кодом ниже.", story="counter"),),
        limits=("Зависимость на макросы приходит через ffcrate. Свойства и классы проверяются при компиляции исходника.",),
    ),
    "layout": ModuleDoc(
        Start(GALLERY, "Откройте Layout и сравните фиксированные и гибкие треки. В Lists есть прокрутка и виртуализация.",
              "/playground/layout/", "Открыть Layout", "macOS или Windows · из корня репозитория"),
        (
            Example("grid", "Сетка со свободной колонкой",
                    "Первый трек занимает 140 логических пикселей. Второй получает остаток после отступов. Измените ширину в живом примере.",
                    Code('''use ffcrate::{Node, Track, view};

fn project() -> Node {
    view! {
        <Grid columns={[Track::Pixels(140.0), Track::Fr(1.0)]} gap={12.0}>
            <Text text="Project Atlas"/>
            <Text text="Research"/>
        </Grid>
    }
}''')),
            Example("scroll", "Прокрутить длинный список",
                    "FlashList рисует видимый диапазон. Передавайте стабильный ID записи в FlashItem и отдельный ключ самому списку.",
                    Code('''use ffcrate::{FlashItem, Node, view};

fn projects() -> Node {
    let items = (1..=1000).map(|id| FlashItem::new(id, format!("Project {id}"), "Ready"));
    view! { <FlashList key={30} height={260.0} items={items}/> }
}''')),
        ),
        (
            group("containers", "Контейнеры",
                  ("Node::row", "ffcrate/struct.Node.html#method.row", "Располагает дочерние узлы по горизонтали."),
                  ("Node::column", "ffcrate/struct.Node.html#method.column", "Располагает дочерние узлы по вертикали."),
                  ("Node::grid", "ffcrate/struct.Node.html#method.grid", "Создаёт сетку с фиксированными и долевыми треками."),
                  ("Node::stack", "ffcrate/struct.Node.html#method.stack", "Накладывает дочерние элементы по порядку.")),
            group("lists", "Прокрутка и списки",
                  ("Node::scroll_view", "ffcrate/struct.Node.html#method.scroll_view", "Прокручивает дочернее дерево в ограниченной области."),
                  ("Node::flash_list", "ffcrate/struct.Node.html#method.flash_list", "Виртуализирует строки FlashItem."),
                  ("Node::virtual_rows", "ffcrate/struct.Node.html#method.virtual_rows", "Виртуализирует собственные узлы с заданной высотой строк."),
                  ("StickySidebar", "ffcrate/struct.StickySidebar.html", "Удерживает длинную панель в видимой части её контейнера.")),
            group("types", "Типы",
                  ("Track", "ffcrate/enum.Track.html", "Задаёт трек в логических пикселях или долях свободного места."),
                  ("Align", "ffcrate/enum.Align.html", "Выбирает выравнивание по поперечной оси."),
                  ("FlashItem", "ffcrate/struct.FlashItem.html", "Хранит ID, текст и дополнительную подпись строки.")),
        ),
        demo=(
            Demo("Гибкая сетка", "Уменьшите ширину. Фиксированный трек сохраняет размер, гибкий подстраивается.", story="layout", resizable=True),
            Demo("Виртуализация", "Прокрутите список и нажмите строку. История показывает ID выбранного элемента.", href="/playground/lists/", link="Открыть Lists"),
            Demo("Закреплённая панель", "Прокрутите журнал вниз и вверх. Фильтры остаются в пределах своей дорожки.", href="/playground/sticky-sidebar/", link="Открыть Sticky sidebar"),
        ),
        limits=("Задавайте ключ прокручиваемому узлу и ограничивайте его высоту. Для собственных виртуальных строк выбранная высота должна совпадать с их раскладкой.",),
    ),
    "controls": ModuleDoc(
        Start(GALLERY, "Откройте Controls, измените значение поля и нажмите Advance. Select показывает поиск и множественный выбор.",
              "/components/button/", "Настроить Button", "macOS или Windows · из корня репозитория"),
        (
            Example("field", "Собрать поле и кнопку",
                    "Передавайте текущее значение из модели. ActionKind::Change обновляет его, action 42 получает нажатие кнопки.",
                    Code('''use ffcrate::{ButtonVariant, Node, view};

fn form(note: &str, saving: bool) -> Node {
    view! {
        <Column gap={10.0}>
            <Field key={10} action={41} label="Примечание" value={note} required/>
            <Button key={11} action={42} label="Сохранить"
                    variant={ButtonVariant::Primary} loading={saving} touch_target/>
        </Column>
    }
}''')),
            Example("select", "Задать варианты поиска",
                    "Передайте контроллер и состояние в тег Select. В обработчике вызывайте Select::update и сохраняйте состояние окна.",
                    Code('''use ffcrate::{Node, Select, SelectOption, SelectState, view};

fn project_picker(state: &SelectState) -> Node {
    let options = [SelectOption::new(1, "Project Atlas").keywords("research")];
    let picker = Select::new(20, 43, "Projects", &options)
        .multiple(true)
        .searchable(true);
    view! { <Select control={picker} state={state}/> }
}''')),
        ),
        (
            group("actions", "Кнопки и состояния",
                  ("Button", "ffcrate/struct.Button.html", "Размер, вариант, доступность, загрузка и сенсорная зона."),
                  ("ButtonGroup", "ffcrate/struct.ButtonGroup.html", "Группа кнопок с независимыми действиями."),
                  ("Progress", "ffcrate/struct.Progress.html", "Измеряемая шкала или индикатор ожидания.")),
            group("fields", "Поля и выбор",
                  ("Field", "ffcrate/struct.Field.html", "Поле с подписью, подсказкой, типом ввода и ошибкой."),
                  ("Select", "ffcrate/struct.Select.html", "Одиночный или множественный выбор, поиск и собственное оформление."),
                  ("SelectState", "ffcrate/struct.SelectState.html", "Выбор, запрос и открытие меню."),
                  ("Checkbox", "ffcrate/struct.Checkbox.html", "Флажок с обычным и смешанным состоянием."),
                  ("RadioGroup", "ffcrate/struct.RadioGroup.html", "Взаимоисключающий выбор с клавиатурной навигацией."),
                  ("Switch", "ffcrate/struct.Switch.html", "Двухпозиционный переключатель.")),
        ),
        demo=(
            Demo("Progress and validation", "Choose `Advance` to update the progress bar. Enter a negative number in `Items completed` to show the field error.", story="controls"),
            Demo("Кастомизация выбора", "Смените настройки поиска и множественного выбора рядом с самим компонентом.", href="/components/select/", link="Настроить Select"),
        ),
        limits=("Описание ошибки Field показывает состояние, заданное приложением. Проверку и правила сохранения выполняет ваша сцена.",),
    ),
    "theme": ModuleDoc(
        Start(GALLERY, "В Semantic tokens сравните каждую роль в светлой и тёмной теме. Colors показывает фиксированные шкалы.",
              "/playground/semantic-tokens/", "Открыть палитру", "macOS или Windows · из корня репозитория"),
        (
            Example("roles", "Семантический цвет",
                    "Роли фона и текста разрешаются по текущей теме. Покажите готовое предупреждение, сменив Theme в корне дерева.",
                    Code('''use ffcrate::{ColorRole, Node, Theme, view};

fn panel(theme: Theme) -> Node {
    view! {
        <Column theme={theme} padding={12.0} background_role={ColorRole::Surface}>
            <Text text="Готово" color_role={ColorRole::Positive}/>
        </Column>
    }
}''')),
            Example("utility", "Утилиты по состояниям",
                    "Один тег может задавать типизированные свойства и классы с условиями.",
                    Code('''use ffcrate::{Node, view};

fn link() -> Node {
    view! {
        <Pressable key={9} action={10} class="p-3 bg-control hover:bg-control-hover rounded-lg">
            <Text text="Открыть" class="text-primary"/>
        </Pressable>
    }
}''')),
        ),
        (
            group("theme", "Цвет и тема",
                  ("Theme", "ffcrate/enum.Theme.html", "Светлая и тёмная схема."),
                  ("ColorRole::resolve", "ffcrate/enum.ColorRole.html#method.resolve", "Выбирает цвет семантической роли в заданной теме."),
                  ("Hue", "ffcrate/enum.Hue.html", "Фиксированные шкалы для графиков и визуализации.")),
            group("style", "Классы и стили",
                  ("classes!", "ffcrate/macro.classes.html", "Проверка утилит на этапе сборки."),
                  ("StyleRule", "ffcrate/struct.StyleRule.html", "Значение свойства с условием применения."),
                  ("Node::theme", "ffcrate/struct.Node.html#method.theme", "Назначает тему поддереву.")),
        ),
        demo=(Demo("Роли в двух темах", "Сравните, какие оттенки одной шкалы использует роль в разных темах.", story="semantic-tokens", resizable=True),),
        limits=("Для статуса интерфейса используйте ColorRole. Для фиксированной шкалы данных берите оттенок из Hue.",),
    ),
    "layers": ModuleDoc(
        Start(GALLERY, "В Layers наберите черновик, нажмите Move editor и проверьте, что текст и счётчик сохранились.",
              "/playground/layers/", "Открыть Layers", "macOS или Windows · из корня репозитория"),
        (
            Example("portal", "Перенести редактор в слой",
                    "Передавайте один GlobalId при обоих размещениях. Ключ самого редактора остаётся стабильным.",
                    Code('''use ffcrate::{GlobalId, Layer, Node, Placement, view};

fn note(floating: bool) -> Node {
    let layer = floating.then(|| Layer::anchored(5, Placement::Below));
    view! {
        <Portal id={GlobalId::new(40)} layer={layer}>
            <Input key={20} action={21} placeholder="Черновик"/>
        </Portal>
    }
}''')),
            Example("dialog", "Вернуть фокус после закрытия",
                    "Показывайте Dialog в ответ на действие кнопки. Снимайте его по действию 23, которое приходит при закрытии.",
                    Code('''use ffcrate::{GlobalId, Node, view};

fn confirm() -> Node {
    view! {
        <Dialog id={GlobalId::new(41)} title="Review task" on_dismiss={23}>
            <Text text="Проверьте черновик."/>
        </Dialog>
    }
}''')),
        ),
        (
            group("layers", "Оверлеи",
                  ("Dialog", "ffcrate/struct.Dialog.html", "Модальный слой с ограничением фокуса."),
                  ("Popup", "ffcrate/struct.Popup.html", "Всплывающий слой рядом с якорем."),
                  ("Popover", "ffcrate/struct.Popover.html", "Привязанная панель с заголовком."),
                  ("Tooltip", "ffcrate/struct.Tooltip.html", "Подсказка при фокусе или наведении.")),
            group("identity", "Перенос и размещение",
                  ("Portal", "ffcrate/struct.Portal.html", "Монтирует узел в дереве или в отдельном слое."),
                  ("GlobalId", "ffcrate/struct.GlobalId.html", "Идентичность компонента между родителями одного окна."),
                  ("Placement", "ffcrate/enum.Placement.html", "Предпочтительное положение панели относительно якоря."),
                  ("Scope::render_retained", "ffcrate/hooks/struct.Scope.html#method.render_retained", "Сохраняет вычисленный вид при подходящих входах.")),
        ),
        demo=(Demo("Перенос живого редактора", "Сохраните заметку при циклической смене размещения. Escape закрывает диалог или плавающий слой.", story="layers"),),
        limits=("Один GlobalId соответствует одному активному экземпляру в окне. При переносе сохраняйте тип узла и явные ключи.",),
    ),
    "table": ModuleDoc(
        Start(GALLERY, "Set a date range and sort a column in Activity table. The row count follows the filter.",
              "/playground/table/", "Открыть таблицу", "macOS или Windows · из корня репозитория"),
        (
            Example("period", "Filter activity by date",
                    "Границы периода включаются. Стабильный ID строки приходит в Action::item и остаётся тем же после сортировки.",
                    Code('''use ffcrate::{Node, Track, view};
use ffcrate_table::{Column, Date, DateRange, Table};

struct Entry {
    id: u64,
    date: Date,
    tasks: u32,
}

fn activity(rows: &[Entry], range: DateRange) -> Node {
    let columns = [Column::new("tasks", "Tasks", Track::Fr(1.0), |entry: &Entry| {
        view! { <Text text={entry.tasks.to_string()}/> }
    })];
    view! {
        <Table key={80} label="Activity" columns={&columns} rows={rows}
               row_id={|entry| entry.id} period={(range, |entry| entry.date)}/>
    }
}''')),
        ),
        (
            group("data", "Столбцы и таблица",
                  ("Column", "ffcrate_table/struct.Column.html", "Описывает ячейку, ширину и, при необходимости, компаратор."),
                  ("Table::period", "ffcrate_table/struct.Table.html#method.period", "Исключает строки за календарными пределами."),
                  ("Table::selection", "ffcrate_table/struct.Table.html#method.selection", "Подключает выбор по сохранённому набору ID."),
                  ("Sort::toggle", "ffcrate_table/struct.Sort.html#method.toggle", "Переключает направление выбранной колонки.")),
            group("dates", "Календарные значения",
                  ("Date", "ffcrate_table/struct.Date.html", "Календарная дата с проверкой допустимости."),
                  ("DateRange::parse", "ffcrate_table/struct.DateRange.html#method.parse", "Читает две границы в формате ГГГГ-ММ-ДД."),
                  ("RangeError", "ffcrate_table/enum.RangeError.html", "Ошибки разбора и порядка границ.")),
        ),
        demo=(Demo("Фильтр смен и сортировка", "Оставьте одну границу пустой или выберите несколько строк после сортировки.", story="table"),),
        configuration=(Example("dependency", "Локальная зависимость", "Укажите путь к пакету table в checkout FFCrate.", Code('''[dependencies]
ffcrate-table = { path = "../ffcrate/crates/components/table" }''', "Cargo.toml", "TOML")),),
        limits=("Сортировку и выбранные ID хранит приложение. При фильтрации выбирайте, нужно ли сохранять выбор скрытых строк.",),
    ),
    "rich-document": ModuleDoc(
        Start(GALLERY, "Откройте Rich text для редактирования форматирования и Markdown для импорта и экспорта.",
              "/components/markdown/", "Попробовать Markdown", "macOS или Windows · из корня репозитория"),
        (
            Example("parse", "Преобразовать Markdown",
                    "Импортируйте черновик в документ. Экспорт возвращает поддерживаемые структуры Markdown, а plain_text даёт текст для поиска.",
                    Code(r'''use ffcrate::RichDocument;

fn export_note() -> (String, String) {
    let doc = RichDocument::from_markdown("# Project Atlas\n\n**Ready** for review.");
    (doc.to_markdown(), doc.plain_text())
}''')),
            Example("editor", "Открыть документ в редакторе",
                    "Подключите RichDocument к узлу с постоянным ключом. Сцена получает изменения документа через Action::rich.",
                    Code('''use ffcrate::{Node, RichDocument, view};

fn editor(document: RichDocument) -> Node {
    view! { <TextArea key={70} action={71} document={document}/> }
}''')),
        ),
        (
            group("document", "Документ и Markdown",
                  ("RichDocument", "ffcrate/struct.RichDocument.html", "Последовательность форматированных фрагментов и inline-элементов."),
                  ("RichDocument::from_markdown", "ffcrate/struct.RichDocument.html#method.from_markdown", "Создаёт документ из поддерживаемого Markdown."),
                  ("RichDocument::to_markdown", "ffcrate/struct.RichDocument.html#method.to_markdown", "Преобразует документ обратно в Markdown."),
                  ("TextStyle", "ffcrate/struct.TextStyle.html", "Начертание, цвет и размер фрагмента.")),
            group("editing", "Редактирование и вложения",
                  ("RichCommand", "ffcrate/enum.RichCommand.html", "Операции над выделением, форматированием и историей."),
                  ("InlineImage", "ffcrate/struct.InlineImage.html", "Встроенное изображение с размером, обрезкой и fit."),
                  ("ImageCrop", "ffcrate/struct.ImageCrop.html", "Прямоугольник обрезки в долях исходного изображения.")),
        ),
        demo=(
            Demo("Markdown в Canvas", "Отредактируйте исходный текст и сравните его с форматированным результатом.", href="/components/markdown/", link="Открыть редактор Markdown"),
            Demo("Форматирование выделения", "Попробуйте редактируемое поле с RichDocument в Canvas. Панель вставки и обрезки изображений доступна в нативной истории Rich text.", href="/components/rich-editor/", link="Открыть RichDocument"),
        ),
        limits=("Семантический DOM-хост публикует текстовую проекцию. Превью редактирования использует Canvas. Произвольное оформление и встроенные виджеты имеют ограничения при экспорте в Markdown.",),
    ),
    "gestures": ModuleDoc(
        Start(GALLERY, "Откройте Gestures. Проверьте жесты на области указателя и ограничения горизонтального перемещения.",
              "/playground/gestures/", "Открыть Gestures", "macOS или Windows · из корня репозитория"),
        (
            Example("pan", "Ограничить горизонтальный жест",
                    "Разрешите только одиночный указатель и отклоняйте движение, когда вертикальное смещение выходит за пределы диапазона.",
                    Code('''use ffcrate::{Gesture, GestureConfig, GesturePhase, GestureRange, Node, view};

fn scrubber() -> Node {
    let config = GestureConfig {
        max_pointers: 1,
        pan_distance: 12.0,
        pan_failure_y: Some(GestureRange::new(-12.0, 12.0)),
        ..GestureConfig::default()
    };
    view! {
        <GestureDetector key={31} gesture_config={config}
                         on_gesture={(Gesture::PAN, GesturePhase::Changed, 90)}
                         on_gesture={(Gesture::PAN, GesturePhase::Ended, 91)}>
            <Text text="Потяните по горизонтали"/>
        </GestureDetector>
    }
}''')),
            Example("pointer", "Построить свой распознаватель",
                    "Повесьте on_pointer и обрабатывайте PointerPhase в сцене. История Gestures показывает L-образный жест на таком потоке.",
                    Code('''use ffcrate::{Node, view};

fn custom_area() -> Node {
    view! { <GestureDetector key={32} on_pointer={92} height={120.0}/> }
}''')),
        ),
        (
            group("recognizers", "Распознаватели",
                  ("Gesture", "ffcrate/struct.Gesture.html", "Нажатия, pan, pinch, поворот, быстрый свайп и наведение."),
                  ("GestureDetector", "ffcrate/struct.GestureDetector.html", "Распознаёт жесты из событий указателя."),
                  ("GestureConfig", "ffcrate/struct.GestureConfig.html", "Ограничения активации, скорости, направления и числа указателей."),
                  ("GestureComposition", "ffcrate/enum.GestureComposition.html", "Одновременное или конкурирующее распознавание.")),
            group("events", "Фазы и события",
                  ("GestureEvent", "ffcrate/struct.GestureEvent.html", "Перемещение, скорость, масштаб, угол и фаза."),
                  ("Node::on_gesture", "ffcrate/struct.Node.html#method.on_gesture", "Отдельное действие для выбранного жеста и фазы."),
                  ("Node::on_pointer", "ffcrate/struct.Node.html#method.on_pointer", "Подписка на сырой поток указателя.")),
        ),
        demo=(Demo("Распознавание указателя", "Перетащите указатель по площадке. Попробуйте вертикальное и горизонтальное движение, затем удержание.", story="gestures"),),
        limits=("Для проверки мультикасания используйте сенсорное устройство. При конфликте pan и прокрутки настройте ограничения осей.",),
    ),
    "animation": ModuleDoc(
        Start(GALLERY, "В Controls нажмите Advance и включите Loading effect. В нативном Storybook также анимируется ширина левой панели.",
              "/playground/controls/", "Проверить переходы", "macOS или Windows · из корня репозитория"),
        (
            Example("transition", "Изменить ширину панели",
                    "При следующем изменении открытости хост интерполирует ширину узла с ключом 15. Повторное действие меняет направление от текущего значения.",
                    Code('''use ffcrate::{Animate, ColorRole, Easing, Node, Transition, view};

fn panel(open: bool) -> Node {
    let resize = Transition::new(Animate::Width, 240).easing(Easing::EaseInOut);
    view! {
        <Column key={15} width={if open { 220.0 } else { 0.0 }}
                background_role={ColorRole::Surface} transition={resize}/>
    }
}''')),
        ),
        (
            group("transitions", "Переходы",
                  ("Transition::new", "ffcrate/struct.Transition.html#method.new", "Задаёт свойство и длительность в миллисекундах."),
                  ("Animate", "ffcrate/enum.Animate.html", "Доступные анимируемые свойства."),
                  ("Easing", "ffcrate/enum.Easing.html", "Форма кривой интерполяции."),
                  ("Node::transition", "ffcrate/struct.Node.html#method.transition", "Подключает переход к узлу.")),
            group("motion", "Интерактивный отклик",
                  ("Node::ripple", "ffcrate/struct.Node.html#method.ripple", "Добавляет визуальный отклик на нажатие."),
                  ("Progress::loading", "ffcrate/struct.Progress.html#method.loading", "Включает эффект ожидания."),
                  ("Ui::set_reduced_motion", "ffcrate/struct.Ui.html#method.set_reduced_motion", "Сообщает нативному рендереру о предпочтении движения.")),
        ),
        demo=(Demo("Переходы и загрузка", "Нажмите Advance несколько раз. Включите Loading effect, чтобы увидеть индикатор ожидания и скелетон.", story="controls"),),
        limits=("Интерполяция применяется, когда один и тот же узел получает новое значение свойства. Нативный Canvas и DOM учитывают предпочтение уменьшенного движения.",),
    ),
    "hooks": ModuleDoc(
        Start(COUNTER, "Нажмите Increment в счётчике. В истории Hooks можно также проверить контекст, императивные ссылки и внешнее хранилище.",
              "/playground/hooks/", "Открыть Hooks", "macOS или Windows · из корня репозитория"),
        (
            Example("counter", "Состояние и производное значение",
                    "Внутри #[component] используйте короткие формы. use_state хранит счётчик под именем переменной, use_derived вычисляет следующее значение, on_press связывает нажатие с обновлением состояния.",
                    Code(COUNTER_SOURCE, "counter.rs")),
            Example("effect", "Измерить жизненный цикл",
                    "После монтирования effect получает разрешение выполнить побочное действие. При смене зависимости или размонтировании выполняется функция очистки.",
                    Code('''use ffcrate::{Node, component, hooks::Scope, view};

#[component]
fn view(cx: &mut Scope<'_>) -> Node {
    use_effect((), |_| {
        println!("Экран открыт");
        Some(Box::new(|| println!("Экран закрыт")))
    });
    view! { <Text text="Экран"/> }
}''')),
        ),
        (
            group("state", "Состояние и вычисления",
                  ("use_state", "ffcrate/hooks/struct.Scope.html#method.use_state", "Хранит состояние под ключом экземпляра."),
                  ("use_derived", "ffcrate/hooks/struct.Scope.html#method.use_derived", "Вычисляет значение при построении представления."),
                  ("use_memo", "ffcrate/hooks/struct.Scope.html#method.use_memo", "Кеширует результат до смены зависимостей.")),
            group("lifecycle", "Эффекты и диагностика",
                  ("use_effect", "ffcrate/hooks/struct.Scope.html#method.use_effect", "Регистрирует действие после commit и очистку."),
                  ("use_debug_value", "ffcrate/hooks/struct.Scope.html#method.use_debug_value", "Показывает отладочное значение в инспекторе.")),
            group("refs", "Ссылки на значения и элементы",
                  ("use_ref", "ffcrate/hooks/struct.Scope.html#method.use_ref", "Хранит изменяемое значение с постоянным адресом."),
                  ("use_element_ref", "ffcrate/hooks/struct.Scope.html#method.use_element_ref", "Даёт ссылку на элемент. Короткая форма берёт ключ из имени переменной."),
                  ("use_imperative_ref", "ffcrate/hooks/struct.Scope.html#method.use_imperative_ref", "Создаёт типизированную ссылку на команды дочернего компонента."),
                  ("use_imperative_handle", "ffcrate/hooks/struct.Scope.html#method.use_imperative_handle", "Публикует команды через ссылку после монтирования.")),
            group("shared", "Контекст и внешнее состояние",
                  ("use_context", "ffcrate/hooks/struct.Scope.html#method.use_context", "Считывает значение ближайшего поставщика контекста."),
                  ("provide_context", "ffcrate/hooks/struct.Scope.html#method.provide_context", "Задаёт значение для дочернего дерева."),
                  ("use_sync_external_store", "ffcrate/hooks/struct.Scope.html#method.use_sync_external_store", "Читает снимок хранилища и подписывается на изменения.")),
            group("background", "Фоновые потоки",
                  ("use_worklet", "ffcrate/hooks/struct.Scope.html#method.use_worklet", "Привязывает зарегистрированную программу к экземпляру."),
                  ("on_worklet", "ffcrate/hooks/struct.Scope.html#method.on_worklet", "Принимает прогресс и результат задачи.")),
        ),
        demo=(Demo("Контекст и ссылки", "Сравните вложенные контексты, отправьте событие внешнего хранилища и сфокусируйте поле из родителя.", story="hooks"),),
        limits=("Эффекты требуют хоста, который вызывает commit. При рендере серверного HTML побочные эффекты не запускаются.",),
    ),
    "routing": ModuleDoc(
        Start(GALLERY, "В File layouts введите черновик, прокрутите журналы и переключитесь между Summary и Details.",
              "/playground/file-layouts/reports/", "Открыть вложенные макеты", "macOS или Windows · из корня репозитория"),
        (
            Example("file-layout", "Разместить дочерние страницы в общей оболочке",
                    "Положите _layout.rs в каталог страниц. В Scene::view вызовите matched.render_layouts с текущей страницей, а обработчики оболочки вызывайте через matched.dispatch_layouts.",
                    Code('''use ffcrate::{Node, hooks::Scope, routing::LayoutMatch, view};

pub(super) fn layout(cx: &mut Scope<'_>, _route: LayoutMatch<'_>, slot: Node) -> Node {
    let entries: Vec<_> = (1..=20)
        .map(|row| view! { <Text text={format!("Запись {row:02}")} /> })
        .collect();
    view! {
        <View class="gap-2">
            <ScrollView key={cx.action("layout-log")} height={100.0}>{entries}</ScrollView>
            {slot}
        </View>
    }
}''')),
            Example("stack", "Открыть отдельный экземпляр экрана",
                    "В обработчике загрузите стек из модели и добавьте запись. При возврате сохраняются оставшиеся записи со своими ключами.",
                    Code('''use ffcrate::{Model, NavigationStack};

fn open_order(model: &mut Model, window: u64) {
    let mut stack = NavigationStack::load(model, window, "orders", "/orders/");
    stack.push(model, "/orders/1042/");
    stack.current().set(model, "draft", "Проверка");
}''')),
            Example("links", "Допустить deep link приложения",
                    "Передайте собственную схему и ожидаемый хост. Обработчик получает маршрут из ссылки, прошедшей проверку.",
                    Code('''use ffcrate::DeepLinks;

fn order_links() -> DeepLinks {
    DeepLinks::new("local.factory.orders", "app", 40).expect("valid scheme")
}''')),
        ),
        (
            group("routes", "Файловые маршруты",
                  ("file_routes!", "ffcrate/macro.file_routes.html", "Формирует маршруты на этапе сборки."),
                  ("recognize", "ffcrate/routing/fn.recognize.html", "Находит маршрут и его динамические параметры."),
                  ("Match::render_layouts", "ffcrate/routing/struct.Match.html#method.render_layouts", "Вставляет страницу во вложенные Slot."),
                  ("Match::dispatch_layouts", "ffcrate/routing/struct.Match.html#method.dispatch_layouts", "Передаёт действие обработчикам активной оболочки.")),
            group("navigation", "Стек и переходы",
                  ("NavigationStack", "ffcrate/struct.NavigationStack.html", "Хранит последовательность экземпляров экранов в модели."),
                  ("NavigationStack::render", "ffcrate/struct.NavigationStack.html#method.render", "Связывает представление с текущей записью стека."),
                  ("Screen::key", "ffcrate/struct.Screen.html#method.key", "Выводит ключ узла из идентичности конкретного экрана."),
                  ("DeepLinks", "ffcrate/struct.DeepLinks.html", "Разбор ссылки и проверка регистрации приложения.")),
        ),
        demo=(
            Demo("Состояние вложенных оболочек", "Измените Workspace draft, нажмите Reviews и прокрутите журналы. Переключите Summary и Details.", story="file-layouts/reports"),
            Demo("Черновик при возврате", "Заполните Handoff note, откройте детали и вернитесь. В нижней части истории есть отдельные экземпляры экранов.", story="navigation"),
        ),
        limits=("В браузере переходы работают в истории страницы. Для возврата из браузера в нативное приложение зарегистрируйте свою URL-схему в пакете ОС.",),
    ),
    "worklets": ModuleDoc(
        Start(GALLERY, "В Thread load запустите два потока. Переключайте элементы UI, пока в сцену приходит прогресс.",
              "/playground/thread-load/", "Открыть нагрузку потоков", "macOS или Windows · из корня репозитория"),
        (
            Example("job", "Запустить зарегистрированную программу",
                    "Сначала зарегистрируйте обработчик с тем же ID в хосте. Компонент создаёт именованный поток, передаёт параметры и показывает поступившее значение.",
                    Code('''use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

#[component]
fn task(cx: &mut Scope<'_>) -> Node {
    let worklet = use_worklet(7);
    let progress = use_state(String::new);
    let spawn = on_press(|event| worklet.spawn(event));
    let run = on_press(|event| worklet.run(event, "12"));

    cx.on_worklet(&worklet, |event| {
        if event.action.kind == ActionKind::WorkletProgress {
            progress.set(event, event.action.value.clone());
        }
    });

    view! {
        <Column>
            <Button key={spawn} action={spawn} label="Создать поток"/>
            <Button key={run} action={run} label="Запустить"/>
            <Text text={progress.get().as_str()}/>
        </Column>
    }
}''')),
        ),
        (
            group("client", "Со стороны сцены",
                  ("Scope::use_worklet", "ffcrate/hooks/struct.Scope.html#method.use_worklet", "Привязывает именованный поток к экземпляру компонента."),
                  ("Worklet", "ffcrate/hooks/struct.Worklet.html", "Посылает команды запуска, отмены и остановки."),
                  ("WorkletCommand", "ffcrate/enum.WorkletCommand.html", "Протокол команд между сценой и хостом."),
                  ("Scope::on_worklet", "ffcrate/hooks/struct.Scope.html#method.on_worklet", "Обрабатывает события хоста в контексте компонента.")),
            group("host", "Хост и фоновые задачи",
                  ("Application::worklet", "ffcrate/desktop/struct.Application.html#method.worklet", "Регистрирует обработчик с ID программы."),
                  ("WorkletContext", "ffcrate/desktop/struct.WorkletContext.html", "Передаёт прогресс и предоставляет сигнал отмены."),
                  ("Worker", "ffcrate/desktop/struct.Worker.html", "Настраивает периодическую фоновую работу хоста.")),
        ),
        demo=(Demo("Два потока под нагрузкой", "Запустите вычисления и сравните прогресс потоков с откликом интерфейса.", story="thread-load"),),
        limits=("Работа в хосте кооперативная. Обработчик должен проверять сигнал отмены и завершаться между порциями. Веб-история запускает свои программы в Web Workers.",),
    ),
    "desktop": ModuleDoc(
        Start(GALLERY, "В Desktop откройте второе окно, проверьте контекстное меню и полноэкранный режим.",
              "/guides/start/", "Установка toolchain", "macOS или Windows · из корня репозитория"),
        (
            Example("window", "Открыть дополнительное окно",
                    "Добавьте команду при обработке нажатия. Новый View получает собственный route, фокус и состояние окна.",
                    Code('''use ffcrate::{WindowCommand, WindowSpec};

fn open_inspector(commands: &mut Vec<WindowCommand>) {
    let window = WindowSpec::new("Инспектор", "inspector", 620, 430)
        .custom_chrome(true);
    commands.push(WindowCommand::Open(window));
}''')),
            Example("tray", "Продолжить работу после закрытия окна",
                    "В нативном Storybook включите Menu bar extra. На macOS панель открывается в строке меню, на Windows в трее. Worker принадлежит хосту приложения."),
        ),
        (
            group("window", "Хост и окна",
                  ("Application", "ffcrate/desktop/struct.Application.html", "Запускает и обслуживает нативные окна и команды."),
                  ("WindowSpec", "ffcrate/struct.WindowSpec.html", "Задаёт маршрут, размеры и оформление окна."),
                  ("WindowCommand", "ffcrate/enum.WindowCommand.html", "Системные команды приложения и окна."),
                  ("WindowControl", "ffcrate/enum.WindowControl.html", "Действие кнопки системного оформления.")),
            group("system", "Системные службы",
                  ("MenuBarExtra", "ffcrate/desktop/struct.MenuBarExtra.html", "Статус-элемент и всплывающая панель."),
                  ("Worker", "ffcrate/desktop/struct.Worker.html", "Фоновая периодическая работа."),
                  ("FileDialog", "ffcrate/struct.FileDialog.html", "Параметры системного выбора файла.")),
        ),
        demo=(
            Demo("Нативный хост", "В истории Desktop откройте второе окно и системную панель. Быстрый старт запускает эту историю на установленной ОС."),
            Demo("Профили окна", "Сравните геометрию и рабочую область macOS и Windows в Canvas.", href="/preview/", link="Открыть Canvas-превью"),
        ),
        configuration=(Example("cargo", "Параметры сборки", "Feature desktop входит в настройки по умолчанию. На macOS требуются Xcode Command Line Tools, на Windows совместимые линкер и SDK."),),
        limits=("Команды AppKit и Win32 исполняет нативный хост. Геометрию и оформление Scene можно заранее посмотреть в Canvas-превью.",),
    ),
    "web": ModuleDoc(
        Start(WEB,
              "Откройте /counter/ на localhost:4387. Страница отдаёт HTML и подключает Rust/Wasm для обработки нажатий.",
              "/playground/counter/", "Попробовать Web Storybook", "Rust wasm32-unknown-unknown · из корня репозитория"),
        (
            Example("html", "Получить HTML для сцены",
                    "Dom строит семантическую разметку из Node. Session хранит модель, принимает события и вычисляет обновления браузерного представления.",
                    Code('''use ffcrate::{view, web::Dom};

fn initial_html() -> String {
    let body = view! {
        <Column>
            <Heading level={1} text="Projects"/>
        </Column>
    };
    Dom::new(&body).html()
}''')),
            Example("offline", "Проверить SPA и офлайн",
                    "При открытии /counter/?render=spa браузер строит интерфейс на клиенте. Для проверки PWA дождитесь Offline ready, переключите браузер в offline и перезагрузите уже открытую историю."),
        ),
        (
            group("render", "Рендер и патчи",
                  ("Dom::html", "ffcrate/web/struct.Dom.html#method.html", "Строит HTML из дерева."),
                  ("Dom::patches", "ffcrate/web/struct.Dom.html#method.patches", "Вычисляет изменения относительно предыдущего DOM."),
                  ("Session::hydrate", "ffcrate/web/struct.Session.html#method.hydrate", "Подхватывает серверный HTML на клиенте."),
                  ("Session::navigate", "ffcrate/web/struct.Session.html#method.navigate", "Меняет активный маршрут в сессии.")),
            group("storybook", "HTML и экспорт",
                  ("storybook::html", "ffcrate_web_storybook/fn.html.html", "Формирует оболочку сессии Storybook для заданного пути."),
                  ("storybook::prerendered", "ffcrate_web_storybook/fn.prerendered.html", "Перечисляет маршруты статического экспорта.")),
        ),
        demo=(Demo("HTML и гидратация", "Сервер отдаёт страницу счётчика сразу, после загрузки Wasm доступно нажатие.", story="counter"),),
        configuration=(Example("wasm", "Цель и размещение", "Установите wasm32-unknown-unknown для текущего toolchain. При публикации ниже корня передайте префикс вторым аргументом build-web-storybook.sh. Wasm отдаётся с типом application/wasm.",
            Code("./scripts/build-web-storybook.sh target/site /storybook/", "Терминал", "Shell")),),
        limits=("Service worker требует HTTPS или loopback. Статический экспорт заранее включает известные маршруты. Для серверных параметров запускайте встроенный сервер Storybook или подключите сервер своего приложения.",),
    ),
    "devtools": ModuleDoc(
        Start("""FFCRATE_WEB_PROFILE=web-dev ./scripts/build-web-storybook.sh target/storybook-web-dev
./target/web-dev/ffcrate-web-storybook serve target/storybook-web-dev 127.0.0.1:4387""",
              "Откройте Counter и нажмите Inspect. В Components выберите CounterView, а в Profiler запишите изменение после нажатия.",
              "/playground/counter/", "Открыть сцену для проверки", "Debug-профиль · из корня репозитория"),
        (
            Example("inspect", "Изменить состояние экземпляра",
                    "В debug Storybook выберите CounterView, раскройте состояние и примените новое числовое или строковое значение через Edit / Apply. Результат сразу виден в сцене."),
            Example("appearance", "Изменить стиль компонента",
                    "В Appearance выберите цвет фона, отступ или другое свойство и нажмите Apply. Reset appearance возвращает стиль из сцены. Правка действует в текущем окне и маршруте."),
            Example("profile", "Измерить очередь потока",
                    "Запустите две задачи в Thread load и откройте Threads & FPS. График показывает обработанные callback за завершившуюся секунду. В Profiler найдите изменения дерева и длительность вычислений."),
        ),
        (
            group("instrumentation", "Подключение и дерево",
                  ("Application::devtools", "ffcrate/desktop/struct.Application.html#method.devtools", "Подключает инспектор к debug-хосту."),
                  ("Inspector", "ffcrate/devtools/struct.Inspector.html", "Снимки дерева, состояния и вычислений."),
                  ("Scope::use_debug_value", "ffcrate/hooks/struct.Scope.html#method.use_debug_value", "Имя и значение для выбранного экземпляра.")),
            group("metrics", "Потоки и измерения",
                  ("ThreadMonitor::probe", "ffcrate/devtools/struct.ThreadMonitor.html#method.probe", "Регистрирует управляемый приложением поток."),
                  ("ThreadProbe", "ffcrate/devtools/struct.ThreadProbe.html", "Собирает отклики цикла потока."),
                  ("FrameCounter", "ffcrate/devtools/struct.FrameCounter.html", "Собирает частоту выполнения callback.")),
        ),
        demo=(Demo("Воспроизводимая нагрузка", "Рабочие потоки завершаются сами. Для графиков подключите DevTools из приведённого debug-запуска.", story="thread-load"),),
        limits=("Веб-панель измеряет requestAnimationFrame основного потока и зарегистрированные Web Workers. В нативном хосте собственные потоки видны после регистрации probe.",),
        status="Debug",
    ),
    "fast-refresh": ModuleDoc(
        Start(GALLERY,
              "В нативном хосте оставьте текст в поле, затем измените подпись в apps/storybook/scene. Следующая рабочая сборка заменит сцену.",
              environment="macOS или Windows · debug-профиль"),
        (
            Example("retain", "Проверить, что черновик остаётся",
                    "Откройте Controls и заполните Handoff note. Измените только строку подписи в apps/storybook/scene/src/demos/widgets/controls_demo.rs. После обновления сравните текст в поле, положение окна и новую подпись."),
            Example("watch", "Подключить наблюдение в своём хосте",
                    "Watch указывает workspace и пакет со сборкой сменной сцены. Reloadable оборачивает начальную реализацию Scene.",
                    Code('''use ffcrate::{Scene, live::{Reloadable, Watch}};

fn watched<S: Scene>(initial: S) -> Reloadable<S> {
    let watch = Watch::new(".", "ffcrate-gallery-live-scene").path("apps/storybook/scene");
    Reloadable::new(initial, watch)
}''')),
        ),
        (
            group("reload", "Хост и подключение",
                  ("Watch", "ffcrate/live/struct.Watch.html", "Регистрирует пути, за которыми нужно следить при разработке."),
                  ("Reloadable", "ffcrate/live/struct.Reloadable.html", "Подменяет реализацию сцены при готовой совместимой сборке."),
                  ("export_scene!", "ffcrate/macro.export_scene.html", "Экспортирует входную точку сменного модуля."),
                  ("Scene::refresh", "ffcrate/trait.Scene.html#method.refresh", "Даёт хосту возможность принять обновление сцены.")),
        ),
        demo=(Demo("Цикл правок", "Оставьте сцену открытой во время сборки. Текст из Model, состояние окна и ключи останутся у хоста."),),
        configuration=(Example("feature", "Feature live", "В ffcrate-gallery она включена по умолчанию. У своего пакета объявите её для отладочного хоста. Сцена для выпуска линкуется с приложением."),),
        limits=("После изменения ABI, типов хоста или нативных ресурсов хост нужно пересобрать. Локальные эффекты выгружаются и регистрируются снова после успешной замены сцены.",),
        status="Debug",
    ),
    "icon-font": ModuleDoc(
        Start(r"""cargo run --locked --offline -p ffcrate-icon-font --bin ffcrate-icon -- \
  --family "Factory Navigation" --enum NavIcon \
  --out target/docs-icons/navigation.ttf --bindings target/docs-icons/navigation.rs \
  --preview-dir target/docs-icons/originals \
  apps/storybook/assets/icon-source/arrow-left.svg \
  apps/storybook/assets/icon-source/arrow-right.svg \
  apps/storybook/assets/icon-source/sidebar.svg""",
              "В target/docs-icons появятся шрифт, типизированное Rust-объявление и исходные превью.",
              "/components/icon/", "Посмотреть глифы", "Из корня репозитория"),
        (
            Example("studio", "Сравнить оригинал и глиф",
                    "В Icon Studio добавьте SVG и нажмите Build preview. Слева отображается исходная графика, справа глифы из нового шрифта. Примените цвет к глифу и экспортируйте TTF и Rust."),
            Example("bind", "Отрисовать типизированную иконку",
                    "Зарегистрируйте TTF один раз. Сгенерированный enum гарантирует, что имя глифа известно в исходном коде.",
                    Code('''use ffcrate::{ColorRole, IconSize, Node, view};

mod navigation;

fn back() -> Node {
    view! { <Icon glyph={navigation::NavIcon::ArrowLeft} icon_size={IconSize::M} color_role={ColorRole::Accent}/> }
}''', "src/icons.rs")),
        ),
        (
            group("compile", "Компилятор",
                  ("compile", "ffcrate_icon_font/fn.compile.html", "Строит TTF и Rust-описание из локальных исходников."),
                  ("Options", "ffcrate_icon_font/struct.Options.html", "Семейство, имя enum и существующий базовый шрифт."),
                  ("Pack", "ffcrate_icon_font/struct.Pack.html", "Результат компиляции и данные глифов.")),
            group("render", "Подключение и рисование",
                  ("register_font", "ffcrate/desktop/fn.register_font.html", "Подключает свой шрифт в нативном приложении."),
                  ("IconGlyph", "ffcrate/trait.IconGlyph.html", "Типизированное соответствие символа и семейства."),
                  ("Node::icon", "ffcrate/struct.Node.html#method.icon", "Рисует глиф с темой и размером.")),
        ),
        demo=(Demo("Цвет и размер глифа", "Измените размер и цвет в примере. Исходные файлы и готовые глифы сравниваются в нативном Icon Studio.", href="/components/icon/", link="Настроить Icon"),),
        limits=("При объединении предоставьте статический TrueType в --base. Цвет исходного SVG сохраняется в оригинале для сравнения, а сгенерированный глиф наследует цвет узла.",),
    ),
    "ota": ModuleDoc(
        Start(GALLERY,
              "В Updates нажмите Check for updates, затем Download and verify. Встроенный тестовый режим проверяет подпись на локальной фикстуре.",
              environment="macOS или Windows · из корня репозитория"),
        (
            Example("target", "Привязать проверку к приложению",
                    "Используйте идентификатор приложения, канал и установленную версию. В примере адреса условные, а открытый ключ передаётся приложением.",
                    Code('''use ffcrate::ota::{Config, Updater};

fn updater(public_key: &str) -> Result<Updater, String> {
    let current = "1.0.0".parse()?;
    let config = Config::new("example.project.workspace", "stable", current)
        .source("https://updates.example.invalid/workspace/index.ota")
        .source("https://mirror.example.invalid/workspace/index.ota")
        .public_key(public_key)?;
    Updater::new(config)
}''')),
            Example("staging", "Разделить проверку и установку",
                    "check возвращает состояния зеркал и подходящее предложение. stage скачивает и проверяет полный пакет. При необходимости используйте отдельный шаг установки после проверки и подтверждения в приложении."),
        ),
        (
            group("configuration", "Конфигурация и проверка",
                  ("Config", "ffcrate/ota/struct.Config.html", "Приложение, канал, версия, зеркала и закреплённые ключи."),
                  ("Updater::check", "ffcrate/ota/struct.Updater.html#method.check", "Проверяет индексы и выбирает версию."),
                  ("Check", "ffcrate/ota/struct.Check.html", "Результаты зеркал и совместимое предложение."),
                  ("Version", "ffcrate/ota/struct.Version.html", "Сравнимая версия релиза.")),
            group("artifacts", "Пакет и установка",
                  ("Offer::stage", "ffcrate/ota/struct.Offer.html#method.stage", "Скачивает пакет и проверяет подписанные метаданные."),
                  ("stage_offline", "ffcrate/ota/fn.stage_offline.html", "Проверяет уже вложенный пакет установщика."),
                  ("StagedUpdate", "ffcrate/ota/struct.StagedUpdate.html", "Проверенный пакет перед системной установкой."),
                  ("InstallProgress", "ffcrate/ota/enum.InstallProgress.html", "Этапы установки, которые можно показать в UI.")),
        ),
        demo=(
            Demo("Проверка локального пакета", "Updates показывает статус двух подписанных индексов и недоступного зеркала. Следите за прогрессом проверки и подготовки пакета."),
            Demo("Проверка при офлайн-установке", "В offline setup проверка выполняется для пакета внутри установщика.",
                 image=Image("offline-setup-macos.jpg", "Окно Offline setup с кнопкой Verify package", "Тестовый установщик FFCrate на macOS", 932, 496)),
        ),
        configuration=(Example("cargo", "Подключить обновления", "Feature ota включает desktop-хост и API проверки пакетов. Индексы можно раздавать через GitHub Pages, GitHub Releases или внутренний HTTPS-сервер.",
           Code('''[dependencies]
ffcrate = { path = "../ffcrate", features = ["ota"] }''', "Cargo.toml", "TOML")),),
        limits=("macOS устанавливает системный PKG, Windows регистрирует MSIX. Подпись OTA и подпись нативного установочного пакета участвуют в разных проверках.",),
    ),
    "pack": ModuleDoc(
        Start("cargo run --locked --offline -p ffcrate-pack --bin ffcrate-pack -- --help",
              "Справка показывает цели сборки, форматы поставки и параметры подписи. Пример ниже собирает portable без сети."),
        (
            Example("portable", "Собрать portable для macOS",
                    "Соберите приложение и передайте .app в упаковщик. В target/packages появится переносимый архив.",
                    Code(r'''./scripts/open-storybook-macos.sh --release --build-only
cargo run --locked --offline -p ffcrate-pack --bin ffcrate-pack -- \
  --app "target/release/FFCrate Storybook.app" --name "FFCrate Storybook" \
  --formats portable --out target/packages''', "Терминал", "Shell")),
            Example("setup", "Добавить online и offline",
                    "Укажите --formats portable,online,offline и передайте идентификатор, открытый ключ, зеркало, системный пакет и подписанный индекс. При повторной сборке задайте новый каталог вывода."),
        ),
        (
            group("delivery", "Форматы",
                  ("Delivery", "ffcrate_pack/enum.Delivery.html", "Online скачивает подготовленный пакет, offline содержит его внутри."),
                  ("Manifest", "ffcrate_pack/struct.Manifest.html", "Конфигурация установщика, зеркал и подписи."),
                  ("Manifest::decode", "ffcrate_pack/struct.Manifest.html#method.decode", "Разбирает конфигурацию из содержимого пакета.")),
            group("installer", "Подготовка установки",
                  ("read_license", "ffcrate_pack/fn.read_license.html", "Читает необязательный текст лицензии."),
                  ("stage_offline", "ffcrate/ota/fn.stage_offline.html", "Проверяет встроенный пакет до установки.")),
        ),
        demo=(Demo("Варианты поставки", "Portable содержит приложение и ресурсы. Online содержит небольшой установщик, offline добавляет полный подписанный пакет.",
                   image=Image("setup-stages-macos.jpg", "Шесть экранов online и offline установщиков от подготовки пакета до завершения установки",
                               "Демонстрационные состояния установщиков FFCrate на macOS", 1896, 1528)),),
        configuration=(Example("inputs", "Входные файлы", "Для Windows portable передайте EXE или каталог с ресурсами. Для установщиков подготовьте подписанный PKG или MSIX и индекс, который ссылается на тот же пакет."),),
        limits=("Подписание нативных пакетов использует инструменты macOS или Windows. Portable собирается без размещения индекса на сервере.",),
    ),
    "storybook": ModuleDoc(
        Start(GALLERY, "В левом меню выберите компонент, библиотеку, экран или сценарий. Общие истории доступны в браузере и нативном каталоге.",
              "/playground/", "Открыть каталог историй", "macOS или Windows · из корня репозитория"),
        (
            Example("story", "Добавить собственную историю",
                    "Разместите файл в apps/storybook/scene/src/stories с константой PAGE. Для общего сценария выберите Shared, чтобы он попал в оба каталога.",
                    Code('''use ffcrate::view;
use ffcrate_gallery_scene::catalog::{Availability, Story};

const PAGE: Story = Story::new(
    90, "project-status", "Project status", "Review project status.",
    Availability::Shared,
    |_| vec![view! { <Text text="Project ready"/> }],
);''', "apps/storybook/scene/src/stories/project_status.rs")),
            Example("export", "Выгрузить веб-истории",
                    "Сборка сохраняет HTML для публичных историй, ресурсы и service worker. Каталог можно открыть через локальный сервер.",
                    Code(WEB, "Терминал", "Shell")),
            Example("embed", "Встроить историю в документацию",
                    "Откройте компактный Canvas по адресу embed. В меню профиля доступны Web, iOS, Android, macOS и Windows.",
                    Code('<iframe src="/playground/embed/counter/" title="Counter example" loading="lazy"></iframe>', "example.html", "HTML")),
            Example("starter", "Создать проект с каталогом",
                    "Шаблон собирает приложение и Storybook из общих Rust-сцен. Флаг --no-storybook оставляет только приложение.",
                    Code("python3 tools/agent/ffcrate-agent new inventory-app", "Терминал", "Shell")),
        ),
        (
            group("catalog", "Каталог",
                  ("Story", "ffcrate_gallery_scene/catalog/struct.Story.html", "Название, описание, платформа и функция построения сцены."),
                  ("StoryView", "ffcrate_gallery_scene/catalog/struct.StoryView.html", "Модель, параметры страницы и текущий хост."),
                  ("Availability", "ffcrate_gallery_scene/catalog/enum.Availability.html", "Общая, нативная или браузерная история."),
                  ("catalog::listed", "ffcrate_gallery_scene/catalog/fn.listed.html", "Истории, доступные в указанном хосте.")),
            group("runtime", "Хосты",
                  ("Gallery", "ffcrate_gallery_scene/struct.Gallery.html", "Сцена и обработчики нативного каталога."),
                  ("Storybook", "ffcrate_web_storybook/struct.Storybook.html", "Сцена браузерного каталога.")),
        ),
        demo=(Demo("Настройки компонента", "Выберите пресет в Controls. Измените подпись, размер, состояние загрузки и цвет Button. В нативном Storybook те же настройки открываются рядом с превью или из нижней панели на телефоне.", story="components/button"),
              Demo("Каталог интерактивных историй", "Проверьте форму, таблицу, навигацию или один из контролов в веб-хосте.", story=".")),
        limits=("Профили браузера воспроизводят размер и безопасные области устройства. Системные функции проверяйте в нативном хосте целевой платформы.",),
    ),
    "preview": ModuleDoc(
        Start("./scripts/build-docs.sh",
              "Откройте /preview/ на сервере документации. Выберите сцену, профиль и ориентацию. Область сцены пересчитывается по выбранному устройству.",
              "/preview/", "Открыть превью устройств", "Rust wasm32-unknown-unknown · из корня репозитория"),
        (
            Example("mount", "Встроить свою сцену",
                    "Соберите свою сцену как Wasm и передайте Canvas и textarea браузерному адаптеру. Имя home поступит в фабрику сцены.",
                    Code('''import { createDevicePreview } from "./browser.mjs";

const preview = await createDevicePreview({
  canvas: document.querySelector("canvas"),
  editor: document.querySelector("textarea"),
  wasm: "./my_app.wasm",
});

preview.mount("home", { device: "ios", theme: "light" });''', "preview.mjs", "JavaScript")),
            Example("profiles", "Сравнить профили без потери состояния",
                    "Откройте отчёт, заполните заметку, затем выберите новое устройство или ориентацию. Ввод, выбранный экран и тема остаются у сцены при смене рабочей области."),
        ),
        (
            group("viewport", "Профили",
                  ("Device", "ffcrate_preview/enum.Device.html", "Профили платформ и свободная область Canvas."),
                  ("Orientation", "ffcrate_preview/enum.Orientation.html", "Портретное и альбомное размещение."),
                  ("Viewport::content", "ffcrate_preview/struct.Viewport.html#method.content", "Вычисляет рабочую область с учётом safe area.")),
            group("host", "Хост и события",
                  ("Preview::paint", "ffcrate_preview/struct.Preview.html#method.paint", "Отрисовка и применение эффектов после монтажа."),
                  ("Preview::dispatch", "ffcrate_preview/struct.Preview.html#method.dispatch", "Передача пользовательского и платформенного события."),
                  ("Preview::configure", "ffcrate_preview/struct.Preview.html#method.configure", "Обновление профиля, темы и предпочтений движения.")),
        ),
        demo=(
            Demo("Четыре профиля", "Переключите iOS, Android, macOS и Windows, проверьте ввод и сохраните PNG.", href="/preview/", link="Открыть интерактивное превью"),
            Demo("Системные области", "Two device profiles show the project dashboard with its frame, cutout and lower safe area.", href="/preview/sketch/", link="Посмотреть мобильный набросок"),
        ),
        configuration=(Example("wasm", "Пакет превью", "Включите ffcrate-preview в Wasm cdylib. Экспортируйте фабрику через browser_preview! и передайте полученный файл в браузер.", Code('''[lib]
crate-type = ["cdylib"]

[dependencies]
ffcrate = { path = "../ffcrate", default-features = false }
ffcrate-preview = { path = "../ffcrate/tools/preview" }''', "Cargo.toml", "TOML")),),
        limits=("Canvas рисует дерево FFCrate в геометрии выбранного профиля. Системные диалоги, поведение аппаратных сенсоров и точность системных шрифтов проверяются в целевой ОС.",),
    ),
}
