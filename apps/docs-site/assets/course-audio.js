const assets = new Set(["relay", "glass", "blue"].map(name => new URL(`./night-signal/${name}.wav`, import.meta.url).href));
const decoder = new TextDecoder("utf-8", { fatal: true });

function fields(packet) {
  if (packet.length > 1024) throw new Error("Media request is too large");
  const [name, ...values] = packet.split("\t");
  return [name, ...values.map(value => {
    if (!/^(?:[\da-f]{2})*$/i.test(value)) throw new Error("Invalid media request");
    return decoder.decode(Uint8Array.from(value.match(/../g) ?? [], byte => parseInt(byte, 16)));
  })];
}

const milliseconds = seconds => String(Math.round(seconds * 1000));
const hex = value => Array.from(value, char => char.charCodeAt(0).toString(16).padStart(2, "0")).join("");

export function courseAudio() {
  let context, track, timer;

  function position(current) {
    return current.source
      ? Math.min(current.buffer.duration, current.offset + context.currentTime - current.startedAt)
      : current.offset;
  }

  function status() {
    if (!track?.reply) return;
    const duration = track.buffer ? milliseconds(track.buffer.duration) : "";
    track.reply(["ready", ...[track.state, milliseconds(position(track)), duration, ""].map(hex)].join("\t"));
  }

  function pause(current) {
    current.wantsPlay = false;
    current.offset = position(current);
    current.state = "paused";
    clearInterval(timer);
    const source = current.source;
    current.source = undefined;
    if (source) { source.stop(); source.disconnect(); }
  }

  function reset() {
    if (!track) return;
    pause(track);
    track.load.abort();
    track = undefined;
  }

  function start(current) {
    if (current.source || !current.buffer) return;
    const source = context.createBufferSource();
    source.buffer = current.buffer;
    source.connect(context.destination);
    current.startedAt = context.currentTime;
    current.source = source;
    current.state = "playing";
    source.onended = () => {
      if (track !== current || current.source !== source) return;
      clearInterval(timer);
      source.disconnect();
      current.source = undefined;
      current.offset = current.buffer.duration;
      current.state = "ended";
      status();
    };
    source.start(0, current.offset);
    timer = setInterval(status, 250);
    status();
  }

  async function open(url, autoplay) {
    reset();
    context ??= new AudioContext();
    const current = track = { load: new AbortController(), offset: 0, state: "loading", wantsPlay: autoplay };
    // Unlock the audio clock during the original press. The bundled WAV can load afterwards.
    const ready = autoplay ? context.resume() : Promise.resolve();
    const bytes = fetch(url, { signal: current.load.signal }).then(response => {
      if (!response.ok) throw new Error(`Could not load mix (${response.status})`);
      return response.arrayBuffer();
    });
    const [, data] = await Promise.all([ready, bytes]);
    if (track !== current) return;
    current.buffer = await context.decodeAudioData(data);
    if (track !== current) return;
    if (current.wantsPlay) start(current);
    else { current.state = "paused"; status(); }
  }

  async function command(packet, reply) {
    try {
      const [name, player, kind, source, autoplay] = fields(packet);
      if (player !== "1") { reply("unsupported"); return; }
      switch (name) {
        case "player_open": {
          const url = new URL(source, location.href).href;
          if (kind !== "audio" || !assets.has(url)) { reply("unsupported"); return; }
          await open(url, autoplay === "1");
          break;
        }
        case "player_control": {
          const current = track;
          if (!current) { reply("failed"); return; }
          if (kind === "pause") { pause(current); status(); }
          else if (kind === "play") {
            current.wantsPlay = true;
            await context.resume();
            if (track === current && current.wantsPlay) start(current);
          } else if (kind === "seek") {
            if (!current.buffer || !/^\d+$/.test(source)) { reply("failed"); return; }
            const playing = !!current.source;
            pause(current);
            current.offset = Math.min(Number(source) / 1000, current.buffer.duration);
            if (current.offset === current.buffer.duration) current.state = "ended";
            else if (playing) { current.wantsPlay = true; start(current); }
            status();
          } else { reply("unsupported"); return; }
          break;
        }
        case "player_status":
          if (!track) { reply("failed"); return; }
          track.reply = reply;
          status();
          return;
        case "player_close":
          reset();
          break;
        default:
          reply("unsupported");
          return;
      }
      reply("ready");
    } catch (error) {
      if (error.name === "AbortError") return;
      console.warn("Night Signal audio playback failed", error);
      reply(error.name === "NotAllowedError" ? "denied" : "failed");
    }
  }

  function dispose() {
    reset();
    if (context) void context.close();
    context = undefined;
  }

  return { command, reset, dispose };
}
