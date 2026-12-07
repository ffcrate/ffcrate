# Build a searchable product list

Follow Thinking in React. Start with product data, add a search field and filter by stock from the same source list.

## React {#upstream}

```tsx Products.tsx
import { useState } from "react";

type Product = [id: number, name: string, inStock: boolean];

export function Products({ products }: { products: Product[] }) {
  const [query, setQuery] = useState("");
  const [inStock, setInStock] = useState(false);
  const needle = query.toLowerCase();
  const visible = products.filter(([, name, available]) =>
    name.toLowerCase().includes(needle) && (!inStock || available)
  );

  return (
    <>
      <label>Search <input value={query} onChange={e => setQuery(e.target.value)} /></label>
      <label>
        <input type="checkbox" checked={inStock} onChange={e => setInStock(e.target.checked)} />
        In stock only
      </label>
      <ul>{visible.map(([id, name]) => <li key={id}>{name}</li>)}</ul>
    </>
  );
}
```

## FFCrate {#ffcrate}

Keep the catalogue as a function argument. Store the query and checkbox in hooks, derive visible rows on render and keep each product's key.

This exercise focuses on the filters. If the original groups products by category, carry the group and row keys over as in the [grouped contact list](/migrate/react-native/contact-sections/).

{{example tutorial:product-filter}}

## Verification {#verify}

- Use two products with the same search term and different stock flags. Toggle the checkbox and clear the query independently.
- Change the catalogue while a filter is active. The visible list updates without resetting the form.

[React · Thinking in React](https://react.dev/learn/thinking-in-react) · [FFCrate hooks](/libraries/hooks/)
