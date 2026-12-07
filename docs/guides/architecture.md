# Scene architecture

See how a button press changes the scene, and give each value the lifetime its screen needs.

## Follow an action {#action-flow}

When you select `Focus` in Night Signal, the host sends an `Action` to `Scene::update`. The handler reads the action ID and item, then writes the selected mood to the window model. In `Scene::view`, the catalog is filtered using that value.

```text
input → host → Action → Scene::update → Model
                           ↓             ↓
                     WindowCommand   Scene::view → Node → renderer
```

Build the tree from the current inputs in `Scene::view`. Send operations such as a network request or focusing a field to the host or a service. Include a request and screen identifier in asynchronous replies so you can discard a reply for a screen that has closed. [Actions lesson](/guides/start/actions/)

## Match the state to its lifetime {#state}

| Lifetime | Example | Where to keep it |
| --- | --- | --- |
| One render | Number of matching mixes | Derive it from the view's inputs |
| One visit to a screen | Search text | A named hook slot or state on the stack entry |
| Life of the window | Saved mix in Night Signal | A key in the window model that includes the mix ID |
| After the app closes | User preferences | A file, database or server |

If you cache a filtered list, include the query and the data revision in its dependencies. Otherwise, a new set of records can leave you showing an old result. [State and effects](/guides/hooks/)

## Choose keys for rows, screens and portals {#identity}

Key a row by its record ID. Give each stack entry its own key, since two visits to the same record can have different drafts. Use `GlobalId` when moving a node into a portal within the same window and keeping its state. An action ID routes a press or edit to a handler. Several rows can share that ID while keeping distinct node keys. [Navigation](/libraries/routing/) · [Layers and portals](/libraries/layers/)

## Separate the scene and the host {#host}

Test the scene without a window, render it in a native window or project it into the browser DOM. The host supplies the viewport and runs available platform commands. During server rendering, give each request its own model and use that initial snapshot for browser hydration. Register adapters through `Services` so the same scene can run with a test service or a host implementation. [Project structure](/guides/project-structure/) · [Web host](/guides/web/)
