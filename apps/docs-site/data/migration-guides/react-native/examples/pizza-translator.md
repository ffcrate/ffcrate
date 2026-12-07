# Translate text as you type

Port the Pizza Translator from React Native's text input tutorial. Turn each nonempty word into 🍕 while keeping spaces.

## React Native {#upstream}

```tsx Pizza.tsx
import { useState } from "react";
import { Text, TextInput, View } from "react-native";

export function Pizza() {
  const [phrase, setPhrase] = useState("");
  const translation = phrase.split(" ").map(word => word ? "🍕" : "").join(" ");

  return (
    <View>
      <Text>Phrase</Text>
      <TextInput accessibilityLabel="Phrase" value={phrase} onChangeText={setPhrase} />
      <Text>{translation}</Text>
    </View>
  );
}
```

## FFCrate {#ffcrate}

Store the phrase once. The result is calculated from it during rendering. `Field` supplies the label and emits `ActionKind::Change`.

{{example tutorial:pizza-translator}}

## Verification {#verify}

- Type two words separated by two spaces. Check that the output has two pizza emoji separated by two spaces.
- Clear the field, then try paste and an IME on each mobile target. The output follows the committed text.

[React Native · Handling Text Input](https://reactnative.dev/docs/handling-text-input) · [FFCrate Field](/components/field/)
