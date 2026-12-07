let ready;

function startProbe() {
  const cadence = 1000 / 60;
  let next = performance.now() + cadence;
  function probe() {
    const now = performance.now();
    if (now >= next) {
      self.postMessage({ tick: performance.timeOrigin + now });
      const missed = Math.floor((now - next) / cadence);
      next += (missed + 1) * cadence;
    }
    setTimeout(probe, Math.max(0, next - performance.now()));
  }
  setTimeout(probe, cadence);
}

function send(kind, value = "", closed = false) {
  self.postMessage({ kind, value, closed });
}

function calculate(wasm, input) {
  if (input !== "30" && input !== "45") throw new Error("Unknown sample duration");
  const seconds = Number(input);
  const started = performance.now();
  let nextReport = 1;
  let batches = 0;
  let checksum = 1;
  // Keep this synchronous so event-loop probes miss their ticks during the load.
  // Messages posted from inside the loop still reach the UI thread.
  for (;;) {
    checksum = wasm.ff_load_batch(checksum) >>> 0;
    batches++;
    const elapsed = Math.floor((performance.now() - started) / 1000);
    if (elapsed < nextReport) continue;
    const value = `${elapsed} / ${seconds} s · ${batches} batches · checksum ${checksum.toString(16).padStart(8, "0")}`;
    if (elapsed >= seconds) {
      send(3, value, true);
      self.close();
      return;
    }
    send(2, value);
    nextReport = elapsed + 1;
  }
}

self.onmessage = async ({ data }) => {
  try {
    if (data.module) {
      ready = WebAssembly.instantiate(data.module, {}).then(({ exports: wasm }) => {
        if (wasm.ff_load_program() !== BigInt(data.program)) throw new Error("Unknown worklet program");
        if (data.profiling) startProbe();
        send(1);
        return wasm;
      });
      await ready;
    } else {
      calculate(await ready, data.input);
    }
  } catch (error) {
    send(4, String(error.message), true);
    self.close();
  }
};
