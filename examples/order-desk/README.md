# Order Desk

Order Desk is a native example of filtering, local component state, navigation and note editing. Run the commands from the SDK workspace root.

```sh
cargo run --locked --offline -p ffcrate-order-desk -- first-window
cargo run --locked --offline -p ffcrate-order-desk -- forms
cargo test --locked --offline -p ffcrate-order-desk --test order_flow
```

The other checkpoints are `components`, `actions`, `search` and `navigation`. The app uses sample records and in-memory notes.

```sh
cargo run --locked --offline -p ffcrate-order-desk --no-default-features --features web --bin order-desk-html > target/order-desk.html
```

The HTML command writes the static initial scene. To work through the current guided project, start with [Night Signal](../night-signal/).
