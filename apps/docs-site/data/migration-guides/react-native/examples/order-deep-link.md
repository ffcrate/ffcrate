# Open an order from a deep link

Keep the existing order URL, open it in a cold or running app and return to the orders list with Back.

## React Navigation {#react-native}

The application already registers the custom scheme on iOS and Android. The navigation container receives the linking configuration below. The order screen in the existing app accepts only positive numeric IDs.

```tsx orderLinking.ts
import type { LinkingOptions } from "@react-navigation/native";

type OrdersRoutes = { Orders: undefined; Order: { id: string } };

export const linking: LinkingOptions<OrdersRoutes> = {
  prefixes: ["local.factory.orders://app"],
  config: {
    initialRouteName: "Orders",
    screens: { Orders: "", Order: "orders/:id" },
  },
};
```

## FFCrate {#ffcrate}

Keep the mobile scheme registration and pass `links()` to the application's `deep_links` configuration. Add the route files relative to the Cargo manifest. In this example `examples/migration_routes/index.rs` exports `PAGE = "orders"` and `examples/migration_routes/orders/[id].rs` exports `PAGE = "order"`.

{{example recipe:react-native-link-config}}

## Deliver link events {#events}

Call the handler from `Scene::update`. The app uses the same navigation stack for taps and links. Render its active entry with `NavigationStack::render` and keep the existing access check before showing the order.

{{example recipe:react-native-order-links}}

## Verify links and Back {#verify}

- Open `local.factory.orders://app/orders/42` when the app is closed, then again with Order 42 open. The second delivery leaves one visit for that order.
- Press Back from the cold-start case. The orders list is the previous entry.
- Try a different authority and a non-numeric or zero ID. The current screen stays open. Check the existing unauthorized-order path separately.

[React Navigation deep linking](https://reactnavigation.org/docs/deep-linking/) · [FFCrate routing](/libraries/routing/)
