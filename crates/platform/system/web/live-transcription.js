export function browserLiveTranscription({ deliver, output, makeRecorder, stopRecorder, unsupported, failed }) {
  const liveWorker = new URL("./tinyasr-demo/worker.js", import.meta.url);
  const pcmModule = new URL("./live-pcm.js", import.meta.url);
  const installers = new Map();
  let active;

  const engine = () => window.SpeechRecognition ?? window.webkitSpeechRecognition;
  const available = () => !!navigator.mediaDevices?.getUserMedia && typeof MediaRecorder === "function";
  const localModel = () => {
    const Recognition = engine();
    if (!Recognition?.available || !Recognition?.install) throw unsupported("On-device speech models");
    return Recognition;
  };

  function disposeSession(session) {
    if (active === session) active = undefined;
    clearTimeout(session.deadline);
    clearTimeout(session.limit);
    session.worker?.terminate();
    session.recognition?.abort();
    stopRecorder(session.recording)?.catch(() => {});
    session.stream?.getTracks().forEach(track => track.stop());
    session.context?.close().catch(() => {});
  }

  function fail(session, error) {
    if (active !== session) return;
    disposeSession(session);
    deliver(session.callback, error.name === "NotAllowedError" ? "denied" : error.status ?? "failed", [String(error.message).slice(0, 800)]);
  }

  async function complete(session) {
    if (active !== session || session.completing) return;
    session.completing = true;
    clearTimeout(session.deadline);
    try {
      const recorded = await stopRecorder(session.recording);
      if (active !== session) return;
      if (recorded?.size) deliver(session.callback, "ready", ["saved", session.id, ...output(recorded)]);
      disposeSession(session);
      deliver(session.callback, "ready", ["ended", session.id]);
    } catch (error) { fail(session, error); }
  }

  function workerRequest(verb, language, callback) {
    const worker = new Worker(liveWorker, { type: "module", name: "ffcrate-tinyasr-model" });
    const end = () => {
      const entry = installers.get(worker);
      if (!entry) return false;
      clearTimeout(entry);
      installers.delete(worker);
      worker.terminate();
      return true;
    };
    installers.set(worker, setTimeout(() => {
      if (end()) deliver(callback, "failed", ["Model download timed out"]);
    }, 180_000));
    worker.onmessage = ({ data }) => {
      if (!installers.has(worker)) return;
      if (data.fields?.[1] !== "downloading") end();
      deliver(callback, data.status, data.fields);
    };
    worker.onerror = () => {
      if (end()) deliver(callback, "unsupported", ["The TinyASR development bundle is unavailable"]);
    };
    worker.postMessage({ command: verb, language });
  }

  async function tinyRecorder(session, command, language, preferred, clip) {
    const worker = session.worker = new Worker(liveWorker, { type: "module", name: "ffcrate-tinyasr-recognition" });
    let queued = 0;
    worker.onerror = () => fail(session, unsupported("The TinyASR development worker"));
    worker.onmessage = async ({ data }) => {
      if (active !== session) return;
      if (data.consumed) { queued = Math.max(0, queued - 1); return; }
      if (data.status !== "ready") { fail(session, failed(data.fields?.[0] ?? "TinyASR could not recognize audio")); return; }
      const [kind, ...fields] = data.fields;
      if (kind === "ended") { void complete(session); return; }
      if (kind === "text" || kind === "language" || kind === "preparing") {
        deliver(session.callback, "ready", [kind, session.id, ...fields]);
        return;
      }
      if (kind !== "started") { fail(session, failed("The language is unavailable")); return; }
      try {
        if (command === "record") {
          const context = session.context = new AudioContext();
          await context.audioWorklet.addModule(pcmModule);
          if (active !== session) return;
          const source = context.createMediaStreamSource(session.stream);
          const tap = session.tap = new AudioWorkletNode(context, "ffcrate-live-pcm", { channelCount: 1 });
          const muted = context.createGain();
          muted.gain.value = 0;
          source.connect(tap).connect(muted).connect(context.destination);
          tap.port.onmessage = ({ data }) => {
            if (active !== session) return;
            if (data.finished) { worker.postMessage({ command: "finish" }); return; }
            if (++queued > 24) { fail(session, failed("Live processing fell behind the audio capture")); return; }
            worker.postMessage({ command: "audio", samples: data.samples }, [data.samples.buffer]);
          };
          session.recording = makeRecorder(session.stream, false);
          await context.resume();
          if (active !== session) return;
        }
        clearTimeout(session.deadline);
        session.limit = setTimeout(() => finish(session), 10 * 60_000);
        deliver(session.callback, "ready", ["started", session.id]);
      } catch (error) { fail(session, error); }
    };
    worker.postMessage({ command, language, preferred, clip });
  }

  function localRecognizer(language) {
    const Recognition = localModel();
    const recognizer = new Recognition();
    if (!("processLocally" in recognizer)) throw unsupported("On-device speech recognition");
    recognizer.lang = language;
    recognizer.processLocally = true;
    recognizer.interimResults = true;
    recognizer.continuous = true;
    return recognizer;
  }

  function platformRecorder(session, recognizer) {
    session.recognition = recognizer;
    recognizer.onresult = ({ results }) => {
      if (active !== session) return;
      const committed = [], draft = [];
      for (const result of results) (result.isFinal ? committed : draft).push(result[0].transcript.trim());
      deliver(session.callback, "ready", ["text", session.id, committed.join(" "), draft.join(" ")]);
    };
    recognizer.onerror = event => fail(session, event.error === "not-allowed"
      ? new DOMException("Microphone permission denied", "NotAllowedError") : failed(event.message || event.error));
    recognizer.onend = () => void complete(session);
    session.recording = makeRecorder(session.stream, false);
    recognizer.start(session.stream.getAudioTracks()[0]);
    clearTimeout(session.deadline);
    session.limit = setTimeout(() => finish(session), 10 * 60_000);
    deliver(session.callback, "ready", ["started", session.id]);
  }

  function finish(session) {
    if (session.finishing) return;
    session.finishing = true;
    clearTimeout(session.deadline);
    clearTimeout(session.limit);
    session.deadline = setTimeout(() => fail(session, failed("The recognizer did not finish")), session.worker ? 180_000 : 12_000);
    stopRecorder(session.recording)?.catch(error => fail(session, error));
    if (session.tap) session.tap.port.postMessage("finish");
    else if (session.worker) session.worker.postMessage({ command: "finish" });
    else if (session.recognition) session.recognition.stop();
    else void complete(session);
  }

  async function run([command, value, language, sessionId, preferred = "", clip = "en"], callback) {
    if (command === "finish" || command === "cancel") {
      if (!active || active.id !== value) return [];
      if (command === "cancel") disposeSession(active);
      else finish(active);
      return [];
    }
    if (!/^[a-z\d]{1,8}(?:-[a-z\d]{1,8}){0,7}$/i.test(language ?? "")) throw failed("Invalid language tag");
    if (value !== "platform" && value !== "tinyasr") throw failed("Invalid live recognizer");
    if (value === "platform" && (language === "auto" || language === "mul")) throw unsupported("Automatic TinyASR language detection");
    if (command === "model" || command === "install") {
      if (value === "tinyasr") { workerRequest(command, language, callback); return []; }
      const Recognition = localModel(), options = { langs: [language], processLocally: true, quality: "dictation" };
      let state = await Recognition.available(options);
      if (command === "install" && state === "downloadable") {
        deliver(callback, "ready", ["model", "downloading", "0", ""]);
        state = await Recognition.install(options) ? await Recognition.available(options) : "unavailable";
      }
      return ["model", ["available", "downloadable"].includes(state) ? state : "unavailable"];
    }
    if (!/^[1-9]\d{0,19}$/.test(sessionId ?? "")) throw failed("Invalid live recording identity");
    if (command !== "record" && (command !== "sample" || value !== "tinyasr")) throw failed("Invalid live recording command");
    if (active) throw failed("A live recording is already active");
    const recognizer = value === "platform" ? localRecognizer(language) : undefined;
    const session = active = { id: sessionId, callback };
    try {
      if (command === "record") {
        if (!available()) throw unsupported("Microphone recording");
        const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1 }, video: false });
        if (active !== session) { stream.getTracks().forEach(track => track.stop()); return []; }
        session.stream = stream;
      }
      session.deadline = setTimeout(() => fail(session, failed("The recognizer did not start")), 25_000);
      if (value === "tinyasr") await tinyRecorder(session, command, language, preferred, clip || "en");
      else platformRecorder(session, recognizer);
    } catch (error) {
      if (active !== session) return [];
      disposeSession(session);
      throw error;
    }
    return [];
  }

  return { available, run, dispose() {
    if (active) disposeSession(active);
    for (const [worker, deadline] of installers) { clearTimeout(deadline); worker.terminate(); }
    installers.clear();
  } };
}
