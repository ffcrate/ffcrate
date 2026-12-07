// A PCM tap on the same MediaStream that MediaRecorder writes.
class LivePcm extends AudioWorkletProcessor {
  constructor() {
    super();
    this.samples = new Float32Array(1600);
    this.length = 0;
    this.width = 0;
    this.area = 0;
    this.stopped = false;
    this.port.onmessage = () => {
      this.stopped = true;
      if (this.length) this.flush();
      this.port.postMessage({ finished: true });
    };
  }
  flush() {
    const samples = this.samples.slice(0, this.length);
    this.length = 0;
    this.port.postMessage({ samples }, [samples.buffer]);
  }
  process(inputs) {
    if (this.stopped || sampleRate < 16_000) return !this.stopped;
    const mono = inputs[0][0];
    if (!mono) return true;
    for (const sample of mono) {
      const used = Math.min(16_000, sampleRate - this.width);
      this.area += sample * used;
      this.width += used;
      if (this.width === sampleRate) {
        this.samples[this.length++] = this.area / sampleRate;
        if (this.length === this.samples.length) this.flush();
        this.width = 16_000 - used;
        this.area = sample * this.width;
      }
    }
    return true;
  }
}
registerProcessor("ffcrate-live-pcm", LivePcm);
