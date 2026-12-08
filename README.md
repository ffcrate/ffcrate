<div align="center">
  <img src="assets/brand/ffcrate.svg" width="74" height="74" alt="FFCrate folded F">
  <h1>FFCrate</h1>
  <p><strong>Rust UI for macOS, Windows, iOS, Android and the web</strong></p>
  <p>Write interfaces in JSX and application logic in Rust. Ship with first-party crates, native APIs and browser standards.</p>
  <p>
    <a href="https://ffcrate.github.io/">Documentation</a> ·
    <a href="https://ffcrate.github.io/playground/">Open Storybook</a> ·
    <a href="https://ffcrate.github.io/guides/downloads/">Downloads</a> ·
    <a href="#run-storybook">Build Storybook</a> ·
    <a href="#mobile-storybook">Mobile Storybook</a> ·
    <a href="#web-storybook">Web Storybook</a> ·
    <a href="#develop-with-ai-agents">Agent tools</a> ·
    <a href="#first-window">Quick start</a> ·
    <a href="#functional-components-and-hooks">Hooks</a> ·
    <a href="#navigation-stack">Navigation</a> ·
    <a href="#rich-text-and-markdown">Markdown</a> ·
    <a href="#package-a-desktop-application">Packaging</a>
  </p>
  <a href="examples/counter.rs"><img src="assets/readme/counter.png" width="952" alt="A Rust counter with use_state, use_derived and a JSX-style Pressable"></a>
</div>

The [counter source](examples/counter.rs) is runnable. The layout engine, component tree and input system are shared by the native hosts. The core also works with `no_std + alloc` when you provide a renderer and input host. FFCrate is under active development.

## Develop with AI agents

Generate the documentation for this SDK and use the local CLI or MCP server to inspect a debug app. The catalogue links component examples, Storybook routes, Rust signatures and the semantic palette used by the framework.

```sh
sh scripts/build-docs.sh
python3 tools/agent/ffcrate-agent search keyboard
cargo build --locked --offline -p ffcrate-gallery --features agent
python3 tools/agent/ffcrate-agent launch macos
python3 tools/agent/ffcrate-agent --session SESSION config codex
```

The tools read the live UI and hook state, send input by semantic selector and record screenshots and trace artifacts. The Chat composer scenario verifies the software keyboard on iOS and Android. The agent bridge is excluded from release builds. See the [CLI and MCP guide](apps/docs-site/agent-guide.md).

## Run Storybook

Use a current stable Rust toolchain. On macOS, install the Xcode command-line tools. On Windows, use a Rust Windows target with a compatible native linker and SDK. The workspace links the Windows compiler runtime statically.

Run from the repository root on either platform.

```sh
cargo run --locked --offline -p ffcrate-gallery
```

On macOS, build and open a native app bundle with `./scripts/open-storybook-macos.sh`. Add `--release` to open a statically linked release build.

- **Overview**, **Gestures** and **Layouts** demonstrate press effects, touch gestures, fixed and flexible tracks, scrolling and virtualized lists.
- **Rich text** demonstrates single-line and multiline editing with formatted text, inline controls and image attachments.
- **Navigation** keeps independent drafts, counters and scroll positions on a stack of screens.
- **Markdown** imports source into an editable rich document and exports the current document to the source editor or clipboard.
- **Desktop** demonstrates nested menus, blur, custom window chrome, full screen and a tray or status-bar panel.
- **Icon Studio** compiles artwork into a font and compares source SVGs and native font glyphs in paired grids with shared scrolling.
- **Colors** shows the fixed color scales. **Semantic tokens** compares the shades used by each role in light and dark mode and lets you copy classes and color values. **Worklets** demonstrates named background threads controlled from a component.
- **Shaders** demonstrates button reflections, translucent glass and animated Orbits and Aurora materials.
- **Updates** exercises signed package selection and staging with an offline fixture.
- **Controls** shows touch targets, two icon families, progress, skeletons and form controls.
- **Layers** shows an anchored popup and popover, a modal dialog, a tooltip and an editor moved between parents.
- **Activity table** uses the first-party table crate with sorting, row selection and date filters.
- **Select** demonstrates a single choice and a searchable multi-select with a custom trigger, styled search input and grouped option rows.
- **Sticky sidebar** keeps the filters within reach as you scroll an activity log in either direction.
- **Animation** plays a dotLottie composition with a bundled image, theme switching and frame controls.
- **System services** shows preview, snapshots and recording from one capture source. See [media, transfers and realtime connections](docs/realtime-media-and-data.md).

Use the button in the top-right corner to switch between the light and dark palettes. Use the sidebar button to open up more space for the current example.

The searchable catalogue groups components, libraries, screens and flows, fixtures, and platform integrations. To create your own project with a companion Storybook, run `python3 tools/agent/ffcrate-agent new inventory-app`. The app and its stories render the same scenes, and Cargo builds both executables by default. Pass `--no-storybook` to create only the app. [Project setup and authoring guide](apps/docs-site/agent-guide.md)

Open **Components → Button** to change the label, size, colors, loading and hover, press or focus appearance under **Controls**, beside the live preview. Other component stories show controls for their own inputs, states and styles. Select a preset to reproduce a state or use **Reset** to start over. Composed stories list the additional FFCrate libraries used by their scenes.

## Mobile Storybook

Build for iOS 15+ or Android API 26+. Both hosts run the shared Rust scene and render with the platform canvas. Storybook uses the same component stories with phone navigation, touch gestures, safe areas and a system keyboard.

Tap the current route at the bottom to search and switch stories. Tap **Controls** beside it to edit the current story. Drag the handle to resize the tools and scroll their contents independently. The same [Bottom Sheet package](crates/components/bottom-sheet/README.md) powers the gallery and is available to applications.

```sh
./scripts/build-mobile-storybook.sh ios
./scripts/build-mobile-storybook.sh android
```

The script prints the path to the simulator app or signed debug APK. Open **Safe area** to compare the content root's insets to the system insets and the current viewport snapshot. Rotate the device to see all three update. Open **Checks** in the debug Storybook to exercise sandbox files, caches, SQLite, local secrets, native decoding and signed feeds. [Build, run and integrate the mobile hosts](docs/architecture/mobile.md)

## Web Storybook

Build with a Rust toolchain that includes the `wasm32-unknown-unknown` target and linker. With rustup, install the target with `rustup target add wasm32-unknown-unknown`. A Homebrew toolchain with vendored Rust sources can build the sysroot with the script below. If its linker is packaged separately, set `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER` to the path of `rust-lld`.

```sh
./scripts/build-web-storybook.sh
./target/release/ffcrate-web-storybook serve target/storybook-web 127.0.0.1:4387
```

Open the local preview. Desktop and web build the same set of portable stories from the same files. **Counter** demonstrates state and memoization. **Form** saves a web draft in IndexedDB and selects the title through a typed child handle. **Navigation** keeps a handoff note across Back and Forward. **Hooks** demonstrates nested context providers and an external store. Once the footer shows **Offline ready**, stop the preview server and reload a story to try its offline copy. [Local preview](http://127.0.0.1:4387/)

Use **Canvas** for the live story, **Docs** for its description and targets, **Checks** for a render and accessible-name check, and **Agents** for a copyable preview context. The device picker offers Web, iOS, Android, macOS and Windows profiles. Embed a story with `<iframe src="/playground/embed/counter/" title="Counter example"></iframe>` and set the iframe dimensions for its container. The URL can carry a profile and mobile orientation. [Documentation site guide](apps/docs-site/README.md)

**Controls** applies typed values to the DOM and device previews. The same panel is available in the interactive example on each component’s documentation page. **Copy link** saves the current parameters and preview profile in a URL.

The Rust server renders HTML for each public story. The browser hydrates those nodes and receives keyed patches calculated by Rust/Wasm. To test a client-only mount, open `/?render=spa` or `/spa.html`. The export also pre-renders the public routes and writes the manifest, service worker and assets to `target/storybook-web`. For deployment below a path prefix, run `./scripts/build-web-storybook.sh target/storybook-web /storybook/` and serve the output at `/storybook/`. Use HTTPS, `application/wasm` for the binary and a revalidating cache policy for HTML, the manifest and the Service Worker. The build embeds no external scripts or npm packages.

Use [`ffcrate::web::Dom`](crates/ffcrate/src/render/dom/mod.rs) for semantic HTML and DOM operations, and `ffcrate::web::Session` for the browser lifecycle of a `Scene`. Browsers handle HTML layout, focus, composition and form events. Build the required semantics in JSX with `<Heading>`, `<Link>`, `<Form>` and the `semantic` property. The first web release covers the Storybook primitives, while the desktop host provides the native worklets, custom chrome, tray and full rich editor.

## Documentation site

The local documentation site includes a library gallery with the Expo SDK index, component playgrounds, guides and Rust API. The ecosystem comparison shows matching and partial capabilities and lists candidates for future packages. Build it with `./scripts/build-docs.sh`. [Build and edit the documentation](apps/docs-site/README.md)

[`ffcrate-preview`](tools/preview) renders a Rust `Scene` in Canvas 2D with macOS, Windows, iOS and Android profiles. Switch profiles to check safe areas and interaction with the app state intact. Preview a local Wasm build through the docs site or embed the same browser adapter in your own page. [Device preview guide](apps/docs-site/README.md#device-previews)

Build a listening room in the [Night Signal lessons](docs/guides/start.md). Continue with [Field Notes](docs/guides/field-notes.md) for a network download, a persistent local file and device verification.

## First window

Run the counter above from the checkout.

```sh
cargo run --locked --offline -p ffcrate --example counter
```

To start an application in a separate project, add `ffcrate` to its Cargo manifest.

```toml
[dependencies]
ffcrate = "0.9.0"
```

Use a path dependency when developing against a local SDK checkout.

```toml
[dependencies]
ffcrate = { path = "../ffcrate" }
```

A `Scene` builds a `Node` tree from the model and receives actions from the host. Use explicit, unique widget keys when edits, focus or scroll positions should survive view rebuilds.

```rust
use ffcrate::{
    Action, ActionKind, Color, Model, Node, Palette, Scene, View, WindowCommand, WindowSpec,
    desktop::Application, view,
};

struct Counter;

impl Scene for Counter {
    fn view(&self, model: &Model, _: &View) -> Node {
        let palette = Palette::DARK;
        view! {
            <Column background={palette.background}>
                <TitleBar background={palette.background}/>
                <View padding={20.0} gap={12.0}>
                    <Text text={format!("Count {}", model.number("count"))}
                          color={palette.text} />
                    <Pressable key={1} action={1} padding={12.0} radius={8.0}
                               background={palette.accent}
                               ripple={Color::rgba(255, 255, 255, 75)}>
                        <Text text={"Increment"} color={palette.on_accent} />
                    </Pressable>
                </View>
            </Column>
        }
    }

    fn update(&self, model: &mut Model, action: &Action, _: &mut Vec<WindowCommand>) {
        if action.id == 1 && action.kind == ActionKind::Press {
            model.set("count", (model.number("count") + 1).to_string());
        }
    }
}

fn main() -> Result<(), String> {
    Application::new(Counter).run(
        WindowSpec::new("Counter", "main", 480, 300).custom_chrome(true),
    )
}
```

## Components and appearance

| Need | API |
| --- | --- |
| Flex and grid layouts and overlays | `View`, `Stack`, fixed and fractional `Track` values |
| Scroll arbitrary content or a long list | `ScrollView`, `FlashList` and `VirtualRows` with fixed-height rows and overscan |
| Scroll a sidebar with its content and pin it at the viewport edge | `StickySidebar` |
| Scroll a sheet over interactive cover content | `AdaptiveLayout` |
| Dock or expand media and reserve app space | `MediaPanel`, `MediaKind`, `MediaPosition` |
| Read viewport geometry and display or device orientation | `Dimensions`, `Orientation`, `ViewportSnapshot` |
| Tap, long press, pan and pinch | `GestureDetector` and `Pressable` |
| Buttons and progress | `Button`, `ButtonSize`, `ButtonVariant`, `ButtonShape`, `Progress`, `ProgressRing` |
| Animation | `Presence`, `Entering`, `Exiting`, `LayoutTransition`, `AnimatedNumber` |
| Procedural backgrounds | `shader::Material`, `Node::shader_background`, `Button::shader_background` |
| Fields and choices | `Field`, `InputGroup`, `Select`, `Checkbox`, `RadioGroup`, `SegmentedRadioGroup`, `Switch`, `PinInput` |
| Panels and status | `Disclosure`, `Accordion`, `Tabs`, `Label`, `Skeleton` |
| File intake | `FileDropZone`, `SelectedFile`, `FilePreview` |
| Select and display dates or times | `DatePicker`, `TimePicker`, `DateTimePicker`, `DateText`, `TimeText`, `DateTimeText` |
| Select date or time intervals | `DateRangePicker`, `TimeRangePicker`, `DateTimeRangePicker`, `TemporalRangeText` |
| Window layers | `Popup`, `Dialog`, `Tooltip`, `Popover`, `Portal`, `GlobalId` |
| Single-line or multiline editing | `Input`, `TextArea`, `RichDocument` and `RichCommand` |
| Images, cropping and text | `Image`, `ImageFit`, `ImageCrop`, `Text`, process-local font registration |
| Themes and button feedback | `Palette::LIGHT`, `Palette::DARK`, `ColorRole`, `Hue`, `Node::theme`, `ripple` class |
| Nested menus and blur | `ContextMenu`, `MenuItem`, `MenuStyle`, `Node::backdrop_blur` |
| Window chrome | `WindowSpec::custom_chrome`, `Node::title_bar`, `Node::window_button` |

A title bar includes close, minimize and maximize controls wired to the host window. Add your own navigation or other nodes and set its color to match the application. The drag region leaves interactive children usable. A ripple starts at a pointer press or at the center when activated by keyboard, and clips to the button's rounded boundary.

The [counter](examples/counter.rs) is the default pattern for FFCrate views. Nest tags inside `ffcrate::view!` and insert nodes, optional nodes and lists with `{child}` and `{rows}`. Use literal classes for fixed layout, typography and theme colors. Use typed props for values from Rust and component behavior. Keep builders in separate API examples when they help explain a lower-level operation.

```rust
use ffcrate::{ButtonVariant, Node, view};

fn save_button(save: u64, saving: bool) -> Node {
    view! {
        <Button key={save} action={save} label="Save report"
                variant={ButtonVariant::Primary} loading={saving}/>
    }
}
```

`Button` supplies five sizes from `Xs` to `Xl` (22 to 44 logical pixels), themed variants, optional leading and trailing icons, an icon-only constructor, and disabled, selected and loading states. Its loading state keeps the label visible and suppresses activation. Use `Node::from(button).width(...)` for a fixed width or place it in a stretch column for a full-width action. `Progress::value(...)` takes a fraction from `0.0` to `1.0` and animates updates. Leave the value unset for an indeterminate bar. Both controls honor reduced-motion preferences. Open **Controls** in the native or web Storybook to try them.

Use `ButtonGroup` for adjacent actions and `Button::touch_target(true)` for larger tap targets. `Progress::text` displays a caption, and `ProgressSize` sets the bar height. `Node::icon_size(IconSize::M)` sets the glyph and its bounds together. The web Storybook exports the same navigation and control font families as the native app.

`Field` pairs an input or textarea with its label, help and validation error. The app owns the value and decides when to commit it. `CheckState` supports partial selection, and `RadioGroup` uses a single Tab stop and arrow-key navigation. `Switch` reports the same press action as the other choices while exposing its own role in the DOM.

### Shader materials

```rust
use ffcrate::{ButtonVariant, shader::{Effect, Material}, view};

let reflect = Material::new(Effect::Sheen, [0.26, 0.17, 0.66, 0.45], [0.57, 0.35, 0.88, 0.60]);
let save = view! { <Button key={1} action={1} label="Save" variant={ButtonVariant::Primary} /> }
    .shader_background(reflect.strength(0.65));
```

`Sheen` responds to hover and press on native pressables. `Glass` adds a translucent tint and a soft reflection. Add `Orbits` or `Aurora` to a background node and set `speed` to animate it. Setting speed to zero pauses a visible effect at its current frame. Shaders follow clipping, border radius, opacity and the system reduced-motion preference.

The macOS host uses the first-party Metal renderer. It publishes material frames asynchronously and reuses cached images and GPU buffers. Other hosts use a static gradient from the same palette. See [the shader crate](crates/foundation/shaders) for the material parameters and Metal source.

### Joined inputs, tabs and file previews

```rust
use ffcrate::{BuiltinIcon, Field, GroupWidth, Node, view};

fn filter(value: &str) -> Node {
    let input = Field::new(110, 110, "Order number")
        .value(value)
        .height(32.0)
        .control()
        .flex_grow(1.0)
        .flex_shrink(1.0);
    view! {
        <InputGroup label="Report filter" width={GroupWidth::Fill}>
            {input}
            <Button key={111} action={111} label="Clear order number" icon={BuiltinIcon::Close}/>
            <Button key={112} action={112} label="Search"/>
        </InputGroup>
    }
}
```

`InputGroup` accepts nodes and component builders. It draws one rounded outline and straight dividers. Use `Field::control()` to keep the accessible name while supplying your own layout for the label and help text.

- `SegmentedRadioGroup` accepts `SegmentedOption` values, intrinsic or full width and disabled options. Tabs can be equal-width or horizontally scrollable. Both send `ItemPress` with the selected value in `Action::item`. A single highlight slides and resizes to the selected option. It follows the platform's reduced-motion preference.
- `Disclosure` animates its content height and keeps the panel mounted. Use `Accordion` to group disclosures and store the open state you want in the scene. `PinInput` is a single field with a visual cell for each digit. It accepts pasted codes and supports optional masking.
- `Label` draws a fully rounded status pill in four sizes with soft, outline, solid or plain paint. Use `value` for a key and value, `on_press` for the main action, and `trailing_action` or `dismiss` for a separate icon button. A copy action can issue `WindowCommand::CopyText` from the scene. `loading` displays a progress ring and suspends both actions.
- `FileDropZone` opens the system picker by keyboard or pointer and accepts desktop and browser file drops. Read paths or browser object URLs with `action.selected_files()`. Pass each selection to `FilePreview` to show a photo thumbnail and file details. Issue `SelectedFile::release()` when you discard a browser selection. Mobile hosts use the system file picker.

Try **Form groups and tabs** and **File drop** in either Storybook.

### Select

```rust
use ffcrate::{Node, Select, SelectOption, SelectState, view};

fn machine_picker(options: &[SelectOption], state: &SelectState) -> Node {
    let picker = Select::new(301, 302, "Machines", options)
        .multiple(true)
        .searchable(true)
        .clearable(true)
        .counter(true);
    view! { <Select control={picker} state={state}/> }
}
```

In `Scene::update`, pass the action and command queue to `Select::update`. Read the IDs from `SelectState::selected()` or use `SelectState::load` and `store` with the scene's `Model`. Option IDs remain stable across filtering and reordering. Search matches the label and additional `keywords`. Options with a shared `group` appear under one heading when they are adjacent.

Use `trigger` for your own pressable, `selected_content` to change the contents of the default trigger, and `search_field` to configure the single-line input. `SelectOption::content` accepts presentational nodes such as an icon, a status mark or a subtitle. `empty_content` customizes the message when no options match. The shared popup handles positioning and dismissal while the selector handles keyboard navigation and focus.

### Dates and times

`DatePicker`, `TimePicker` and `DateTimePicker` share `PickerState<T>`. Inline pickers commit valid edits immediately. Call `.modal()` to open a dialog that keeps its draft until Apply and restores the previous value on Cancel, Escape or an outside click. In `Scene::update`, forward the action and command queue to the picker's `update` and read the committed value with `state.value()`. Use `PickerState::load` and `store` to keep a picker's draft in `Model` within each window.

```rust
use ffcrate::{Date, DatePicker, DateStyle, DateText, DateTimeFormat, Node, PickerState, view};

fn event_date(state: &PickerState<Date>) -> Node {
    let format = DateTimeFormat::default().date_style(DateStyle::Iso);
    let picker = DatePicker::new(40, 41, "Activity date")
        .min(Date::new(2026, 11, 1).unwrap())
        .format(format)
        .modal();
    view! {
        <View gap={8.0}>
            <DatePicker control={picker} state={state}/>
            <DateText value={state.value()} format={format}/>
        </View>
    }
}
```

Set inclusive `min` and `max`, the first weekday, and a `MinuteStep` that divides 60. The app can pass its current date using `.today(date)`. Use `DateTimeFormat` to select a 12-hour or 24-hour clock, seconds and, with `i18n`, the display locale. The direct-entry fields accept `YYYY-MM-DD` and `HH:MM` or `HH:MM:SS`. In the calendar, arrow keys move the focused day, Home and End move within a week, and Page Up and Page Down move between months. Press Enter or Space to select the focused day.

`Date`, `Time` and `DateTime` are validated civil values. Apply a time zone at the application boundary when converting to or from a timestamp. The three text components use `<time datetime=…>` on the web. The **Date and time** story covers all six picker combinations.

### Masked entry and mobile numbers

Call `.field()` on `DatePicker`, `TimePicker` or `DateTimePicker` for a masked text field with a button that opens the picker. `DateStyle::DayMonthYear` gives dates the `DD.MM.YYYY` format. The seconds setting determines the time mask. Existing inline and modal pickers can enable masking with `.masked_input(true)`.

For other single-line inputs, pass a [`ffcrate::mask::Pattern`](crates/foundation/mask/src/lib.rs) to `Field::mask`. `0` accepts a decimal digit, `A` a letter and `*` either. Escape a literal with `\`. The mask handles paste, selection and caret movement. Use `Pattern::apply` to read the raw slot values and check whether every slot is filled.

```rust
use ffcrate::{PhoneInput, PhoneInputState, phone::Country, view};

let country = Country::find("GB").expect("supported country");
let state = PhoneInputState::new("", country);
let phone = PhoneInput::new(42, 43, "Mobile number");
let field = view! { <View>{phone.render(&state)}</View> };
```

Forward actions to `PhoneInput::update` and read `state.number().e164()` when saving. Country search works offline by name, ISO code and dialing code. Paste a number starting with `+` or `00` to infer its country. `e164` checks the dialing code and national length before returning a standardized number. See **Phone input**, **Input masks**, and **Date and time** for separate examples in Storybook.

### Date and time ranges

`TemporalRange::new(start, end)` creates an inclusive range and rejects a reversed endpoint order. `DateRangePicker` places both editable dates above the calendar and advances to the end after the start is selected. `TimeRangePicker` edits two times within one day, and `DateTimeRangePicker` edits intervals that can span midnight. Each picker has inline and modal presentations and uses one `RangePickerState<T>`. Open **Date and time** to try an overnight event.

```rust
use ffcrate::{DateTime, DateTimeRangePicker, Node, RangePickerState, TemporalRangeText, view};

fn reporting_interval(state: &RangePickerState<DateTime>) -> Node {
    let picker = DateTimeRangePicker::new(80, 81, "Reporting interval").modal();
    view! {
        <View gap={8.0}>
            <DateTimeRangePicker control={picker} state={state}/>
            <TemporalRangeText value={state.value()}/>
        </View>
    }
}
```

Forward actions to `picker.update`, then read `state.value()` when applying a table or chart filter. Invalid dates, times, step values and reversed intervals keep the previous selection. Use `RangePickerState::load` and `store` to persist a draft per window.

### Collapsible sidebar

Put a sidebar in a row next to the main content and keep its toggle outside the sidebar. Pass the current visibility on each render and use a stable key to animate width changes. The sidebar keeps its contents mounted and excludes them from input and focus while closed. Use `.duration_ms()` to set the duration, which defaults to 200 ms.

```rust
use ffcrate::{CollapsibleSidebar, Node, view};

fn workspace(visible: bool, navigation: Node, content: Node) -> Node {
    let sidebar = CollapsibleSidebar::new(400, 216.0, navigation).open(visible);
    view! { <Row>{sidebar}<View flex={1.0}>{content}</View></Row> }
}
```

### Sticky sidebar

```rust
use ffcrate::{Node, view};

fn catalog(filters: Node, results: Node) -> Node {
    view! {
        <ScrollView>
            <Row gap={16.0}>
                <StickySidebar key={401} spacing={(12.0, 12.0)} width={216.0}>
                    {filters}
                </StickySidebar>
                <Column flex={1.0}>{results}</Column>
            </Row>
        </ScrollView>
    }
}
```

Place the sidebar in a stretched row or grid cell next to the main content. That row defines the end of its travel. `spacing` sets the top and bottom insets inside the visible scroll area. A short panel sticks to the top. A tall one moves with the content until its bottom reaches the inset while scrolling down or its top reaches the inset while scrolling up. The existing subtree moves with the panel, so controls retain their state.

### Adaptive screen and media panel

Give `AdaptiveLayout` a stable scroll key and three children. The sheet moves over the cover as it scrolls, with a fixed header and diminishing top radius. When scrolling stops in the reveal region, the sheet settles at the cover or the header. Content scrolls freely beyond the header. Use `.snap(false)` to allow intermediate resting positions. Buttons remain available on the exposed cover. Resizing preserves reveal progress or the distance scrolled into the sheet.

```rust
use ffcrate::{AdaptiveLayout, Model, Node, view};

fn run_log(cover: Node, header: Node, activity: Node) -> Node {
    let sheet = AdaptiveLayout::new(700, cover, header, activity).header_height(52.0).radius(20.0);
    view! { <View flex={1.0}>{Node::from(sheet).flex(1.0)}</View> }
}

fn player_area(model: &Model, window: u64, app: Node, video: Node, controls: Node) -> Node {
    use ffcrate::{GlobalId, MediaKind, MediaPanel, MediaPosition};

    let Some(viewport) = model.viewport(window) else { return app; };
    let panel = MediaPanel::new(GlobalId::new(701), MediaKind::Floating, MediaPosition::Mid)
        .fullscreen_on_rotation(true);
    panel.render_with_controls(panel.layout_viewport(viewport), app, video, controls)
}
```

Floating `Mid` leaves the app below its video. `Bottom` expands from the bottom. `Conference` expands from a short strip to the full window. `MediaLayout` supplies the exact application, panel, video and controls rectangles. Keep the same player identity across visible positions. Provide a video surface from your application.

Pass `drag_offset(Some(gesture.translation.y))` while a pan is active. On release use `after_drag(layout, gesture.translation.y, gesture.velocity.y)` to choose the position, then clear the offset. Clear the offset on cancellation to return to the committed position. Position changes settle over 260 ms by default. Animated hiding retains the player outside the visible bounds. `transition_ms(0)` applies positions immediately and unmounts the hidden player.

For platform adapters, [`ffcrate-safe-area`](crates/platform/safe-area), `ffcrate-dimensions` and `ffcrate-orientation` are `no_std` crates. FFCrate enables all three with `viewport`. `Model::viewport` reads one revision of the window's measurements. `viewport_for` returns a previously measured orientation. See **Safe area**, **Adaptive layout** and **Media panel** in Storybook.

Enable `safe-area` on its own to publish insets from a custom host with `Model::publish_safe_area(window, area)` and read them with `Model::safe_area(window)` or `cx.use_safe_area()`. In a full viewport, `ViewportSnapshot::safe_area()` exposes those same measurements. Use `area.insets()` for the content root's padding and `area.system_insets()` when positioning relative to the window. `area.consume(used)` accounts for padding already applied by a parent. Keyboard occlusion is measured in `dimensions.visible()`.

## View layout

`<View>` is the flex and grid container. Set its JSX properties or compose utility classes. Its default layout is vertical flex. The `Row` and `Grid` tags select presets on the same container.

```rust
use ffcrate::{Align, Basis, Direction, Distribution, FlexWrap, view};

let filters = view! {
    <View direction={Direction::Row} flex_wrap={FlexWrap::Wrap}
          column_gap={12.0} row_gap={8.0}
          justify_content={Distribution::SpaceBetween} align_items={Align::Center}>
        <Text text="Project" flex_basis={Basis::Pixels(96.0)}/>
        <Input flex_grow={1.0} flex_shrink={1.0}/>
    </View>
};
```

Use `display(Layout::Grid)`, `columns`, and `rows` for explicit pixel and fractional tracks. `align_self` overrides item alignment and grid additionally supplies `justify_items` and `justify_self`. Utilities include `flex-row-reverse`, `flex-wrap`, `justify-evenly`, `content-between`, `items-center`, `self-end`, `gap-x-3`, `grow-2`, `shrink`, `basis-1/2`, and `grid grid-cols-3 grid-rows-2`. The Layout story demonstrates both modes.

### Pointer cursors

In JSX, pass `cursor={Cursor::Crosshair}` or use classes such as `cursor-pointer`, `cursor-grab`, `active:cursor-grabbing`, `cursor-ew-resize` and `cursor-not-allowed`. A view inherits its parent's cursor until it sets its own. An explicit property takes priority over utilities.

`Input`, `TextArea` and the editable part of `Field` use the text cursor by default. Disabled editors use the arrow. Call `Field::cursor` to override the editable part. macOS and Windows use system cursors and the DOM renderer emits the matching CSS. Windows uses its hand and move cursors for `Grab` and `Grabbing`.

## Component and vector motion

`Transition` interpolates a property to its next declared value. `Motion` plays a component clip whose keyframes can set opacity, translation, scale, rotation, tilt, shear and origin. Use `Timing` for easing, delay, repeats and alternating direction. A new `replay` revision starts a clip on the same mounted node. Presets include FadeIn, SlideUp, Pulse and Shake.

```rust
use ffcrate::{Motion, MotionPreset, Point, Size, Timing, VectorPath, view};

let motion = Motion::preset(MotionPreset::SlideUp, Timing::new(240));
let report = view! { <View key={12} motion={motion}/> };
let outline = VectorPath::new([Point::new(4.0, 20.0), Point::new(44.0, 20.0)]);
let trace = view! {
    <Vector size={Size::new(48.0, 24.0)} paths={[outline]} draw={Timing::new(500)}
            accessible_name="Report trace"/>
};
```

`ffcrate_icon_font::flatten_svg_path` converts a designer's SVG `d` attribute to vector points during asset preparation. The native host strokes the outline through Canvas and the browser renders inline SVG. Both respect reduced motion. The Animation story combines presets with an imported outline.

### Presence and layout transitions

Attach `entering`, `exiting` and `layout_transition` to a node with a stable key. `Presence` groups lifecycle animations. Sync starts the replacement immediately. Wait keeps it hidden until the group's exits finish. Set `initial={false}` to skip entering animations when the group first mounts. Exits leave layout and release focus immediately while their visual remains. Returning with the same key can interrupt the exit and enter from its current pose.

```rust
use ffcrate::{
    AnimatedNumber, Entering, Exiting, LayoutPreset, LayoutTransition, MotionDirection,
    NumberFormat, PresenceMode, PresencePreset, ProgressRing, Spring, view,
};

let enter = Entering::preset(PresencePreset::Slide(MotionDirection::Up))
    .spring(Spring::duration(420, 0.72));
let exit = Exiting::preset(PresencePreset::Fade(None)).duration(180);
let report = view! {
    <Presence key={10} mode={PresenceMode::Wait} initial={false}>
        <View key={11} entering={enter} exiting={exit}
              layout_transition={LayoutTransition::new(LayoutPreset::Linear).duration(300)}>
            <AnimatedNumber key={12} value={1_250.5} width={160.0}
                            format={NumberFormat::new(1).group(' ').suffix(" boxes")}/>
            <ProgressRing key={13} value={0.75} size={48.0} label="Project target"/>
        </View>
    </Presence>
};
```

The entering and exiting families are Fade, Bounce, Flip, LightSpeed, Pinwheel, Roll, Rotate, Slide, Stretch and Zoom. Variants are typed by direction, axis, corner or zoom style. Flip uses a planar projection on both renderers. Build your own clip with `Entering::keyframes` or `Exiting::keyframes`, or override its endpoints with `Pose`. Settings include duration, delay, a stable per-key random delay, easing, spring and reduced motion. `on_finish(action)` sends an `AnimationEnd` to the scene. `Action::animation_outcome` reports its phase and whether it finished or was interrupted.

`LayoutTransition` animates a keyed node when its container's layout inputs change, for example after a reorder, insertion or gap change. Ancestor resizes and moves follow the new layout directly. This keeps transitions inside a panel independent of a sidebar toggle or window resize. It provides Linear, Sequenced with reversible axis order, Fading, Jumping, Curved with four easing curves, and EntryExit with independent clips. The renderer animates the visual position and size while layout uses the destination. Keep keys stable when reordering.

`AnimatedNumber` and determinate `ProgressRing` retarget from the displayed value. `NumberFormat` sets decimal places, separators, prefix and suffix. A reserved width helps when digit counts change. A ring without a value displays an indeterminate arc. Give the ring a label for its progressbar semantics. All these examples are available in **Animation** in both Storybooks.

## Suspense and service scopes

A render helper can return `RenderResult<T>`. `Suspense::render` and `Scope::suspense` show a fallback until a `Suspension` becomes ready. Resolve a typed `Resource<T>` with its `Resolve<T>` handle, or use `Suspension::pending` and `Resume` for custom integrations. Keep the pending resource in app state or a memo. With `Resource<Result<T, E>>` the completed view chooses how to display errors.

```rust
use ffcrate::{Model, Node, Resource, Suspense, View, view};

fn report(model: &Model, view: &View, resource: &Resource<String>) -> Node {
    Suspense::render(model, view, || view! { <Skeleton/> }, || {
        let name = resource.read()?;
        Ok(view! { <Text text={name.as_str()}/> })
    })
}
```

`Services` binds types or trait objects to instances. Set application bindings with `Model::with_services`. Use `Services::inject` at the composition root and `Scope::use_service` in a component. `provide_services` gives descendants local overrides during render and event dispatch. The Data loading story replaces a report adapter in one scope and exercises pending, successful and failed results.

## Layers and retained portals

`Popup` and `Popover` are anchored by a widget key. `Tooltip` uses the same placement engine and opens from hover or keyboard focus in the active layer. Dialogs, popups and popovers suppress hover behind them. `Dialog` keeps Tab inside the active layer and returns focus when it closes. Supply an action ID with `on_dismiss` and close the layer when the scene receives it.

```rust
use ffcrate::{GlobalId, Layer, Node, Placement, view};

fn place_draft(floating: bool, draft: &str) -> Node {
    let id = GlobalId::new(200);
    let layer = floating.then(|| Layer::anchored(100, Placement::Below));
    view! {
        <Portal id={id} layer={layer}>
            <Input width={240.0} text={draft}/>
        </Portal>
    }
}
```

`GlobalId` is stable across physical parents within one window. Mount each ID once, and keep the node kind and explicit widget keys stable during a move. For a component with hooks, use `Scope::render_retained` with the same ID in render and dispatch. It tracks `Model` reads and reuses the view while those reads and its explicit inputs stay equal. Include external props and values from a provider in the explicit inputs when they influence the view.

The DOM host moves the existing element and uses `moveBefore` where available. Its fallback retains the element and restores focus and text selection when the browser resets them. The native Canvas host keeps editor state, keys and hook lifetimes, then paints the subtree at its new bounds.

For a custom panel in a `Stack`, set `pointer_boundary` on the foreground `View` to capture presses across its surface. Its child controls remain interactive, and the backdrop receives presses in the exposed area. Popup, Popover and Dialog use the bounds of the rendered panel for outside dismissal.

## Activity tables

`ffcrate-table` supplies typed `Column<T>` definitions, stable row IDs, controlled sorting and selection, and a virtualized body below a fixed header. Use `DateRange::parse` for inclusive local calendar dates with optional endpoints. Rows can use the calendar date supplied by their data adapter. A selection action is `ActionKind::ItemPress` with the row ID in `Action::item`. The Activity table story demonstrates filtering, validation and sorting on both hosts.

Use `Table::date_time_period(range, timestamp)` to filter by an inclusive `TemporalRange<DateTime>`. The timestamp function returns the civil date and time associated with each row.

## Charts

Add the first-party `ffcrate-charts` crate when an application needs charts. Its Rust geometry and hit testing drive native Canvas, server-rendered SVG and the live DOM. The crate works with `no_std` and `alloc` and uses the same color scales as the rest of FFCrate. Open **Charts** in Storybook to try the available families.

```rust
use ffcrate::{Node, view};
use ffcrate_charts::{Cartesian, Chart, ChartState, LineStyle, Sample, Series, SeriesData};

fn output_chart(state: &ChartState) -> Node {
    let actual = [Sample::new(0.0, 125.0), Sample::gap(1.0), Sample::new(2.0, 156.0)];
    let target = [Sample::new(0.0, 140.0), Sample::new(2.0, 150.0)];
    let series = [
        Series::new(1, "Actual", SeriesData::Line(&actual, LineStyle::Linear)),
        Series::new(2, "Target", SeriesData::Line(&target, LineStyle::StepAfter)),
    ];
    let plot = Chart::new(500, 501, "Items completed by project", Cartesian::new(&series))
        .brush(true)
        .render(state);
    view! { <View>{plot}</View> }
}
```

| Family | API and supported forms |
| --- | --- |
| Series over time | Lines, steps, areas with optional stacking, ranges or confidence bands, horizontal reference lines, and sparklines with `Cartesian::axes(false)` |
| Comparisons | Horizontal and vertical grouped, stacked and percentage bars, lollipop, waterfall, Pareto with a secondary axis, and bullet KPI with a target |
| Quality and distributions | Scatter, bubble, histogram, box plot with Tukey whiskers, violin density, error bars, I-MR and X-bar/R helpers |
| Timeline data | State timeline, parallel plan and actual Gantt tracks, and heatmap |
| Composition and relationships | Pie, donut, funnel, radar, treemap, sunburst, Sankey and network |
| Specialized | Candlestick and OHLC, equirectangular projection for supplied map regions and markers, orthographic mesh surfaces |

Use `Axis` for linear or logarithmic scales and labels for numbers, categories, percentages and civil time. `Domain::date_time` connects a date and time picker to the chart's time axis. Configure dark or light colors with `.theme` or supply `ChartColors`. In `Scene::update`, forward actions to `Chart::update` and keep the `ChartState` per window. Legends toggle series. Use the pointer or keyboard to inspect marks. Set `.brush(true)` on a horizontal time axis for drag selection, then use **Zoom to selection** or **Reset zoom**.

`Chart::prepare` returns a `ChartFrame` with shared plot geometry and hit regions. Use `render_prepared` and `update_prepared` to reuse a frame while data, axes, size, series visibility and zoom remain stable. Sort line data by X to index the visible window efficiently. Use `Sample::gap` to split paths, and `Sample::key` to preserve mark identity when observations are reordered. `point_budget` bounds sampling within continuous runs while preserving their endpoints and extrema. Stacked series align observations by X.

Choose **Show data** to inspect the paginated source table. `Chart::data()` returns the underlying rows, `to_csv()` exports them, and `to_svg(state)` exports the current geometry and viewport. The Storybook exposes both exports. Control chart helpers cover two-point moving ranges and equal-sized subgroups of 2–10 observations. [NIST control charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc31.htm)

## Notifications

`ffcrate-notifications` provides in-app toasts and typed system notification requests. Mount `ToastViewport` in a window and use a `ToastQueue` for loading, progress, error, success and undo messages. A toast keeps its key when its content changes, and the timer pauses while the user interacts with it.

Set the banner limit with `ToastQueue::new(visible, pending)` or change it at runtime with `set_visible_limit`. The overflow button shows how many notifications are waiting. Handle `ToastViewport::list_request` with `WindowCommand::Show` and use `render_list` for a separate desktop window. Web and mobile can pass the requested visibility to `list_open` for an in-app dialog.

Send a `WindowCommand::Notification` for system delivery, permission, inventory, cancellation or scheduling on supported hosts. The package includes APNs registration and a Web Push service worker. Open **Notifications** in the native or web Storybook to explore the queue and system capabilities. [API examples and host setup](crates/platform/notifications/README.md)

## System services

Open **System services** in Storybook to check capabilities, read device state, play bundled media, capture a video frame, transform an image, or test the offline map. The web story also has a private-file round trip. Device access and system dialogs depend on the host's capabilities and permissions.

A scene sends `ffcrate::system::Request` through `WindowCommand::System`. The host responds with the supplied action ID and a `system::Reply`. An application can detect support with `Request::capabilities` and handle unavailable hardware or denied permissions separately.

```rust
use ffcrate::{Action, WindowCommand, system::{Battery, Request}};

const BATTERY: u64 = 20;

fn request_battery(commands: &mut Vec<WindowCommand>) {
    commands.push(Battery::read(BATTERY).into());
}

fn battery_result(action: &Action) -> Option<Battery> {
    if action.id != BATTERY { return None; }
    Battery::from_reply(&action.system_reply()?)
}
```

`ffcrate-system` owns the native request protocol. `ffcrate-audio` provides playback and recording. `ffcrate-video` provides a player, inline surfaces and thumbnails. `ffcrate-media` covers camera capture, image transforms and Live Photos. `ffcrate-image` contains the portable pixel operations, `ffcrate-crypto` contains hashing and key derivation, and `ffcrate-maps` projects tiles and markers onto a `Node` tree. Use `routing::Inbox` to hold a validated app link through sign-in, `mobile::background::schedule_with` for constrained OS jobs, and `Catalog::preferred` to resolve only languages the app translates. [Platform coverage and configuration](docs/platform-services.md) · [Realtime connections, media and data](docs/realtime-media-and-data.md)

See [platform extensions](docs/platform-extensions.md) for network monitoring, OAuth sessions, app metadata, embedded hosts, accessibility and document services.
See [application services](docs/application-services.md) for the share inbox, resumable downloads, speech, graphics, release diagnostics and TestKit.

## Files, data and media

| Package | Use |
| --- | --- |
| `ffcrate-storage` | Typed mmap key-value log, atomic batches, checksums, subscriptions and backups. `SharedStore::with` serializes operations between processes with a file lock |
| `ffcrate-files` | `File`, `Directory`, local file URIs, streaming handles and application paths |
| `ffcrate-secrets` | Keychain, Android Keystore and Windows Credential Manager |
| `ffcrate-local-auth` | Native user presence through Apple LocalAuthentication, Android BiometricPrompt and Windows Hello |
| `ffcrate-db` | Composable typed SQLite queries, transactions and migrations. Observable record pages also work through IndexedDB on the web |
| `ffcrate-assets` | Bundled bytes, local files and bounded HTTPS downloads |
| `ffcrate-cache` | Byte limits, group paths, lightweight usage counts and persisted last-access order |
| `ffcrate-pickers` | Document and photo requests with selected, cancelled and failed results |
| `ffcrate-media-library` | App-owned albums, Apple Photos and Android MediaStore |

Enable `db` for local SQLite. Compose reads with `Table::query`, `filter` and `select`, execute with `Connection::fetch`, and use `Connection::apply` for writes. [Compose SQLite queries](docs/guides/sqlite-queries.md)

Enable `cache` on the main `ffcrate` package to give existing `Image` nodes a native HTTPS cache. The host creates a default cache when it opens. Call `assets::images::configure` before starting the host to set the folder, group budgets, one-file budget and decoded image budget. `Images::disk()` gives the shared cache for file groups. The disk cache evicts the least recently accessed entry and records each disk access. Oversized downloads can be displayed from bounded temporary storage. The browser host stores image bytes in IndexedDB and bounds decoded Canvas images separately.

```rust
use ffcrate::{assets::images, cache::{GroupConfig, Limits}};

fn configure_images() -> std::io::Result<()> {
    let paths = ffcrate::files::Paths::desktop("com.example.projects")?;
    let mut settings = images::Settings::new(paths.cache.path().join("assets"));
    settings.disk.groups[0].limits = Limits {
        max_item_bytes: Some(8 * 1024 * 1024),
        max_total_bytes: Some(192 * 1024 * 1024),
    };
    settings.disk = settings.disk
        .max_total_bytes(256 * 1024 * 1024)
        .group(GroupConfig::new("reports", Limits::default()));
    images::configure(settings)?;
    Ok(())
}
```

Use `disk().stats()` for group usage and `disk().entries("images")` for paths, sizes and access times. `disk().clear("reports")` clears the report group. `Images::clear()` clears photo data and invalidates requests pending at the time of the call.

Open one long-lived `Store` per profile for fast synchronous reads. Use `Durability::Sync` for writes that must finish synchronizing before returning or call `sync()` after a series of buffered writes. Compare the two modes independently.

```sh
cargo run --locked --offline --release -p ffcrate-storage --example benchmark
```

On iOS declare photo-library and Face ID usage descriptions before requesting those capabilities. Android system storage, media and authentication calls run through the Activity bridge. Windows Hello can use a PIN, so strict biometrics-only policy is available on Apple and Android. Use Keychain access control or an authenticated Android Keystore key for secrets gated by biometrics. See the [storage and media documentation](http://127.0.0.1:4392/libraries/storage-options/).

## Navigation stack

Load the same stack name and root route in the scene's `view` and `update`. Use `render` to build the current `Screen`. Each window can have multiple independent stacks.

```rust
use ffcrate::{Model, NavigationStack, Node, View, view};

fn screen(model: &Model, view: &View) -> Node {
    let stack = NavigationStack::load(model, view.window, "orders", "list");
    stack.render(|screen| view! {
        <Column>
            <Text text={screen.route()}/>
            <Input key={screen.key(1)} placeholder="Draft notes"/>
        </Column>
    })
}

fn open_order(model: &mut Model, window: u64, order: &str) {
    let mut stack = NavigationStack::load(model, window, "orders", "list");
    let details = stack.push(model, "details");
    details.set(model, "order", order);
}
```

| Operation | Result |
| --- | --- |
| `push(model, route)` | Opens a new instance at the top, even if the route is already in the stack |
| `pop(model)` | Removes the current instance and returns to the previous one. Returns `false` at the root |
| `replace(model, route)` | Substitutes the current screen with a fresh instance at the same depth |
| `pop_to_root(model)` | Returns to the first instance and drops the entries above it |
| `current()`, `entries()`, `can_pop()` | Read the active entry, build a breadcrumb or enable a Back button |

Pass stable screen-local IDs to `Screen::key` for keyed editors and scroll views. Drafts, selections, undo history and scrolling stay separate for repeated visits to a route. Use `Screen::get` and `Screen::set` for application values associated with that visit. The host model holds the stack and screen values through Fast Refresh. Popped screen values and widget buffers are retired. Saving a workspace between application launches requires application-level storage.

## Multiline inputs

Use `TextAreaGrowth` on a text area or a controlled `Field`. Wrapped lines count toward the row limit. The height cap includes padding. Overflow scrolls inside the editor, and typing resumes following the caret after you scroll. Set `height` after `auto_grow` for a fixed-height editor.

```rust
use ffcrate::{Edges, TextAreaGrowth, view};

let message = view! {
    <TextArea key={10} action={11} accessible_name="Message" placeholder="Write a message"
        auto_grow={TextAreaGrowth::new(1, 5).max_height(130.0)}
        padding_edges={Edges { top: 8.0, right: 15.0, bottom: 8.0, left: 12.0 }} />
};
```

`Field` and `Node` both accept `padding`, `padding_xy` and `padding_edges`. On iOS and Android a docked keyboard reveals the focused editor in its enclosing scroll view or shifts the canvas enough to expose it. Custom native hosts can report the keyboard boundary through `Ui::set_keyboard_viewport`. The DOM renderer emits CSS `field-sizing` and the browser adapter in `web::EDITORS_BROWSER` provides a fallback and handles visual-viewport changes. Try **Chat composer** in Storybook.

### Keyboard-aware chat

Wrap a footer in `KeyboardStickyView` to move it above the docked keyboard. Pair it with `KeyboardChatScrollView::with_composer` to reserve its measured height in the message list. Give the pair a fixed height or let it fill a bounded parent. Render messages from oldest to newest.

```rust
use ffcrate::{KeyboardChatScrollView, KeyboardStickyView, view};

let history = view! { <Text text="Project started" /> };
let messages = KeyboardChatScrollView::new(12, [history])
    .gap(6.0)
    .with_composer(KeyboardStickyView::new(message).keyboard_gap(8.0))
    .flex(1.0);
let chat = view! { <View flex={1.0}>{messages}</View> };
```

The list starts at the newest message. Its default `WhenAtEnd` behavior follows the latest messages while the reader is near the end and preserves the scroll position while they read older messages. Set `KeyboardLiftBehavior::Always` to keep the same content at the bottom edge when the viewport changes. Growing the composer follows the same scroll policy. In **Chat composer**, try typing, sending a message, and scrolling through history while the keyboard stays open.

iOS uses the UIKit keyboard animation curve and duration. Android 11 and later uses the system IME animation insets. Android 8 through 10 uses the available keyboard geometry when the window insets change. Web Storybook uses the browser's `VisualViewport` through the editor adapter.

## Rich text and Markdown

A `RichDocument` can hold styled text, links, images and inline components. Attach it to a `Node::label`, `Node::input` or `Node::text_area`. An input normalizes line breaks to spaces. A keyed text area retains its selection and undo history. `WindowCommand::Edit` applies colors, highlight, font size, bold and image geometry. Use `RichCommand::ReplaceDocument` to import a whole document as one undo step, or `RichCommand::Insert` to insert it at the selection. A rich change action carries the edited document in `action.rich`.

```rust
use ffcrate::{RichDocument, view};

let source = "# Project notes\n\n**Project Atlas** is ready. ![Sample](sample.png)";
let document = RichDocument::from_markdown_with_images(source, |reference| {
    (reference == "sample.png").then(|| "assets/sample.png".into())
});
let portable = document.to_markdown();
let editor = view! { <TextArea key={3} action={3} document={document}/> };
```

| Markdown import and export | Behavior |
| --- | --- |
| Paragraphs, ATX headings and quoted lines | Preserves text and visual hierarchy |
| Simple unordered and numbered items | Keeps item prefixes and line order |
| Bold, italic, inline links and inline code | Stores styled runs and link destinations |
| Fenced code | Preserves code as monospaced text and selects a suitable fence on export |
| Image references | Keeps the destination and alt text. `from_markdown` shows a placeholder. `from_markdown_with_images` accepts a resolver for trusted image assets |

Markdown is a portable representation. Custom fonts, colors, highlights, image dimensions, crops and fit belong to the rich document. Inline widgets export as their labels. The parser covers this subset of CommonMark and preserves unsupported syntax as text where possible, including HTML. Complex nested lists, tables, reference-style links and fence language tags are outside the supported subset.

## HTML documents and embedded pages

Use `ffcrate-html` to parse an HTML fragment once and render it as FFCrate views. Pass the measured content width when rendering again after a resize. The renderer handles inherited styles, tag and class overrides, nested lists, images, links, table spans, subscripts, superscripts, and a subset of TeX. The document parser discards executable elements and event attributes.

```rust
use ffcrate::view;
use ffcrate_html::{Document, Renderer};

let document = Document::parse("<p>Check H<sub>2</sub>O before release.</p>")?;
let markup = Renderer::new(72, 560.0)
    .base_url("https://school.example/lessons/")
    .lesson_markup(true)
    .on_link(40)
    .render(&document);
let content = view! { <ScrollView>{markup}</ScrollView> };
```

`lesson_markup` preserves blank paragraphs, recognizes lesson callouts and `data-direction`, and applies the lesson list spacing. Use `Document::restore_inline_marks` with ordered structured text runs when a saved HTML projection lost its formatting. `Renderer::tag` lets an application render custom blocks or inline widgets. `resolve_with` exposes the decoded resource reference, resolved URL, and image size bucket for an application CDN adapter. Link actions carry the resolved URL in `Action::value`.

Use the `webview` feature and `Node::web_view` for pages that need a full browser. Supply a stable key, a title, and a child for hosts without an embedded browser. Inline documents use a fixed content security policy. Remote pages can opt into scripts, native navigation origins, and a message action. Native messages from the original origin arrive as `ActionKind::WebMessage`. The page can use `window.postMessage(value, location.origin)` for text or JSON-serializable values.

| Host | Embedded page |
| --- | --- |
| macOS and iOS | System WKWebView with inline media, a per-view nonpersistent store, and checked top-level navigation and messages |
| Android | System WebView with checked navigation, an origin-targeted message port, and inline media |
| Web | Sandboxed iframe with an opaque origin. Scripts and fullscreen are separately configurable |
| Windows | Opt-in WebView2 Evergreen with an InPrivate browser profile. Remote views offer **Open in browser** when the embedded surface is unavailable |

Canvas hosts show a supplied fallback child when an embedded surface is unavailable. A remote view with no fallback child displays **Open in browser**. The browser sandbox limits integrations that require a same-origin frame session. [WKWebView](https://developer.apple.com/documentation/webkit/wkwebview)

### WebView2 on Windows

Enable `ffcrate/webview2` in an application that needs embedded pages. Set `FFCRATE_WEBVIEW2_SDK` to the extracted [Microsoft.Web.WebView2 SDK](https://www.nuget.org/packages/Microsoft.Web.WebView2) directory containing `build/native`. The MSVC target links the official loader statically. Windows GNU/LLVM targets stage the official `WebView2Loader.dll` next to the application. Include that DLL in the staging directory when signing an MSIX built with GNU/LLVM. All WebView2 builds use the Evergreen Runtime installed on the computer.

```powershell
$env:FFCRATE_WEBVIEW2_SDK = "C:\SDK\Microsoft.Web.WebView2"
cargo build --locked --offline --release -p ffcrate-gallery --no-default-features --features webview2
```

Open **HTML and WebView** to try the local document and the remote example. A standard Windows build uses the FFCrate fallback views. On WebView2, the shared `WebView` message API accepts messages from the configured source origin. [WebView2 deployment](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)

## Context menu previews

Attach `ContextMenu::new(items).preview(MenuPreview::default())` to the source node. Right-click or hold the source to lift its preview. The menu and background blur animate when opening and closing. The preview scrolls at the source size when it exceeds the available space. Use `MenuReaction` to add quick reactions. Items and reactions both deliver `MenuSelect`. A reaction also supplies its emoji as the action value.

`Portal::scoped` evaluates a child under its source providers with a stable `GlobalId`. When another branch builds the content, capture its source providers with `Scope::capture_contexts` and pass that snapshot to `Portal::with_contexts`. A full snapshot includes scoped services. Use `ContextSnapshot::only` with typed context keys to forward a subset. Build the same subtree during event dispatch so it observes the same providers and state.

Try **HTML and WebView** and **Context preview** in the native and web Storybooks.

## Palette, utility classes and transitions

`Hue` defines the palette. **Colors** lists the fixed shades. **Semantic tokens** shows how each role maps to those shades in both themes. Graphite supplies the base surfaces and text. Steel supplies the light-theme accent and Copper supplies the dark-theme accent. The Neutral scale includes `neutral-0` for white and `neutral-1000` for black.

`ColorRole::shade(theme)` maps each semantic role to a palette shade. `ColorRole::resolve(theme)` produces the paint color. For example, `text-positive` uses `emerald-800` in light mode and `emerald-300` in dark mode. `text-danger` uses `red-900` and `red-300`. The `ripple` alias uses the foreground shade with opacity. Pick a fixed shade such as `bg-steel-700` when the color should stay the same across themes.

Use `class` for literal utility rules in `view!`. Use `classes!` and `Node::classes` for typed rule sets selected by Rust expressions. The macro checks names during compilation. The window resolves semantic colors and interaction conditions when it draws the tree. Base rules apply first, then matching condition rules in declaration order, then explicit component properties.

```rust
use ffcrate::{Node, Theme, view};

fn badges(dark: bool) -> Node {
    let theme = if dark { Theme::Dark } else { Theme::Light };
    view! {
        <Row theme={theme} class="flex-row gap-3 p-4 bg-surface">
            <Text class="font-semibold text-primary" text={"Quality checks"}/>
            <Text class="bg-positive-soft text-positive px-2 rounded" text={"Ready"}/>
        </Row>
    }
}
```

In Rust builders, use `background_role`, `color_role` or `border_role` when the role is chosen dynamically. Resolve a role directly with `ColorRole::resolve` when a platform API or document needs a concrete color. Pair `bg-accent` with `text-on-accent` for primary actions and use `bg-control` for secondary actions. The `ripple` class uses the same palette for native press feedback.

Spacing classes use four logical pixels per unit. Apply `grid-cols-3` to a `Grid` for three equal columns. Available conditions include `light:`, `dark:`, `hover:`, `focus:`, `pressed:` and `disabled:`. Combine conditions such as `dark:hover:bg-steel-800`. Headless hosts can set the theme at the root.

Use `Node::transition(Transition::new(Animate::Width, 200))` with a stable key and change the node's target width. Targets include width, height, opacity, translation and foreground or background color. A new target starts from the sampled value of the running transition. Width and height animate between explicit values. The desktop host reads the system's motion preference when a window opens.

## Functional components and hooks

Start with the short forms inside `#[component]`. Bind values and actions with a top-level `let`. The binding name supplies the key. Write `use_effect`, `use_imperative_handle` and `use_debug_value` as top-level statements. The macro adds the runtime scope for short hooks and `<Suspense>`. Declare `cx: &mut Scope<'_>` for direct access or use `#[component(my_scope)]` to name an existing parameter. Run the root with `ComponentScene::new(key, component)`, or pass the same instance key to `Scope::render` and `Scope::dispatch` inside an existing `Scene`.

```rust
use ffcrate::{Node, component, view};

#[component]
fn counter() -> Node {
    let presses = use_state(|| 0_u32);
    let increment = on_press(|event| {
        presses.update(event, |count| count + 1);
    });
    view! {
        <Pressable action={increment} key={increment} class="p-3 rounded-lg bg-accent">
            <Text class="text-on-accent">{presses.get()}</Text>
        </Pressable>
    }
}
```

| Hook | Use it for | API and behavior |
| --- | --- | --- |
| `use_state(initializer)` | Local state that survives re-evaluation and Fast Refresh | Returns `State<T>`. Read with `get()`. Write with `set(event, value)` or update the latest value with `update(event, f)`. A slot is scoped by window, component key and binding name. A pure initializer supplies the default until the first write |
| `use_derived(compute)` | A value computed from current state or props | Returns the expression's value on each evaluation. Host tasks and worklets can run expensive or blocking calculations |
| `use_memo(dependencies, compute)` | Reuse a calculation between evaluations | Returns `Rc<T>`. Recomputes when the dependencies differ by `PartialEq`. Use a tuple for multiple values |
| `use_ref(initializer)` | Mutable component-local data | Returns a stable `Rc<RefCell<T>>`. Changes through the ref do not request a redraw |
| `use_element_ref()` | Control a mounted child | Attach the handle with `Node::reference`. Use `focus` or `select_all` with a host command queue |
| `use_effect(dependencies, setup)` | Connect to external resources after commit | Each call site has a slot. `setup` receives the command queue and returns `None` or a boxed cleanup. Cleanup runs on dependency change or unmount. `()` ties the effect to the component mount |
| `use_context(&CONTEXT)` | Read the nearest typed provider | Define a `Context<T>` with a fallback and use `cx.provide_context(&CONTEXT, value, ...)` around the descendant evaluation |
| `use_imperative_ref::<T>()` | Pass a typed handle to a child | The parent reads `current()` after mounting and calls the methods the child exposed |
| `use_imperative_handle(&handle, dependencies, create)` | Publish a child's operations | Each call site has a slot. Replaces the handle after commit when dependencies change and clears it after unmount |
| `use_sync_external_store(identity, subscribe, snapshot, server_snapshot)` | Subscribe to state owned outside the scene | `subscribe` receives a `StoreSignal` and returns a boxed unsubscribe. SSR and the first hydration use `server_snapshot`. Call `notify` to schedule a new snapshot on the owning window |
| `use_debug_value(format)` | Show a value in DevTools | Receives a formatting closure in development builds. A named call adds a label |
| `cx.use_service::<T>()` | Resolve a service by type | The nearest scope override takes precedence over the application binding |
| `cx.use_safe_area()` | Read the content root and system insets for the current window | Works with the standalone `safe-area` feature. A change to keyboard visibility alone keeps this measurement stable |
| `cx.use_dimensions()` | Read logical window, root, screen and visible dimensions | Includes scale and safe-area insets for this window |
| `cx.use_orientation()` | Read the device pose and display orientation | A missing sensor returns `DeviceOrientation::Unknown` |
| `cx.use_viewport()` | Read dimensions and orientation atomically | Returns a shared snapshot revision for layout calculations |
| `use_worklet(PROGRAM_ID)` | A handle to a named background thread | Returns a `Worklet`. Its binding name identifies the lane within the component. Use `spawn`, `run`, `cancel` and `stop` during an event and observe messages with `cx.on_worklet` |
| `on_press(handler)`, `on(kind, handler)` | Handle a press or another action | Return the action ID for the view. The handler receives a `HookEvent` with the action, model and command queue |

Use named `Scope` methods in ordinary helpers, when several calls in one component need stable item keys, or when callers share a key. For example, `let filter = cx.use_state("query", String::new)` reads the existing `"query"` slot after a variable rename. See the [hook reference](http://127.0.0.1:4392/libraries/hooks/#api) for each explicit form and when to use it.

`HookValue` implements built-in storage for strings, booleans, common signed and unsigned integers and floats. For application data, implement `SCHEMA`, `encode` and `decode`. Reordering bindings keeps state. Renaming a binding changes its slot. Change the schema name when the encoding changes and an older value should fall back to the initializer.

```rust
use ffcrate::{Node, component, hooks::Scope, view};

#[component]
fn title_editor(cx: &mut Scope<'_>) -> Node {
    let request = use_state(|| 0_u32);
    let title = use_element_ref();
    let revision = *request.get();
    use_effect(revision, move |commands| {
        if revision > 0 {
            title.select_all(commands);
        }
        None
    });
    let select = on_press(|event| {
        request.update(event, |previous| previous.saturating_add(1));
    });
    view! {
        <Column>
            <Input reference={title} placeholder="Title"/>
            <Button key={select} action={select} label="Select title"/>
        </Column>
    }
}
```

Refs, memoized data and effects are local to the UI runtime. A development scene replacement cleans up the previous effects before unloading that module, then recreates them in the new one. Serialized `use_state` values continue through the host model. Server HTML rendering skips the commit phase.

### DevTools

Open **Dev menu** in a debug Storybook and choose **Inspect element**. Tap a control or any painted view to highlight its bounds and padding and inspect its properties. Select a parent to walk up the hierarchy. **Touch targets** outlines the interactive areas. **Move up** or **Move down** makes room to select covered elements. **Open in DevTools** carries the selection into the component tree.

Press **F12** in a desktop app with `Application::devtools()` to open DevTools in a separate window. On mobile, choose **Open DevTools** from the developer menu. In the debug web Canvas, choose **Inspect**. Use **Open in window** and **Show in app** to switch between the two layouts. Mobile hosts present the separate DevTools window as a screen in the app's window stack. A web browser can open the separate window as a tab or require permission for pop-ups.

Choose **Select an element to inspect**, then click or tap a control in the app. DevTools selects it in the component tree. **Copy element reference** copies the route, element ID, view path, and source location when available. Paste the reference into a chat with a description of the change you want. Give a control an explicit `key` if you need its ID to survive reordering. Unkeyed views use a path that can change when their siblings move.

Select `CounterView` to inspect its state and memo. **Show views** includes layout and control nodes. Use **Edit** and **Apply** to change scalar or string `use_state` values or fields under **Model state**. The **Appearance** section edits a keyed component or view in the current window and route. **Reset appearance** restores its scene styles. **Profiler** records evaluations, changes and their duration. Drag the web panel by its header or move it with the arrow keys when the header is focused.

Choose **Show performance monitor** in the developer menu. The compact panel shows **RAM**, **Views**, and callback graphs for **UI** and **BG**. Tap its top row to expand or collapse it, or drag the same row to move it. **Overview** explains the view ratio and shows recent timings. **Threads** lists registered threads and lets you choose the next compact background graph.

Choose **Record a performance trace** in the developer menu to go straight to **Trace**. Select **Start recording**, reproduce the interaction, then select **Stop recording** and **Copy trace JSON**. Native Storybook also offers **Save trace and copy path**. Recording continues with the overlay collapsed. Open the JSON in a Chrome Trace-compatible viewer.

Open **Diagnostics** in a debug Storybook to exercise missed UI callbacks, a blocked event loop, duplicate keys, application reports and worker failures. The web story also exercises exceptions, rejected promises and failed assets. The developer notice shows at the bottom of the application. Open it for the route and any measured timings or source context. **Dev menu → Diagnostics** also opens the history. Enable diagnostics in a native debug app with `Application::devtools()` or `devtools_with_monitor`. Fast Refresh reports compiler and scene-loading failures with source excerpts when available. Once the scene reloads successfully, its failure notices clear and their history remains available.

The native developer menu shows **Fast Refresh** when the application uses a reloadable scene. It displays the watched checkout or mobile staging path, and the active scene library when one is loaded. On desktop, set `FFCRATE_DEV_CARGO` before launching the app to choose the Cargo executable or wrapper used by the watcher. The mobile and Wasm build scripts accept the same variable. [Parallel worktrees](docs/guides/project-structure.md#worktrees) · [Mobile scene replacement](docs/architecture/mobile.md#development-scene-replacement)

Send `WindowCommand::DebugDiagnostic(Report::warning("..."))` from a debug scene to report an application warning. Use `Report::error` for errors and `SourceFrame::excerpt` to supply a source excerpt around a known line. The debug host handles display and history. Keep release debugging symbols and source maps with the artifacts that identify the exact build.

`#[component]` registers the name of a function in DevTools, with or without a hook scope. `Scope::render` can also infer the name of a Rust function passed directly. For a struct-backed view, call `Node::component_type::<Self>()` on its root. Use `Node::named_component("CounterView")` to choose a name explicitly. These names use the existing layout node and are recorded in development builds.

**Threads & FPS** graphs how many display or event-loop callbacks each registered thread handled in a second. Desktop tracks the UI, managed workers, worklets, tasks and Fast Refresh. The web tracks the browser main thread and workers created by its worklet host. Register your own native loops through `ThreadMonitor::probe`. Use **Thread load** in either Storybook to run separate 30-second and 45-second CPU-bound workloads that update the UI each second and then exit. The graph retains the finished worker briefly.

Run the browser inspector with automatic rebuilds after a source edit.

```sh
cargo run --locked --offline -p ffcrate-web-storybook -- dev 127.0.0.1:0
```

The web panel measures `requestAnimationFrame` callbacks on the browser's main thread, live Rust heap and the capacity of linear Wasm memory. Enable the native menu in your own debug app with `Application::devtools()` and a button whose action is `ffcrate::devtools::TOGGLE_DEV_MENU`. To monitor an application-owned loop, share a `ThreadMonitor` with `Application::devtools_with_monitor()` and register a probe from the thread itself.

### Worklets

Register a Rust handler on the desktop host with `Application::worklet`. In a component, bind it with `let worker = use_worklet(PROGRAM_ID)`. Invoke `worker.spawn(event)` to create the named thread, then `worker.run(event, input)` to queue a job. Use `cancel` to request cooperative cancellation and `stop` to retire the thread. The handler can call `context.cancelled()` and `context.report(value)`. Handle its messages on the UI thread with `cx.on_worklet(&worker, |event| { ... })`. `desktop::SharedValue<T>` provides host-owned snapshots for passing values between Rust threads.

The native host owns thread handlers and retires a window's threads when it closes. Jobs and progress carry owned values through the scene ABI, so Fast Refresh can replace the scene while a thread is working.

## File routes and deep links

Use `file_routes!("src/pages", ROUTES, Page)` with a `PAGE: Page` constant in each screen file. `index.rs` represents its directory, `[id].rs` defines a parameter, and a terminal `[...path].rs` catches a path suffix. `routing::recognize(ROUTES, path)` returns the page and decoded parameters. Add `println!("cargo:rerun-if-changed=src/pages");` to the package build script to track newly added route files. The shared Storybook catalogue contains examples of index, static and parameter routes.

Add a `_layout.rs` file to the root or any directory to wrap its pages in a shared layout. Export a `layout` function and insert the supplied Slot where the child belongs.

```rust
// src/pages/[region]/orders/_layout.rs
use ffcrate::{Node, hooks::Scope, routing::LayoutMatch, view};

pub(super) fn layout(cx: &mut Scope<'_>, scope: LayoutMatch<'_>, slot: Node) -> Node {
    let region = scope.param("region").unwrap_or("All orders");
    view! {
        <Column>
            <Text text={region}/>
            <ScrollView key={cx.action("orders")} height={280.0}>{slot}</ScrollView>
        </Column>
    }
}
```

In `Scene::view`, call `matched.render_layouts(model, view, page)`. In `Scene::update`, call `matched.dispatch_layouts(model, action, commands)` to handle layout actions. The router nests layouts from the root to the active page. Shared layouts keep their hooks and keyed scroll views when the child route changes. Each distinct set of layout parameters has its own identity. Use a keyed scroll region outside the Slot to keep a sidebar or log mounted. For manual composition, use `routing::Slot` with an explicit `GlobalId`.

Open **File layouts** in either Storybook. Enter a workspace draft, scroll both logs and switch between Summary and Details. [Web Storybook](http://127.0.0.1:4392/playground/file-layouts/reports/)

Use `DeepLinks::new(scheme, authority, action)` and `Application::deep_links` to accept a custom application URL. `WindowCommand::OpenBrowser` launches an HTTPS URL or a loopback HTTP URL in the default browser. The browser can link back with `Node::app_link`. The scene receives `ActionKind::DeepLink`, with the URL in `Action::value`. Parse it with your `DeepLinks` configuration before taking an application action.

Storybook uses the URL scheme `local.factory.ffcrate.storybook`. The macOS bundle declares it in `CFBundleURLTypes` and the Windows MSIX declares it under `windows.protocol`. For the portable Windows Storybook, run `ffcrate-gallery.exe --register-deep-links` once from its final location. In the native Storybook, open **Deep links** and use **Open demo sign-in**, then **Return to Storybook** in the browser. The local preview serves the example callback page.

## Gestures

`GestureDetector` recognizes tap, double tap, long press, pan, pinch, rotation and fling. The native and browser hosts also deliver hover. Apply `GestureConfig` for movement, velocity, time, pointer-count and axis constraints. Use `Node::on_gesture(gesture, phase, action)` for individual handlers and `Node::on_pointer(action)` for raw streams. `Action::gesture` carries translation, velocity, scale and angle. `GestureComposition::Simultaneous` lets gestures share a target. **Gestures** includes a horizontal pan, rightward fling and a custom L-shaped recognizer.

iOS uses exponential deceleration and a rubber-band boundary. Android uses an OverScroller-style spline and a stretch boundary. Release a fast swipe to start a fling, then touch the same region to catch it. On all native hosts, scroll or hover at the edge to reveal the scrollbar. Drag its thumb to reach any part of the content and let it fade when scrolling ends. Set `.scrollbar(ScrollbarVisibility::Always)` on a `ScrollView` or virtual list to keep the scrollbar visible in a dedicated gutter. The default is `ScrollbarVisibility::Auto`. The browser uses DOM scrolling. [ScrollView playground](http://127.0.0.1:4392/components/scroll-view/#sandbox)

## Drag and drop

`dnd::Sortable` adds sorting to a row, column or grid of custom `Node` values. Choose `Mode::Swap` to exchange two positions or `Mode::Move` to insert at the destination and shift the intervening items. Put a drag handle inside each sortable item so that any other controls remain independently interactive.

```rust
use ffcrate::{Action, Node, dnd::{Mode, Sortable}, view};

fn queue(order: &[u64]) -> Node {
    let queue = Sortable::new(10, 20, Mode::Move);
    let cards: Vec<_> = order.iter().map(|&id| {
        let handle = queue.handle(id, 1000 + id, format!("Card {id}"))
            .child(view! { <Text text="Drag" /> });
        let card = view! { <Row gap={12.0}>{handle}<Text text={format!("Card {id}")} /></Row> };
        queue.item(id, card)
    }).collect();
    queue.container(view! { <View class="gap-2">{cards}</View> })
}

fn update_queue(order: &mut [u64], action: &Action) {
    if action.id == 20 && let Some(change) = action.reorder() {
        let _ = change.apply(order, |id| *id);
    }
}
```

Use unique nonzero keys for the collection, each item, and each handle. Sibling items move as you drag, and a dashed placeholder reserves the dragged item's space in the projected order. The overlay follows the pointer from the original grip and animates into the reserved slot on release. Space or Enter picks up and drops the item with a keyboard, and Escape cancels the drag. Apply the change to scene state when the single reorder action arrives. The inline component keeps its key, including its editors and nested controls. `ffcrate-dnd` provides the order operations in `no_std` code.

`item_with` lets the same view builder render each `ItemPlacement`. Return `None` for `Placeholder` to use the dashed frame or for `Overlay` to preview the inline card. Keep the drag handle and editable controls in `Inline`.

```rust
use ffcrate::{Easing, dnd::{DropAnimation, ItemPlacement, Mode, PickupAnimation, Sortable}, view};

let queue = Sortable::new(10, 20, Mode::Move)
    .pickup_animation(PickupAnimation::tilt())
    .drop_animation(DropAnimation::custom(320, Easing::EaseInOut, 24.0));
let item = queue.item_with(42, |placement| match placement {
    ItemPlacement::Inline => Some(view! { <Row>{queue.handle(42, 1042, "Move order")}</Row> }),
    ItemPlacement::Placeholder => None,
    ItemPlacement::Overlay => Some(view! { <Text text="Order 42" /> }),
});
```

Pickup presets are `lift`, `tilt` and `pop`. `PickupAnimation::custom` takes a target `Pose`, duration and easing. Drop presets are `glide`, `arc` and `snap`. Set the sibling movement with `reflow(duration_ms, easing)`. Both renderers respect reduced-motion preferences.

The native host binds pointer and keyboard input automatically. Browser hosts can serve `web::DND_BROWSER`, call `mountSortable(root, commit)` and pass the three keys to `web::Session::reorder`. Native and Web Storybook both have a **Drag & drop** story with preset controls and custom views.

For a board, apply `Sortable::board(board_key)` to each column with the same nonzero board key. Give each column its own group key and use stable item keys across the board. A drag reserves the card's space in the target column even when it is empty. Handle `Action::transfer()` to move the card between the source and destination collections. `Transfer::apply` updates two vectors of cards and uses `before` as the destination anchor. When `before` is `None`, the card goes at the end.

Browser hosts pass a third callback to `mountSortable(root, commit, transfer)`. Call `web::Session::transfer` with its source, item, destination and optional anchor. Try **Kanban** in either Storybook.

## Hero transitions

Use `Hero::new(GlobalId::new(key))` with `.source(thumbnail)` and `.destination(detail)` to animate a shared view within a window. Render the active endpoint for that key. When opening an overlay from a list, leave a spacer in the thumbnail's slot to preserve its scroll position. The transition interpolates the endpoints' bounds and image crops in both directions. Customize it with `.duration(milliseconds)` and `.easing(easing)`.

`Dialog::cover` fills the application window. The **Hero images** story opens a cropped thumbnail in a window-sized viewer and returns it to the gallery on close or Escape. Browser hosts can serve `web::HERO_BROWSER` and call `prepare()` before a DOM update and `after()` after placing layers on the controller returned by `mountHero(root)`. Both hosts respect reduced-motion preferences.

## Linear gradients and scroll edges

`LinearGradient` draws a gradient behind a view's children. Use normalized points and equally spaced colors, supply ascending `locations`, or construct it with explicit `GradientStop` values and apply it via `Node::gradient`.

```rust
use ffcrate::{Color, ColorRole, Edges, Point, ScrollEdgeFade, view};

let preview = view! {
    <ScrollView height={220.0} content_padding={Edges::all(16.0)}
        scroll_edge_fade={ScrollEdgeFade::new(24.0).color_role(ColorRole::Surface)}>
        <LinearGradient colors={[Color::rgb(28, 47, 64), Color::rgb(71, 117, 149)]}
            start={Point::new(0.0, 0.2)} end={Point::new(1.0, 0.8)} height={280.0} radius={10.0}>
            <Text text={"Project overview"} color={Color::WHITE} padding={16.0}/>
        </LinearGradient>
    </ScrollView>
};
```

`content_padding` scrolls with the content and keeps the clipping region and scrollbar at the edge of the view. `ScrollEdgeFade` uses the scroll axis and fades at the ends with hidden content. Set the fade color to the list's surface color and adjust either length with `.start` and `.end`. Custom DOM hosts can serve `ffcrate::web::SCROLL_EDGES_BROWSER` and call the function returned by `mountScrollEdges(root)` after applying each DOM frame. See **Lists** in Storybook for vertical and horizontal examples. [React Native Linear Gradient](https://github.com/react-native-linear-gradient/react-native-linear-gradient)

## Icons and icon fonts

Use `BuiltinIcon` for standard controls. These icons are vector paths that scale with the requested size and use the component's foreground color. Give an icon-only button its action name so the control is still identifiable without the picture.

```rust
use ffcrate::{BuiltinIcon, Button, ButtonSize};

let dismiss = Button::icon(31, 9, "Dismiss notification", BuiltinIcon::Close)
    .size(ButtonSize::S);
```

Use **Icon Studio** to add several SVGs or bitmaps and optionally attach a static TrueType font. **Build preview** displays the original artwork on the left and the glyphs rendered from the new TTF on the right. **Load example** builds both grids with the packaged FFCrate icon set, including the toolkit vectors, gallery font artwork, documentation icons and app mark. The two grids scroll together. Filter by a name or Unicode codepoint, select a pair and change the glyph tint. **Export TTF and Rust** saves the font and its matching enum.

The same compiler is available as `ffcrate-icon`. This command builds a navigation font, its Rust bindings and the source previews.

```sh
cargo run --locked --offline -p ffcrate-icon-font --bin ffcrate-icon -- \
  --family "Factory Navigation" --enum NavIcon \
  --out target/icons/navigation.ttf --bindings target/icons/navigation.rs \
  --preview-dir target/icons/originals \
  apps/storybook/assets/icon-source/arrow-left.svg \
  apps/storybook/assets/icon-source/arrow-right.svg \
  apps/storybook/assets/icon-source/sidebar.svg
```

Use `--base path/to/existing.ttf` to keep the base glyphs and append icons in unused Private Use Area codepoints. Give each font its own family and enum, then ship the generated source with the matching TTF. Register each font once and import its enum in the application.

```rust
use ffcrate::{Color, Node, desktop::register_font, view};

mod navigation;

fn icon() -> Result<Node, String> {
    register_font("assets/navigation.ttf")?;
    Ok(view! {
        <Icon glyph={navigation::NavIcon::Sidebar} font_size={22.0} color={Color::hex(0x126b51)}/>
    })
}
```

The same enum works in JSX-style markup with `<Icon glyph={navigation::NavIcon::Sidebar} />`. The compiler supplies ordinary TrueType outlines that inherit the node's color. Original colors remain visible in the source preview. The portable importer handles static paths, shapes, groups, transforms and local references. AppKit can handle additional artwork on macOS. For more complex static artwork, specify an Inkscape executable with `--inkscape` or `FFCRATE_INKSCAPE` while authoring, or export a transparent bitmap. Variable fonts, CFF OpenType fonts and collections need a static TrueType instance to serve as a merge base.

[Icon sources](apps/storybook/assets/icon-source) · [Compiler and CLI source](tools/icon-font) · [Icon Studio source](apps/storybook/scene/src/demos/studio.rs)

## Desktop hosting and updates

`Application` routes actions to the scene and hosts native windows. Open additional windows or toggle fullscreen with `WindowCommand`. Use platform file pickers with `FileDialog` and `WindowCommand::ChooseFiles`.

`Worker` schedules periodic work off the UI thread. A configured `MenuBarExtra` keeps the process alive when its last window closes and can show a custom FFCrate popover from the system menu bar or tray. Use `--background` to run Storybook with only the status item.

The optional `ota` feature checks signed HTTPS update indexes and stages full native packages. Use GitHub Pages, public GitHub Release assets or any HTTPS static host. The updater selects the newest verified compatible package from the available sources. macOS uses a signed `.pkg` and Windows uses a signed `.msix`. Storybook accepts `FFCRATE_OTA_SOURCES`, `FFCRATE_OTA_PUBLIC_KEY`, `FFCRATE_OTA_CHANNEL` and `FFCRATE_OTA_VERSION` at build time. The local fixture runs without a live update source.

[Desktop host](crates/ffcrate/src/host/native/mod.rs) · [OTA API](crates/ffcrate/src/distribution/ota/mod.rs) · [Package and index tools](scripts/ota)

## Package a desktop application

`ffcrate-pack` selects the distributable artifacts. The default is **portable**, an archive containing the built app and its resources. **Online** is a small setup app that checks signed HTTPS sources and fetches a whole package. **Offline** carries the same signed package and its signed descriptor. Both installers show transfer progress, package verification, installation and its result in the FFCrate window.

On macOS, setup waits for the system `installer` command and macOS may ask for administrator authorization. On Windows, setup waits for MSIX registration for the current user. Package deployment has an indeterminate indicator while the system works. The completion screen appears after deployment succeeds. Errors stay in the wizard with a retry action.

Pass `--license path/to/LICENSE.txt` to embed an optional UTF-8 agreement of up to 128 KiB in the online and offline installers. **Accept license** unlocks when the end of the agreement is visible. Short agreements that fit in the viewport can be accepted immediately. Setup waits for the user's explicit acceptance before preparing the package.

The progress view shows three consecutive steps and moves the list as work advances. It shows the transferred and remaining bytes, an estimated remaining time when enough data has arrived, and measured durations for completed steps. While release mirrors are checked in parallel, the wizard shows the status of every configured source.

On Windows, **Install location** displays the selected MSIX store before installation. **Change** lists the mounted package stores when more than one is available. Windows manages the application directory within the selected store. [MSIX package storage volumes](https://learn.microsoft.com/en-us/windows/msix/package/package-volumes)

```sh
./scripts/open-storybook-macos.sh --release --build-only
cargo run --locked --offline -p ffcrate-pack -- \
  --app "target/release/FFCrate Storybook.app" --name "FFCrate Storybook" \
  --formats portable --out target/packages
```

For all three, set `--formats portable,online,offline` and pass `--app-id`, `--public-key`, `--source`, `--package` and `--index`. Source URLs can point to GitHub Pages, GitHub release assets or internal HTTPS mirrors. Repeat `--source` for additional mirrors. An offline macOS bundle stores the signed PKG in its Resources. The Windows offline executable embeds the MSIX payload and descriptor in its read-only data. For Windows portable output, point `--app` at an executable or at a staging directory containing the executable and its assets.

Use `-WebView2` with [`package-windows.ps1`](scripts/ota/package-windows.ps1) to build and sign a Storybook MSIX with the WebView2 feature. Pass `--webview2` to `ffcrate-pack` when packaging a Windows application built with WebView2. Online and offline setup check for the Evergreen Runtime. When it is missing, setup downloads Microsoft's Evergreen Bootstrapper, verifies its Authenticode signature and runs it before installing the signed application. Offline setup bundles the application payload and needs a network connection for this WebView2 prerequisite when it is absent. Portable apps use the installed Runtime and offer the browser fallback when it is unavailable. For a Windows GNU/LLVM executable passed as `--app`, `--target` and `--webview2` also include the loader DLL beside the executable in the portable ZIP. [Microsoft Evergreen Bootstrapper](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution#online-only-deployment)

Build the platform-signed payload and generate its index before packaging. Use `ffcrate-pack --help` for target and signing flags or `ffcrate-pack --help --lang de` for localized help. The installer starts in the system language and lets the user switch languages from its footer. Output files already present in the destination need a different output path. The packer uses the Rust toolchain, macOS distribution tools or Windows SignTool during production. The installed apps and setup UI link first-party crates and system APIs.

## Localization

The first-party [`ffcrate-i18n`](crates/foundation/i18n) crate supports English (`en`), Russian (`ru`), Simplified Chinese (`zh-Hans`), German (`de`), Spanish (`es`), Arabic (`ar`), and Hebrew (`he`). Add `features = ["i18n"]` to your `ffcrate` dependency to use `ffcrate::i18n`. A device host without an operating system can pass its selected locale directly. On desktop, depend on `ffcrate-i18n` with the `system` feature to read system preferences or the `FFCRATE_LANG` override.

```rust
use ffcrate::i18n::{Bundle, Catalog, Locale, Message, Plural};

const CATALOG: Catalog<'static, &str> = Catalog {
    fallback: Locale::En,
    bundles: &[Bundle {
        locale: Locale::En,
        messages: &[("files", Message::Plural(&[
            (Plural::One, "{count} file"),
            (Plural::Other, "{count} files"),
        ]))],
    }, Bundle {
        locale: Locale::De,
        messages: &[("files", Message::Plural(&[
            (Plural::One, "{count} Datei"),
            (Plural::Other, "{count} Dateien"),
        ]))],
    }],
};

let locale = Locale::accept_language("de-DE, en;q=0.8", CATALOG.fallback);
let label = CATALOG.translate(locale, &"files", Some(3), &[]).unwrap();
assert_eq!(label, "3 Dateien");
```

Store a locale per window or server request. `Locale` also formats integers, fixed-precision decimals, percentages and Gregorian dates. Catalogs take typed keys and named arguments, and fall back to the configured language for missing messages. Plural forms take whole numbers.

Set `Node::column().reading_direction(locale.direction())` on a localized scene or subtree. The direction reaches child layouts and portal content. DOM emits `dir` and the Canvas renderer orders items from the inline start. The seven static documentation sites and the installers use the same language registry.

[Desktop package signing scripts](scripts/ota) · [Packer and setup source](tools/pack) · [SVG and system icons](assets/brand)

## Builds and Fast Refresh

The release links the scene with the application and uses only first-party Cargo crates and operating-system APIs. The debug Desktop Storybook watches its scene package and builds a replacement native module in the same Cargo target directory as its host. The host swaps the UI and event handlers while keeping the model, windows and widget state. Changes to the host or its scene ABI require rebuilding the host. [Parallel worktrees and build sizes](docs/guides/project-structure.md#worktrees)

The layout, input and component core also builds with `no_std` and `alloc`. Embedded use requires providing a renderer and input host for the board. The bundled native hosts target macOS, Windows, iOS and Android.

```sh
cargo build --locked --offline --release --no-default-features -p ffcrate-gallery
cargo test --locked --offline --workspace --all-features
cargo check --locked --offline -p ffcrate --no-default-features
cargo tree --locked --offline -p ffcrate-gallery --no-default-features -e normal,build
cargo doc --locked --offline --workspace --no-deps
```

Regenerate the counter image on macOS with `swift -module-cache-path target/readme-swift-cache scripts/generate-readme-card.swift`. The checked-in image uses the same [source](examples/counter.rs) as the runnable example.

## Repository map

The SDK, Storybook, documentation site and developer tools share this Git repository and Cargo workspace. The root Cargo manifest remains the entry point for `ffcrate`. See the [workspace architecture](docs/architecture/workspace.md) for package boundaries, source placement and build commands.

For an application built with the SDK, see the [project structure guide](docs/guides/project-structure.md) and [migration from React](docs/guides/migrate-react.md).

- [Core API, UI and native hosts](crates/ffcrate/src)
- [Civil date and time values](crates/foundation/temporal)
- [Chart geometry, scales and interaction](crates/components/charts)
- [Toast queues and system notifications](crates/platform/notifications)
- [JSX-style macro](crates/macros)
- [Storybook host](apps/storybook/desktop) and [component examples](apps/storybook/scene)
- [Rust web renderer](crates/ffcrate/src/render/dom/mod.rs) and [Web Storybook](apps/storybook/web)
- [Canvas device preview](tools/preview)
- [Runnable counter](examples/counter.rs)
- [Icon font compiler](tools/icon-font) and [desktop delivery tools](tools/pack)
- [Interaction and update tests](tests)

## License

FFCrate code is available under the [MIT or Apache 2.0 license](LICENSE), at your option. The [phone data](phone/NOTICE.md), [documentation fonts](apps/docs-site/assets/fonts/Source-Sans-OFL.md) and [migration logos](apps/docs-site/assets/migration-icons/SOURCES.md) keep their respective notices and terms.
