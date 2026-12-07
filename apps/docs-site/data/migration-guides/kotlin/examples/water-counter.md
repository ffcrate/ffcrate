# Count glasses of water

Port the water counter from State in Jetpack Compose. Exercise conditional text, a disabled button and restoration after rotation.

## Jetpack Compose {#upstream}

```kotlin WaterCounter.kt
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable

@Composable
fun WaterCounter() {
    var glasses by rememberSaveable { mutableIntStateOf(0) }
    Column {
        if (glasses > 0) Text("$glasses glasses")
        Button(onClick = { glasses++ }, enabled = glasses < 10) {
            Text("Add glass")
        }
    }
}
```

## FFCrate {#ffcrate}

A hook slot supplies the counter and `State::update` reads the latest value when processing an action. Pass the count as data and an action ID to a presentation function when you lift ownership to a parent.

The counter stays in the scene model. Saving it through Activity recreation or process death requires restoring that model or storing the count in app data. Verify these outcomes based on what your app promises.

{{example tutorial:water-counter}}

## Verification {#verify}

- Start at zero, add two glasses quickly and stop at ten. Check that the button is disabled at ten.
- Rotate with a nonzero count. Repeat after recreating the Activity when restoration is part of the migration.

[Android Developers · State in Jetpack Compose](https://developer.android.com/codelabs/jetpack-compose-state)
