// The browser owns speech voices and the downloadable language packs.
export function browserSpeech({ unsupported, failed, deliver, safeUrl }) {
  let listening;
  const engine = () => window.SpeechRecognition ?? window.webkitSpeechRecognition;
  const available = () => !!(engine() || window.speechSynthesis);
  const localModel = () => {
    const Recognition = engine();
    if (!Recognition?.available || !Recognition?.install) throw unsupported("Downloadable speech models");
    return Recognition;
  };
  const language = value => {
    if (!/^[a-z\d]{1,8}(?:-[a-z\d]{1,8}){0,7}$/i.test(value)) throw failed("Invalid language");
    return value;
  };
  const model = locale => ({ langs: [language(locale)], processLocally: true, quality: "dictation" });
  function close() {
    if (!listening) return;
    const current = listening;
    listening = undefined;
    current.recognition.abort();
    current.audio?.close().catch(() => {});
  }

  async function run([verb, value, locale, voice, rate, pitch], callback) {
    if (verb === "voices") {
      if (!window.speechSynthesis) throw unsupported("Speech synthesis");
      return window.speechSynthesis.getVoices().slice(0, 256).flatMap(item => [item.voiceURI, item.name, item.lang]);
    }
    if (verb === "speak" || verb === "silent") {
      if (!window.speechSynthesis) throw unsupported("Speech synthesis");
      if (verb === "silent") { window.speechSynthesis.cancel(); return []; }
      const utterance = new SpeechSynthesisUtterance(value);
      utterance.lang = language(locale);
      utterance.rate = Math.max(0.25, Math.min(2, Number(rate)));
      utterance.pitch = Math.max(0.5, Math.min(2, Number(pitch)));
      if (voice) utterance.voice = window.speechSynthesis.getVoices().find(item => item.voiceURI === voice) ?? null;
      window.speechSynthesis.speak(utterance);
      return [];
    }
    if (verb === "model" || verb === "install") {
      const Recognition = localModel(), options = model(value);
      let status = await Recognition.available(options);
      if (verb === "install" && status === "downloadable") {
        deliver(callback, "ready", ["downloading"]);
        if (!await Recognition.install(options)) return ["unavailable"];
        status = await Recognition.available(options);
      }
      return [["available", "downloadable", "downloading"].includes(status) ? status : "unavailable"];
    }
    if (verb === "cancel") { close(); return []; }
    if (verb === "finish") { listening?.recognition.stop(); return []; }
    if (verb !== "listen" && verb !== "file") throw failed("Unknown speech command");
    const Recognition = localModel();
    close();
    const recognition = new Recognition();
    if (!("processLocally" in recognition)) throw unsupported("On-device speech recognition");
    recognition.lang = language(value);
    recognition.processLocally = true;
    recognition.interimResults = true;
    recognition.continuous = verb === "listen";
    const session = { recognition, audio: undefined };
    listening = session;
    recognition.onresult = event => {
      if (listening !== session) return;
      for (let index = event.resultIndex; index < event.results.length; index++) {
        const result = event.results[index];
        const first = result[0];
        deliver(callback, "ready", [result.isFinal ? "final" : "partial", first.transcript, first.confidence]);
      }
    };
    recognition.onerror = event => {
      if (listening !== session) return;
      deliver(callback, event.error === "not-allowed" ? "denied" : "failed", [event.message || event.error]);
    };
    recognition.onend = () => {
      if (listening !== session) return;
      listening = undefined;
      session.audio?.close().catch(() => {});
      deliver(callback, "ready", ["ended"]);
    };
    try {
      if (verb === "file") {
        const audio = session.audio = new AudioContext();
        await audio.resume();
        const response = await fetch(safeUrl(locale), { credentials: "same-origin" });
        if (!response.ok || !response.body) throw failed("The audio source could not be opened");
        const reader = response.body.getReader();
        const chunks = [];
        let total = 0;
        try {
          for (;;) {
            const { done, value } = await reader.read();
            if (done) break;
            total += value.byteLength;
            if (total > 16 * 1024 * 1024) throw failed("The speech source exceeds the size limit");
            chunks.push(value);
          }
        } finally { await reader.cancel().catch(() => {}); }
        const buffer = await audio.decodeAudioData(await new Blob(chunks).arrayBuffer());
        if (listening !== session) throw failed("Recognition was cancelled");
        const node = audio.createBufferSource(), stream = audio.createMediaStreamDestination();
        node.buffer = buffer;
        node.connect(stream);
        recognition.start(stream.stream.getAudioTracks()[0]);
        node.onended = () => { if (listening === session) recognition.stop(); };
        node.start();
      } else {
        recognition.start();
      }
    } catch (error) {
      if (listening === session) close();
      throw error;
    }
    return ["listening"];
  }

  return { available, run, dispose: close };
}
