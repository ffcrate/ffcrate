export function createLibraryWorklets(deliver) {
  const lanes = new Map();

  function close(lane) {
    lanes.get(lane)?.terminate();
    lanes.delete(lane);
  }

  function spawn(lane, argument) {
    if (lanes.has(lane)) return;
    const [program, name] = argument.split("\0", 2);
    if (program !== "1") {
      deliver("error", lane, "This worklet is not registered");
      return;
    }
    try {
      const worker = new Worker(new URL("./library-worklet.js", import.meta.url), { type: "module", name });
      lanes.set(lane, worker);
      worker.onmessage = ({ data: { kind, value } }) => {
        if (lanes.get(lane) !== worker) return;
        if (kind === "done" || kind === "error") close(lane);
        deliver(kind, lane, value);
      };
      worker.onerror = event => {
        if (lanes.get(lane) !== worker) return;
        event.preventDefault();
        close(lane);
        deliver("error", lane, "The background worker failed");
      };
      deliver("started", lane);
    } catch {
      close(lane);
      deliver("error", lane, "Could not start the background worker");
    }
  }

  return {
    command(message) {
      const [operation, lane, ...args] = message.split("\0");
      const argument = args.join("\0");
      if (operation === "spawn") spawn(lane, argument);
      if (operation === "run") lanes.get(lane)?.postMessage(argument);
      if (operation === "cancel" || operation === "stop") {
        close(lane);
        deliver(operation === "cancel" ? "cancelled" : "stopped", lane);
      }
    },
    dispose() { for (const lane of lanes.keys()) close(lane); },
  };
}
