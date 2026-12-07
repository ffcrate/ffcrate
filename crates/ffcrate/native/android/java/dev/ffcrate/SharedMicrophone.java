package dev.ffcrate;

import android.Manifest;
import android.content.pm.PackageManager;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.os.Handler;
import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;

/** One device input feeds both the live PCM observer and a bounded WAV recording. */
final class SharedMicrophone {
    static final int PERMISSION = 0x7f39;
    private static final long FILE_LIMIT = 96 * 1024 * 1024;
    private final MobileActivity activity;
    private final Handler main;
    private final Map<String, Capture> captures = new HashMap<>();
    private Capture permission;
    private boolean closed;

    SharedMicrophone(MobileActivity activity, Handler main) { this.activity = activity; this.main = main; }

    boolean owns(long window, String id) { return captures.containsKey(key(window, id)); }

    private static String key(long window, String id) { return Long.toUnsignedString(window) + ":" + id; }

    void command(long window, String[] fields, SystemServices.Result result) throws Exception {
        String verb = fields[1], id = fields[2], key = key(window, id);
        if (!id.matches("[1-9][0-9]{0,19}")) throw new IllegalArgumentException("Invalid media stream identity");
        Capture capture = captures.get(key);
        if ("capture".equals(verb)) {
            if (!"microphone".equals(fields[3])) { result.send("unsupported", "This media source is unavailable"); return; }
            if (closed || capture != null || !captures.isEmpty()) throw new IllegalStateException("A shared microphone is already active");
            capture = new Capture(key, id, result);
            captures.put(key, capture);
            if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                permission = capture;
                activity.requestPermissions(new String[] { Manifest.permission.RECORD_AUDIO }, PERMISSION);
            } else capture.start();
            return;
        }
        if ("close".equals(verb)) {
            if (capture != null) {
                captures.remove(key);
                capture.stop();
            }
            result.send("ready");
            return;
        }
        if (capture == null || !capture.open) { result.send("failed", "The shared microphone is unavailable"); return; }
        switch (verb) {
            case "pcm": capture.observer = result; return;
            case "stop_pcm": capture.observer = null; break;
            case "audio": capture.enabled = "1".equals(fields[3]); break;
            case "recording_formats": result.send("ready", "recording_formats", "wav-pcm"); return;
            case "record":
                if (fields.length > 3 && !"wav-pcm".equals(fields[3])) {
                    result.send("unsupported", "The microphone records PCM16 WAV"); return;
                }
                capture.begin(); break;
            case "finish_recording":
                result.send("ready", capture.finish().getAbsolutePath(), "audio/wav");
                return;
            default: result.send("unsupported", "This source only has audio"); return;
        }
        result.send("ready");
    }

    void permission() {
        Capture pending = permission;
        permission = null;
        if (pending == null || captures.get(pending.key) != pending) return;
        if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) pending.start();
        else {
            captures.remove(pending.key);
            pending.ready.send("denied", "Microphone permission was denied");
        }
    }

    void close(long window) {
        String prefix = Long.toUnsignedString(window) + ":";
        for (String key : new ArrayList<>(captures.keySet()))
            if (key.startsWith(prefix)) captures.remove(key).stop();
    }

    void dispose() {
        closed = true;
        for (Capture capture : captures.values()) capture.stop();
        captures.clear();
        permission = null;
    }

    private final class Capture {
        final String key, id;
        final SystemServices.Result ready;
        volatile SystemServices.Result observer;
        volatile boolean open, stopped, enabled = true;
        int rate, pending;
        File file;
        RandomAccessFile recording;
        long bytes, sequence;
        IOException writeError;

        Capture(String key, String id, SystemServices.Result ready) { this.key = key; this.id = id; this.ready = ready; }

        void start() { new Thread(this::run, "ffcrate-microphone").start(); }

        void run() {
            AudioRecord source = null;
            try {
                for (int candidate : new int[] {48000, 44100, 16000}) {
                    int minimum = AudioRecord.getMinBufferSize(candidate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
                    if (minimum <= 0) continue;
                    source = new AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, candidate, AudioFormat.CHANNEL_IN_MONO,
                        AudioFormat.ENCODING_PCM_16BIT, Math.max(minimum * 2, candidate / 5));
                    if (source.getState() == AudioRecord.STATE_INITIALIZED) { rate = candidate; break; }
                    source.release(); source = null;
                }
                if (source == null) throw new IOException("Could not initialize the microphone");
                if (stopped) return;
                source.startRecording();
                if (source.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) throw new IOException("Could not start the microphone");
                open = true;
                main.post(() -> {
                    if (current()) ready.send("ready", "stream", id, "1", "0");
                });
                short[] samples = new short[rate / 50];
                byte[] pcm = new byte[samples.length * 2];
                while (!stopped) {
                    int count = source.read(samples, 0, samples.length, AudioRecord.READ_BLOCKING);
                    if (count < 0) throw new IOException("AudioRecord read failed (" + count + ")");
                    if (count == 0) continue;
                    for (int index = 0; index < count; index++) {
                        int value = enabled ? samples[index] : 0;
                        pcm[2 * index] = (byte)value;
                        pcm[2 * index + 1] = (byte)(value >>> 8);
                    }
                    publish(pcm, count * 2);
                }
            } catch (Exception error) {
                main.post(() -> {
                    if (current()) {
                        captures.remove(key);
                        if (open) ready.send("ready", "track_ended", id, "audio");
                        else ready.send("failed", SystemServices.message(error));
                    }
                });
            } finally {
                if (source != null) {
                    if (source.getRecordingState() == AudioRecord.RECORDSTATE_RECORDING) source.stop();
                    source.release();
                }
                abortRecording();
            }
        }

        private boolean current() { return captures.get(key) == this && !stopped; }

        private synchronized void publish(byte[] pcm, int count) {
            if (stopped) return;
            if (recording != null && writeError == null && bytes < FILE_LIMIT) {
                try {
                    int allowed = (int)Math.min(count, FILE_LIMIT - bytes);
                    recording.write(pcm, 0, allowed);
                    bytes += allowed;
                } catch (IOException error) { writeError = error; }
            }
            SystemServices.Result callback = observer;
            long generation = ++sequence;
            if (callback == null || pending >= 5) return;
            pending++;
            StringBuilder packet = new StringBuilder(count * 2);
            for (int i = 0; i < count; i++) packet.append(Character.forDigit((pcm[i] & 255) >>> 4, 16)).append(Character.forDigit(pcm[i] & 15, 16));
            String data = packet.toString();
            main.post(() -> {
                synchronized (this) { pending--; }
                if (current() && observer == callback) callback.send("ready", "pcm", id, Integer.toString(rate), Long.toString(generation), data);
            });
        }

        synchronized void begin() throws IOException {
            if (recording != null) throw new IOException("This stream is already recording");
            file = File.createTempFile("ffcrate-microphone-", ".wav", activity.getCacheDir());
            try {
                recording = new RandomAccessFile(file, "rw");
                recording.write(new byte[44]);
            } catch (IOException error) { abortRecording(); throw error; }
            bytes = 0;
            writeError = null;
        }

        synchronized File finish() throws IOException {
            if (recording == null) throw new IOException("There is no recording to finish");
            File result = file;
            try {
                if (writeError != null) throw writeError;
                if (bytes == 0) throw new IOException("No audio has been recorded");
                recording.seek(0);
                recording.writeBytes("RIFF");
                recording.writeInt(Integer.reverseBytes((int)(36 + bytes)));
                recording.writeBytes("WAVEfmt ");
                recording.writeInt(Integer.reverseBytes(16));
                recording.writeShort(Short.reverseBytes((short)1));
                recording.writeShort(Short.reverseBytes((short)1));
                recording.writeInt(Integer.reverseBytes(rate));
                recording.writeInt(Integer.reverseBytes(rate * 2));
                recording.writeShort(Short.reverseBytes((short)2));
                recording.writeShort(Short.reverseBytes((short)16));
                recording.writeBytes("data");
                recording.writeInt(Integer.reverseBytes((int)bytes));
                recording.close();
                recording = null;
                file = null;
                return result;
            } catch (IOException error) { abortRecording(); throw error; }
        }

        synchronized void abortRecording() {
            if (recording != null) try { recording.close(); } catch (IOException ignored) {}
            if (file != null) file.delete();
            recording = null;
            file = null;
        }

        void stop() { stopped = true; observer = null; abortRecording(); }
    }
}
