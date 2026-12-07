use proc_macro::TokenStream;

mod component;
mod routes;
mod style;
mod view;

/// Compile the files under a package-relative directory into a route table.
#[proc_macro]
pub fn file_routes(input: TokenStream) -> TokenStream {
    routes::expand(input)
        .unwrap_or_else(|error| format!("compile_error!({error:?})").parse().unwrap())
}

/// Names a view and supplies a scope parameter for short hooks and JSX `<Suspense>`.
///
/// Bind value hooks and actions with `let name = hook(...)`. Use effects and debug
/// values as statements. Declare a `Scope` parameter to call its methods directly.
#[proc_macro_attribute]
pub fn component(attribute: TokenStream, input: TokenStream) -> TokenStream {
    component::expand(attribute, input)
        .unwrap_or_else(|error| format!("compile_error!({error:?})").parse().unwrap())
}

/// Compiles literal utility class names to typed rules.
#[proc_macro]
pub fn classes(input: TokenStream) -> TokenStream {
    style::expand(input)
        .unwrap_or_else(|error| format!("compile_error!({error:?})").parse().unwrap())
}

/// Builds a `Node` from JSX-style tags. Properties and children can use Rust in braces.
/// Built-in widget tags call their typed constructors and preserve their behavior.
/// Write text directly in `<Text>Loading...</Text>` or interpolate a Rust value with
/// `<Text>{value}</Text>`. The same syntax works in `<Heading>`.
///
/// In a `#[component]`, `<Suspense fallback={<Text>Loading...</Text>}>`
/// evaluates one child view and shows the fallback if a resource read suspends.
/// Read pending resources inside the child, where `resource.read()?` can suspend.
/// Outside a `#[component]`, pass a scope with `view! { scope = cx; <Suspense …>…</Suspense> }`.
#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    view::expand(input)
        .unwrap_or_else(|error| format!("compile_error!({error:?})").parse().unwrap())
}
