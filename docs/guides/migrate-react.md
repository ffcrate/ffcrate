# Migrate from React

Port a searchable list from React, then compare the old and new screens using the same records and actions.

## Record what the route must do {#start-with-the-route-behavior}

Run `ffcrate-agent migrate` to list the source dependencies and generate a separate pilot from supported JSX. Read its report before porting hand-written handlers and services. [Migration CLI](/migrate/tool/)

Pick one route and record its URL, source component, API call and return path. Save sample replies for loading, results, no results and errors. Write down when a new visit should start with an empty filter and when a return should restore the previous one.

| Record | Order list example |
| --- | --- |
| Entry | Open `/orders/` through a menu link and directly by URL |
| Data | Same list contract and fixtures, including an empty reply and an error |
| State | Keep the current filter when returning from details. Open a new list instance with an empty filter. |
| Verification | Enter `summary`, open the only match and return. Check keyboard, focus and empty results. |
| Rollout | Send one route to the new host with a fallback to the original app. |

Keep the API and authentication contract for the pilot. On the web, route just that URL to the new host. Leave React and FFCrate in separate roots. [Next.js incremental migration](https://nextjs.org/docs/app/guides/migrating/from-vite)

In React Native, run a separate prototype or embed the scene through `ffcrate-brownfield::Embedded`. The host supplies the surface and forwards input and commands. Check keyboard, touch and lifecycle on both target platforms. [FFCrate Brownfield](/api/#ffcrate-brownfield)

## Map the React APIs {#map-the-code}

Store the query and the original list. Calculate the visible rows and count from those inputs during rendering. [Thinking in React](https://react.dev/learn/thinking-in-react) · [Derived values in React](https://react.dev/learn/you-might-not-need-an-effect)

| React | FFCrate |
| --- | --- |
| JSX and props | Write `view!` and put Rust expressions in braces. |
| `useState` and `useReducer` | Use `let value = use_state(initializer)` in `#[component]` for a local value and `Scene::update` for transitions that belong to the screen. |
| `useMemo` and `useEffect` | Cache an expensive calculation with `let result = use_memo(dependencies, compute)`. Subscribe with a `use_effect(dependencies, setup)` statement and return cleanup. |
| `useContext` and external stores | Use `Context<T>` in the tree, `Services` for adapters and `use_sync_external_store` for store snapshots. |
| Refs and `useImperativeHandle` | Use `use_ref` for mutable data, `ElementRef` for node commands and `ImperativeRef` for a child API. |
| React Router, Next.js and Expo Router | Compile the route table with `file_routes!`. Keep per-visit state in `NavigationStack`. Port loaders and login separately. |
| `Suspense` and fetching | Put the loading view in `<Suspense fallback={…}>` and call `resource.read()?` inside its child. Keep each reply tied to the resource for its request. |
| CSS, Tailwind and native views | Use typed props and checked classes. Test focus and platform integration on each host. |

Use the record ID for a row and a separate key for a screen visit. The visit key determines whether a draft follows the existing instance when you go back. [React state preservation](https://react.dev/learn/preserving-and-resetting-state) · [FFCrate state and effects](/guides/hooks/)

## Port the order filter

The React version accepts the order records and keeps the query in component state. Each row uses the record ID as its key.

```tsx
import { useState } from "react";

type Order = { id: number; title: string };

export function Orders({ orders }: { orders: Order[] }) {
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const visible = orders.filter(({ title }) => title.toLowerCase().includes(needle));

  return (
    <section>
      <label>
        Find orders
        <input value={query} onChange={(event) => setQuery(event.target.value)} />
      </label>
      <p>{visible.length} of {orders.length} orders</p>
      {visible.length === 0 ? (
        <p>No matching orders</p>
      ) : (
        <ul>{visible.map((order) => <li key={order.id}>{order.title}</li>)}</ul>
      )}
    </section>
  );
}
```

In the Rust version, the field sends `ActionKind::Change`. `Scene::update` stores the query and `Scene::view` filters the rows. The field's key stays the same as the value changes.

```rust
use ffcrate::{
    Action, ActionKind, Model, Node, Scene, View, WindowCommand, WindowSpec,
    desktop::Application, view,
};

const QUERY: &str = "orders.query";
const QUERY_FIELD: u64 = 20;
const QUERY_CHANGED: u64 = 21;

struct Order {
    id: u64,
    title: &'static str,
}

const ORDERS: &[Order] = &[
    Order { id: 501, title: "Review the design" },
    Order { id: 502, title: "Check the draft" },
    Order { id: 503, title: "Prepare the summary" },
];

struct OrderList;

impl Scene for OrderList {
    fn view(&self, model: &Model, _: &View) -> Node {
        let query = model.get(QUERY);
        let needle = query.trim().to_lowercase();
        let visible: Vec<_> = ORDERS.iter()
            .filter(|order| order.title.to_lowercase().contains(&needle))
            .collect();
        let summary = format!("{} of {} orders", visible.len(), ORDERS.len());
        let rows = if visible.is_empty() {
            view! { <Text text="No matching orders" /> }
        } else {
            let items: Vec<_> = visible.into_iter().map(|order| {
                view! { <Text key={order.id} text={order.title} /> }
            }).collect();
            view! { <View gap={6.0}>{items}</View> }
        };

        view! {
            <View class="p-6 gap-3 bg-canvas">
                <Field key={QUERY_FIELD} action={QUERY_CHANGED} label="Find orders" value={query} />
                <Text text={summary}/>
                {rows}
            </View>
        }
    }

    fn update(&self, model: &mut Model, action: &Action, _: &mut Vec<WindowCommand>) {
        if action.id == QUERY_CHANGED && action.kind == ActionKind::Change {
            model.set(QUERY, action.value.as_str());
        }
    }
}

fn main() -> Result<(), String> {
    Application::new(OrderList).run(WindowSpec::new("Orders", "orders", 480, 320))
}
```

The checked-in Rust example runs on macOS and Windows with the default Cargo features. Run it from the FFCrate repository.

```sh
cargo run --locked --offline --example order_filter
```

An empty query shows all three orders. Enter `summary` to match Prepare the summary and `123` to see the empty state. When several lists can be open at once, put the query under the window and visit key. Keep it in the URL if a shared link should restore it.

## Verify the new route before rollout

Run both versions against the same replies. Type, save a draft, open details and return with the keyboard. Use `ffcrate-testkit` to replay the scene steps and inspect accessible names and actions. Repeat the flow in a live window. [FFCrate Testkit](/api/#ffcrate-testkit) · [Verify UI from the CLI](/agents/#verify)

On the web, open the SSR URL directly. Check that the first Wasm view uses the same data and keys as the HTML. Try reload, Back and the offline route. If the origin changes, verify login and stored drafts on that origin. [Web and static export](/guides/web/) · [React hydration](https://react.dev/reference/react-dom/client/hydrateRoot)

On mobile, check the system keyboard, permission prompts and opening from a deep link. Include the Android Back action. On desktop, test focus, shortcuts and window actions.

Switch the route after direct entry and the main workflow pass on each target. Before enabling rollback, verify that the old build understands any persisted data written by the new one. [Project structure](/guides/project-structure/)
