const maximumBytes = 64 * 1024 * 1024;
const maximumPackets = 65_536;
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const inRange = (value, min, max) => Number.isInteger(value) && value >= min && value <= max;

function packetBlob(codec, primary, secondary, description, packets) {
  const name = encoder.encode(codec), metadata = new Uint8Array(17 + name.length);
  const fields = new DataView(metadata.buffer);
  metadata.set(encoder.encode("FCP1"));
  metadata[4] = name.length;
  metadata.set(name, 5);
  fields.setUint32(5 + name.length, primary, true);
  fields.setUint32(9 + name.length, secondary, true);
  fields.setUint32(13 + name.length, description.byteLength, true);
  const parts = [metadata, description];
  for (const packet of packets) {
    const header = new DataView(new ArrayBuffer(21));
    header.setBigInt64(0, BigInt(packet.timestamp), true);
    header.setUint32(8, packet.duration, true);
    header.setUint8(12, packet.keyframe ? 1 : 0);
    header.setUint32(13, packet.data.length, true);
    header.setUint32(17, packet.alpha.length, true);
    parts.push(header.buffer, packet.data, packet.alpha);
  }
  return new Blob(parts, { type: "application/vnd.ffcrate.codec-packets" });
}

function readPackets(input, failed) {
  const fields = new DataView(input);
  let at = 0;
  function take(length) {
    if (at + length > fields.byteLength) throw failed("Truncated codec packet file");
    const result = new Uint8Array(input, at, length);
    at += length;
    return result;
  }
  const u32 = () => fields.getUint32(take(4).byteOffset, true);
  if (decoder.decode(take(4)) !== "FCP1") throw failed("Invalid codec packet file");
  const codec = decoder.decode(take(take(1)[0]));
  const primary = u32(), secondary = u32(), description = take(u32());
  if (!["opus", "vp8", "vp09.00.10.08"].includes(codec) || description.length > 64 * 1024) throw failed("Invalid codec configuration");
  const packets = [];
  while (at < fields.byteLength) {
    if (packets.length >= maximumPackets) throw failed("Too many codec packets");
    const timestamp = Number(fields.getBigInt64(take(8).byteOffset, true)), duration = u32(), flags = take(1)[0];
    const length = u32(), alphaLength = u32();
    if (!Number.isSafeInteger(timestamp) || flags > 1 || !length) throw failed("Invalid codec packet");
    const data = take(length), alpha = take(alphaLength);
    packets.push({ type: flags ? "key" : "delta", timestamp, ...(duration ? { duration } : {}), data, alphaSideData: alpha.length ? alpha : undefined });
  }
  return { codec, primary, secondary, description, packets };
}

export function browserCodecs({ lookup, safeUrl, output, failed, unsupported }) {
  const available = () => typeof globalThis.AudioEncoder === "function" || typeof globalThis.VideoEncoder === "function" || typeof globalThis.ImageDecoder === "function";

  async function source(path) {
    const selected = lookup(path);
    if (selected) {
      if (selected.size > maximumBytes) throw failed("Codec input exceeds its byte limit");
      return selected;
    }
    const response = await fetch(safeUrl(path), { credentials: "same-origin", redirect: "error" });
    if (!response.ok || !response.body) throw failed("Could not read codec input");
    const reader = response.body.getReader(), chunks = [];
    let length = 0;
    try {
      for (;;) {
        const { value, done } = await reader.read();
        if (done) return new Blob(chunks, { type: response.headers.get("content-type") ?? "" });
        length += value.byteLength;
        if (length > maximumBytes) throw failed("Codec input exceeds its byte limit");
        chunks.push(value);
      }
    } finally { await reader.cancel().catch(() => {}); }
  }

  async function encode(path, config, rawSize, rawFrame, Constructor, keyFrame) {
    if (!Constructor || !(await Constructor.isConfigSupported(config)).supported) throw unsupported("Requested encoder");
    let error, bytes = 0, description = new Uint8Array();
    const packets = [];
    const engine = new Constructor({
      output(chunk, metadata) {
        const alpha = new Uint8Array(metadata?.alphaSideData ?? []);
        const configBytes = metadata?.decoderConfig?.description;
        if (configBytes && !description.length) description = new Uint8Array(configBytes);
        bytes += chunk.byteLength + alpha.length + 21;
        if (bytes > maximumBytes - 65568 || packets.length >= maximumPackets) {
          error = failed("Codec output exceeds its limit");
          return;
        }
        const data = new Uint8Array(chunk.byteLength);
        chunk.copyTo(data);
        packets.push({ timestamp: chunk.timestamp, duration: chunk.duration ?? 0, keyframe: chunk.type === "key", data, alpha });
      },
      error(value) { error = value; },
    });
    try {
      engine.configure(config);
      const raw = await source(path);
      if (!raw.size || raw.size % rawSize.alignment !== 0 || (rawSize.exact && raw.size % rawSize.bytes !== 0)) throw failed("Invalid raw sample or frame length");
      const input = new Uint8Array(await raw.arrayBuffer());
      for (let at = 0, index = 0; at < input.length; at += rawSize.bytes, index++) {
        if (error) throw error;
        const frame = rawFrame(input.subarray(at, at + rawSize.bytes), index);
        try {
          if (keyFrame) engine.encode(frame, { keyFrame: keyFrame(index) });
          else engine.encode(frame);
        } finally { frame.close(); }
        if (engine.encodeQueueSize >= 8) await engine.flush();
      }
      await engine.flush();
      if (error) throw error;
      return output(packetBlob(config.codec, config.sampleRate ?? config.width, config.numberOfChannels ?? config.height, description, packets));
    } finally { if (engine.state !== "closed") engine.close(); }
  }

  async function decode(path) {
    const { codec, primary, secondary, packets, description } = readPackets(await (await source(path)).arrayBuffer(), failed);
    const audio = codec === "opus";
    if (!(audio ? inRange(primary, 8000, 48000) && inRange(secondary, 1, 2)
      : inRange(primary, 1, 4096) && inRange(secondary, 1, 4096))) throw failed("Invalid decoded sample or frame configuration");
    const Constructor = audio ? globalThis.AudioDecoder : globalThis.VideoDecoder;
    const Chunk = audio ? globalThis.EncodedAudioChunk : globalThis.EncodedVideoChunk;
    const config = { codec, ...(audio ? { sampleRate: primary, numberOfChannels: secondary } : { codedWidth: primary, codedHeight: secondary }),
      ...(description.length ? { description } : {}) };
    if (!Constructor || !(await Constructor.isConfigSupported(config)).supported) throw unsupported("Requested decoder");
    let error, bytes = 0, resume;
    const frames = [];
    function decodeFrame(frame) {
      if (audio) {
        if (frame.numberOfChannels !== secondary || frame.sampleRate !== primary) throw failed("Decoder changed the PCM configuration");
        const length = frame.numberOfFrames, data = new DataView(new ArrayBuffer(length * secondary * 2));
        for (let channel = 0; channel < secondary; channel++) {
          const plane = new Float32Array(length);
          frame.copyTo(plane, { planeIndex: channel, format: "f32-planar" });
          for (let index = 0; index < length; index++) data.setInt16((index * secondary + channel) * 2,
            Math.max(-32768, Math.min(32767, Math.round(plane[index] * 32768))), true);
        }
        frame.close();
        return data.buffer;
      }
      const copy = { format: "RGBA" };
      if (frame.visibleRect.width !== primary || frame.visibleRect.height !== secondary) throw failed("Decoder changed the video dimensions");
      const data = new Uint8Array(frame.allocationSize(copy));
      return frame.copyTo(data, copy).then(() => data).finally(() => frame.close());
    }
    const engine = new Constructor({
      output(frame) {
        try {
          bytes += audio ? frame.numberOfFrames * secondary * 2 : primary * secondary * 4;
          if (bytes > maximumBytes) throw failed("Decoded output exceeds its byte limit");
          const data = decodeFrame(frame);
          if (data instanceof Promise) void data.catch(() => {});
          frames.push(data);
        } catch (value) { error = value; frame.close(); }
      },
      error(value) { error = value; resume?.(); },
    });
    engine.addEventListener("dequeue", () => resume?.());
    try {
      engine.configure(config);
      for (const packet of packets) {
        if (error) throw error;
        engine.decode(new Chunk(packet));
        // VideoDecoder requires a new key frame after flush.
        if (engine.decodeQueueSize >= 16) await new Promise(resolve => { resume = resolve; });
      }
      await engine.flush();
      if (error) throw error;
      return output(new Blob(await Promise.all(frames), { type: audio ? "application/vnd.ffcrate.pcm16" : "application/vnd.ffcrate.rgba8" }));
    } finally { if (engine.state !== "closed") engine.close(); }
  }

  async function webpFrame(path, index) {
    if (!inRange(index, 0, 4095)) throw failed("Invalid WebP frame index");
    let image, codec;
    try {
      const file = await source(path);
      if (typeof globalThis.ImageDecoder === "function" && await ImageDecoder.isTypeSupported("image/webp")) {
        codec = new ImageDecoder({ type: "image/webp", data: file.stream(), preferAnimation: true });
        image = (await codec.decode({ frameIndex: index })).image;
      } else if (index === 0 && typeof createImageBitmap === "function") image = await createImageBitmap(file);
      else throw unsupported("Animated WebP decoder");
      const width = image.displayWidth ?? image.width, height = image.displayHeight ?? image.height;
      if (width * height > 16_777_216) throw failed("Decoded image exceeds its size limit");
      const canvas = new OffscreenCanvas(width, height);
      canvas.getContext("2d").drawImage(image, 0, 0);
      return output(await canvas.convertToBlob({ type: "image/png" }));
    } finally { image?.close(); codec?.close(); }
  }

  return {
    available,
    async run([verb, path, ...args]) {
      if (verb === "opus_encode") {
        const [sampleRate, numberOfChannels, bitrate] = args.map(Number);
        if (![8000, 12000, 16000, 24000, 48000].includes(sampleRate) || !inRange(numberOfChannels, 1, 2) || !inRange(bitrate, 6000, 512000)) throw failed("Invalid Opus configuration");
        const alignment = numberOfChannels * 2, sampleFrames = sampleRate / 50;
        return encode(path, { codec: "opus", sampleRate, numberOfChannels, bitrate, opus: { format: "opus", frameDuration: 20000 } },
          { alignment, bytes: sampleFrames * alignment }, (data, index) => {
            const padded = new Uint8Array(sampleFrames * alignment);
            padded.set(data);
            return new AudioData({ format: "s16", sampleRate, numberOfChannels, numberOfFrames: sampleFrames,
              timestamp: index * 20000, data: padded });
          }, globalThis.AudioEncoder);
      }
      if (verb === "video_encode") {
        const [codec, w, h, rate, speed, alpha] = args;
        const [width, height, framerate, bitrate] = [w, h, rate, speed].map(Number);
        if (!["vp8", "vp09.00.10.08"].includes(codec) || !inRange(width, 1, 4096)
          || !inRange(height, 1, 4096) || !inRange(framerate, 1, 120) || !inRange(bitrate, 10000, 100000000)) throw failed("Invalid video encoder configuration");
        const bytes = width * height * 4;
        return encode(path, { codec, width, height, framerate, bitrate, alpha: alpha === "1" ? "keep" : "discard" },
          { alignment: bytes, bytes, exact: true }, (data, index) =>
            new VideoFrame(data, { format: "RGBA", codedWidth: width, codedHeight: height,
              timestamp: Math.round(index * 1000000 / framerate), duration: Math.round(1000000 / framerate) }),
          globalThis.VideoEncoder, index => index % (framerate * 2) === 0);
      }
      if (verb === "decode") return decode(path);
      if (verb === "webp_frame") return webpFrame(path, Number(args[0]));
      throw failed("Unknown media codec operation");
    },
  };
}
