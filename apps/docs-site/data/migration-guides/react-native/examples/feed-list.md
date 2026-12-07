# Keep a ticket selected in a virtual list

Port a support queue from FlatList to FlashList and keep the selected ticket when the list is sorted or filtered.

## React Native {#react-native}

Both versions receive tickets with positive numeric IDs and a measured viewport height. The rows have a fixed height of 56 points. The state stores the ticket ID, and the footer resolves the current title from the data.

```tsx TicketList.tsx
import { useState } from "react";
import { FlatList, Pressable, Text, View } from "react-native";

type Ticket = { id: number; title: string; status: string };
type Props = { tickets: Ticket[]; height: number };

export function TicketList({ tickets, height }: Props) {
  const [selected, setSelected] = useState<number>();
  const title = tickets.find((ticket) => ticket.id === selected)?.title;

  return (
    <View style={{ gap: 8 }}>
      <FlatList
        data={tickets}
        style={{ height, flexGrow: 0 }}
        keyExtractor={(ticket) => String(ticket.id)}
        renderItem={({ item }) => (
          <Pressable style={{ height: 56 }} onPress={() => setSelected(item.id)}>
            <Text numberOfLines={1}>{item.title}</Text>
            <Text numberOfLines={1}>{item.status}</Text>
          </Pressable>
        )}
      />
      <Text>{title ?? "No ticket selected"}</Text>
    </View>
  );
}
```

## FFCrate {#ffcrate}

Pass the records as `FlashItem` values. On `ItemPress`, the event's `item` contains the record ID. Use [VirtualRows](/components/virtual-rows/) if each row needs its own JSX controls, and derive their keys from the record ID.

{{example recipe:react-native-ticket-list}}

## Verify after sorting and scrolling {#verify}

- Select ticket 42. Insert a ticket above it and reverse the sort. The footer still shows ticket 42.
- Scroll ticket 42 out of view and back. Press the item now at its former position and verify that the footer follows the newly pressed ID.
- Try system text enlargement. If the title and status no longer fit, adjust the row height or change the list layout.

[React Native FlatList](https://reactnative.dev/docs/flatlist) · [FFCrate FlashList](/components/flash-list/)
