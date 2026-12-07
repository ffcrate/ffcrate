# Styles and themes

Set spacing and color with checked utility classes, and pass values such as widths or selection state as Rust props.

## Follow the counter {#counter}

The counter below takes the count and action ID as inputs. Use classes for spacing and theme colors. Put the formatted count and action ID in braces so Rust supplies their values. [Try the counter](/playground/counter/)

```rust counter.rs
use ffcrate::{Node, view};

fn counter_view(count: u32, increment: u64) -> Node {
    let label = format!("Count {count}");
    view! {
        <View class="p-6 gap-4 bg-canvas">
            <Text class="text-2xl text-primary">{label}</Text>
            <Pressable class="p-3 bg-accent rounded-lg" action={increment}>
                <Text class="text-on-accent">Increment</Text>
            </Pressable>
        </View>
    }
}
```

Put plain text between `Text` or `Heading` tags. Insert a value with `<Text>{label}</Text>`. Use a quoted Rust string in braces for characters such as emoji or the typographic ellipsis.

Inside a `View`, insert an optional node with `{child}` or a list or iterator with `{rows}`. Use `{if error { <Text>Try again</Text> }}` for a conditional child. Interactive tags use their `action` as the key when you omit `key`. Give each control its own key when several controls share an action. If a class and a prop set the same property, the explicit prop wins.

Use `sm:` and `md:` for viewport thresholds. Mark a parent with `@container` and use `@sm:` on its children for a width threshold inside the parent. See the [Tailwind utility map](/migrate/react-native/tailwind-classes/) for supported classes and host differences.

## Arrange a row or column {#layout}

Night Signal places cards in three equal columns in a wide window and uses cover-and-title rows on a phone. Set the gap on the container to space all of its children evenly. [Art and layout lesson](/guides/start/components/)

{{source src/browse.rs#track-card}}

Set the direction, alignment across the row or column, wrapping and starting size on `View`. Use props or utility classes. If the layout changes at a particular width, read the viewport at that decision point. [View and layout](/libraries/layout/) · [Viewport hooks](/libraries/hooks/#hook-window) · [CSS Flexbox axes](https://www.w3.org/TR/css-flexbox-1/#box-model)

## Give colors a role {#theme}

Use `ColorRole` when the color should follow the theme. Give the panel and page background their own roles, and use the muted text role for a secondary status. Use a fixed shade for a chart series that should keep the same color in both themes. [Themes](/libraries/theme/) · [Palette](/components/palette/)

## Apply a variant {#variants}

Use the model to choose a selected or disabled style. Night Signal changes the fill of the active mood button and exposes its selected state to assistive technology. For a field with an error, provide an error message alongside the visual treatment. [Custom pressables](/guides/start/actions/)

## Test at the boundaries {#check}

Try a longer title in a narrow window. Check that the text wraps, focus stays visible and touch targets remain usable in both themes. For an animated transition, change its destination midway and repeat with reduced motion enabled. [Animation](/libraries/animation/)
