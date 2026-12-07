"""Functional usage and the exact Rust source mounted by each sandbox."""
from functools import lru_cache
from pathlib import Path
import re
from textwrap import dedent, indent


SANDBOX = Path(__file__).resolve().parents[2] / "apps/storybook/scene/src/components/examples.rs"
USAGE = {
    "bottom-sheet": (", sheet: &ffcrate_bottom_sheet::BottomSheet<'_>, state: ffcrate_bottom_sheet::State, size: ffcrate::Size, insets: ffcrate::Edges",
        '''let panel = sheet.render(
    state, size, insets, Some(sheet.close_button("Закрыть")),
    [view! { <Text text="Период" /> }], None,
);
view! {
    <View class="gap-2">
        <Button key={1} action={sheet.open_action()} label="Фильтры" />
        {panel}
    </View>
}'''),
    "column": ("", '''view! {
    <View class="gap-2">
        <Text class="font-bold" text="Project" />
        <Text text="Участок печати"/>
    </View>
}'''),
    "row": (", caption: &str", '''view! {
    <Row class="items-center gap-2">
        <Text text="Участок"/>
        <Spacer class="flex-1" />
        <Text text={caption}/>
    </Row>
}'''),
    "grid": (", cells: Vec<Node>", '''view! {
    <Grid columns={[Track::Pixels(112.0), Track::Fr(1.0)]} gap={10.0}>{cells}</Grid>
}'''),
    "stack": (", artwork: Node, label: Node", '''view! {
    <Stack height={168.0}>
        {artwork}
        {label}
    </Stack>
}'''),
    "spacer": ("", '''view! {
    <Row>
        <Text text="Project ID"/>
        <Spacer flex={1.0}/>
        <Text text="42"/>
    </Row>
}'''),
    "scroll-view": (", entries: Vec<Node>", '''let list = cx.action("entries");
view! { <ScrollView key={list} height={220.0}>{entries}</ScrollView> }'''),
    "sticky-sidebar": (", filters: Node, results: Node", '''view! {
    <Row class="gap-4">
        <StickySidebar key={cx.action("filters")} width={180.0} spacing={(12.0, 12.0)}>
            {filters}
        </StickySidebar>
        <View class="flex-1">{results}</View>
    </Row>
}'''),
    "flash-list": (", records: Vec<FlashItem>", '''let key = cx.action("lines");
view! { <FlashList key={key} height={210.0} row_height={38.0} items={records}/> }'''),
    "virtual-rows": (", rows: Vec<Node>", '''let key = cx.action("rows");
view! { <VirtualRows key={key} row_height={42.0} overscan={4}>{rows}</VirtualRows> }'''),
    "table": (", columns: &[Column<(u64, String)>], rows: &[(u64, String)]", '''let key = cx.action("results");
view! { <Table key={key} label="Activity" columns={columns} rows={rows} row_id={|row| row.0}/> }'''),
    "button": ("", '''let enabled = use_state(|| true);
let run = on_press(|e| enabled.set(e, false));
view! {
    <Button key={run} action={run} label="Начать экспорт"
            variant={ButtonVariant::Primary} enabled={*enabled.get()}/>
}'''),
    "button-group": (", previous: u64, next: u64", '''view! {
    <ButtonGroup>
        <Button key={previous} action={previous} label="Назад"/>
        <Button key={next} action={next} label="Дальше"/>
    </ButtonGroup>
}'''),
    "pressable": ("", '''let count = use_state(|| 0_u32);
let press = on_press(|e| count.update(e, |n| n.saturating_add(1)));
view! { <Pressable key={press} action={press} class="p-3 rounded-lg bg-control ripple">
    <Text text={format!("Нажатий: {}", count.get())}/>
</Pressable> }'''),
    "progress": (", fraction: f32", '''let id = cx.action("reading");
view! { <Progress key={id} value={fraction} label="Чтение отчёта"/> }'''),
    "skeleton": (", loading: bool", '''if loading {
    view! { <Skeleton width={150.0} height={18.0}/> }
} else {
    view! { <Text text="Данные загружены"/> }
}'''),
    "disclosure": (", content: Node", '''let open = use_state(|| false);
let toggle = on_press(|e| open.update(e, |value| !value));
let panel = cx.action("panel");
view! {
    <Disclosure key={toggle} panel={panel} action={toggle} label="Дополнительные фильтры" open={*open.get()}>
        {content}
    </Disclosure>
}'''),
    "form": (", field: Node", '''let submitted = use_state(|| false);
let submit = on_press(|e| submitted.set(e, true));
// Browser submit and the press handler share the submit action ID.
let submit_dom = cx.on("submit", ActionKind::Submit, |e| submitted.set(e, true));
view! { <Form action={submit_dom} gap={10.0}>
    {field}
    <Button key={submit} action={submit} label="Отправить" semantic={Semantic::Submit}/>
    <Text text={if *submitted.get() { "Готово" } else { "Черновик" }}/>
</Form> }'''),
    "field": ("", '''let note = use_state(String::new);
let edit = on(ActionKind::Change, |e| note.set(e, e.action.value.clone()));
view! { <Field key={edit} action={edit} label="Номер партии" value={note.get().as_str()}/> }'''),
    "input": ("", '''let value = use_state(String::new);
let edit = on(ActionKind::Change, |e| value.set(e, e.action.value.clone()));
view! { <Input key={edit} action={edit} text={value.get().as_str()} placeholder="Найти заказ"/> }'''),
    "text-area": ("", '''let comment = use_state(String::new);
let edit = on(ActionKind::Change, |e| comment.set(e, e.action.value.clone()));
view! { <TextArea key={edit} action={edit} height={120.0} text={comment.get().as_str()}/> }'''),
    "checkbox": ("", '''let archived = use_state(|| false);
let toggle = on_press(|e| archived.update(e, |value| !value));
view! { <Checkbox key={toggle} action={toggle} label="Включить архив" state={*archived.get()}/> }'''),
    "radio": (", selected: bool", '''let choose = on_press(|e| e.model.set("section", "offset"));
view! { <Radio key={choose} action={choose} label="Офсетная печать" checked={selected}/> }'''),
    "radio-group": ("", '''let night = use_state(|| false);
let morning = on_press(|e| night.set(e, false));
let evening = on_press(|e| night.set(e, true));
view! {
    <RadioGroup key={cx.action("project")} label="Project">
        <Radio key={morning} action={morning} label="Утренняя" checked={!*night.get()}/>
        <Radio key={evening} action={evening} label="Ночная" checked={*night.get()}/>
    </RadioGroup>
}'''),
    "switch": ("", '''let sounds = use_state(|| true);
let toggle = on_press(|e| sounds.update(e, |value| !value));
view! { <Switch key={toggle} action={toggle} label="Звук уведомлений" checked={*sounds.get()}/> }'''),
    "select": (", options: &[SelectOption]", '''let key = cx.action("projects");
let picker = Select::new(key, cx.action("choose"), "Машина", options).multiple(true);
// All event kinds use the picker's action ID.
for kind in [ActionKind::Press, ActionKind::Change, ActionKind::ItemPress, ActionKind::Key] {
    cx.on("choose", kind, |e| {
        let mut state = SelectState::load(e.model, e.action.window, key);
        if picker.update(&mut state, e.action, e.commands) {
            state.store(e.model, e.action.window, key);
        }
    });
}
let state = SelectState::load(cx.model(), cx.window(), key);
view! { <Select control={picker} state={&state}/> }'''),
    "text": (", heading: &str", '''view! { <Text semantic={Semantic::Heading(2)} font_size={22.0} bold={true} text={heading}/> }'''),
    "image": (", src: &str", '''view! { <Image src={src} height={160.0} fit={ImageFit::Contain} accessible_name="Project artwork"/> }'''),
    "icon": ("", '''view! {
    <Row gap={7.0}>
        <Icon glyph={ControlIcon::Checkmark} icon_size={IconSize::M}/>
        <Text text="Проверено"/>
    </Row>
}'''),
    "rich-editor": (", document: RichDocument", '''let editor = cx.action("editor");
view! { <TextArea key={editor} document={document} height={132.0}/> }'''),
    "markdown": (", source: &str", '''let document = use_memo(source.to_owned(), || RichDocument::from_markdown(source));
view! { <Text document={(*document).clone()} wrap={true}/> }'''),
    "popup": (", anchor: u64, shown: bool", '''if shown {
    view! {
        <Popup id={GlobalId::new(cx.action("popup"))} anchor={anchor} placement={Placement::Below}>
            <Text text="Данные готовы"/>
        </Popup>
    }
} else {
    view! { <Spacer/> }
}'''),
    "popover": (", anchor: u64, content: Node", '''let id = GlobalId::new(cx.action("summary"));
view! { <Popover id={id} anchor={anchor} label="Project summary">{content}</Popover> }'''),
    "dialog": (", shown: bool, confirm: u64", '''if shown {
    view! {
        <Dialog id={GlobalId::new(cx.action("finish"))} title="Complete the task?">
            <Button key={confirm} action={confirm} label="Завершить"/>
        </Dialog>
    }
} else {
    view! { <Spacer/> }
}'''),
    "tooltip": (", anchor: u64", '''let id = GlobalId::new(cx.action("tooltip"));
view! { <Tooltip id={id} anchor={anchor} text="Выработка в листах"/> }'''),
    "portal": (", anchor: u64, floating: bool, editor: Node", '''let id = GlobalId::new(cx.action("editor"));
let layer = floating.then(|| Layer::anchored(anchor, Placement::Below));
view! { <Portal id={id} layer={layer}>{editor}</Portal> }'''),
    "gesture-detector": ("", '''let offset = use_state(|| 0_f32);
let drag = on(ActionKind::PanMove, |e| offset.set(e, e.action.delta.x));
view! { <GestureDetector key={drag} action={drag} gestures={Gesture::PAN} class="p-4 bg-accent-soft">
    <Text text={format!("Сдвиг: {:.0}", offset.get())}/>
</GestureDetector> }'''),
    "navigation-stack": ("", '''let window = cx.window();
let back = on_press(|e| { NavigationStack::load(e.model, window, "report", "list").pop(e.model); });
let pages = NavigationStack::load(cx.model(), window, "report", "list");
pages.render(|screen| view! { <Column gap={10.0}>
    <Text text={screen.route()}/>
    <Button key={back} action={back} label="Назад" enabled={pages.can_pop()}/>
</Column> })'''),
    "slot": (", route: &View, page: Node", '''let id = GlobalId::new(cx.action("outlet"));
Slot::new(id).render(cx.model(), route, (), page, |_, outlet| {
    view! { <Column gap={12.0}>
        <Text text="Отчётность" bold={true}/>
        {outlet}
    </Column> }
})'''),
    "link": (", url: &str", '''view! { <Link href={url}><Text text="Открыть каталог"/></Link> }'''),
    "app-link": (", link: &DeepLink", '''view! { <AppLink link={link}><Text text="Вернуться в приложение"/></AppLink> }'''),
    "context-menu": ("", '''let export = on_press(|e| e.model.set("export", "csv"));
let actions = ContextMenu::new([MenuItem::action("Скачать CSV", export)]);
view! { <Column context_menu={actions} class="p-4"><Text text="Отчёт"/></Column> }'''),
    "title-bar": (", title: &str", '''view! { <TitleBar><Text text={title}/></TitleBar> }'''),
    "window-button": ("", '''view! {
    <Row gap={8.0}>
        <WindowButton control={WindowControl::Minimize} accessible_name="Свернуть"/>
        <Text text="Рабочее окно"/>
    </Row>
}'''),
    "backdrop-blur": (", image: Node", '''view! { <Stack height={125.0}>
    {image}
    <Column backdrop_blur={10.0} background={Color::rgba(34, 54, 76, 120)} padding={12.0}>
        <Text text="Обновлено"/>
    </Column>
</Stack> }'''),
    "palette": ("", '''view! { <Column background_role={ColorRole::Surface} class="p-3 rounded-lg">
    <Text color_role={ColorRole::Positive} text="Task complete"/>
</Column> }'''),
}


@lru_cache(maxsize=1)
def examples():
    source = SANDBOX.read_text(encoding="utf-8")
    body, helpers = source.split("\n// End examples\n", 1)
    header, *records = body.split("\n// Example\n")
    routes = {name: slug for slug, name in re.findall(r'^\s*"([a-z-]+)" => Some\((\w+)\),$', header, re.M)}
    samples = {}
    for code in records:
        name = re.search(r"\bfn (\w+)\(", code).group(1)
        slug = routes[name]
        if slug in samples:
            raise ValueError(f"Duplicate sandbox for {slug}")
        snippet = dedent(code).strip()
        if "preview_window(" in snippet:
            snippet += "\n\n" + helpers.strip()
        samples[slug] = add_imports(snippet)
    return samples


def import_groups(source):
    imports = {}
    for package, paths in re.findall(r"^use ([\w:]+)::(\{[^}]+\}|\w+);", source, re.M):
        imports.setdefault(package, set()).update(path.strip() for path in paths.strip("{}").split(",") if path.strip())
    return imports


@lru_cache(maxsize=1)
def available_imports():
    before = SANDBOX.read_text(encoding="utf-8").split("\nconst KEY:", 1)[0]
    imports = import_groups(before)
    imports["ffcrate"].update({"Semantic", "DeepLink", "WindowSpec", "desktop::Application",
                              "desktop::MenuBarExtra", "hooks::ComponentScene"})
    return imports


def add_imports(snippet, groups=None):
    code = re.sub(r'"(?:[^"\\]|\\.)*"', "", snippet)
    # The macro resolves built-in tags; Table is supplied by ffcrate-table.
    code = re.sub(r"(?<![\w:])</?(?!Table\b)[A-Z]\w*(?=[\s>/])", "", code)
    identifiers = set(re.findall(r"\b[A-Za-z_]\w*\b", code))
    if not re.search(r"\bview\s*!", snippet):
        identifiers.discard("view")
    imports = []
    for package, paths in (available_imports() if groups is None else groups).items():
        used = sorted(path for path in paths if path.rsplit("::", 1)[-1] in identifiers)
        if used:
            symbols = used[0] if len(used) == 1 else "{" + ", ".join(used) + "}"
            imports.append(f"use {package}::{symbols};")
    return "\n".join(imports) + "\n\n" + snippet


def functional_usage(slug):
    if slug == "menu-bar-extra":
        return add_imports('''#[component]
fn status(_cx: &mut Scope<'_>) -> Node {
    view! { <Text text="Project Atlas is active"/> }
}

fn run() -> Result<(), String> {
    let panel = WindowSpec::new("Состояние", "status", 230, 100);
    Application::new(ComponentScene::new(49, status))
        .menu_bar_extra(MenuBarExtra::new("Статус линии", panel))
        .run(WindowSpec::new("Activity", "main", 480, 320))
}''')
    params, body = USAGE[slug]
    scope = "cx" if re.search(r"\bcx\b|\buse_\w+\(", body) else "_cx"
    return add_imports(f"#[component]\nfn example({scope}: &mut Scope<'_>{params}) -> Node {{\n{indent(body, '    ')}\n}}")
