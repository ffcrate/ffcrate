// Local development worker for the pinned TinyASR and TinyLID Wasm interfaces.
const base = new URL("./", import.meta.url);
const decode = new TextDecoder("utf-8", { fatal: true });
const encode = new TextEncoder();
const rate = 16000;
const vad = "silero_vad.onnx.gz";
const lid = "tinylid.bin.gz";
let frames, failed = false;

const ready = (...fields) => postMessage({ status: "ready", fields });
const status = (phase, ...rest) => ready("model", phase, ...rest);
const verifyKey = asset => new URL(`/.ffcrate-tinyasr-cache/${asset.sha}`, base).href;

async function textFile(name) {
  const response = await fetch(new URL(name, base), { cache: "no-store" });
  if (!response.ok) throw Error("The TinyASR development bundle is unavailable");
  return (await response.text()).trim().split(/\r?\n/);
}

async function catalogue() {
  const [assets, languages] = await Promise.all([textFile("catalog.tsv"), textFile("languages.tsv")]);
  const catalog = new Map(assets.map(row => {
    const [name, length, sha] = row.split("\t");
    if (!/^[\w.-]+$/.test(name) || !/^[1-9]\d{0,8}$/.test(length) || !/^[0-9a-f]{64}$/.test(sha)) {
      throw Error("Invalid TinyASR model catalogue");
    }
    return [name, { url: new URL(name, base).href, length: Number(length), sha }];
  }));
  const options = languages.map(row => {
    const [locale, code, label, pack] = row.split("\t");
    if (!catalog.has(pack)) throw Error("The TinyASR language pack is missing from the catalogue");
    return { locale, code, label, pack };
  });
  return { catalog, options };
}

function findLanguage(options, language) {
  const tag = language.toLowerCase(), primary = tag.split("-")[0];
  return options.find(option => option.locale.toLowerCase() === tag || option.code.toLowerCase() === tag)
    ?? options.find(option => option.label && option.locale.split("-")[0] === primary);
}

async function bytesOf(response, limit, progress = () => {}) {
  if (!response?.ok || !response.body) throw Error("The TinyASR asset could not be opened");
  const reader = response.body.getReader(), chunks = [];
  let length = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      length += value.length;
      if (length > limit) throw Error("TinyASR asset exceeds its size limit");
      chunks.push(value);
      progress(length);
    }
  } finally { await reader.cancel().catch(() => {}); }
  const bytes = new Uint8Array(length);
  let offset = 0;
  for (const chunk of chunks) { bytes.set(chunk, offset); offset += chunk.length; }
  return bytes;
}

async function verify(bytes, asset) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  const sha = Array.from(hash, byte => byte.toString(16).padStart(2, "0")).join("");
  if (bytes.length !== asset.length || sha !== asset.sha) throw Error("TinyASR asset failed SHA-256 verification");
  return bytes;
}

async function checkedAsset(cache, asset, progress = () => {}) {
  const key = verifyKey(asset);
  const cached = await cache.match(key);
  if (cached) {
    try { return await verify(await bytesOf(cached, asset.length), asset); }
    catch { await cache.delete(key); }
  }
  progress(0);
  const response = await fetch(asset.url, { cache: "no-store", credentials: "same-origin" });
  const bytes = await bytesOf(response, asset.length, progress);
  await verify(bytes, asset);
  await cache.put(key, new Response(bytes));
  return bytes;
}

async function download(cache, assets, report) {
  if (assets.some(asset => !asset)) throw Error("TinyASR asset is absent from the catalogue");
  const total = assets.reduce((sum, asset) => sum + asset.length, 0), files = [];
  let completed = 0;
  for (const asset of assets) {
    let last = -Infinity;
    files.push(await checkedAsset(cache, asset, received => {
      const now = performance.now();
      if (now - last < 100) return;
      last = now;
      report(completed + received, total);
    }));
    completed += asset.length;
  }
  return files;
}

const unzip = (bytes, limit) => bytesOf(new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))), limit);

function stringAt(memory, pointer, limit) {
  const bytes = new Uint8Array(memory.buffer);
  let end = pointer;
  while (end - pointer < limit && end < bytes.length && bytes[end] !== 0) end++;
  if (!pointer || bytes[end] !== 0) throw Error("Invalid text returned by the Wasm engine");
  return decode.decode(bytes.subarray(pointer, end));
}

function allocate(memory, alloc, bytes) {
  const pointer = alloc(bytes.length);
  if (!pointer) throw Error("Wasm engine allocation failed");
  new Uint8Array(memory.buffer, pointer, bytes.length).set(bytes);
  return pointer;
}

async function recognizerModel(weights, voice, runtime) {
  const [asr, vadBytes, instance] = await Promise.all([
    unzip(weights, 128 * 1024 * 1024), unzip(voice, 8 * 1024 * 1024),
    WebAssembly.instantiate(runtime, { env: { now: () => performance.now() / 1000 } }),
  ]);
  const engine = instance.instance.exports;
  if (engine.tinyasr_version() !== 7) throw Error("Wrong TinyASR ABI");
  const put = bytes => allocate(engine.memory, engine.tinyasr_alloc, bytes);
  const asrPtr = put(asr), vadPtr = put(vadBytes), err = put(new Uint8Array(512));
  let model;
  try {
    model = engine.tinyasr_load(asrPtr, asr.length, vadPtr, vadBytes.length, err, 512);
    if (!model) throw Error(stringAt(engine.memory, err, 512));
  } finally {
    engine.tinyasr_dealloc(asrPtr, asr.length);
    engine.tinyasr_dealloc(vadPtr, vadBytes.length);
    engine.tinyasr_dealloc(err, 512);
  }
  const events = pointer => JSON.parse(stringAt(engine.memory, pointer, 256 * 1024));
  return {
    session(code) {
      const tag = encode.encode(code + "\0"), lang = put(tag);
      const session = engine.tinyasr_session_new(model, lang, lang, engine.tinyasr_clock(), 4, 0);
      engine.tinyasr_dealloc(lang, tag.length);
      if (!session) throw Error("TinyASR session could not be opened");
      return {
        push(samples) {
          const data = new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength);
          const pointer = put(data);
          try { return events(engine.tinyasr_session_push(session, pointer, samples.length)); }
          finally { engine.tinyasr_dealloc(pointer, data.length); }
        },
        finish() { return events(engine.tinyasr_session_finish(session)); },
        close() { engine.tinyasr_session_free(session); },
      };
    },
    close() { engine.tinyasr_free(model); },
  };
}

async function detector(weights, runtime) {
  const [bytes, module] = await Promise.all([unzip(weights, 16 * 1024 * 1024), WebAssembly.instantiate(runtime)]);
  const engine = module.instance.exports;
  const put = bytes => allocate(engine.memory, engine.tinylid_alloc, bytes);
  const pointer = put(bytes);
  const model = engine.tinylid_load(pointer, bytes.length);
  engine.tinylid_dealloc(pointer, bytes.length);
  if (!model) throw Error("TinyLID model could not be opened");
  const count = engine.tinylid_num_languages(model);
  if (count < 2 || count > 256) throw Error("Invalid TinyLID language list");
  const labels = Array.from({ length: count }, (_unused, i) => stringAt(engine.memory, engine.tinylid_language(model, i), 32));
  return {
    vote(audio, bar, options) {
      const samples = put(new Uint8Array(audio.buffer, audio.byteOffset, audio.byteLength));
      const scores = put(new Uint8Array(count * 4));
      try {
        if (engine.tinylid_predict(model, samples, audio.length, rate, 0, scores) !== 0) throw Error("TinyLID inference failed");
        const probabilities = new Float32Array(engine.memory.buffer, scores, count);
        const ranked = labels.map((label, index) => ({ label, score: probabilities[index] })).sort((a, b) => b.score - a.score);
        const [first, second] = ranked;
        if (first.score < bar || first.score - second.score < 0.15) return undefined;
        const language = options.find(option => option.label === first.label);
        if (language) return { language, score: Math.round(first.score * 100) };
      } finally {
        engine.tinylid_dealloc(samples, audio.byteLength);
        engine.tinylid_dealloc(scores, count * 4);
      }
    },
    close() { engine.tinylid_free(model); },
  };
}

class AudioFrames {
  pending = [];
  samples = 0;
  done = false;
  reader;

  push(frame) {
    if (this.done) return;
    if (this.reader) {
      const reader = this.reader;
      this.reader = undefined;
      return reader(frame);
    }
    if (this.samples + frame.length > 120 * rate) throw Error("Live processing fell behind the audio capture");
    this.pending.push(frame);
    this.samples += frame.length;
  }

  read() {
    const frame = this.pending.shift();
    if (frame) { this.samples -= frame.length; return frame; }
    if (!this.done) return new Promise(resolve => { this.reader = resolve; });
  }

  finish() {
    this.done = true;
    this.reader?.(undefined);
    this.reader = undefined;
  }
}

const speechFrame = frame => frame.length > 0 && frame.reduce((sum, value) => sum + value * value, 0) >= frame.length * 0.000036;

function speechSegment(input, first) {
  let samples = 0, silence = 0;
  return { async read() {
    if (silence >= 0.6 * rate || samples >= 12 * rate) return;
    const frame = first ?? await input.read();
    first = undefined;
    if (frame) {
      samples += frame.length;
      silence = speechFrame(frame) ? 0 : silence + frame.length;
    }
    return frame;
  } };
}

async function detect(input, prefix, model, options) {
  const voiced = new Float32Array(10 * rate);
  const checks = [[rate, 0.85], [2 * rate, 0.75], [5 * rate, 0.64]];
  let speech = 0, examined = 0;
  for (let frame; (frame = await input.read());) {
    examined += frame.length;
    prefix.push(frame);
    if (speechFrame(frame)) {
      const part = frame.subarray(0, voiced.length - speech);
      voiced.set(part, speech);
      speech += part.length;
    }
    const [count, bar] = checks[0] ?? [Infinity, 1];
    if (speech >= count) {
      checks.shift();
      const decision = model.vote(voiced.subarray(0, count), bar, options);
      if (decision) return decision;
    }
    if (speech >= 10 * rate || examined >= 20 * rate) break;
  }
  if (speech >= rate / 2) return model.vote(voiced.subarray(0, speech), 0.60, options);
}

function transcript() {
  const render = (text, words) => words.reduce((value, word) => value + (value && !word.join ? " " : "") + word.text, text);
  let committed = "", draft = "";
  return events => {
    for (const event of events) {
      if (event.type === "commit") { committed = render(committed, event.words); draft = ""; }
      else if (event.type === "partial") { draft = render(render("", event.open), event.tail); }
      else continue;
      ready("text", committed, draft);
    }
  };
}

function reportError(error) {
  if (failed) return;
  failed = true;
  frames?.finish();
  postMessage({ status: "failed", fields: [String(error.message || error)] });
}

async function playSample(input, clip) {
  if (!["en", "fr", "mixed"].includes(clip)) throw Error("Unknown audio sample");
  const bytes = await bytesOf(await fetch(new URL(`sample-${clip}.pcm`, base)), 2 * rate * 30);
  if (bytes.length % 2 !== 0) throw Error("Invalid sample PCM");
  const pcm = new Int16Array(bytes.buffer);
  for (let index = 0; index < pcm.length && !input.done; index += rate / 10) {
    input.push(Float32Array.from(pcm.subarray(index, index + rate / 10), value => value / 32768));
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  input.finish();
}

async function run({ command, language: tag, preferred = "", clip = "en" }) {
  const { catalog, options } = await catalogue();
  const cache = await caches.open("ffcrate-tinyasr-demo-v7");
  const automatic = tag === "auto" || tag === "mul";
  let language = findLanguage(options, tag);
  if (!automatic && !language) return status("unavailable");
  const assets = names => names.map(name => catalog.get(name));
  if (command === "model" || command === "install") {
    const needed = assets(automatic ? [lid, "tinylid.wasm"] : [language.pack, vad, "tinyasr.wasm"]);
    if (command === "install") await download(cache, needed, (received, total) => status("downloading", received, total));
    const installed = await Promise.all(needed.map(asset => cache.match(verifyKey(asset))));
    return status(installed.every(Boolean) ? "available" : "downloadable");
  }
  const input = frames = new AudioFrames();
  ready("started");
  if (command === "sample") void playSample(input, clip).catch(reportError);
  const preparing = (received, total) => ready("preparing", received, total);
  const publish = transcript();
  let loaded, model;
  async function recognize(lang, source, prefix = []) {
    if (failed) return;
    if (loaded !== lang.pack) {
      model?.close();
      model = undefined;
      model = await recognizerModel(...await download(cache, assets([lang.pack, vad, "tinyasr.wasm"]), preparing));
      loaded = lang.pack;
    }
    const session = model.session(lang.code);
    try {
      for (const frame of prefix) publish(session.push(frame));
      for (let frame; !failed && (frame = await source.read());) publish(session.push(frame));
      if (!failed) publish(session.finish());
    } finally { session.close(); }
  }
  try {
    if (!automatic) await recognize(language, input);
    else {
      const identifier = await detector(...await download(cache, assets([lid, "tinylid.wasm"]), preparing));
      let previous = findLanguage(options, preferred) ?? findLanguage(options, "en"), lastReported;
      async function recognizeSpeech(source) {
        const prefix = [];
        const result = await detect(source, prefix, identifier, options);
        previous = result?.language ?? previous;
        if (previous.locale !== lastReported) {
          ready("language", previous.locale, result?.score ?? "");
          lastReported = previous.locale;
        }
        await recognize(previous, source, prefix);
      }
      try {
        if (tag === "auto") await recognizeSpeech(input);
        else for (let first; !failed && (first = await input.read());) {
          if (speechFrame(first)) await recognizeSpeech(speechSegment(input, first));
        }
      } finally { identifier.close(); }
    }
    if (!failed) ready("ended");
  } finally { model?.close(); }
}

self.onmessage = ({ data }) => {
  if (failed) return;
  try {
    if (data.command === "audio") {
      if (data.samples instanceof Float32Array && data.samples.length <= 8192) frames?.push(data.samples);
      postMessage({ consumed: true });
    } else if (data.command === "finish") frames?.finish();
    else void run(data).catch(reportError);
  } catch (error) { reportError(error); }
};
