import { browserSystem } from "./system/system.js";

const operations = new Set(["transfer", "browser_blob", "browser_file"]);

export function courseFiles() {
  const callbacks = new Map();
  let system, nextCallback = 0;

  function reset() {
    callbacks.clear();
    system?.dispose();
    system = undefined;
  }

  return {
    command(packet, reply) {
      if (!operations.has(packet.split("\t", 1)[0])) {
        reply("unsupported");
        return;
      }
      system ??= browserSystem((id, result) => {
        const receive = callbacks.get(id);
        callbacks.delete(id);
        receive?.(result);
      });
      const id = ++nextCallback;
      callbacks.set(id, reply);
      system.command(id, packet);
    },
    reset,
    dispose: reset,
  };
}
