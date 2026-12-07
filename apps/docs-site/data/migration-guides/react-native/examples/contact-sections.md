# Render a grouped contact list

Both implementations receive the same sections and render an accessible heading followed by its contacts in one scroll view.

## Input {#input}

Both versions use the same named fields. Give Dispatch (ID 1) the contacts Sam (11) and Lee (12), and give Returns (ID 2) a different Sam (21).

## React Native {#upstream}

```tsx Contacts.tsx
import { ScrollView, Text, View } from "react-native";

interface Contact {
  id: number;
  name: string;
}

interface Section {
  id: number;
  title: string;
  contacts: Contact[];
}

export function Contacts({ sections }: { sections: Section[] }) {
  return (
    <ScrollView style={{ flex: 1 }}>
      {sections.map(section => (
        <View key={section.id}>
          <Text accessibilityRole="header">{section.title}</Text>
          {section.contacts.map(contact => (
            <Text key={contact.id}>{contact.name}</Text>
          ))}
        </View>
      ))}
    </ScrollView>
  );
}
```

## FFCrate {#ffcrate}

{{example tutorial:contact-sections}}

## Verification {#verify}

- Pass the same two sections to both versions. Move Lee above Sam and verify that both rows retain their IDs.
- Scroll across a section boundary and check heading announcements with a screen reader.
- For a source app that depends on SectionList virtualization or sticky headers, carry those requirements into a separate list migration.

[React Native · Using List Views](https://reactnative.dev/docs/using-a-listview) · [FFCrate VirtualRows](/components/virtual-rows/)
