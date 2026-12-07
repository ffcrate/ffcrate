"""First-party catalog entries, grouped by the job they do."""
from dataclasses import dataclass


@dataclass(frozen=True)
class Library:
    slug: str
    title: str
    api: str
    group: str
    summary: str
    details: tuple[str, ...]
    source: str
    diagram: tuple[str, str, str]
    art: str = "flow"
    platforms: str = "macOS · Windows · Web"


LIBRARIES = (
    Library("core", "Ядро FFCrate", "ffcrate", "Основа",
        "Build a scene from state, handle actions and render its tree on a native Canvas or in the browser DOM.",
        (
            "`Scene::view` builds a node tree from the model. The host forwards input to `Scene::update`, runs its window commands and renders the next tree.",
            "Keep node keys stable to preserve focus, scroll position and editor state. The core supports `no_std` with `alloc`. An embedded board needs a host for input and painting.",
        ), "crates/ffcrate/src/runtime/scene.rs", ("Model", "Scene", "Node"), "core"),
    Library("macros", "Макросы разметки", "ffcrate-macros", "Основа",
        "Write a JSX tree in Rust. Check utility classes and route declarations at compile time.",
        (
            "`view!` expands JSX tags and props to Rust calls. Expressions inside braces are ordinary Rust.",
            "`classes!` checks utility names at compile time. `#[component]` names hook slots from their bindings. `file_routes!` builds a route table from files.",
        ), "crates/macros/src/lib.rs", ("view!", "Rust", "Node"), "code"),
    Library("layout", "Раскладка и списки", "Node · ScrollView · FlashList", "Интерфейс",
        "Arrange children with flex or grid. Use scrolling and virtualized rows for long lists.",
        (
            "Choose a direction, gap and alignment on `View`. Use fixed and fractional tracks for a grid, or a stack to place children over one another.",
            "`FlashList` and `VirtualRows` mount a range around the viewport. Give the scroll container a stable key and key each row by its record.",
        ), "crates/ffcrate/src/layout.rs", ("Измерение", "Раскладка", "Видимые строки"), "layout"),
    Library("controls", "Элементы управления", "Button · Field · Select", "Интерфейс",
        "Build forms with labeled fields, buttons, switches and searchable selection.",
        (
            "`Field` puts the label, help and validation message beside an input. Store the field value in the model or component state.",
            "Use `Select` for searchable single or multiple choice. You can draw the trigger and option rows yourself.",
        ), "crates/ffcrate/src/widgets/controls.rs", ("Ввод", "Action", "Model"), "controls"),
    Library("theme", "Оформление", "ColorRole · Theme · classes!", "Интерфейс",
        "Use color roles that follow the light or dark theme, plus utility classes for spacing, layout and state.",
        (
            "Use a semantic role for a color that follows the theme. Pick a fixed shade for a chart series that should stay the same in both themes.",
            "Classes set colors, spacing, layout and interaction states. Rust props can supply measurements and state-dependent values.",
        ), "crates/ffcrate/src/style/mod.rs", ("Палитра", "Роль", "Тема"), "colors"),
    Library("layers", "Всплывающие слои", "Portal · GlobalId", "Интерфейс",
        "Anchor a popup or tooltip to a control, open a modal dialog or move mounted content into a portal.",
        (
            "A popup uses its anchor and the window boundaries to choose a position. A modal dialog keeps Tab inside it and restores focus on close.",
            "Use a stable `GlobalId` to move mounted content within the same window. `Scope::render_retained` reuses the rendered subtree when its inputs compare equal.",
        ), "crates/ffcrate/src/widgets/layers.rs", ("Компонент", "GlobalId", "Слой окна"), "layers"),
    Library("table", "Таблицы", "ffcrate-table", "Данные",
        "Define columns with Rust types, sort the records, select rows and filter by an inclusive date range.",
        (
            "Set a width and cell renderer on `Column<T>`. Add a comparator to make that column sortable. `DateRange` includes both endpoints.",
            "Keep the sort order and selected record IDs in the model. The table keeps its header in view while mounting a range of rows.",
        ), "crates/components/table/src/lib.rs", ("Activity", "Dates and sorting", "Rows"), "table"),
    Library("rich-document", "Документы и Markdown", "RichDocument · RichCommand", "Данные",
        "Edit styled text and inline images on native hosts. Import and export the supported Markdown syntax.",
        (
            "`RichDocument` stores formatting, images and inline objects. The native editor supports selection and undo.",
            "Markdown conversion covers headings, lists, links, code and images. The browser host displays a text projection. Visual editing is available in the native editor.",
        ), "crates/ffcrate/src/text/rich.rs", ("Markdown", "RichDocument", "Редактор"), "rich", "macOS · Windows"),
    Library("gestures", "Жесты", "GestureDetector", "Выполнение",
        "Recognize taps, drags and multi-touch gestures. Combine recognizers and handle the phases your scene needs.",
        (
            "Recognizers handle taps, long presses, pans, swipes, pinches and rotation. Set activation thresholds and choose which phases emit actions.",
            "Let recognizers run together or compete for input. For a custom gesture, combine pointer events or consume the phases of a pan.",
        ), "crates/ffcrate/src/input.rs", ("Указатель", "Распознаватель", "Action"), "gesture"),
    Library("animation", "Анимации", "Animate · Transition", "Выполнение",
        "Animate property changes and press feedback with shared timing and easing.",
        (
            "`Transition` specifies a property, duration and easing curve. The native renderer samples the value as it draws, and the DOM renderer uses CSS transitions.",
            "Transitions honor the reduced-motion preference. To play a design asset, load Lottie or dotLottie and render frames inside the scene. [Lottie migration](/migrate/react-native/lottie/)",
        ), "crates/ffcrate/src/animation.rs", ("Начало", "Easing", "Значение"), "chart"),
    Library("hooks", "Хуки", "ffcrate::hooks", "Выполнение",
        "Keep component state, run effects, read context and subscribe to external stores inside a scene.",
        (
            "`ComponentScene` and `Scope` identify state by window, component key and slot name. `use_memo` computes again when its dependencies change.",
            "Effects run after commit. Supply `use_sync_external_store` with a server snapshot for SSR and a subscribe function for the mounted component.",
        ), "crates/ffcrate/src/runtime/hooks/mod.rs", ("Событие", "State", "Commit"), "code"),
    Library("routing", "Навигация и deep links", "file_routes! · NavigationStack", "Выполнение",
        "Match a file-based route, preserve state when going back and open an app from a deep link.",
        (
            "`NavigationStack` holds a separate draft, focus and scroll position for each entry. Back returns to the previous entry and its state.",
            "On desktop, register a URL scheme so the OS can open a deep link in the app. In the browser, the router matches the path and parameters and handles history.",
        ), "crates/ffcrate/src/navigation/mod.rs", ("Ссылка", "Маршрут", "Экран"), "route"),
    Library("worklets", "Потоки и задачи", "Worklet · Worker", "Выполнение",
        "Run work on named background workers and send progress, results or cancellation back to the scene.",
        (
            "Register a program with the host and start it from an action handler. The scene receives progress or a result as an action.",
            "The desktop host runs background work on native threads. Web Storybook runs Wasm work in a Web Worker. DevTools lists registered loops.",
        ), "crates/ffcrate/src/runtime/hooks/mod.rs", ("UI", "Worklet", "Прогресс"), "threads"),
    Library("desktop", "Desktop host", "ffcrate::desktop", "Платформы",
        "Open native windows, provide a custom title bar and show controls in the menu bar or notification area.",
        (
            "The AppKit and Win32 hosts can open multiple windows, choose files through OS dialogs, read the clipboard and register custom fonts.",
            "`MenuBarExtra` opens an FFCrate panel from the system menu bar or notification area. A `Worker` can continue while all app windows are closed.",
        ), "crates/ffcrate/src/host/native/mod.rs", ("Scene", "AppKit", "Win32"), "desktop", "macOS · Windows"),
    Library("web", "Web host", "ffcrate::web · Wasm", "Платформы",
        "Render semantic HTML, handle input with a Rust/Wasm session and serve public routes offline.",
        (
            "Rust renders the initial HTML and calculates DOM changes from later actions. During hydration, the browser attaches to the existing DOM and keeps matching node keys.",
            "The static export contains route HTML, Wasm, a web app manifest and a service worker. Open Web Storybook to see a working export.",
        ), "crates/ffcrate/src/render/dom/mod.rs", ("HTML", "Wasm", "DOM-патч"), "browser", "Web"),
    Library("devtools", "DevTools", "ffcrate::devtools", "Инструменты",
        "Inspect the mounted tree, edit supported hook values and profile renders, memory and thread callback rates.",
        (
            "In a debug build, select a mounted node to inspect its hook slots and edit values the inspector supports. The Profiler records component evaluation and tree changes.",
            "Each thread graph counts completed display or event-loop callbacks per second. Inspect memory and the number of views in separate counters.",
        ), "crates/ffcrate/src/development/devtools/mod.rs", ("Дерево", "Профиль", "Потоки"), "threads"),
    Library("fast-refresh", "Fast Refresh", "ffcrate::live", "Инструменты",
        "Reload a compatible Rust scene in development while the native host keeps its state.",
        (
            "The development host watches the scene package and rebuilds it incrementally. It loads the new module after checking its ABI.",
            "Keep compatible keys and state types when you edit a view or handler. Changes to the host or scene ABI need a new host build.",
        ), "crates/ffcrate/src/development/live/mod.rs", ("Правка", "Сборка сцены", "Замена"), "code", "macOS · Windows"),
    Library("icon-font", "Иконки и Icon Studio", "ffcrate-icon-font", "Инструменты",
        "Convert SVG outlines to a TrueType font, compare glyphs with their SVGs and generate typed icon names.",
        (
            "The CLI turns SVG outlines into a font and named Rust glyphs. In Icon Studio, compare the source SVG and generated glyph in scrollable grids.",
            "Register multiple icon fonts in one app. Choose the size and color for each use of a glyph.",
        ), "tools/icon-font/src/lib.rs", ("SVG", "TTF", "IconGlyph"), "icons"),
    Library("ota", "Обновления OTA", "ffcrate::ota", "Поставка",
        "Check HTTPS mirrors and install the newest compatible release after verifying the package signature.",
        (
            "The updater checks the signed release index, package compatibility and file digest. Publish the index and package on GitHub Releases, GitHub Pages or another HTTPS mirror.",
            "The desktop updater installs a full system-signed package. The built-in formats are PKG for macOS and MSIX for Windows.",
        ), "crates/ffcrate/src/distribution/ota/mod.rs", ("Источники", "Подпись", "Пакет"), "release", "macOS · Windows"),
    Library("pack", "Упаковщик", "ffcrate-pack", "Поставка",
        "Package an app as a portable archive, a small online installer or a complete offline installer.",
        (
            "The portable archive includes the app and its resources. The online installer downloads the signed package. The offline installer includes that package.",
            "The setup UI displays the selected source, download, verification and installation. Add license text when the package requires it.",
        ), "tools/pack/src/main.rs", ("Релиз", "Portable", "Online / Offline"), "release", "macOS · Windows"),
    Library("storybook", "Storybook", "ffcrate-gallery · ffcrate-web-storybook", "Инструменты",
        "Try shared scenes in native and web hosts with editable controls and runnable JSX examples.",
        (
            "`ffcrate-gallery-scene` holds the shared stories. `ffcrate-gallery` opens them on desktop and `ffcrate-web-storybook` exports them to HTML and Wasm.",
            "The native debug host can reload the scene module from `ffcrate-gallery-live-scene`. The documentation embeds the browser stories.",
        ), "apps/storybook/scene/src/catalog.rs", ("Истории", "Desktop", "Web"), "browser"),
    Library("preview", "Превью устройств", "ffcrate-preview", "Инструменты",
        "Test layout, input and safe areas in browser previews with macOS, Windows, iOS and Android profiles.",
        (
            "The Wasm preview runs the scene and draws it on Canvas. The selected profile supplies the viewport and safe-area insets.",
            "Try buttons, scrolling, text and gestures in the browser. Confirm system services and native rendering on the target device.",
        ), "tools/preview/src/lib.rs", ("Scene", "Rust / Wasm", "Canvas 2D"), "desktop", "Web · профили macOS, Windows, iOS и Android"),
)

LIBRARY_GROUPS = ("Основа", "Интерфейс", "Данные", "Выполнение", "Платформы", "Инструменты", "Поставка")


@dataclass(frozen=True)
class Component:
    slug: str
    title: str
    group: str
    library: str
    summary: str
    code: str
    route: str = ""
    preview_height: int = 250


def controls(slug, title, summary, code, route="controls", preview_height=250):
    return Component(slug, title, "Ввод и действия", "controls", summary, code, route, preview_height)


def layer(slug, title, summary, code):
    return Component(slug, title, "Всплывающие слои", "layers", summary, code, "layers", 320)


COMPONENTS = (
    Component("column", "Column", "Раскладка", "layout", "Stack children vertically and set one gap for the column.", 'Node::column().gap(12.0).child(Node::label().text("Project"))', "layout"),
    Component("row", "Row", "Раскладка", "layout", "Place children side by side and align them across the row.", "Node::row().align(Align::Center).gap(8.0)", "layout"),
    Component("grid", "Grid", "Раскладка", "layout", "Arrange content in a grid with fixed and proportional column widths.", "Node::grid().columns([Track::Pixels(110.0), Track::Fr(1.0)])", "layout"),
    Component("stack", "Stack", "Раскладка", "layout", "Place children above one another, such as a label on an image.", "Node::stack().child(background).child(foreground)", "layout"),
    Component("spacer", "Spacer", "Раскладка", "layout", "Reserve a fixed space or let the spacer take the remaining space.", "Node::spacer().flex(1.0)", "layout"),
    Component("scroll-view", "ScrollView", "Списки и данные", "layout", "Scroll a group of children and keep the position while the container stays mounted.", "Node::scroll_view().key(20).height(240.0).child(content)", "lists", 286),
    Component("sticky-sidebar", "StickySidebar", "Списки и данные", "layout", "Keep a sidebar aligned to the viewport edge while the surrounding content scrolls.", '''Node::row().gap(12.0)
    .child(Node::from(StickySidebar::new(20, filters).spacing(10.0, 10.0)).width(207.0))
    .child(results.flex(1.0))''', "sticky-sidebar", 640),
    Component("flash-list", "FlashList", "Списки и данные", "layout", "Render the visible portion of a long list from keyed FlashItem values.", 'Node::flash_list().key(30).items([FlashItem::new(1, "Project Nova", "In review")])', "lists", 286),
    Component("virtual-rows", "VirtualRows", "Списки и данные", "layout", "Render the visible range of a fixed-height list with a custom row view.", "Node::virtual_rows().key(31).row_height(42.0).children(rows)", "table", 286),
    Component("table", "Table", "Списки и данные", "table", "Show records in typed columns with sorting, row selection and a date range filter.", 'Table::new(8, "Activity", &columns, &entries, |entry| entry.id)', "table", 476),
    controls("button", "Button", "Trigger an action with a labeled or icon button. Show a loading state while the action runs.", 'Button::new(10, 101, "Сохранить").variant(ButtonVariant::Primary)'),
    controls("button-group", "ButtonGroup", "Join adjacent buttons visually while keeping their actions separate.", "ButtonGroup::new([back_button, forward_button])"),
    controls("pressable", "Pressable", "Make custom content respond to presses and keyboard activation.", 'Node::pressable().key(6).action(110).child(Node::label().text("Open"))', "."),
    controls("progress", "Progress", "Show how much work is complete, or indicate ongoing work with an unknown total.", 'Progress::new(7).value(0.4).text("40%").size(ProgressSize::Large)'),
    controls("skeleton", "Skeleton", "Reserve the space a piece of content will occupy while it loads.", "Node::skeleton().width(160.0).height(16.0)"),
    controls("disclosure", "Disclosure", "Expand or collapse a content section with a labeled toggle.", 'Disclosure::new(1, 2, 3, "Дополнительные фильтры", content).open(open)', "widgets"),
    controls("form", "Form", "Group fields and send their values in one submit action.", '''Node::form().action(20).child(field).child(
    Node::from(Button::new(5, 20, "Отправить")).semantic(Semantic::Submit),
)''', "form", 310),
    controls("field", "Field", "Give an input a label, help text and a validation message.", 'Field::new(1, 20, "Дата").kind(InputKind::Date).help("ГГГГ-ММ-ДД")'),
    controls("input", "Input", "Edit one line of text and send changes to the scene.", 'Node::input().key(1).action(20).placeholder("Введите номер")', "form"),
    controls("text-area", "TextArea", "Edit several lines, grow the editor up to a limit and scroll longer text within it.", 'Field::new(2, 21, "Комментарий").multiline()', "form"),
    controls("checkbox", "Checkbox", "Show a checked, unchecked or mixed state, as in a Select all control.", 'Checkbox::new(1, 2, "Проверено", CheckState::Mixed)'),
    controls("radio", "Radio", "Show one mutually exclusive choice in a group.", 'Radio::new(1, 2, "Completed", true)'),
    controls("radio-group", "RadioGroup", "Keep one selection across a group of options and let arrow keys move between them.", 'RadioGroup::new(4, "Показатель", [completed, pending])'),
    controls("switch", "Switch", "Turn a setting on or off and expose its current state.", 'Switch::new(1, 2, "Показывать оценки", true)'),
    controls("select", "Select", "Search grouped options and select one or several with a customizable trigger.", 'Select::new(40, 140, "Projects", &options)\n    .multiple(true)\n    .searchable(true)\n    .render(&state)', "select", 340),
    Component("text", "Text", "Текст и медиа", "core", "Show a label, paragraph or heading with the font and wrapping your layout needs.", 'Node::label().text("Отчёт").font_size(18.0).bold(true)', "media"),
    Component("image", "Image", "Текст и медиа", "core", "Fit an image into its frame and choose which region to show.", 'Node::picture().src("press.png").fit(ImageFit::Cover)', "media"),
    Component("icon", "Icon", "Текст и медиа", "icon-font", "Render a glyph from a typed icon set with your chosen size and color.", "Node::icon(MyIcon::Checkmark).icon_size(IconSize::M)", "controls"),
    Component("rich-editor", "RichDocument editor", "Текст и медиа", "rich-document", "Edit formatted text and inline objects in a native text field.", "Node::text_area().key(3).action(3).document(document)"),
    Component("markdown", "Markdown", "Текст и медиа", "rich-document", "Convert supported Markdown blocks and inline formatting to and from RichDocument.", 'let doc = RichDocument::from_markdown("**Project Atlas**");\nlet markdown = doc.to_markdown();'),
    layer("popup", "Popup", "Open a lightweight layer beside the control you use as an anchor.", "Popup::new(GlobalId::new(30), trigger_key, content).on_dismiss(90)"),
    layer("popover", "Popover", "Show a panel with a heading and interactive content next to an anchor.", 'Popover::new(GlobalId::new(30), trigger_key, "Детали", content)'),
    layer("dialog", "Dialog", "Keep keyboard focus inside a modal and return it to the trigger when the dialog closes.", 'Dialog::new(GlobalId::new(30), "Review task", content).on_dismiss(90)'),
    layer("tooltip", "Tooltip", "Show a short hint when a control is hovered or receives keyboard focus.", 'Tooltip::new(GlobalId::new(30), trigger_key, "Waiting time")'),
    layer("portal", "Portal", "Move mounted content to a layer in the same window and retain its state with a stable GlobalId.", "Portal::new(GlobalId::new(30), editor)\n    .layer(Layer::anchored(trigger_key, Placement::Below))"),
    Component("bottom-sheet", "Bottom Sheet", "Всплывающие слои", "layers",
        "Open a panel from the bottom with snap positions, scrollable content and keyboard handling.",
        'BottomSheet::new(GlobalId::new(30), 90, "Фильтры", &[Detent::Fraction(0.55), Detent::Fraction(0.92)])'),
    Component("gesture-detector", "GestureDetector", "Взаимодействие", "gestures", "Report phases of a tap, pan, pinch or other configured gesture to the scene.", "Node::detector().key(5).gestures(Gesture::TAP | Gesture::PAN)", "gestures"),
    Component("navigation-stack", "NavigationStack", "Взаимодействие", "routing", "Open a new screen and restore the previous screen's state when going back.", 'NavigationStack::load(model, window, "orders", "list")', "navigation", 420),
    Component("slot", "Slot", "Взаимодействие", "routing", "Replace the current child screen while its surrounding layout and hooks stay mounted.", '''Slot::new(GlobalId::new(45)).render(model, view, (), current_page, |_, outlet| {
    Node::column().gap(12.0).child("Отчёты").child(outlet)
})''', "navigation"),
    Component("link", "Link", "Взаимодействие", "routing", "Open a page or resource using the semantics of an HTML link.", 'Node::link().href("/orders/").child("Заказы")', "navigation"),
    Component("app-link", "AppLink", "Взаимодействие", "routing", "Validate a URI and pass it to the application registered to open it.", 'Node::app_link(&link).text("Открыть приложение")'),
    Component("context-menu", "ContextMenu", "Окна и система", "desktop", "Open a menu beside the pointer. Keep a submenu open while the pointer moves toward it.", 'Node::column().context_menu(ContextMenu::new([MenuItem::action("CSV", 30)]))'),
    Component("title-bar", "TitleBar", "Окна и система", "desktop", "Add a draggable title area to a window with custom chrome.", "Node::title_bar().child(custom_title)"),
    Component("window-button", "WindowButton", "Окна и система", "desktop", "Close, minimize or toggle maximize from a custom title bar.", "Node::window_button(WindowControl::Close)"),
    Component("menu-bar-extra", "MenuBarExtra", "Окна и система", "desktop", "Open an app panel from the macOS menu bar or Windows notification area.", 'MenuBarExtra::new("FFCrate", status_window)'),
    Component("backdrop-blur", "Backdrop blur", "Взаимодействие", "theme", "Blur the content behind a translucent panel.", "Node::column().backdrop_blur(12.0).child(content)"),
    Component("palette", "Palette", "Оформление", "theme", "Choose a color scale or a semantic role that follows the current theme.", "ColorRole::Accent.resolve(Theme::Light)", "semantic-tokens", 420),
)

COMPONENT_GROUPS = tuple(dict.fromkeys(item.group for item in COMPONENTS))
