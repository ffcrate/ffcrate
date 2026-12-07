import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import test from "node:test";
import { browserSystem } from "../crates/platform/system/web/system.js";
import { browserSpeech } from "../crates/platform/system/web/speech.js";
import { browserLiveTranscription } from "../crates/platform/system/web/live-transcription.js";

function install(name, value) {
  const previous = Object.getOwnPropertyDescriptor(globalThis, name);
  Object.defineProperty(globalThis, name, { configurable: true, value });
  return () => {
    if (previous) Object.defineProperty(globalThis, name, previous);
    else delete globalThis[name];
  };
}

function fixture(t, navigator, motion, fileForUrl) {
  const restore = [
    install("navigator", navigator),
    install("document", new EventTarget()),
    install("window", Object.assign(new EventTarget(), { DeviceMotionEvent: motion })),
    install("DeviceMotionEvent", motion),
  ];
  const replies = new Map();
  const system = browserSystem((id, reply) => replies.set(id, reply.split("\t")[0]), fileForUrl);
  t.after(() => {
    system.dispose();
    for (const reset of restore) reset();
  });
  return {
    replies,
    send(id, operation, ...fields) {
      system.command(id, [operation, ...fields.map(value => Buffer.from(value).toString("hex"))].join("\t"));
    },
  };
}

test("speech installs the selected language pack and keeps recognition local", async t => {
  let state = "downloadable";
  let active;
  const progress = [];
  class LocalRecognizer {
    static async available({ langs, processLocally, quality }) {
      assert.deepEqual(langs, ["en-US"]);
      assert.equal(processLocally, true);
      assert.equal(quality, "dictation");
      return state;
    }
    static async install(options) { assert.equal(options.processLocally, true); state = "available"; return true; }
    processLocally = false;
    start() { assert.equal(this.processLocally, true); active = this; }
    stop() { this.onend(); }
    abort() {}
  }
  t.after(install("window", { SpeechRecognition: LocalRecognizer }));
  const speech = browserSpeech({ unsupported: Error, failed: Error, deliver: (...event) => progress.push(event) });
  assert.deepEqual(await speech.run(["model", "en-US"], 10), ["downloadable"]);
  assert.deepEqual(await speech.run(["install", "en-US"], 11), ["available"]);
  assert.deepEqual(await speech.run(["listen", "en-US"], 12), ["listening"]);
  active.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: "Verified PDF", confidence: 0.9 }], { isFinal: true })] });
  await speech.run(["finish"], 13);
  assert.deepEqual(progress, [[11, "ready", ["downloading"]], [12, "ready", ["final", "Verified PDF", 0.9]], [12, "ready", ["ended"]]]);
});

test("live recording passes one audio track to recognition and saves audio after the final text", async t => {
  const track = { stop: t.mock.fn(() => {}) };
  const stream = { getTracks: () => [track], getAudioTracks: () => [track] };
  let listening;
  class LocalRecognizer {
    static available = async () => "available";
    static install = async () => true;
    processLocally = false;
    start(input) { assert.equal(input, track); assert.equal(this.processLocally, true); listening = this; }
    stop() { this.onend(); }
    abort() {}
  }
  t.after(install("window", { SpeechRecognition: LocalRecognizer }));
  t.after(install("navigator", { mediaDevices: { getUserMedia: async () => stream } }));
  t.after(install("MediaRecorder", class {}));
  const recorder = {};
  const replies = [];
  const live = browserLiveTranscription({
    deliver: (...event) => replies.push(event),
    output: audio => ["blob:recorded", audio.type],
    makeRecorder(source) { assert.equal(source, stream); return recorder; },
    stopRecorder(current) { assert.equal(current, recorder); return Promise.resolve(new Blob(["audio"], { type: "audio/webm" })); },
    failed: message => Error(message), unsupported: message => Error(message),
  });
  t.after(() => live.dispose());
  await live.run(["record", "platform", "en-US", "7"], 11);
  listening.onresult({ results: [Object.assign([{ transcript: "production" }], { isFinal: false })] });
  listening.onresult({ results: [Object.assign([{ transcript: "Production report." }], { isFinal: true })] });
  await live.run(["finish", "7"], 12);
  await setImmediate();
  assert.deepEqual(replies, [
    [11, "ready", ["started", "7"]],
    [11, "ready", ["text", "7", "", "production"]],
    [11, "ready", ["text", "7", "Production report.", ""]],
    [11, "ready", ["saved", "7", "blob:recorded", "audio/webm"]],
    [11, "ready", ["ended", "7"]],
  ]);
  assert.equal(track.stop.mock.callCount(), 1);
});

test("live recording does not open the microphone without an on-device recognizer", async t => {
  const getUserMedia = t.mock.fn();
  t.after(install("window", {}));
  t.after(install("navigator", { mediaDevices: { getUserMedia } }));
  t.after(install("MediaRecorder", class {}));
  const live = browserLiveTranscription({ unsupported: Error });
  await assert.rejects(live.run(["record", "platform", "en-US", "8"], 13), /On-device speech models/);
  assert.equal(getUserMedia.mock.callCount(), 0);
});

test("wake lock acquisitions share the pending result", async t => {
  const request = Promise.withResolvers();
  let requests = 0;
  const { replies, send } = fixture(t, {
    wakeLock: { request: () => { requests++; return request.promise; } },
  });
  send(1, "display_acquire", "first");
  send(2, "display_acquire", "second");
  send(3, "display_acquire", "first");
  await setImmediate();
  assert.equal(requests, 1);
  assert.equal(replies.size, 0);
  request.reject(new DOMException("Display denied", "NotAllowedError"));
  await setImmediate();
  assert.deepEqual(replies, new Map([[1, "denied"], [2, "denied"], [3, "denied"]]));
});

test("a released owner cannot adopt a pending screen wake lock", async t => {
  const request = Promise.withResolvers();
  const { replies, send } = fixture(t, { wakeLock: { request: () => request.promise } });
  send(1, "display_acquire", "screen");
  send(2, "display_release", "screen");
  const released = t.mock.fn(async () => {});
  request.resolve({ release: released });
  await setImmediate();
  assert.equal(released.mock.callCount(), 1);
  assert.equal(replies.get(1), "cancelled");
  assert.equal(replies.get(2), "ready");
});

test("stopping motion invalidates a delayed permission result", async t => {
  const permission = Promise.withResolvers();
  const { replies, send } = fixture(t, {}, { requestPermission: () => permission.promise });
  const listen = t.mock.method(window, "addEventListener");
  send(1, "sensor_start", "gyroscope", "16");
  send(2, "sensor_stop", "gyroscope");
  permission.resolve("granted");
  await setImmediate();
  assert.equal(replies.get(1), "cancelled");
  assert.equal(replies.get(2), "ready");
  assert.equal(listen.mock.callCount(), 0);
});

test("sharing a picked file uses the original gesture and file name", async t => {
  const file = new File(["sample"], "shift.txt", { type: "text/plain" });
  const share = t.mock.fn(async () => {});
  const { replies, send } = fixture(t, { share }, undefined, () => file);
  send(1, "share", "", "", "", "blob:https://app.example/local");
  assert.deepEqual(share.mock.calls[0].arguments[0].files, [file]);
  await setImmediate();
  assert.equal(replies.get(1), "ready");
});

test("network watches publish changes exactly once and unsubscribe", async t => {
  const navigator = { onLine: true };
  const { replies, send } = fixture(t, navigator);
  send(1, "network_watch");
  await setImmediate();
  assert.equal(replies.get(1), "ready");
  replies.delete(1);
  window.dispatchEvent(new Event("online"));
  assert.equal(replies.has(1), false);
  navigator.onLine = false;
  window.dispatchEvent(new Event("offline"));
  assert.equal(replies.get(1), "ready");
  replies.delete(1);
  send(2, "network_stop");
  navigator.onLine = true;
  window.dispatchEvent(new Event("online"));
  assert.equal(replies.has(1), false);
});
