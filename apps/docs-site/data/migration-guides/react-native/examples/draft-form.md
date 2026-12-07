# Edit an order note

Replace a controlled TextInput and Pressable with a labelled Field and a Button. Keep the draft and the last saved value separate.

## What stays the same {#behavior}

The field accepts multiple lines. Save is disabled while the draft is empty. Pressing Save updates the confirmation, and further typing leaves that confirmation intact until the next save. This example saves in screen state. Connect a real order write to a service and update the confirmation on success.

## React Native {#react-native}

```tsx OrderNote.tsx
import { useState } from "react";
import { Pressable, Text, TextInput, View } from "react-native";

export function OrderNote() {
  const [draft, setDraft] = useState("");
  const [saved, setSaved] = useState("");
  const canSave = draft.length > 0;

  return (
    <View style={{ padding: 16, gap: 12 }}>
      <Text>Note</Text>
      <TextInput
        accessibilityLabel="Note"
        multiline
        value={draft}
        onChangeText={setDraft}
      />
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ disabled: !canSave }}
        disabled={!canSave}
        onPress={() => setSaved(draft)}
      >
        <Text>Save</Text>
      </Pressable>
      <Text>Saved: {saved}</Text>
    </View>
  );
}
```

## FFCrate {#ffcrate}

`Field` supplies the label and the multiline editor. `Button` supplies the button role and reflects its enabled state. The same action IDs are also the stable keys for the controls.

{{example recipe:react-native-order-note}}

## Verify the form {#verify}

- Open the screen with an empty draft. Confirm that Save is disabled.
- Paste two lines and press Save. Append a third line. The confirmation shows two lines until the next save.
- Clear the field. Check that Save is disabled again and the confirmation still contains the saved note.
- Repeat on iOS and Android with the keyboard open. Check focus, selection and the label announced by the screen reader.

[React Native TextInput](https://reactnative.dev/docs/textinput) · [FFCrate Field](/components/field/)
