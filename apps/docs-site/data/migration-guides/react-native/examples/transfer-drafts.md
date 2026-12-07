# Import saved drafts from AsyncStorage

Preserve offline order notes across an app update and make a repeated import safe for drafts already edited in FFCrate.

## Read from the old app {#react-native}

Export through the AsyncStorage instance used by the installed version. This app stores plain text under `order-draft:<id>`. The export is scoped to the current account and takes the set of positive order IDs that belong to it. An empty string is a stored draft.

```tsx exportDrafts.ts
import AsyncStorage from "@react-native-async-storage/async-storage";

const prefix = "order-draft:";

export async function exportDrafts(orderIds: number[]) {
  const entries = await AsyncStorage.multiGet(orderIds.map((id) => prefix + id));
  const drafts = entries.flatMap(([key, body]) =>
    body === null ? [] : [{ orderId: Number(key.slice(prefix.length)), body }],
  );
  return { version: 1, drafts };
}
```

## Import into FFCrate {#ffcrate}

Enable the `db` feature and open the current account's native database. Pass the export through your app's file or host bridge. Decode version 1 into pairs of numeric order ID and text before invoking the importer.

Insert the batch in one transaction. If a draft already exists in FFCrate, preserve it. Keep the original export available until a successful import and a restart have been checked.

{{example recipe:react-native-drafts}}

## Verify an update and a retry {#verify}

- In the old build, save a multiline draft and an empty draft. Install the candidate over the old build with the same app identity and a compatible signature. Confirm both drafts survive a restart.
- Edit order 42 in FFCrate and import the old export again. The edit stays.
- Add an invalid order ID to the batch. The operation fails and none of that batch is inserted.

[AsyncStorage usage](https://github.com/react-native-async-storage/async-storage/blob/main/docs/api/usage.md) · [FFCrate storage](/libraries/storage-options/#ffcrate-db)
