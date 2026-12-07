# Archive a message with a swipe

Port the horizontal gesture from Gesture Handler to GestureDetector and keep vertical scrolling and an explicit Archive button.

## React Native {#react-native}

This Gesture Handler 2 example runs inside the existing `GestureHandlerRootView`. A horizontal drag may activate after 12 points. A vertical drag past 10 points can fall through to scrolling before horizontal activation. Archive on a successful release at least 72 points to the left.

```tsx MessageCard.tsx
import { useState } from "react";
import { Button, Text, View } from "react-native";
import { Gesture, GestureDetector } from "react-native-gesture-handler";

export function MessageCard() {
  const [archived, setArchived] = useState(false);
  const swipe = Gesture.Pan()
    .maxPointers(1)
    .activeOffsetX([-12, 12])
    .failOffsetY([-10, 10])
    .runOnJS(true)
    .onEnd(({ translationX }, success) => {
      if (success && translationX <= -72) setArchived(true);
    });

  if (archived) return <Text>Archived</Text>;

  return (
    <GestureDetector gesture={swipe}>
      <View style={{ padding: 12, gap: 8 }}>
        <Text>Pickup at 14:00</Text>
        <Button title="Archive" onPress={() => setArchived(true)} />
      </View>
    </GestureDetector>
  );
}
```

## FFCrate {#ffcrate}

Set the two ranges with `gesture_config!`. Its other fields start with the standard defaults. Handle a completed pan in `ActionKind::PanEnd`. FFCrate delivers cancellation as its own action. The button reaches the same archived state without a swipe.

{{example recipe:react-native-archive}}

## Verify the gesture in a scroll view {#verify}

- Drag mostly vertically from the card. The list scrolls and the card stays in the inbox.
- Swipe left 50 points, then 90 points. Only the longer completed drag archives the card.
- Cancel a long drag and test the button with a screen reader. Cancellation keeps the card in the inbox, and the button archives it once.

[Gesture Handler 2 pan](https://docs.swmansion.com/react-native-gesture-handler/docs/2.x/gestures/pan-gesture/) · [FFCrate gestures](/libraries/gestures/)
