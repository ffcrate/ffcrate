try {
  document.documentElement.dataset.theme =
    localStorage.getItem("ffcrate-docs-theme") === "dark" ? "dark" : "light";
} catch {
  // The default theme also works with storage disabled.
}
