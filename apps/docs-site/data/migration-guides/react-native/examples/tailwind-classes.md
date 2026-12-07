# Tailwind class compatibility

Look up Tailwind and NativeWind utility classes before copying them into an FFCrate view. Check spelling, layout, states and visual differences.

## What this map compares {#baseline}

This map covers FFCrate's literal `class` in `view!` and `classes!`. It compares that syntax with NativeWind 4 and Tailwind 3.4, and flags relevant changes in Tailwind 4.

The macro checks each token at compile time. Put fixed utility tokens in the literal. Use typed props for values calculated at run time, such as a measured width.

{{example comparison:responsive-card}}

[NativeWind · Installation example](/migrate/react-native/nativewind/#move-classes) · [NativeWind · Platform Differences](https://www.nativewind.dev/docs/core-concepts/differences)

## Layout and spacing {#layout}

| Tailwind utilities | Support | Porting to FFCrate |
| --- | --- | --- |
| `flex`, `grid`, `flex-col`, `flex-row`, `flex-col-reverse`, `flex-row-reverse`, `flex-nowrap`, `flex-wrap`, `flex-wrap-reverse` | Available | The default FFCrate view stacks vertically. Specify axis and wrapping when the source depends on them. |
| `flex-1`, `flex-none`, `flex-auto`, `flex-initial`, `grow`, `shrink`, `grow-0`, `shrink-0` | Available | The four flex shorthands set grow, shrink and basis. Numeric `grow-*` and `shrink-*` take the number as a factor. |
| `basis-4`, `basis-auto`, `basis-full`, `basis-1/2` | Available | A number uses the spacing scale. A fraction is a percentage along the main axis. Other CSS basis keywords require a layout adjustment. |
| `items-*`, `self-*`, `justify-items-*`, `justify-self-*` | Available | Includes baseline, last baseline and safe center or end. The self forms accept `auto`. DOM uses the browser's font baselines. Canvas uses its text metrics. |
| `justify-*`, `content-*` | Available | Supports the standard distribution keywords, including normal, stretch, safe end and safe center. Content alignment also accepts baseline. |
| `grid-cols-3`, `grid-rows-2` | Available | Numeric templates create equal tracks. Use typed `columns` and `rows` for custom tracks. |
| `col-span-2`, `row-span-2`, `col-start-*`, `row-start-*` | Available | Use one-based grid lines, numeric spans, full spans, auto and start or end lines counted from either edge. |
| `p-4`, `px-3`, `py-2`, `gap-3`, `gap-x-5`, `gap-y-2` | Available | These numeric utilities use the four-point scale. `p-4` sets 16 logical points per edge. |
| `pt-*`, `pr-*`, `pb-*`, `pl-*`, `ps-*`, `pe-*` | Available | Physical edges use the four-point scale. `ps-*` and `pe-*` follow the reading direction. The parser also accepts px and literal lengths such as `pt-[6px]`. |
| `m-*`, `mx-auto`, `-mt-*`, `space-x-*`, `space-y-*` | Gap | Use parent alignment or gap and child wrappers when the behavior matches. Negative margins and auto margins need dedicated layout support. |
| `w-10`, `h-8`, `w-2.5` | Available | Numeric widths and heights use four logical points per unit, including decimals. Use a literal length such as `w-[37px]` for a fixed off-scale size. |
| `w-full`, `h-auto`, `w-1/2`, `min-w-*`, `max-w-*`, `h-screen`, `aspect-*` | Partial | Use stretch or flex basis where applicable. Otherwise calculate width and height from layout or viewport measurements and pass typed sizes. |
| `overflow-hidden`, `overflow-auto`, `object-cover`, `object-contain` | Available | Overflow can clip or scroll a box. A regular View with overflow-auto scrolls each axis that overflows. Image fit supports cover, contain, fill, none and scale-down. |
| `block`, `inline-flex`, `hidden`, `absolute`, `sticky`, `inset-*`, `order-*` | App logic | Insert or omit a child in Rust, order children from the data and use a stack, layer or sticky sidebar for the matching layout. |

## Typography and appearance {#appearance}

| Tailwind utilities | Support | Porting to FFCrate |
| --- | --- | --- |
| `text-xs`, `text-sm`, `text-base`, `text-lg`, `text-xl`, `text-2xl`, `text-3xl` | Partial | Sizes are 12, 14, 16, 18, 20, 24 and 30 logical points respectively. Set `line_height` separately to match a Tailwind size and line-height pair. |
| `font-normal`, `font-medium`, `font-semibold`, `font-bold` | Partial | Normal uses the regular face. Medium, semibold and bold all set the same bold flag. |
| `font-mono`, `leading-*`, `text-center`, `whitespace-nowrap` | Typed props | Use typed `font`, `line_height`, `text_align` and `wrap` on text nodes. |
| `tracking-*`, `truncate`, `line-clamp-*`, `underline` | Gap | Check the text component and host for the required metrics. Use rich text for styled spans and explicit overflow behavior when needed. |
| `bg-*`, `text-*`, `border-*` | Partial | Colors include white, black, transparent, FFCrate theme roles and palette shades. They resolve through FFCrate's palette. A familiar shade name can produce a different color. Border classes choose its paint. |
| `bg-black/50`, `text-current`, `bg-[...]` | Partial | Use color opacity suffixes or explicit hex colors such as `bg-[#182234]`. Use a typed color or a theme role for colors resolved from application data. |
| `rounded`, `rounded-md`, `rounded-lg`, `rounded-xl`, `rounded-full` | Partial | These map to 4, 6, 8, 12 and 999 logical points. Use a typed `radius` when you need an exact radius or a pill based on measurement. |
| `opacity-0`, `opacity-50`, `opacity-100` | Available | Opacity takes a numeric percentage and clamps the resolved fraction to 0–1. |
| `border`, `border-2`, `ring-*`, `shadow-*` | Available | Border width reserves layout space. Rings support numeric widths, inset, offset and colors. Shadows support the standard size presets and colors. The Canvas shadow is drawn with layered fills. |

FFCrate accepts slate, gray, zinc, neutral, stone, red, orange, amber, yellow, lime, green, emerald, teal, cyan, sky, blue, indigo, violet, purple, fuchsia, pink and rose with steps from 50 through 950. It adds graphite, steel and copper. Tailwind 4's taupe, mauve, mist and olive are absent from this parser.

Examples of semantic roles are `bg-canvas`, `bg-surface`, `bg-accent`, `text-primary`, `text-on-accent`, `text-danger` and `border-border`. Use a role when it expresses a design decision that should follow the theme.

## States, responsive rules and precedence {#variants}

| Tailwind utilities | Support | Porting to FFCrate |
| --- | --- | --- |
| `light:`, `dark:`, `hover:`, `focus:`, `active:`, `pressed:`, `disabled:` | Available | Variants combine on the same utility. `dark:hover:bg-accent` matches a dark theme and hover. Active and pressed name the same interaction state. |
| `cursor-pointer`, `cursor-text`, `cursor-grab` | Partial | Other accepted values are auto, default, crosshair, move, grabbing, not-allowed, ew-resize and ns-resize. These affect pointer-capable hosts. |
| `sm:`, `md:`, `lg:`, `xl:`, `2xl:`, `max-md:`, `@sm:` | Available | The viewport thresholds are 640, 768, 1024, 1280 and 1536 logical points. `max-md:` applies below 768. `@sm:` starts at 384 inside the nearest `@container`. |
| `group-hover:`, `peer-checked:`, `focus-visible:`, `first:`, `data-*:`, `ios:`, `android:`, `web:` | App logic | Represent dependencies on a parent, peer, platform or input mode in state or component logic. |
| `grid-cols-[...]`, `transition-*`, `animate-*`, custom utilities and theme config | Typed props | Use typed sizes, tracks and animation properties. Map configured colors and spacing to app theme values. Custom CSS selectors, plugins and arbitrary variants need a separate port. |

Window and container rules follow breakpoint order. Within the same variant, side-specific padding and grid line utilities take precedence over their shorthands. Explicit typed props control the same property ahead of classes.

[Tailwind CSS · Utility classes](https://tailwindcss.com/docs/styling-with-utility-classes) · [Responsive design](https://tailwindcss.com/docs/responsive-design) · [Colors](https://tailwindcss.com/docs/colors) · [FFCrate styling](/guides/styling/)
