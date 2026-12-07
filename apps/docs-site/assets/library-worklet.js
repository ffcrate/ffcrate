const items = [880, 720, 946, 810];

self.onmessage = async ({ data }) => {
  const count = Number(data);
  if (!Number.isInteger(count) || count < 1 || count > items.length) {
    self.postMessage({ kind: "error", value: "Choose one to four batches" });
    return;
  }
  let total = 0;
  for (let i = 0; i < count; i++) {
    total += items[i];
    self.postMessage({ kind: "progress", value: `Batches counted: ${i + 1} of ${count}` });
    // Pause between reports so each stage can be observed while switching device profiles.
    await new Promise(resolve => setTimeout(resolve, 300));
  }
  self.postMessage({ kind: "done", value: `Total: ${total} items` });
};
