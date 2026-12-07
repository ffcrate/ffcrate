#[cfg(feature = "lottie")]
mod lottie {
    // docs:lottie-frame
    use ffcrate::{
        Node,
        media::animation::{DotLottie, Error, Lottie, Palette},
        view,
    };

    fn open_animation(bundle: &[u8], animation: &str) -> Result<Lottie, Error> {
        DotLottie::parse(bundle)?.animation(animation)
    }

    fn animation_view(clip: &Lottie, frame: f64) -> Result<Node, Error> {
        let art = Node::lottie_frame(clip, frame, [144, 144], Palette::default())?
            .accessible_name("Orbit animation");
        Ok(view! { <View>{art}</View> })
    }
    // docs:end
}

mod composition {
    // docs:composition
    use ffcrate::{Node, view};

    fn order_row(title: &str, urgent: bool) -> Node {
        view! {
            <Row class="items-center gap-2">
                <Text text={title}/>
                {if urgent { <Text text="Urgent"/> }}
            </Row>
        }
    }
    // docs:end
}

mod react_native_order_note {
    // docs:react-native-order-note
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

    #[component]
    fn order_note(cx: &mut Scope<'_>) -> Node {
        let draft = use_state(String::new);
        let saved = use_state(String::new);
        let edit = on(ActionKind::Change, |e| draft.set(e, e.action.value.clone()));
        let save = on_press(|e| saved.set(e, draft.get().clone()));
        let can_save = !draft.get().is_empty();
        let status = format!("Saved: {}", saved.get());

        view! {
            <View class="p-4 gap-3 bg-canvas">
                <Field action={edit} label="Note" value={draft.get()} multiline/>
                <Button action={save} label="Save" enabled={can_save}/>
                <Text text={status}/>
            </View>
        }
    }
    // docs:end

    #[cfg(feature = "web")]
    #[test]
    fn note_keeps_its_last_saved_value_while_editing() {
        use ffcrate::{Action, Model, View, web::Dom};

        const SCOPE: u64 = 1;
        let mut model = Model::default();
        let view = View {
            window: 2,
            route: "/orders/42/".into(),
        };
        let (mut edit, mut save) = (0, 0);
        let initial = Scope::render(&model, &view, SCOPE, |cx| {
            edit = cx.action("edit");
            save = cx.action("save");
            order_note(cx)
        });
        assert!(Dom::new(&initial).html().contains(" disabled"));

        let render =
            |model: &Model| Dom::new(&Scope::render(model, &view, SCOPE, order_note)).html();
        let change = |model: &mut Model, kind, id, value: &str| {
            let mut action = Action::new(id, id, kind);
            action.window = view.window;
            action.value = value.into();
            assert!(Scope::dispatch(
                model,
                &action,
                &mut Vec::new(),
                SCOPE,
                order_note
            ));
        };

        change(&mut model, ActionKind::Change, edit, "Line one\nLine two");
        assert!(!render(&model).contains(" disabled"));
        change(&mut model, ActionKind::Press, save, "");
        assert!(render(&model).contains("Saved: Line one\nLine two"));

        change(&mut model, ActionKind::Change, edit, "Unsaved");
        let html = render(&model);
        assert!(html.contains("Unsaved") && html.contains("Saved: Line one\nLine two"));
        change(&mut model, ActionKind::Change, edit, "");
        let html = render(&model);
        assert!(html.contains(" disabled") && html.contains("Saved: Line one\nLine two"));
    }
}

mod react_native_ticket_list {
    // docs:react-native-ticket-list
    use ffcrate::{ActionKind, FlashItem, Node, component, hooks::Scope, view};

    #[component]
    fn ticket_list(cx: &mut Scope<'_>, tickets: &[FlashItem], height: f32) -> Node {
        let selected = use_state(|| 0u64);
        let select = on(ActionKind::ItemPress, |e| {
            if let Some(id) = e.action.item {
                selected.set(e, id);
            }
        });
        let title = tickets
            .iter()
            .find(|ticket| ticket.key == *selected.get())
            .map_or("No ticket selected", |ticket| ticket.title.as_str());
        view! {
            <View class="gap-2">
                <FlashList action={select} height={height} items={tickets.iter().cloned()} row_height={56.0}/>
                <Text text={title}/>
            </View>
        }
    }
    // docs:end
}

mod react_native_order_links {
    // docs:react-native-link-config
    use ffcrate::{DeepLinks, file_routes};

    file_routes!("examples/migration_routes", ROUTES, &'static str);
    const OPEN_ORDER_LINK: u64 = 70;

    fn links() -> DeepLinks {
        DeepLinks::new("local.factory.orders", "app", OPEN_ORDER_LINK).expect("valid scheme")
    }
    // docs:end

    // docs:react-native-order-links
    use ffcrate::{Action, ActionKind, Model, NavigationStack, routing};

    fn order_id(url: &str) -> Option<u64> {
        let link = links().parse(url)?;
        routing::recognize(ROUTES, link.path())?
            .param("id")?
            .parse()
            .ok()
            .filter(|id| *id > 0)
    }

    fn handle_open_order(model: &mut Model, action: &Action) {
        if action.kind != ActionKind::DeepLink || action.id != OPEN_ORDER_LINK {
            return;
        }
        let Some(id) = order_id(&action.value) else {
            return;
        };
        let route = format!("/orders/{id}/");
        let mut stack = NavigationStack::load(model, action.window, "orders", "/");
        if stack.current().route() != route {
            stack.push(model, route);
        }
    }
    // docs:end

    #[test]
    fn deep_link_opens_one_visit_and_keeps_back_to_orders() {
        let mut model = Model::default();
        let mut action = Action::new(0, OPEN_ORDER_LINK, ActionKind::DeepLink);
        action.window = 2;
        action.value = "local.factory.orders://other/orders/42".into();
        handle_open_order(&mut model, &action);
        assert_eq!(
            NavigationStack::load(&model, 2, "orders", "/")
                .entries()
                .len(),
            1
        );
        assert_eq!(order_id("local.factory.orders://app/orders/zero"), None);
        assert_eq!(order_id("local.factory.orders://app/orders/0"), None);

        action.value = "local.factory.orders://app/orders/42".into();
        handle_open_order(&mut model, &action);
        handle_open_order(&mut model, &action);
        let mut stack = NavigationStack::load(&model, 2, "orders", "/");
        assert_eq!(stack.entries().len(), 2);
        assert_eq!(stack.current().route(), "/orders/42/");
        assert!(stack.pop(&mut model));
        assert_eq!(stack.current().route(), "/");
    }
}

mod react_native_archive {
    // docs:react-native-archive
    use ffcrate::{ActionKind, Gesture, Node, component, gesture_config, hooks::Scope, view};

    #[component]
    fn message_card(cx: &mut Scope<'_>) -> Node {
        let archived = use_state(|| false);
        let swipe = on(ActionKind::PanEnd, |e| {
            if e.action.delta.x <= -72.0 {
                archived.set(e, true);
            }
        });
        let archive = on_press(|e| archived.set(e, true));
        let horizontal = gesture_config!(pan_activation_x: [-12.0, 12.0], pan_failure_y: [-10.0, 10.0], max_pointers: 1);
        if *archived.get() {
            return view! { <Text text="Archived"/> };
        }
        view! {
            <GestureDetector action={swipe} gestures={Gesture::PAN} gesture_config={horizontal} class="p-3 gap-2">
                <Text text="Pickup at 14:00"/>
                <Button action={archive} label="Archive"/>
            </GestureDetector>
        }
    }
    // docs:end
}

#[cfg(feature = "db")]
mod react_native_drafts {
    // docs:react-native-drafts
    use ffcrate::db::{Connection, Error, Migration, Param};

    fn import_drafts(db: &mut Connection, drafts: &[(i64, &str)]) -> Result<(), Error> {
        db.migrate(&[Migration {
            version: 1,
            sql: "CREATE TABLE drafts (
                order_id INTEGER PRIMARY KEY CHECK (order_id > 0),
                body TEXT NOT NULL
            );",
        }])?;
        db.transaction(|db| {
            for &(id, body) in drafts {
                db.execute(
                    "INSERT INTO drafts (order_id, body) VALUES (?1, ?2)
                     ON CONFLICT(order_id) DO NOTHING",
                    &[Param::Integer(id), Param::Text(body)],
                )?;
            }
            Ok(())
        })
    }
    // docs:end

    #[test]
    fn reimport_keeps_existing_edits_and_a_failed_batch_rolls_back() {
        use ffcrate::db::Value;

        let mut db = Connection::memory().unwrap();
        import_drafts(&mut db, &[(42, "original")]).unwrap();
        db.execute("UPDATE drafts SET body = 'edited' WHERE order_id = 42", &[])
            .unwrap();
        import_drafts(&mut db, &[(42, "original")]).unwrap();
        assert!(import_drafts(&mut db, &[(43, "valid"), (0, "invalid")]).is_err());
        let rows = db
            .query("SELECT body FROM drafts ORDER BY order_id", &[])
            .unwrap();
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.get(0, "body"), Some(&Value::Text("edited".into())));
    }
}

mod reducer {
    // docs:reducer
    use ffcrate::{Action, ActionKind, Model, Node, Scene, View, WindowCommand, view};

    const ADD: u64 = 10;
    const RESET: u64 = 11;
    struct Counter;

    impl Scene for Counter {
        fn view(&self, model: &Model, _: &View) -> Node {
            let count = model.get("count").parse::<u32>().unwrap_or_default();
            view! {
                <View class="p-6 gap-4 bg-canvas">
                    <Text class="text-2xl text-primary" text={format!("Count {count}")} />
                    <Button action={ADD} label="Add" />
                    <Button action={RESET} label="Reset" />
                </View>
            }
        }

        fn update(&self, model: &mut Model, action: &Action, _: &mut Vec<WindowCommand>) {
            let current = model.get("count").parse::<u32>().unwrap_or_default();
            let next = match (action.kind, action.id) {
                (ActionKind::Press, ADD) => current.saturating_add(1),
                (ActionKind::Press, RESET) => 0,
                _ => return,
            };
            model.set("count", next.to_string());
        }
    }
    // docs:end
}

mod routes {
    // docs:route-params
    use ffcrate::{Node, View, file_routes, routing, view};

    // index.rs exports PAGE = "orders"; orders/[id].rs exports PAGE = "order".
    file_routes!("examples/migration_routes", ROUTES, &'static str);

    fn screen(view: &View) -> Node {
        let title = match routing::recognize(ROUTES, &view.route) {
            Some(route) => match route
                .param("id")
                .and_then(|id| id.parse::<u64>().ok())
                .filter(|id| *id > 0)
            {
                Some(id) => format!("Order {id}"),
                None if route.route.page == "orders" => "Orders".to_owned(),
                None => "Order not found".to_owned(),
            },
            None => "Page not found".to_owned(),
        };
        view! { <Heading level={1} text={title} /> }
    }
    // docs:end
}

mod deferred {
    // docs:suspense
    use ffcrate::{Node, Resource, component, view};

    #[component]
    fn order(resource: &Resource<Result<String, String>>) -> Node {
        view! {
            <Suspense fallback={<Text>Loading order...</Text>}>
                {order_result(resource.read()?.as_ref())}
            </Suspense>
        }
    }

    fn order_result(result: &Result<String, String>) -> Node {
        result.as_ref().map_or_else(
            |error| view! { <Text class="text-danger">{error}</Text> },
            |title| view! { <Heading level={1}>{title}</Heading> },
        )
    }
    // docs:end
}

mod transport {
    // docs:http-client
    use std::{collections::BTreeMap, time::Duration};

    struct Request {
        method: &'static str,
        path: String,
        headers: BTreeMap<&'static str, String>,
        body: Vec<u8>,
        timeout: Duration,
    }

    struct Response {
        status: u16,
        body: Vec<u8>,
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Error {
        Transport(String),
        Status(u16),
    }

    // Supply an OS or browser adapter with your request/response semantics.
    trait Http {
        fn send(&self, request: Request) -> Result<Response, String>;
    }

    fn load_order(http: &dyn Http, id: u64, token: &str) -> Result<Vec<u8>, Error> {
        let response = http
            .send(Request {
                method: "GET",
                path: format!("/api/orders/{id}"),
                headers: BTreeMap::from([
                    ("accept", "application/json".to_owned()),
                    ("authorization", format!("Bearer {token}")),
                ]),
                body: Vec::new(),
                timeout: Duration::from_secs(8),
            })
            .map_err(Error::Transport)?;
        match response.status {
            200..=299 => Ok(response.body),
            status => Err(Error::Status(status)),
        }
    }
    // docs:end
}

mod queries {
    // docs:query-result
    #[derive(Default)]
    struct Query<T> {
        active: u64,
        result: Option<Result<T, String>>,
    }

    impl<T> Query<T> {
        fn start(&mut self) -> u64 {
            self.active += 1;
            self.active
        }

        fn finish(&mut self, ticket: u64, result: Result<T, String>) -> bool {
            if self.active != ticket {
                return false;
            }
            self.result = Some(result);
            true
        }
    }
    // docs:end

    #[test]
    fn a_late_response_cannot_overwrite_a_newer_result() {
        let mut query = Query::default();
        let old = query.start();
        let new = query.start();
        assert!(query.finish(new, Ok(42)));
        assert!(!query.finish(old, Err("request timed out".into())));
        assert_eq!(query.result, Some(Ok(42)));
    }
}

mod app_state {
    // docs:typed-state
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct Orders {
        selected: Option<u64>,
    }

    enum Message {
        Select(u64),
        Leave,
    }

    fn reduce(state: &mut Orders, message: Message) {
        state.selected = match message {
            Message::Select(id) => Some(id),
            Message::Leave => None,
        };
    }
    // docs:end
}

mod form {
    // docs:validation
    use ffcrate::{ActionKind::*, Node, Semantic, component, hooks::Scope, view};

    #[component]
    fn amount(cx: &mut Scope<'_>) -> Node {
        let draft = use_state(String::new);
        let saved = use_state(|| 0u32);
        let value = draft.get().trim().parse::<u32>().ok().filter(|n| *n > 0);
        let edit = on(Change, |e| draft.set(e, e.action.value.clone()));
        let submit = on([Press, Submit], |e| {
            if let Some(value) = value {
                saved.set(e, value);
            }
        });
        let error = if value.is_some() {
            ""
        } else {
            "Enter a positive integer"
        };
        view! {
            <Form action={submit}>
                <Field action={edit} label="Quantity" value={draft.get()} error={error}/>
                <Button action={submit} label="Save" enabled={value.is_some()} semantic={Semantic::Submit}/>
                <Text text={format!("Saved {}", saved.get())}/>
            </Form>
        }
    }
    // docs:end
}

mod data_import {
    // docs:versioned-import
    use std::collections::BTreeMap;

    #[derive(Default, Debug, PartialEq, Eq)]
    struct Preferences {
        compact: bool,
        limit: u32,
    }

    fn read_export(fields: &BTreeMap<String, String>) -> Result<Preferences, &'static str> {
        if fields.get("version").map(String::as_str) != Some("1") {
            return Err("unsupported export version");
        }
        Ok(Preferences {
            compact: fields
                .get("compact")
                .ok_or("missing compact")?
                .parse()
                .map_err(|_| "invalid compact flag")?,
            limit: fields
                .get("limit")
                .ok_or("missing limit")?
                .parse()
                .map_err(|_| "invalid page limit")?,
        })
    }
    // docs:end
}

mod sqlite {
    // docs:sql
    #[cfg(feature = "db")]
    use ffcrate::db::{
        Connection, Error, Migration,
        query::{Column, Table},
    };

    #[cfg(feature = "db")]
    const ORDERS: Table = Table::new("orders");
    #[cfg(feature = "db")]
    const ID: Column<i64> = ORDERS.column("id");
    #[cfg(feature = "db")]
    const TITLE: Column<String> = ORDERS.column("title");

    #[cfg(feature = "db")]
    fn import_order(db: &mut Connection, id: i64, title: &str) -> Result<(), Error> {
        db.migrate(&[Migration {
            version: 1,
            sql: "CREATE TABLE orders (id INTEGER PRIMARY KEY, title TEXT NOT NULL);",
        }])?;
        let update = ORDERS.update(ID.eq(id), [TITLE.set(title)]);
        let insert = ORDERS.insert([ID.set(id), TITLE.set(title)]);
        db.transaction(|db| {
            if db.apply(&update)? == 0 {
                db.apply(&insert)?;
            }
            Ok(())
        })
    }

    #[cfg(feature = "db")]
    fn lookup(db: &mut Connection, id: i64) -> Result<Option<String>, Error> {
        let order_title = ORDERS.query().filter(ID.eq(id)).select(TITLE);
        Ok(db.fetch(&order_title)?.into_iter().next())
    }
    // docs:end
}

mod cache {
    // docs:memory-cache
    #[cfg(feature = "cache")]
    use ffcrate::cache::{Limits, MemoryCache};

    #[cfg(feature = "cache")]
    fn thumbnail(
        cache: &mut MemoryCache<Vec<u8>>,
        key: &str,
        load: impl FnOnce() -> Vec<u8>,
    ) -> Vec<u8> {
        if let Some(bytes) = cache.get(key) {
            return bytes.clone();
        }
        let bytes = load();
        let _ = cache.insert(key.to_owned(), bytes.clone(), bytes.len() as u64);
        bytes
    }

    #[cfg(feature = "cache")]
    fn thumbnails() -> MemoryCache<Vec<u8>> {
        MemoryCache::new(Limits {
            max_total_bytes: Some(32 * 1024 * 1024),
            ..Limits::default()
        })
    }
    // docs:end
}

mod platform {
    // docs:system-capability
    use ffcrate::system::{Operation, Reply, Request, Status};

    fn capabilities(action_id: u64) -> Request {
        Request::capabilities(action_id)
    }

    fn result(encoded: &str, operation: Operation) -> Result<bool, String> {
        let reply = Reply::decode(encoded).ok_or("Invalid host reply")?;
        if reply.status != Status::Ready {
            return Err(reply
                .message()
                .unwrap_or("Operation unavailable")
                .to_owned());
        }
        Ok(reply.supports(operation))
    }
    // docs:end
}

mod camera {
    // docs:camera
    use ffcrate::{
        media::{Barcode, BarcodeFormat, Camera, Facing},
        system::{Reply, Request},
    };

    fn open_preview() -> Request {
        Camera(101).open(201, Facing::Back)
    }

    fn scan_once() -> Request {
        Camera(101).scan(202, &[BarcodeFormat::Qr])
    }

    fn read_scan(reply: &Reply) -> Option<String> {
        Barcode::from_reply(reply)?
            .into_iter()
            .next()
            .map(|code| code.value)
    }

    fn leave_screen() -> Request {
        Camera(101).close(203)
    }
    // docs:end
}

mod location {
    // docs:location
    use ffcrate::system::{Location, LocationOptions, Reply, Request, stop_location};

    fn start_tracking() -> Request {
        LocationOptions::default().watch(51, 2_000)
    }

    fn coordinates(reply: &Reply) -> Option<(f64, f64)> {
        let location = Location::from_reply(reply)?;
        Some((location.latitude, location.longitude))
    }

    fn stop_tracking() -> Request {
        stop_location(52)
    }
    // docs:end
}

mod files {
    // docs:staged-file
    use std::{fs, io, path::Path};

    fn validate_and_publish(
        staged: &Path,
        destination: &Path,
        verify: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        verify(staged)?;
        fs::File::open(staged)?.sync_all()?;
        fs::rename(staged, destination)
    }
    // docs:end
}

mod keyboard {
    // docs:keyboard
    use ffcrate::{KeyboardChatScrollView, KeyboardStickyView, Node, view};

    fn conversation(messages: impl IntoIterator<Item = Node>, draft: &str) -> Node {
        KeyboardChatScrollView::new(701, messages)
            .gap(6.0)
            .with_composer(KeyboardStickyView::new(
                view! { <Field key={702} action={703} label="Message" value={draft} /> },
            ))
            .into()
    }
    // docs:end
}

mod video {
    // docs:video
    #[cfg(feature = "video")]
    use ffcrate::{
        system::{Request, Source},
        video::{Control, PlaybackOptions, Player},
    };

    #[cfg(feature = "video")]
    fn play_inline(source: &Source) -> Request {
        Player::new(40).open_inline(41, source, PlaybackOptions::default())
    }

    #[cfg(feature = "video")]
    fn pause() -> Request {
        Player::new(40).control(42, Control::Pause)
    }

    #[cfg(feature = "video")]
    fn close() -> Request {
        Player::new(40).close(43)
    }
    // docs:end
}

mod ipc {
    // docs:host-command
    enum Command {
        OpenOrder(u64),
        Cancel,
    }

    fn decode(name: &str, payload: &str) -> Option<Command> {
        match name {
            "open-order" => Some(Command::OpenOrder(payload.parse().ok()?)),
            "cancel" if payload.is_empty() => Some(Command::Cancel),
            _ => None,
        }
    }
    // docs:end
}

mod printing {
    // docs:print
    #[cfg(feature = "document-services")]
    use ffcrate::{
        print,
        system::{Reply, Request, Source, Status},
    };

    #[cfg(feature = "document-services")]
    fn print_order(path: &str) -> Option<Request> {
        let document = Source::new(path)?;
        Some(print::pdf(52, &document, "Orders"))
    }

    #[cfg(feature = "document-services")]
    fn print_result(reply: &Reply) -> &'static str {
        match reply.status {
            Status::Ready => "Print request accepted",
            Status::Cancelled => "Cancelled",
            _ => "Printing unavailable",
        }
    }

    #[cfg(feature = "document-services")]
    fn print_command(path: &str) -> Option<ffcrate::WindowCommand> {
        Some(print_order(path)?.into())
    }
    // docs:end
}

mod translations {
    // docs:locale
    #[cfg(feature = "i18n")]
    use ffcrate::i18n::Locale;

    #[cfg(feature = "i18n")]
    fn format_count(preferred: &[&str], fallback: Locale, total: i64) -> String {
        let locale = Locale::choose(preferred.iter().copied(), fallback);
        locale.integer(total)
    }
    // docs:end
}

mod release_plan {
    // docs:release-input
    use std::path::Path;

    struct Release<'a> {
        platform: &'a str,
        version: &'a str,
        signed_bundle: &'a Path,
    }

    fn accept(manifest: &Release<'_>, expected_platform: &str) -> Result<(), &'static str> {
        if manifest.platform != expected_platform || manifest.version.is_empty() {
            return Err("release does not match the selected platform");
        }
        if !manifest.signed_bundle.is_file() {
            return Err("missing signed bundle");
        }
        Ok(())
    }
    // docs:end
}
