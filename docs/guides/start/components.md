# Build a card from a mix

Use the same catalog record for a mix's title, cover and card key. Fit the covers to wide and narrow windows.

## Open the catalog {#data}

```sh
cargo run --locked --offline -p ffcrate-night-signal -- components
```

Relay at Dusk appears in the featured area and in the catalog below it. Both read from `TRACKS`. Each record holds the title, artist, mood and cover for one mix.

{{source src/tracks.rs#catalogue}}

## Crop the artwork {#row}

Give the image a frame and set `ImageFit::Cover`. The picture fills the frame without stretching, so its edges may be cropped. Set `clip_children` on the rounded parent to follow its corners. Give the featured cover an accessible name. The card repeats the image next to the mix title, which already labels it.

{{source src/artwork.rs#cover}}

## Build the card from one record {#keys}

Use the mix ID as the card key so a card keeps its identity when its neighbors disappear. At 630 logical points and wider, the cards sit in three equal columns. In a narrower window, each row shows a cover beside its title.

{{source src/browse.rs#track-card}}

Swap Glass Tide and Blue Hour in `TRACKS`. Rerun and check that each title still has the right cover in both layouts. [Layout and styling](/guides/styling/)
