# Filter favorite places

Port the Favorites only toggle from Apple's SwiftUI tutorial using your own place data.

## SwiftUI {#upstream}

```swift Places.swift
import SwiftUI

struct Place: Identifiable {
    let id: UInt64
    let name: String
    let favorite: Bool
}

struct Places: View {
    let places: [Place]
    @State private var onlyFavorites = false

    var body: some View {
        VStack {
            Toggle("Favorites only", isOn: $onlyFavorites)
            List(places.filter { !onlyFavorites || $0.favorite }) {
                Text($0.name)
            }
        }
    }
}
```

## FFCrate {#ffcrate}

Feed the switch a boolean and update it from its action. The list is derived from the input slice. This scroll view suits a short list. Use `VirtualRows` for larger data sets and verify any swipe actions separately.

{{example tutorial:favorite-places}}

## Verification {#verify}

- Turn the filter on and off with both touch and accessibility actions. Update one place's favorite flag while the filter is active and verify the row by ID.

[Apple · Handling user input](https://developer.apple.com/tutorials/swiftui/handling-user-input)
