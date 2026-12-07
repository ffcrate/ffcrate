# Add search to the library

Keep the query in screen state and filter by both the query and the selected mood.

## Search a title or an artist {#run}

```sh
cargo run --locked --offline -p ffcrate-night-signal -- search
```

Enter `current` to find Glass Tide by its artist. With that query still present, select `Focus`. The catalog should show no matches. Clear the query to see the two Focus mixes again.

## Read and update the query {#state}

Use the short `use_state` and `on` calls inside `#[component]`. The `query` binding gives this screen its state key. The field displays the current value. In the `Change` handler, use `HookEvent` to store the edited text. The next view reads that text and the selected mood before filtering the catalog.

{{source src/browse.rs#search}}

## Use the same key to render and dispatch {#scope}

Pass the same scope key to `Scope::render` and `Scope::dispatch`. The handler then updates the slot that the rendered field reads. In the next lesson, that key comes from the navigation entry. It stays the same when you open a mix and go back.

Filter the three records directly in the view. For a larger catalog, measure the filtering cost before adding `use_memo`. [State and effects](/guides/hooks/) · [All hooks](/libraries/hooks/#api)

## Add another searchable field {#exercise}

Include the mix description in `matching_tracks`. Search for `desert`. Relay at Dusk should appear because the word is in its description.
