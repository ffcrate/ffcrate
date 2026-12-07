# Project structure

Start with one Rust package. Split shared screens, business rules and platform entry points when they have separate uses.

## When to add a package {#where-to-put-repository-boundaries}

For a single executable, put its entry point in `src/main.rs` and each screen in a module such as `src/orders/`. Keep resources under `assets/` and integration tests under `tests/`.

When you add another host or a tool with its own entry point, give it a package in the same Cargo workspace. Members share `Cargo.lock`. Declare common versions and paths in `[workspace.dependencies]`, then enable the features each host needs. [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html)

Keep Storybook, examples and tools alongside the API they exercise. If an app and SDK release independently, pin the SDK version from the app. Use a Cargo `path` dependency while developing against a local checkout.

## Develop in parallel Git worktrees {#worktrees}

Give each worktree its own Cargo target and build directories. Cargo already shares downloaded registry and Git sources through `CARGO_HOME`. The `target` directory holds compiled objects and libraries for your workspace and its dependencies, incremental state, tests, executables and debugging symbols. On macOS, the default `unpacked` debugging format also keeps object files for the debugger. Features, platforms and profiles can produce additional copies. Sharing the compiler output directory can make a build in one worktree reuse stale code from another. [Cargo build cache](https://doc.rust-lang.org/cargo/reference/build-cache.html) · [Cargo debug information](https://doc.rust-lang.org/cargo/reference/profiles.html#split-debuginfo) · [Cargo worktree freshness issue](https://github.com/rust-lang/cargo/issues/12516)

For `ffcrate = { path = "../ffcrate" }`, resolve that sibling in each worktree. From an application checkout with a sibling SDK, run the following in a POSIX shell.

```sh
sdk=$(cd ../ffcrate && pwd -P)
mkdir -p ../feature-a
git worktree add -b feature-a ../feature-a/app
ln -s "$sdk" ../feature-a/ffcrate
cd ../feature-a/app
```

Keep the shared SDK checkout at a fixed revision during app-only work. When a branch changes the SDK, give that branch its own SDK checkout at the sibling path.

Use `cargo check` in worktrees where you only need compiler feedback. It writes metadata and builds tools needed at compile time. Build, run and link tests in the worktrees that need executables.

```sh
CARGO_PROFILE_DEV_INCREMENTAL=false cargo check --locked --offline
```

For a worktree that runs an app and needs to save disk space, set these options before the first build and keep them in the launch environment for Fast Refresh.

```sh
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_PROFILE_DEV_INCREMENTAL=false
cargo build --locked --offline
```

Use `CARGO_PROFILE_DEV_DEBUG=line-tables-only` to keep file and line information for backtraces. On macOS, `CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=packed` puts that information in `.dSYM` bundles and can reduce disk use further. Leave incremental compilation enabled in worktrees where faster repeated builds matter more than disk use. Changing these settings creates a new set of build artifacts. [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)

Desktop Storybook uses the same Cargo target directory for its host and its local Fast Refresh worker. The default is `target` in its worktree. When you move that directory, pass `CARGO_TARGET_DIR` in the launch environment. Other desktop apps using `Reloadable::new` can opt in with `Watch::target_dir`. When migrating from an older Desktop Storybook, the previous `target/ffcrate-live/build` can be removed after stopping any older instances that use it.

Start with plain Cargo. If the second worktree still spends a lot of time rebuilding dependencies, measure a compiler cache with the same commit, compiler, profile, target and features in two fresh worktrees. On APFS, Kache and mbx can restore matching files as copy-on-write clones when the cache and targets share a volume. Absolute paths and compiler settings can change artifact bytes even when source code matches. [Kache configuration](https://ninja.kunobi.com/docs/kache/getting-started/configuration) · [sccache](https://github.com/mozilla/sccache#usage) · [mbx output restoration](https://mr-boxington.jdx.dev/installation#supported-platforms)

Let each running Storybook use the source checkout that built it. Give web servers different ports and choose a different simulator or emulator for each native mobile worktree. [Web Storybook development server](/guides/web/#live-reload)

## Desktop, mobile and web hosts

This example has three entry points and one shared UI library. The generated app and Storybook also use the same library and run as separate executables.

```text
orders-app/
  Cargo.toml
  Cargo.lock
  README.md
  apps/
    desktop/             # Windows, menus and packaging
    mobile/              # iOS and Android entry points, manifests and permissions
    web/                 # HTTP entry point, SSR, Wasm loading and PWA
  crates/
    orders-ui/
      src/
        lib.rs
        app.rs           # Shared shell and scene composition
        routes.rs        # Route table
        screens/
          orders.rs      # Screen composition and actions
        features/
          order_filter/  # Shared by screens that use the same filter
        shared/
          theme.rs       # Product roles and styling
    orders-domain/       # Order types, validation and rules
    orders-data/         # Data adapters, requests and persistence
  assets/
  docs/
  scripts/
  tests/
```

Declare `OrderSource` in `orders-domain` and supply the implementation at launch. The UI can then read orders through the same contract on each host. Keep the iOS manifest, Windows Share Target and service-worker settings with the host that uses them.

```text
desktop / mobile / web ──→ orders-ui   ──┐
                      └──→ orders-data ──┴──→ orders-domain
```

## Where to put a change {#where-new-code-belongs}

| Change | Location |
| --- | --- |
| Layout and events for one screen | A module in `screens/` |
| Validation or business rules | Domain types and ordinary Rust tests |
| Workflow used by several screens | A module in `features/` with a small public API |
| HTTP, SQL, files and cache | An adapter that translates transport records to domain types |
| Widget or theme role shared across screens | `shared/ui` or `shared/theme` |
| OS settings and service initialization | The package for that host |

Keep the files for a workflow together. Re-export the types that callers need with `pub use`. If two modules need the same type, put it with the rule or data it describes. [Feature-Sliced Design](https://feature-sliced.design/docs/reference/slices-segments) · [Rust visibility](https://doc.rust-lang.org/reference/visibility-and-privacy.html)

## State and events

Build the `Node` tree in `Scene::view` from the model. In `Scene::update`, change the model or send a `WindowCommand`. Run slow I/O through a service or host task, and send owned values across threads.

Write screens with `ffcrate::view!`. Use the short hook forms in `#[component]` for local state, effects and events. Mount a root function with `ComponentScene`. Inside an existing scene, pair `Scope::render` with `Scope::dispatch`. [State and effects](/guides/hooks/)

Keep a field draft on its screen. Put a filter in the URL if a shared link should restore it. Write settings or drafts to storage only when they need to survive a restart.

Key rows by record ID and give each navigation entry its own key. End subscriptions when the owning component is removed. Keep window models and request-specific `Services` scopes separate. [Scene architecture](/guides/architecture/) · [Navigation and deep links](/libraries/routing/)

## Project documentation

Show JSX first when teaching UI. Use the short hook forms in the first example, and show a named call when the example requires an explicit key. Put Rust models, host setup and build commands next to the step that uses them.

Put the run and test commands, pinned SDK version and entry points in `README.md`. Keep architectural decisions in `docs/`.

Describe an expected result you can reproduce. For `/orders/`, check that returning from details preserves the filter and opening a fresh list starts with an empty filter.

- Find Markdown, the Rust API and Storybook examples for the pinned SDK in `llms.txt` and the versioned catalogue.
- Use `ffcrate-testkit` to check a shared scene. Check the system keyboard, permission prompts and signing on the target host.
- Inspect the `normal,build` dependency graph with the features and target you will ship. Keep tracing tools and test fixtures in the development build.

[Develop with the local agent](/agents/) · [Migrate from React](/guides/migrate-react/)
