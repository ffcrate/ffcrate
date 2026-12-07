# State and effects

Use the short hook forms inside `#[component]` for state, subscriptions and imperative access to a node or child component.

## Choose where state lives {#ownership}

Night Signal stores the mood in the window model because it applies across screens. The search query belongs to one instance of Discover. Derive the visible mixes and their count from those two values. [Search lesson](/guides/start/search/)

## Read state and handle events {#scope}

Declare the component's inputs in its signature. When it uses a short hook or JSX `<Suspense>`, `#[component]` adds the scope parameter that `ComponentScene` supplies at runtime.

Bind state with `let query = use_state(String::new)` and events with `let search = on(ActionKind::Change, handler)`. The binding names supply the keys. Read with `State::get` and call `State::set` or `State::update` with the handler's `HookEvent`.

{{source src/browse.rs#search}}

Use `ComponentScene` to mount a function as the root. When embedding a component in a scene, pass the same instance key to `Scope::render` and `Scope::dispatch`.

## Subscribe after the view commits {#effects}

Calculate labels and filtered rows during rendering. Write `use_effect(dependencies, setup)` as a statement at the top level, and return cleanup when setup opens an external subscription. For an external store, bind the result of `use_sync_external_store`. For focus, enqueue a command from the effect or event handler. Server rendering uses the initial state and generates HTML without a commit.

## Choose a ref for the operation {#references}

Bind `use_ref` for a mutable value whose changes should leave the view as it is. Bind `let field = use_element_ref()` and pass `field` as the input's `reference` prop for focus and selection. To let a parent clear a child editor, create the reference with `use_imperative_ref::<EditorCommands>()` and publish its operations with a `use_imperative_handle` statement in the child.

## Give a hook an explicit key {#explicit-keys}

Declare `cx: &mut Scope<'_>` when you need the named methods. Use them in ordinary helpers or when several calls in one scope need keys based on item IDs. Keep the existing name when renaming a binding whose state or action ID must remain stable. For example, after renaming `query` to `filter`, use `let filter = cx.use_state("query", String::new)`. See the named example under each applicable hook. [All hooks](/libraries/hooks/#api)
