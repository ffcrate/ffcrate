use super::*;

pub(super) fn project(
    node: &Node,
    path: String,
    inherited: Theme,
    css: &mut String,
    scroll: &BTreeMap<u64, (f32, f32)>,
) -> Element {
    let id = node.dom_id(path);
    let tag = match node.semantic {
        Semantic::Header => "header",
        Semantic::Navigation => "nav",
        Semantic::Main => "main",
        Semantic::Section => "section",
        Semantic::Aside => "aside",
        Semantic::Footer => "footer",
        Semantic::Heading(level) => {
            ["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(level.clamp(1, 6) - 1)]
        }
        Semantic::Paragraph => "p",
        Semantic::Form => "form",
        Semantic::FieldLabel | Semantic::FieldLabelFor(_) => "label",
        Semantic::Submit
        | Semantic::SelectTrigger { .. }
        | Semantic::ListOption { .. }
        | Semantic::CalendarDay { .. }
        | Semantic::PickerTrigger { .. }
        | Semantic::DisclosureTrigger { .. }
        | Semantic::Tab { .. } => "button",
        Semantic::SelectSearch { .. } | Semantic::TemporalInput | Semantic::PinInput { .. } => {
            "input"
        }
        Semantic::FileImage => "img",
        Semantic::DisclosureIndicator { .. } => "svg",
        Semantic::Temporal { .. } => "time",
        Semantic::Link | Semantic::AppLink => "a",
        Semantic::List => "ul",
        Semantic::ListItem => "li",
        Semantic::Status => "output",
        Semantic::ToastStack | Semantic::ToastMessage { .. } => "div",
        Semantic::Inline | Semantic::FieldDescription(_) | Semantic::Presentation => "span",
        Semantic::RadioGroup
        | Semantic::Table
        | Semantic::TableHeader
        | Semantic::TableBody
        | Semantic::TableRow
        | Semantic::ColumnHeader(_)
        | Semantic::TableCell
        | Semantic::CalendarGrid
        | Semantic::CalendarRow
        | Semantic::CalendarWeekday
        | Semantic::CalendarCell { .. }
        | Semantic::Group
        | Semantic::DisclosureFrame { .. }
        | Semantic::DisclosurePanel { .. }
        | Semantic::TabList
        | Semantic::TabPanel { .. }
        | Semantic::VideoSurface(_)
        | Semantic::ListBox { .. } => "div",
        Semantic::Auto => match node.kind {
            NodeKind::Text | NodeKind::Icon | NodeKind::Spacer => "span",
            NodeKind::Pressable => "button",
            NodeKind::Input => "input",
            NodeKind::TextArea => "textarea",
            NodeKind::Image => "img",
            NodeKind::WebView => "iframe",
            NodeKind::Vector | NodeKind::ProgressRing => "svg",
            _ => "div",
        },
    };
    let theme = node.style.theme.unwrap_or(inherited);
    let (style, mut base) = utility_rules::project_style(node, &id, theme, css);
    if node.kind == NodeKind::Text && style.wrap && node.document.is_some() {
        base.insert("white-space", "pre-wrap".into());
    }
    if let Some(toast) = node.toast {
        base.insert("--ff-toast-tint", color(toast.tint.resolve(theme)));
    }
    let mut attributes = BTreeMap::new();
    if !node.enabled {
        attributes.insert("data-ff-disabled", String::new());
    }
    if let Semantic::VideoSurface(player) = node.semantic {
        attributes.insert("data-ff-video-surface", player.to_string());
    }
    if node.key != 0 {
        attributes.insert("data-ff-snapshot-key", node.key.to_string());
    }
    use crate::widgets::keyboard::KeyboardLayout;
    match node.keyboard {
        Some(KeyboardLayout::Sticky(gap)) => {
            attributes.insert("data-ff-keyboard-sticky", gap.to_string());
        }
        Some(KeyboardLayout::Dock(gap)) => {
            attributes.insert("data-ff-keyboard-dock", gap.to_string());
        }
        Some(KeyboardLayout::Chat(behavior)) => {
            attributes.insert(
                "data-ff-chat-scroll",
                match behavior {
                    crate::KeyboardLiftBehavior::Always => "always",
                    crate::KeyboardLiftBehavior::WhenAtEnd => "when-at-end",
                }
                .into(),
            );
            attributes.insert("tabindex", "0".into());
        }
        None => {}
    }
    if node.scrollbar == crate::ScrollbarVisibility::Always
        && matches!(
            node.kind,
            NodeKind::ScrollView | NodeKind::VirtualRows | NodeKind::FlashList
        )
    {
        attributes.insert("data-ff-scrollbar-always", String::new());
        if node.semantic != Semantic::TabList {
            attributes.insert("tabindex", "0".into());
        }
    }
    #[cfg(feature = "i18n")]
    if let Some(direction) = node.reading_direction {
        attributes.insert("dir", direction.as_str().into());
    } else if matches!(tag, "input" | "textarea")
        && node
            .input_options
            .as_ref()
            .is_none_or(|field| field.kind == crate::InputKind::Text)
    {
        attributes.insert("dir", "auto".into());
    }
    match node.semantic {
        Semantic::FieldLabelFor(key) => {
            attributes.insert("for", format!("ff-input-{key:x}"));
        }
        Semantic::FieldDescription(key) => {
            attributes.insert("id", format!("ff-help-{key:x}"));
        }
        Semantic::ToastMessage { urgent } => {
            attributes.insert(
                "data-ff-toast-announce",
                if urgent { "assertive" } else { "polite" }.into(),
            );
        }
        Semantic::RadioGroup => {
            attributes.insert("role", "radiogroup".into());
        }
        Semantic::Group | Semantic::ToastStack => {
            attributes.insert("role", "group".into());
        }
        Semantic::DisclosureFrame { .. } => {
            attributes.insert("data-ff-disclosure-frame", String::new());
        }
        Semantic::DisclosureTrigger { panel, open } => {
            attributes.insert("data-ff-disclosure-trigger", String::new());
            attributes.insert("id", format!("ff-disclosure-{:x}", node.key));
            attributes.insert("aria-expanded", open.to_string());
            attributes.insert("aria-controls", format!("ff-disclosure-{panel:x}"));
        }
        Semantic::DisclosurePanel { trigger } => {
            attributes.insert("id", format!("ff-disclosure-{:x}", node.key));
            attributes.insert("role", "region".into());
            attributes.insert("aria-labelledby", format!("ff-disclosure-{trigger:x}"));
            attributes.insert("data-ff-disclosure-panel", String::new());
        }
        Semantic::DisclosureIndicator { .. } => {
            attributes.insert("data-ff-disclosure-indicator", String::new());
            attributes.insert("aria-hidden", "true".into());
        }
        Semantic::TabList => {
            attributes.insert("role", "tablist".into());
            if node.kind == NodeKind::ScrollView {
                attributes.insert("data-ff-tab-strip", String::new());
            }
        }
        Semantic::Tab { panel } => {
            attributes.insert("id", format!("ff-tab-{:x}", node.key));
            attributes.insert("aria-controls", format!("ff-tab-{panel:x}"));
        }
        Semantic::TabPanel { tab } => {
            attributes.insert("id", format!("ff-tab-{:x}", node.key));
            attributes.insert("aria-labelledby", format!("ff-tab-{tab:x}"));
            attributes.insert("role", "tabpanel".into());
            if node.inert {
                attributes.insert("hidden", String::new());
            } else {
                attributes.insert("tabindex", "0".into());
            }
        }
        Semantic::Table => {
            attributes.insert("role", "table".into());
        }
        Semantic::TableHeader | Semantic::TableBody => {
            attributes.insert("role", "rowgroup".into());
            if node.semantic == Semantic::TableHeader {
                attributes.insert("data-ff-table-header", String::new());
            } else if node.kind == NodeKind::VirtualRows {
                attributes.insert("tabindex", "0".into());
            }
        }
        Semantic::TableRow => {
            attributes.insert("role", "row".into());
        }
        Semantic::ColumnHeader(sort) => {
            attributes.insert("role", "columnheader".into());
            if let Some(ascending) = sort {
                attributes.insert(
                    "aria-sort",
                    if ascending { "ascending" } else { "descending" }.into(),
                );
            }
        }
        Semantic::TableCell => {
            attributes.insert("role", "cell".into());
        }
        Semantic::SelectTrigger {
            list,
            active,
            open,
            searchable,
        } => {
            attributes.insert("data-ff-select-trigger", String::new());
            attributes.insert("aria-haspopup", "listbox".into());
            attributes.insert("aria-expanded", open.to_string());
            if !searchable {
                attributes.insert("role", "combobox".into());
            }
            if open {
                attributes.insert("aria-controls", format!("ff-list-{list:x}"));
                if let Some(active) = active.filter(|_| !searchable) {
                    attributes.insert("aria-activedescendant", format!("ff-option-{active:x}"));
                }
            }
        }
        Semantic::SelectSearch {
            trigger,
            list,
            active,
        } => {
            attributes.insert("data-ff-select-search", trigger.to_string());
            attributes.insert("role", "combobox".into());
            attributes.insert("autocomplete", "off".into());
            attributes.insert("aria-autocomplete", "list".into());
            attributes.insert("aria-expanded", "true".into());
            attributes.insert("aria-controls", format!("ff-list-{list:x}"));
            attributes.insert("tabindex", "-1".into());
            if let Some(active) = active {
                attributes.insert("aria-activedescendant", format!("ff-option-{active:x}"));
            }
        }
        Semantic::ListBox { multiple } => {
            attributes.insert("id", format!("ff-list-{:x}", node.key));
            attributes.insert("role", "listbox".into());
            attributes.insert("data-ff-select-list", String::new());
            if multiple {
                attributes.insert("aria-multiselectable", "true".into());
            }
        }
        Semantic::ListOption { selected, active } => {
            attributes.insert("id", format!("ff-option-{:x}", node.key));
            attributes.insert("role", "option".into());
            attributes.insert("aria-selected", selected.to_string());
            attributes.insert("tabindex", "-1".into());
            if active {
                attributes.insert("data-ff-select-active", String::new());
            }
            if !node.enabled {
                attributes.insert("aria-disabled", "true".into());
            }
        }
        Semantic::Presentation => {
            attributes.insert("role", "presentation".into());
        }
        Semantic::CalendarGrid => {
            attributes.insert("role", "grid".into());
        }
        Semantic::CalendarRow => {
            attributes.insert("role", "row".into());
        }
        Semantic::CalendarWeekday => {
            attributes.insert("role", "columnheader".into());
        }
        Semantic::CalendarCell { selected } => {
            attributes.insert("role", "gridcell".into());
            attributes.insert("aria-selected", selected.to_string());
        }
        Semantic::CalendarDay { active, today } => {
            attributes.insert("data-ff-calendar-day", String::new());
            attributes.insert("tabindex", if active { "0" } else { "-1" }.into());
            if today {
                attributes.insert("aria-current", "date".into());
            }
        }
        Semantic::PickerTrigger { open } => {
            attributes.insert("aria-haspopup", "dialog".into());
            attributes.insert("aria-expanded", open.to_string());
        }
        Semantic::TemporalInput => {
            attributes.insert("data-ff-temporal-input", String::new());
        }
        Semantic::Temporal { date, time } => {
            let value = match (date, time) {
                (Some(date), Some(time)) => crate::DateTime::new(date, time).to_string(),
                (Some(date), None) => date.to_string(),
                (None, Some(time)) => time.to_string(),
                (None, None) => String::new(),
            };
            if !value.is_empty() {
                attributes.insert("datetime", value);
            }
        }
        _ => {}
    }
    if let Some(spacing) = node.sticky {
        attributes.insert("data-ff-sticky-top", spacing.top.to_string());
        attributes.insert("data-ff-sticky-bottom", spacing.bottom.to_string());
    }
    if node.joined_group() {
        attributes.insert("data-ff-joined", String::new());
    }
    let selection_strip = node.selection_strip();
    if let Some(menu) = &node.menu
        && !menu.is_empty()
    {
        attributes.insert(
            "data-ff-context-menu",
            context_menu_json(menu, theme, node.key),
        );
    }
    if selection_strip {
        attributes.insert("data-ff-selection-strip", String::new());
    }
    if let Some(choice) = node.choice {
        use crate::widgets::forms::ChoiceKind;
        attributes.insert(
            "role",
            match choice.kind {
                ChoiceKind::Checkbox => "checkbox",
                ChoiceKind::Radio => "radio",
                ChoiceKind::Switch => "switch",
                ChoiceKind::Tab => "tab",
            }
            .into(),
        );
        attributes.insert(
            if choice.kind == ChoiceKind::Tab {
                "aria-selected"
            } else {
                "aria-checked"
            },
            match choice.state {
                crate::CheckState::Unchecked => "false",
                crate::CheckState::Checked => "true",
                crate::CheckState::Mixed => "mixed",
            }
            .into(),
        );
        if choice.group != 0 {
            attributes.insert("data-ff-choice-group", choice.group.to_string());
            attributes.insert("tabindex", if choice.tab_stop { "0" } else { "-1" }.into());
        }
    }
    if node.kind == NodeKind::Skeleton {
        attributes.insert("aria-hidden", "true".into());
        attributes.insert("data-ff-skeleton", String::new());
    }
    if matches!(node.kind, NodeKind::Icon | NodeKind::Vector) {
        if node.accessible_name.is_empty() {
            attributes.insert("aria-hidden", "true".into());
        } else {
            attributes.insert("role", "img".into());
        }
    }
    if node.drawing.is_some() {
        attributes.insert("data-ff-drawing", String::new());
        if node.action != 0 && node.enabled {
            attributes.insert("tabindex", "0".into());
            write!(
                css,
                "[data-ff-id=\"{id}\"]:focus-visible{{outline:2px solid {};outline-offset:2px;}}",
                color(crate::ColorRole::Focus.resolve(theme))
            )
            .unwrap();
        }
    }
    if let Some(theme) = node.style.theme {
        attributes.insert(
            "data-ff-theme",
            match theme {
                Theme::Dark => "dark",
                Theme::Light => "light",
            }
            .into(),
        );
    }
    let mut inline = String::new();
    declarations(&mut inline, &base, "");
    if let Some(hero) = node.hero {
        let curve = (0..=24)
            .map(|step| format!("{:.5}", hero.easing.sample(step as f32 / 24.0)))
            .collect::<Vec<_>>()
            .join(",");
        attributes.insert(
            "data-ff-hero",
            format!(
                "[\"{}\",{},{},[{curve}]]",
                hero.id, hero.destination, hero.duration
            ),
        );
    }
    use crate::dnd::{Layout as SortLayout, Role as SortRole};
    match node.sortable.as_deref() {
        Some(SortRole::Group(group)) if node.enabled && group.key != 0 && group.action != 0 => {
            attributes.insert("data-ff-sort-group", group.key.to_string());
            attributes.insert("data-ff-sort-mode", group.mode.name().into());
            attributes.insert(
                "data-ff-sort-layout",
                match group.layout {
                    SortLayout::Vertical => "vertical",
                    SortLayout::Horizontal => "horizontal",
                    SortLayout::Grid => "grid",
                }
                .into(),
            );
            attributes.insert("data-ff-sort-motion", sortable_motion(*group));
            if group.board != 0 {
                attributes.insert("data-ff-sort-board", group.board.to_string());
                if node.style.height.is_none() {
                    write!(inline, "min-height:{}px;", crate::dnd::BOARD_MIN_HEIGHT).unwrap();
                }
            }
            write!(
                inline,
                "--ff-sort-ink:{};",
                color(ColorRole::Accent.resolve(theme))
            )
            .unwrap();
        }
        Some(SortRole::Item {
            group,
            placeholder,
            overlay,
        }) if node.key != 0 => {
            attributes.insert("data-ff-sort-item", node.key.to_string());
            attributes.insert("data-ff-sort-owner", group.to_string());
            if !node.enabled {
                attributes.insert("data-ff-sort-disabled", String::new());
            }
            if let Some(view) = overlay {
                attributes.insert(
                    "data-ff-sort-preview",
                    sort_visual(view, format!("{id}.drag"), theme, css, scroll),
                );
            }
            if let Some(view) = placeholder {
                attributes.insert(
                    "data-ff-sort-placeholder",
                    sort_visual(view, format!("{id}.gap"), theme, css, scroll),
                );
            }
        }
        Some(SortRole::Handle { group, item }) if node.enabled && node.key != 0 => {
            attributes.insert("data-ff-sort-handle", item.to_string());
            attributes.insert("data-ff-sort-owner", group.to_string());
            attributes.insert(
                "aria-keyshortcuts",
                "Space Enter Escape ArrowUp ArrowDown ArrowLeft ArrowRight".into(),
            );
        }
        _ => {}
    }
    if selection_strip {
        use crate::animation::{SELECTION_DURATION, SELECTION_EASING};
        write!(
            inline,
            "--ff-selection-fill:{};--ff-selection-radius:{}px;--ff-selection-timing:{SELECTION_DURATION}ms {};",
            color(ColorRole::Selection.resolve(theme)),
            (style.radius - 2.0).max(0.0),
            easing(SELECTION_EASING),
        )
        .unwrap();
    }
    if node.joined_group() {
        write!(
            inline,
            "--ff-joined-focus:{};",
            color(ColorRole::Focus.resolve(theme))
        )
        .unwrap();
    }
    if matches!(node.semantic, Semantic::DisclosureFrame { .. }) {
        write!(
            inline,
            "--ff-disclosure-focus:{};",
            color(ColorRole::Focus.resolve(theme))
        )
        .unwrap();
    }
    if let Semantic::DisclosureIndicator { milliseconds, .. } = node.semantic {
        write!(inline, "--ff-disclosure-ms:{milliseconds}ms;").unwrap();
    }
    if let Some(transition) = style
        .transitions
        .iter()
        .find(|transition| transition.property == Animate::Collapse)
    {
        write!(inline, "--ff-disclosure-ms:{}ms;", transition.milliseconds).unwrap();
    }
    if let Some(files) = &node.file_drop {
        let extensions = files
            .extensions
            .iter()
            .map(|extension| format!(".{extension}"))
            .collect::<Vec<_>>();
        attributes.insert("data-ff-file-drop", extensions.join(","));
        if files.multiple {
            attributes.insert("data-ff-file-multiple", String::new());
        }
        write!(
            inline,
            "--ff-file-highlight:{};--ff-file-outline:{};",
            color(ColorRole::Selection.resolve(theme)),
            color(ColorRole::Focus.resolve(theme))
        )
        .unwrap();
    }
    if node.kind == NodeKind::Stack {
        attributes.insert("data-ff-stack", String::new());
    }
    if node.inert {
        attributes.insert("inert", String::new());
    }
    if !style.transitions.is_empty() {
        attributes.insert("data-ff-transition", String::new());
    }
    if let Some(spec) = node.reveal {
        reveal::attributes(&mut attributes, &mut inline, theme, spec);
    }
    motion::attributes(node, &id, &mut attributes, &mut inline);
    if let Some(animation) = &node.motion {
        attributes.insert("data-ff-clip", String::new());
        motion::component(animation, &id, &mut inline, css);
    }
    if (node.kind == NodeKind::Pressable && node.loading)
        || (node.kind == NodeKind::Progress && (node.loading || style.progress.is_none()))
    {
        write!(
            inline,
            "--ff-progress-stripe:{};",
            color(ColorRole::ProgressStripe.resolve(theme))
        )
        .unwrap();
    }
    attributes.insert("style", inline);
    if node.key != 0 {
        attributes.insert("data-ff-key", node.key.to_string());
    }
    if let Some(toast) = node.toast {
        attributes.insert("data-ff-toast-card", String::new());
        if let Some(ms) = toast.milliseconds {
            attributes.insert("data-ff-toast-ms", ms.to_string());
            attributes.insert("data-ff-toast-revision", toast.revision.to_string());
            attributes.insert("data-ff-toast-callback", toast.callback.to_string());
        }
    }
    if !node.toast_waiting.is_empty() {
        let mut waiting = String::new();
        for &(key, revision) in &node.toast_waiting {
            write!(waiting, "{key}:{revision} ").unwrap();
        }
        waiting.pop();
        attributes.insert("data-ff-toast-waiting", waiting);
    }
    if node.action != 0 {
        attributes.insert("data-ff-action", node.action.to_string());
        if let Some(item) = node.action_item {
            attributes.insert("data-ff-item", item.to_string());
        }
    }
    if input::captures(node) {
        attributes.insert("data-ff-gestures", String::new());
        if node.gestures.contains(crate::Gesture::HOVER) {
            attributes.insert("data-ff-hover", String::new());
        }
    }
    if matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows) && node.key != 0 {
        attributes.insert("data-ff-list", String::new());
        if node.anchored_rows.is_some() || node.indexed_rows.is_some() {
            attributes.insert("data-ff-anchored", String::new());
        }
        if let Some((top, _)) = scroll.get(&node.key) {
            attributes.insert("data-ff-scroll-top", top.to_string());
        } else if let Some(rows) = node.indexed_rows {
            attributes.insert("data-ff-scroll-top", rows.initial.to_string());
        }
    }
    if !node.enabled && matches!(tag, "button" | "input" | "textarea") {
        attributes.insert("disabled", String::new());
    }
    if !node.accessible_name.is_empty() && tag != "img" {
        attributes.insert("aria-label", node.accessible_name.clone());
    }
    if node.loading && node.kind == NodeKind::Pressable {
        attributes.insert("data-ff-loading", String::new());
        attributes.insert("aria-busy", "true".into());
    }
    if let Some(selected) = node.selected {
        attributes.insert("aria-pressed", selected.to_string());
    }
    if node.kind == NodeKind::Progress {
        attributes.insert("role", "progressbar".into());
        attributes.insert("aria-valuemin", "0".into());
        attributes.insert("aria-valuemax", "100".into());
        let value = style.progress.map(|fraction| fraction * 100.0);
        attributes.insert(
            "data-ff-progress",
            if value.is_some() {
                "determinate"
            } else {
                "indeterminate"
            }
            .into(),
        );
        if let Some(percent) = value {
            attributes.insert("aria-valuenow", format!("{percent:.2}"));
        }
        let mut fill_style = format!("background-color:{}", color(style.foreground));
        if let Some(percent) = value {
            write!(fill_style, ";width:{percent}%").unwrap();
            if let Some(transition) = style
                .transitions
                .iter()
                .find(|value| value.property == Animate::Progress)
            {
                write!(
                    fill_style,
                    ";transition:width {}ms {}",
                    transition.milliseconds,
                    easing(transition.easing)
                )
                .unwrap();
            }
        }
        let mut fill = BTreeMap::from([
            ("data-ff-progress-fill", String::new()),
            ("style", fill_style),
        ]);
        if node.loading || value.is_none() {
            fill.insert("data-ff-striped", String::new());
        }
        return Element {
            id: id.clone(),
            tag,
            attrs: attributes,
            text: String::new(),
            children: alloc::vec![Element {
                id: format!("{id}.fill"),
                tag: "span",
                attrs: fill,
                text: String::new(),
                children: Vec::new(),
            }],
        };
    }
    let mut text = String::new();
    match tag {
        "button" => {
            attributes.insert(
                "type",
                if node.semantic == Semantic::Submit {
                    "submit"
                } else {
                    "button"
                }
                .into(),
            );
            text.clone_from(&node.text);
        }
        "input" | "textarea" => {
            let value = node
                .document
                .as_ref()
                .map_or_else(|| node.text.clone(), |doc| doc.plain_text());
            if tag == "input" {
                let kind = node
                    .input_options
                    .map_or(crate::InputKind::Text, |field| field.kind);
                attributes.insert(
                    "type",
                    match kind {
                        crate::InputKind::Text => "text",
                        crate::InputKind::Number => "number",
                        crate::InputKind::Date => "date",
                        crate::InputKind::Digits => "text",
                        crate::InputKind::Phone => "tel",
                        crate::InputKind::Password => "password",
                    }
                    .into(),
                );
                if kind == crate::InputKind::Number {
                    attributes.insert("step", "any".into());
                }
                if kind == crate::InputKind::Digits {
                    attributes.insert("inputmode", "numeric".into());
                }
                if kind == crate::InputKind::Password {
                    attributes.insert("autocomplete", "current-password".into());
                    attributes.insert("spellcheck", "false".into());
                }
                attributes.insert("value", value.clone());
            }
            if tag == "textarea"
                && let Some(growth) = node.growth()
            {
                attributes.insert("data-ff-autogrow", String::new());
                attributes.insert("rows", growth.min_rows.to_string());
            }
            if let Some(field) = node.input_options {
                attributes.insert("id", format!("ff-input-{:x}", node.key));
                if node.document.is_none() {
                    attributes.insert("data-ff-controlled", String::new());
                    if let Some(pattern) = &node.input_mask {
                        attributes.insert("data-ff-mask", pattern.clone());
                    }
                }
                if field.read_only {
                    attributes.insert("readonly", String::new());
                }
                if field.required {
                    attributes.insert("required", String::new());
                }
                if field.invalid {
                    attributes.insert("aria-invalid", "true".into());
                }
                if field.description {
                    attributes.insert("aria-describedby", format!("ff-help-{:x}", node.key));
                }
            }
            attributes.insert("data-ff-value", value);
            attributes.insert("placeholder", node.placeholder.clone());
        }
        "img" => {
            if safe_url(&node.text)
                || node.semantic == Semantic::FileImage
                    && crate::widgets::file_drop::browser_url(&node.text)
            {
                attributes.insert("src", node.text.clone());
            }
            attributes.insert("alt", node.accessible_name.clone());
        }
        #[cfg(feature = "webview")]
        "iframe" => {
            if let Some(view) = &node.web_view {
                attributes.insert(
                    if view.is_document() { "srcdoc" } else { "src" },
                    view.source().into(),
                );
                attributes.insert(
                    "sandbox",
                    if view.allows_scripts() {
                        "allow-scripts"
                    } else {
                        ""
                    }
                    .into(),
                );
                attributes.insert("referrerpolicy", "no-referrer".into());
                attributes.insert("title", node.accessible_name.clone());
                attributes.insert("loading", "lazy".into());
                if view.allows_fullscreen() {
                    attributes.insert("allowfullscreen", String::new());
                }
            }
        }
        "a" => {
            let app_link = node.semantic == Semantic::AppLink
                && node.href.split_once(':').is_some_and(|(scheme, rest)| {
                    let authority = rest
                        .strip_prefix("//")
                        .and_then(|rest| rest.split('/').next())
                        .unwrap_or_default();
                    crate::DeepLinks::new(scheme, authority, 1)
                        .is_ok_and(|links| links.parse(&node.href).is_some())
                });
            if (node.semantic == Semantic::Link && safe_url(&node.href)) || app_link {
                attributes.insert("href", node.href.clone());
                if node.action != 0 && node.semantic == Semantic::Link {
                    attributes.insert("data-ff-link-action", node.action.to_string());
                } else if node.href.starts_with('/') {
                    attributes.insert("data-ff-route", String::new());
                }
            }
            text.clone_from(&node.text);
        }
        "output" => {
            attributes.insert("aria-live", "polite".into());
            text.clone_from(&node.text);
        }
        _ if node.kind == NodeKind::FlashList => {}
        _ => {
            text = node
                .document
                .as_ref()
                .map_or_else(|| node.text.clone(), |doc| doc.plain_text());
        }
    }
    let mut children = if node.reveal.is_some() {
        reveal::children(node, &id, theme, css, scroll)
    } else if matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows) {
        let viewport = scroll.get(&node.key).copied().unwrap_or((
            node.indexed_rows.map_or(0.0, |rows| rows.initial),
            style.height.unwrap_or(320.0),
        ));
        list_children(node, &style, &id, viewport, theme, css, scroll)
    } else if node.kind == NodeKind::WebView {
        Vec::new()
    } else if node.kind == NodeKind::Text
        && let Some(document) = &node.document
    {
        text.clear();
        document
            .items()
            .iter()
            .enumerate()
            .map(|(index, item)| {
                rich_child(item, format!("{id}.rich{index}"), node, theme, css, scroll)
            })
            .collect()
    } else if let Some(ring) = node.ring
        && tag == "svg"
    {
        motion::ring(&id, &mut attributes, &style, ring, theme)
    } else if let Some(drawing) = &node.drawing
        && tag == "svg"
    {
        attributes.insert("viewBox", drawing.view_box());
        drawing
            .graphics()
            .iter()
            .enumerate()
            .map(|(index, graphic)| {
                let (tag, attrs, text) = graphic.svg();
                Element {
                    id: format!("{id}.mark{index}"),
                    tag,
                    attrs,
                    text: text.into(),
                    children: Vec::new(),
                }
            })
            .collect()
    } else if let Some(vector) = &node.vector
        && tag == "svg"
    {
        attributes.insert(
            "viewBox",
            format!("0 0 {} {}", vector.size.width, vector.size.height),
        );
        attributes.insert("fill", "none".into());
        attributes.insert("stroke", "currentColor".into());
        attributes.insert("stroke-width", vector.stroke.to_string());
        attributes.insert("stroke-linecap", "round".into());
        attributes.insert("stroke-linejoin", "round".into());
        motion::vector(vector, &id, css)
    } else if matches!(tag, "input" | "textarea" | "img") {
        Vec::new()
    } else {
        node.children
            .iter()
            .enumerate()
            .map(|(index, child)| project(child, format!("{id}.{index}"), theme, css, scroll))
            .collect()
    };
    if selection_strip {
        children.insert(
            0,
            Element {
                id: format!("{id}.selection"),
                tag: "span",
                attrs: BTreeMap::from([
                    ("data-ff-selection-marker", String::new()),
                    ("aria-hidden", "true".into()),
                ]),
                text: String::new(),
                children: Vec::new(),
            },
        );
    }
    if let Some(overlay) = scroll_edges::overlay(node, &id, theme, &mut attributes) {
        children.push(overlay);
    }
    let element = Element {
        id,
        tag,
        attrs: attributes,
        text,
        children,
    };
    match node.semantic {
        Semantic::PinInput { length, masked } => pin_control(element, length, masked, theme),
        _ => element,
    }
}

fn sortable_motion(group: crate::dnd::Sortable) -> String {
    let pickup = group.pickup;
    let drop = group.drop;
    let mut out = format!(r#"{{"pickup":[{},["#, pickup.duration);
    const SAMPLES: u32 = 24;
    for index in 0..=SAMPLES {
        let t = index as f32 / SAMPLES as f32;
        motion::pose_values(
            &mut out,
            crate::Pose::IDENTITY.blend(pickup.pose, pickup.easing.sample(t)),
        );
        out.push(',');
    }
    out.pop();
    write!(out, r#"]],"drop":[{},{},["#, drop.duration, drop.arc).unwrap();
    for index in 0..=SAMPLES {
        write!(
            out,
            "{:.5},",
            drop.easing.sample(index as f32 / SAMPLES as f32),
        )
        .unwrap();
    }
    out.pop();
    write!(
        out,
        r#"]],"reflow":[{},"{}"]}}"#,
        group.reflow_duration,
        easing(group.reflow_easing),
    )
    .unwrap();
    out
}

fn sort_visual(
    node: &Node,
    id: String,
    theme: Theme,
    css: &mut String,
    scroll: &BTreeMap<u64, (f32, f32)>,
) -> String {
    // These views live outside the keyed DOM tree. Prefix their generated CSS
    // identities and keep their controls out of the Scene event index.
    fn noninteractive(node: &mut Node) {
        node.key = 0;
        node.global = None;
        node.action = 0;
        node.sortable = None;
        for child in &mut node.children {
            noninteractive(child);
        }
        if let Some(document) = &mut node.document {
            for item in &mut document.items {
                if let crate::Inline::Widget { node, .. } = item {
                    noninteractive(node);
                }
            }
        }
    }
    let mut node = node.clone();
    noninteractive(&mut node);
    let mut html = String::new();
    project(&node, id, theme, css, scroll).html(&mut html);
    html
}

fn pin_control(mut input: Element, length: u8, masked: bool, theme: Theme) -> Element {
    use crate::widgets::forms::pin::{PIN_GAP, PIN_HEIGHT, PIN_WIDTH};
    let id = input.id.clone();
    input.attrs.insert("data-ff-pin-input", String::new());
    input.attrs.insert("spellcheck", "false".into());
    input.attrs.insert(
        "autocomplete",
        if masked { "off" } else { "one-time-code" }.into(),
    );
    if masked {
        input.attrs.insert("type", "password".into());
    }
    let value = input
        .attrs
        .get("data-ff-value")
        .map(String::as_str)
        .unwrap_or_default();
    let mut digits = value.chars();
    let cells = (0..length)
        .map(|index| {
            let digit = digits.next();
            let mut attrs = BTreeMap::from([("data-ff-pin-cell", String::new())]);
            if digit.is_some() && masked {
                attrs.insert("data-ff-pin-filled", String::new());
            }
            Element {
                id: format!("{id}.pin.cell{index}"),
                tag: "span",
                attrs,
                text: digit
                    .filter(|_| !masked)
                    .map(String::from)
                    .unwrap_or_default(),
                children: Vec::new(),
            }
        })
        .collect();
    let width = f32::from(length) * (PIN_WIDTH + PIN_GAP) - PIN_GAP;
    let mut css = format!("width:{width}px;height:{PIN_HEIGHT}px;--ff-pin-count:{length};");
    for (name, role) in [
        ("border", ColorRole::Border),
        ("field", ColorRole::Field),
        ("text", ColorRole::Text),
        ("focus", ColorRole::Focus),
        ("selection", ColorRole::Selection),
    ] {
        write!(css, "--ff-pin-{name}:{};", color(role.resolve(theme))).unwrap();
    }
    Element {
        id: format!("{id}.pin"),
        tag: "div",
        attrs: BTreeMap::from([("data-ff-pin", String::new()), ("style", css)]),
        text: String::new(),
        children: alloc::vec![
            Element {
                id: format!("{id}.pin.cells"),
                tag: "div",
                attrs: BTreeMap::from([
                    ("data-ff-pin-cells", String::new()),
                    ("aria-hidden", "true".into())
                ]),
                text: String::new(),
                children: cells,
            },
            input
        ],
    }
}

fn list_children(
    node: &Node,
    style: &Style,
    id: &str,
    (top, height): (f32, f32),
    theme: Theme,
    css: &mut String,
    scroll: &BTreeMap<u64, (f32, f32)>,
) -> Vec<Element> {
    let row = node.row_height.max(1.0);
    let count = if node.kind == NodeKind::VirtualRows {
        node.indexed_rows
            .map_or(node.children.len(), |rows| rows.count)
    } else {
        node.count
    };
    let anchored = node.anchored_rows.as_ref();
    let at = |index| anchored.map_or(index as f32 * row, |rows| rows.at(index));
    let maximum = (at(count) + node.content_padding.y() - height).max(0.0);
    let top = top.min(maximum) - node.content_padding.top;
    let range = if let Some(rows) = anchored {
        rows.visible(top, height, node.overscan)
    } else {
        let first = ((top / row) as usize)
            .saturating_sub(node.overscan)
            .min(count);
        let end = crate::layout::round_up((top + height) / row)
            .saturating_add(node.overscan)
            .min(count)
            .max(first);
        first..end
    };
    let (first, end) = if let Some(window) = node.indexed_rows {
        let start = range.start.max(window.first);
        (
            start,
            range.end.min(window.first + node.children.len()).max(start),
        )
    } else {
        (range.start, range.end)
    };
    let spacer = |suffix, size: f32| Element {
        id: format!("{id}.{suffix}"),
        tag: "div",
        text: String::new(),
        children: Vec::new(),
        attrs: BTreeMap::from([
            ("style", format!("flex:none;height:{size}px")),
            ("aria-hidden", "true".into()),
        ]),
    };
    let mut children = alloc::vec![spacer("top", at(first))];
    for index in first..end {
        if let Some(child) = node
            .children
            .get(index - node.indexed_rows.map_or(0, |rows| rows.first))
            .filter(|_| node.kind == NodeKind::VirtualRows)
        {
            let mut element = project(child, format!("{id}.item{index}"), theme, css, scroll);
            let row = at(index + 1) - at(index);
            write!(
                element.attrs.entry("style").or_default(),
                "flex:none;height:{row}px;"
            )
            .unwrap();
            children.push(element);
            continue;
        }
        let item = node.items.get(index);
        let title = item.map_or_else(
            || format!("{} {:05}", node.text, index + 1),
            |item| item.title.clone(),
        );
        let row_node = Node::pressable()
            .text(title)
            .height(row)
            .padding_xy(13.0, 4.0)
            .action(node.action)
            .background(
                style
                    .list_surface()
                    .mix(style.foreground, if index % 2 == 0 { 0.08 } else { 0.04 }),
            )
            .color(style.foreground)
            .radius(6.0);
        let mut element = project(&row_node, format!("{id}.item{index}"), theme, css, scroll);
        element
            .attrs
            .entry("style")
            .or_default()
            .push_str("flex:none;box-sizing:border-box;");
        element.attrs.insert(
            "data-ff-item",
            item.map_or(index as u64 + 1, |item| item.key).to_string(),
        );
        element.attrs.insert("data-ff-key", node.key.to_string());
        children.push(element);
    }
    children.push(spacer("bottom", at(count) - at(end)));
    children
}

fn context_menu_json(menu: &crate::ContextMenu, theme: Theme, target: u64) -> String {
    fn items(out: &mut String, entries: &[crate::MenuItem], depth: usize) {
        out.push('[');
        if depth < 12 {
            for (index, item) in entries.iter().take(256).enumerate() {
                if index != 0 {
                    out.push(',');
                }
                out.push('[');
                json_string(out, &item.label);
                write!(
                    out,
                    ",\"{}\",{},{},",
                    item.action, item.enabled, item.separator
                )
                .unwrap();
                items(out, &item.children, depth + 1);
                out.push(']');
            }
        }
        out.push(']');
    }
    let style = menu
        .style
        .clone()
        .unwrap_or_else(|| crate::MenuStyle::for_theme(theme));
    let mut out = format!("{{\"key\":\"{target}\",\"items\":");
    items(&mut out, &menu.items, 0);
    if menu.open != 0 {
        write!(out, ",\"open\":\"{}\"", menu.open).unwrap();
    }
    write!(out, ",\"background\":\"{}\",\"foreground\":\"{}\",\"disabled\":\"{}\",\"highlight\":\"{}\",\"border\":\"{}\",\"width\":{},\"row\":{},\"radius\":{},\"size\":{},\"font\":",
        color(style.background), color(style.foreground), color(style.disabled), color(style.highlight), color(style.border),
        style.min_width.max(60.0).min(600.0), style.row_height.max(24.0).min(80.0),
        style.radius.max(0.0).min(48.0), style.font_size.max(9.0).min(36.0)).unwrap();
    json_string(&mut out, &style.font);
    if let Some(preview) = &menu.preview {
        write!(
            out,
            ",\"blur\":{},\"hold\":{},\"reactions\":[",
            preview.blur, preview.hold_ms
        )
        .unwrap();
        for (index, reaction) in preview.reactions.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            out.push('[');
            json_string(&mut out, &reaction.emoji);
            out.push(',');
            json_string(&mut out, &reaction.label);
            write!(out, ",\"{}\"]", reaction.action).unwrap();
        }
        out.push(']');
    }
    out.push('}');
    out
}

fn rich_child(
    inline: &crate::Inline,
    id: String,
    node: &Node,
    theme: Theme,
    css: &mut String,
    scroll: &BTreeMap<u64, (f32, f32)>,
) -> Element {
    let mut attrs = BTreeMap::new();
    let mut declarations = String::new();
    let mut children = Vec::new();
    let mut text = String::new();
    let tag = match inline {
        crate::Inline::Text { text: value, style }
        | crate::Inline::Link {
            text: value, style, ..
        } => {
            text.clone_from(value);
            if let Some(size) = style.size {
                write!(declarations, "font-size:{size}px;").unwrap();
            }
            if let Some(bold) = style.bold {
                write!(
                    declarations,
                    "font-weight:{};",
                    if bold { 700 } else { 400 }
                )
                .unwrap();
            }
            if let Some(tint) = style.color {
                write!(declarations, "color:{};", color(tint)).unwrap();
            }
            if let Some(tint) = style.highlight {
                write!(declarations, "background-color:{};", color(tint)).unwrap();
            }
            if style.italic {
                declarations.push_str("font-style:italic;");
            }
            if style.code {
                declarations.push_str("font-family:monospace;");
            }
            if style.underline || style.strike {
                write!(
                    declarations,
                    "text-decoration-line:{}{};",
                    if style.underline { "underline " } else { "" },
                    if style.strike { "line-through" } else { "" }
                )
                .unwrap();
            }
            match style.script {
                crate::TextScript::Sub => {
                    declarations.push_str("vertical-align:sub;font-size:72%;")
                }
                crate::TextScript::Sup => {
                    declarations.push_str("vertical-align:super;font-size:72%;")
                }
                crate::TextScript::Normal => {}
            }
            if let crate::Inline::Link { destination, .. } = inline
                && safe_url(destination)
            {
                attrs.insert("href", destination.clone());
                if node.action != 0 {
                    attrs.insert("data-ff-key", node.key.to_string());
                    attrs.insert("data-ff-link-action", node.action.to_string());
                }
                "a"
            } else {
                "span"
            }
        }
        crate::Inline::Image(image) => {
            if safe_url(&image.source) {
                attrs.insert("src", image.source.clone());
            }
            attrs.insert("alt", image.alt.clone());
            attrs.insert("loading", "lazy".into());
            write!(
                declarations,
                "width:{}px;height:{}px;max-width:100%;object-fit:{};",
                image.size.width,
                image.size.height,
                super::css::fit(image.fit)
            )
            .unwrap();
            "img"
        }
        crate::Inline::Widget { node, size, .. } => {
            write!(
                declarations,
                "display:inline-block;vertical-align:middle;width:{}px;height:{}px;",
                size.width, size.height
            )
            .unwrap();
            children.push(project(node, format!("{id}.widget"), theme, css, scroll));
            "span"
        }
    };
    if !declarations.is_empty() {
        write!(css, "[data-ff-id=\"{id}\"]{{{declarations}}}").unwrap();
    }
    Element {
        id,
        tag,
        attrs,
        text,
        children,
    }
}

fn safe_url(url: &str) -> bool {
    if url.is_empty()
        || url != url.trim()
        || url.starts_with("//")
        || url.chars().any(|ch| ch.is_control() || ch == '\\')
    {
        return false;
    }
    let first = url.split(['/', '?', '#']).next().unwrap_or("");
    !first.contains(':') || url.starts_with("https://") || url.starts_with("http://")
}
