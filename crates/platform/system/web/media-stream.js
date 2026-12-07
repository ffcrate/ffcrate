export function browserMediaStreams({ deliver, failed, unsupported, output, makeRecorder, stopRecorder, hex, canvasFrame, mediaDialog, awaitEvent }) {
  const streams = new Map();
  const available = () => typeof globalThis.MediaStream === "function";
  const valid = id => /^[1-9]\d{0,19}$/.test(id);
  function reserve(id) {
    if (!available()) throw unsupported("Media streams");
    if (!valid(id) || streams.has(id) || streams.size >= 24) throw failed("Invalid, duplicate or excessive media stream identity");
    const stream = { id, media: new MediaStream() };
    streams.set(id, stream);
    return stream;
  }
  function stopPcm(stream) {
    const monitor = stream.monitor;
    stream.monitor = undefined;
    if (!monitor) return;
    monitor.node?.port.close();
    monitor.context.close().catch(() => {});
  }
  function stopVideo(stream) {
    const monitor = stream.videoMonitor;
    stream.videoMonitor = undefined;
    if (monitor) monitor.video.cancelVideoFrameCallback(monitor.handle);
  }
  async function observeVideo(stream, rate, callback) {
    const video = await videoFor(stream);
    if (!video.requestVideoFrameCallback) throw unsupported("Video frame timestamps");
    if (streams.get(stream.id) !== stream) return [];
    stopVideo(stream);
    const monitor = stream.videoMonitor = { video, last: -Infinity };
    function tick(now, frame) {
      if (stream.videoMonitor !== monitor) return;
      if (now - monitor.last >= 1000 / rate - 1) {
        monitor.last = now;
        deliver(callback, "ready", ["video_frame", stream.id, frame.presentedFrames, frame.mediaTime, frame.width, frame.height]);
      }
      monitor.handle = video.requestVideoFrameCallback(tick);
    }
    monitor.handle = video.requestVideoFrameCallback(tick);
    return [];
  }
  function close(id) {
    const stream = streams.get(id);
    if (!stream) return;
    streams.delete(id);
    stopPcm(stream);
    stopVideo(stream);
    if (stream.recording) stopRecorder(stream.recording)?.catch(() => {});
    stream.media.getTracks().forEach(track => track.stop());
    stream.video?.remove();
    if (stream.video) stream.video.srcObject = null;
    stream.dialog?.close();
    stream.dialog?.remove();
  }
  function lookup(id) {
    const stream = streams.get(id);
    if (!stream || stream.pending) throw failed("Media stream is unavailable");
    return stream;
  }
  async function videoFor(stream) {
    if (!stream.media.getVideoTracks().length) throw failed("The media stream has no video track");
    if (!stream.video) {
      const video = stream.video = document.createElement("video");
      video.muted = true;
      video.playsInline = true;
      video.srcObject = stream.media;
      await video.play();
    }
    if (!stream.video.videoWidth) await awaitEvent(stream.video, "loadedmetadata");
    return stream.video;
  }
  async function capture(id, kind, audio, facing, callback) {
    const stream = reserve(id);
    stream.pending = true;
    try {
      if (kind === "display" && !navigator.mediaDevices?.getDisplayMedia) throw unsupported("Display capture");
      if (kind !== "display" && !navigator.mediaDevices?.getUserMedia) throw unsupported("Device capture");
      const additions = kind === "display" ? await navigator.mediaDevices.getDisplayMedia({ video: true, audio: audio === "1" })
        : await navigator.mediaDevices.getUserMedia({ audio: kind === "microphone" || audio === "1" ? { echoCancellation: true, noiseSuppression: true, autoGainControl: true } : false,
          video: kind === "camera" ? { facingMode: facing === "back" ? "environment" : "user" } : false });
      if (streams.get(id) !== stream) { additions.getTracks().forEach(track => track.stop()); return []; }
      for (const track of additions.getTracks()) {
        stream.media.addTrack(track);
        track.addEventListener("ended", () => {
          if (streams.get(id) === stream) deliver(callback, "ready", ["track_ended", id, track.kind]);
        }, { once: true });
      }
      stream.pending = false;
      return ["stream", id, stream.media.getAudioTracks().length, stream.media.getVideoTracks().length];
    } catch (error) { close(id); throw error; }
  }
  async function pcm(stream, callback) {
    if (!stream.media.getAudioTracks().length) throw failed("The media stream has no audio track");
    stopPcm(stream);
    const context = new AudioContext(), monitor = stream.monitor = { context };
    try {
      await context.audioWorklet.addModule(new URL("./media-pcm.js", import.meta.url));
      if (stream.monitor !== monitor) return [];
      const node = monitor.node = new AudioWorkletNode(context, "ffcrate-media-pcm", { channelCount: 1 });
      const mute = context.createGain();
      mute.gain.value = 0;
      const source = context.createMediaStreamSource(stream.media);
      source.connect(node).connect(mute).connect(context.destination);
      node.port.onmessage = ({ data }) => {
        if (stream.monitor !== monitor) return;
        const bytes = new Uint8Array(data.samples.length * 2), view = new DataView(bytes.buffer);
        for (let i = 0; i < data.samples.length; i++) view.setInt16(i * 2, data.samples[i], true);
        deliver(callback, "ready", ["pcm", stream.id, data.rate, data.sequence, hex(bytes)]);
      };
      await context.resume();
      return [];
    } catch (error) { if (stream.monitor === monitor) stopPcm(stream); throw error; }
  }
  function recordingFormats(media) {
    const video = media.getVideoTracks().length > 0;
    const audio = media.getAudioTracks().length > 0;
    const formats = video ? [
      ["webm-vp8", `video/webm;codecs=vp8${audio ? ",opus" : ""}`],
      ["webm-vp9", `video/webm;codecs=vp9${audio ? ",opus" : ""}`],
      ["mp4-h264", `video/mp4;codecs=avc1.42001f${audio ? ",mp4a.40.2" : ""}`],
    ] : [
      ["ogg-opus", "audio/ogg;codecs=opus"],
      ["webm-opus", "audio/webm;codecs=opus"],
    ];
    return new Map(formats.filter(([, mime]) => globalThis.MediaRecorder?.isTypeSupported(mime)));
  }
  async function run([verb, id, first, second, third], callback) {
    if (verb === "close") { close(id); return []; }
    if (verb === "capture") {
      if (!["microphone", "camera", "display"].includes(first)) throw failed("Unknown media source");
      return capture(id, first, second, third, callback);
    }
    const stream = lookup(id);
    if (verb === "audio") { stream.media.getAudioTracks().forEach(track => { track.enabled = first === "1"; }); return []; }
    if (verb === "pcm") return pcm(stream, callback);
    if (verb === "stop_pcm") { stopPcm(stream); return []; }
    if (verb === "video") {
      const rate = Number(first);
      if (!Number.isInteger(rate) || rate < 1 || rate > 60) throw failed("Invalid video event rate");
      return observeVideo(stream, rate, callback);
    }
    if (verb === "stop_video") { stopVideo(stream); return []; }
    if (verb === "preview") {
      const video = await videoFor(stream);
      if (!stream.dialog) stream.dialog = mediaDialog(video, "Live media", () => { stream.dialog?.remove(); stream.dialog = undefined; });
      return [];
    }
    if (verb === "frame") {
      const width = Number(first), height = Number(second);
      if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1 || width > 4096 || height > 4096) throw failed("Invalid frame dimensions");
      return output(await canvasFrame(await videoFor(stream), width, height));
    }
    if (verb === "recording_formats") return ["recording_formats", ...recordingFormats(stream.media).keys()];
    if (verb === "record") {
      if (stream.recording) throw failed("This stream is already recording");
      const mime = first && recordingFormats(stream.media).get(first);
      if (first && !mime) throw unsupported("Requested recording format");
      stream.recording = makeRecorder(stream.media, false, mime);
      return [];
    }
    if (verb === "finish_recording") {
      const recording = stream.recording;
      if (!recording) throw failed("There is no recording to finish");
      stream.recording = undefined;
      const file = await stopRecorder(recording);
      if (streams.get(id) !== stream) return [];
      return output(file);
    }
    throw failed("Unknown media stream operation");
  }
  return { available, reserve, close, lookup, run, dispose() { for (const id of streams.keys()) close(id); } };
}
