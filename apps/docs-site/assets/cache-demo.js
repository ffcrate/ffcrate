import { ImageSource, ResourceCache } from "./preview/image-cache.mjs";

export function mountCacheDemo(root, signal) {
  const container = root.querySelector("[data-cache-demo]");
  const output = container.querySelector("output");
  const image = container.querySelector("[data-cache-sample]");
  const buttons = Array.from(container.querySelectorAll("[data-cache-action]"));
  const photo = new URL("./preview/press.png", import.meta.url).href;
  const disk = new ResourceCache({
    namespace: "ffcrate-docs-cache-demo",
    maxTotalBytes: 8 * 1024 * 1024,
    groups: {
      images: { maxItemBytes: 4 * 1024 * 1024, maxTotalBytes: 6 * 1024 * 1024 },
      reports: { maxItemBytes: 1024, maxTotalBytes: 4096 },
    },
  });
  const source = new ImageSource({ disk, maxDownloadBytes: 4 * 1024 * 1024 });
  const names = { images: "Images", reports: "Reports" };
  const format = new Intl.NumberFormat("ru");
  const plural = new Intl.PluralRules("ru");
  const files = { one: "file", few: "files", many: "files", other: "files" };
  let url;

  async function refresh() {
    const stats = await disk.stats();
    output.textContent = stats.map(({ group, items, bytes }) =>
      `${names[group]} · ${format.format(items)} ${files[plural.select(items)]} · ${format.format(bytes) } bytes`
    ).join("     ");
  }

  function hideImage() {
    image.hidden = true;
    image.removeAttribute("src");
    if (url) URL.revokeObjectURL(url);
    url = undefined;
  }

  async function run(action) {
    if (action === "photo") {
      const blob = await source.load(photo);
      if (!blob) throw new Error("The image did not load");
      if (signal.aborted) return;
      hideImage();
      url = URL.createObjectURL(blob);
      image.src = url;
      image.hidden = false;
    } else if (action === "report") {
      await disk.put("reports", "activity.csv", new Blob(["project,completed\n42,8\n"], { type: "text/csv" }));
    } else {
      await disk.clear(action === "clear-photo" ? "images" : undefined);
      hideImage();
    }
    await refresh();
  }

  for (const button of buttons) {
    button.addEventListener("click", async () => {
      for (const item of buttons) item.disabled = true;
      try {
        await run(button.dataset.cacheAction);
      } catch (error) {
        output.textContent = error.message;
      } finally {
        for (const item of buttons) item.disabled = false;
      }
    }, { signal });
  }
  signal.addEventListener("abort", () => {
    hideImage();
    disk.channel?.close();
    disk.opening?.then(database => database.close(), () => {});
  }, { once: true });
  refresh().catch(() => { output.textContent = "The browser could not open IndexedDB."; });
}
