class MediaPcm extends AudioWorkletProcessor {
  samples = new Int16Array(2048);
  position = 0;
  sequence = 0;

  process(inputs) {
    const audio = inputs[0]?.[0];
    if (!audio) return true;
    for (const sample of audio) {
      this.samples[this.position++] = Math.trunc(Math.max(-1, Math.min(1, sample)) * (sample < 0 ? 32768 : 32767));
      if (this.position === this.samples.length) {
        this.port.postMessage({ samples: this.samples, rate: sampleRate, sequence: this.sequence++ }, [this.samples.buffer]);
        this.samples = new Int16Array(2048);
        this.position = 0;
      }
    }
    return true;
  }
}
registerProcessor("ffcrate-media-pcm", MediaPcm);
