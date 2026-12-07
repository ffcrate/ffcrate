export class Worklets {
  #lanes = new Map();
  #serial = 0;

  constructor(module, dispatch, profile) {
    this.module = module;
    this.dispatch = dispatch;
    this.profile = profile;
  }

  command(operation, lane, argument, name) {
    if (operation === "spawn") {
      if (!this.#lanes.has(lane)) this.#spawn(lane, argument, name);
      return;
    }
    const active = this.#lanes.get(lane);
    if (!active) return;
    if (operation === "run") {
      active.worker.postMessage({ input: argument });
    } else if (operation === "cancel" || operation === "stop") {
      this.#close(lane, active);
      queueMicrotask(() => this.dispatch(operation === "cancel" ? 5 : 6, lane, ""));
    }
  }

  #spawn(lane, program, name) {
    let worker;
    try {
      worker = new Worker(new URL("./worklet.js", import.meta.url), { type: "module", name });
      worker.postMessage({ module: this.module, program, profiling: Boolean(this.profile) });
    } catch (error) {
      worker?.terminate();
      queueMicrotask(() => this.dispatch(4, lane, String(error.message)));
      return;
    }
    const id = ++this.#serial;
    const active = { id, worker };
    this.#lanes.set(lane, active);
    this.profile?.open(id, name);
    worker.onmessage = ({ data }) => {
      if (this.#lanes.get(lane) !== active) return;
      if (data.tick !== undefined) {
        this.profile?.tick(id, data.tick - performance.timeOrigin);
      } else {
        if (data.closed) this.#close(lane, active);
        this.dispatch(data.kind, lane, data.value);
      }
    };
    worker.onerror = event => {
      if (this.#lanes.get(lane) !== active) return;
      event.preventDefault();
      this.#close(lane, active);
      this.dispatch(4, lane, event.message || "The worker failed to start.");
    };
  }

  #close(lane, { worker, id }) {
    this.#lanes.delete(lane);
    worker.terminate();
    this.profile?.end(id);
  }

  close() {
    for (const [lane, active] of this.#lanes) this.#close(lane, active);
  }
}
