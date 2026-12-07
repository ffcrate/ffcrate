# Load and render a movie list

Load the film list from the networking tutorial. Both screens put the loading label in a JSX Suspense boundary. The child renders the list or the request error.

## React Native {#upstream}

```tsx MovieList.tsx
import { Suspense, use } from "react";
import { ScrollView, Text } from "react-native";

type Movies = { movies: [number, string][] } | { error: string };

export function MovieList({ request }: { request: Promise<Movies> }) {
  return (
    <Suspense fallback={<Text>Loading films...</Text>}>
      <MovieRows request={request} />
    </Suspense>
  );
}

function MovieRows({ request }: { request: Promise<Movies> }) {
  const result = use(request);
  if ("error" in result) return <Text>{result.error}</Text>;
  return (
    <ScrollView>
      {result.movies.map(([id, title]) => <Text key={id}>{title}</Text>)}
    </ScrollView>
  );
}
```

## FFCrate {#ffcrate}

{{example tutorial:movie-list}}

## Connect the request {#request}

Create one request outside the render for each screen instance. In React Native, keep the same Promise across renders and resolve it with the list or an error. In FFCrate, retain the `Resource` from `Resource::pending()` and call `Resolve::complete(result)` on the UI thread.

Use the same [movies endpoint](https://reactnative.dev/movies.json) with `fetch` in React Native and your application's HTTP client in FFCrate. Check the HTTP status, decode the array and turn the string IDs into stable numeric keys.

## Verification {#verify}

- Delay completion and check the loading label. Then try a valid list, an empty list and an HTTP or decode error.
- Leave and reopen the screen before the first request returns. Its result must only reach the old request.

[React Native · Networking](https://reactnative.dev/docs/network) · [React · use](https://react.dev/reference/react/use) · [FFCrate hooks](/libraries/hooks/)
