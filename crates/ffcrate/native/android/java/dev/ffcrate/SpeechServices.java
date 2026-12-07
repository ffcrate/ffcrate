package dev.ffcrate;

import android.Manifest;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.speech.ModelDownloadListener;
import android.speech.RecognitionListener;
import android.speech.RecognitionSupport;
import android.speech.RecognitionSupportCallback;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;
import android.speech.tts.TextToSpeech;
import android.speech.tts.Voice;
import java.util.ArrayList;
import java.util.Locale;
import java.util.UUID;

final class SpeechServices {
    private static final int MICROPHONE = 0x7f61;
    private final MobileActivity activity;
    private SpeechRecognizer recognizer;
    private long owner;
    private TextToSpeech tts;
    private boolean ready;
    private final ArrayList<Invocation> waiting = new ArrayList<>();
    private Runnable pending;

    private interface Command { void apply(TextToSpeech tts); }
    private static final class Invocation {
        final Command command;
        final SystemServices.Result result;
        Invocation(Command command, SystemServices.Result result) { this.command = command; this.result = result; }
    }

    SpeechServices(MobileActivity activity) { this.activity = activity; }

    void dispatch(long window, String[] args, SystemServices.Result result) {
        switch (args[1]) {
            case "voices": withSpeech(tts -> {
                ArrayList<String> values = new ArrayList<>();
                if (tts.getVoices() != null) for (Voice voice : tts.getVoices()) {
                    if (voice.isNetworkConnectionRequired()) continue;
                    values.add(voice.getName()); values.add(voice.getName()); values.add(voice.getLocale().toLanguageTag());
                    if (values.size() >= 768) break;
                }
                result.send("ready", values.toArray(new String[0]));
            }, result); return;
            case "speak": withSpeech(tts -> {
                Voice selected = null;
                Locale locale = Locale.forLanguageTag(args[3]);
                if (tts.getVoices() != null) for (Voice voice : tts.getVoices()) {
                    if (voice.isNetworkConnectionRequired()) continue;
                    if ((!args[4].isEmpty() && args[4].equals(voice.getName()))
                        || (args[4].isEmpty() && locale.getLanguage().equals(voice.getLocale().getLanguage()))) {
                        selected = voice; break;
                    }
                }
                if (selected == null || tts.setVoice(selected) == TextToSpeech.ERROR) {
                    result.send("unsupported", "No local voice is installed for this language"); return;
                }
                tts.setSpeechRate(Float.parseFloat(args[5]));
                tts.setPitch(Float.parseFloat(args[6]));
                if (tts.speak(args[2], TextToSpeech.QUEUE_ADD, null, UUID.randomUUID().toString()) == TextToSpeech.ERROR)
                    result.send("failed", "Speech could not be queued");
                else result.send("ready");
            }, result); return;
            case "silent": if (tts != null) tts.stop(); result.send("ready"); return;
            case "cancel": close(window); result.send("ready"); return;
            case "finish": if (recognizer != null && window == owner) recognizer.stopListening(); result.send("ready"); return;
            case "model": case "install": model(args[1], args[2], result); return;
            case "listen":
                if (Build.VERSION.SDK_INT < 31 || !SpeechRecognizer.isOnDeviceRecognitionAvailable(activity)) {
                    result.send("unsupported", "No on-device Android recognizer is installed"); return;
                }
                if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                    if (pending != null) { result.send("failed", "A microphone permission request is pending"); return; }
                    pending = () -> {
                        if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED)
                            listen(window, args[2], result);
                        else result.send("denied", "Microphone permission was denied");
                    };
                    activity.requestPermissions(new String[] { Manifest.permission.RECORD_AUDIO }, MICROPHONE);
                } else listen(window, args[2], result);
                return;
            default: result.send("unsupported", "The Android recognizer accepts microphone input");
        }
    }

    boolean permission(int code) {
        if (code != MICROPHONE) return false;
        Runnable start = pending;
        pending = null;
        if (start != null) start.run();
        return true;
    }

    private void withSpeech(Command command, SystemServices.Result result) {
        if (ready) { command.apply(tts); return; }
        waiting.add(new Invocation(command, result));
        if (tts != null) return;
        tts = new TextToSpeech(activity, status -> activity.runOnUiThread(() -> {
            ready = status == TextToSpeech.SUCCESS && tts != null;
            ArrayList<Invocation> commands = new ArrayList<>(waiting);
            waiting.clear();
            for (Invocation invocation : commands) {
                try {
                    if (ready) invocation.command.apply(tts);
                    else invocation.result.send("unsupported", "No system speech engine");
                } catch (RuntimeException error) { invocation.result.send("failed", "Speech synthesis failed"); }
            }
        }));
    }

    private static Intent language(String tag) {
        return new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, tag)
            .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true);
    }

    private void model(String command, String tag, SystemServices.Result result) {
        if (Build.VERSION.SDK_INT < 33 || !SpeechRecognizer.isOnDeviceRecognitionAvailable(activity)) {
            result.send("unsupported", "Speech model management requires an on-device recognizer on Android 13"); return;
        }
        SpeechRecognizer engine = SpeechRecognizer.createOnDeviceSpeechRecognizer(activity);
        Intent settings = language(tag);
        if ("install".equals(command)) {
            if (Build.VERSION.SDK_INT >= 34) {
                engine.triggerModelDownload(settings, activity.getMainExecutor(), new ModelDownloadListener() {
                    @Override public void onProgress(int progress) { result.send("ready", "downloading"); }
                    @Override public void onSuccess() { result.send("ready", "available"); engine.destroy(); }
                    @Override public void onScheduled() { result.send("ready", "downloading"); engine.destroy(); }
                    @Override public void onError(int code) { result.send("failed", "Model download failed (" + code + ")"); engine.destroy(); }
                });
            } else {
                engine.triggerModelDownload(settings);
                result.send("ready", "downloading");
                engine.destroy();
            }
            return;
        }
        engine.checkRecognitionSupport(settings, activity.getMainExecutor(), new RecognitionSupportCallback() {
            @Override public void onSupportResult(RecognitionSupport support) {
                String state = support.getInstalledOnDeviceLanguages().contains(tag) ? "available"
                    : support.getPendingOnDeviceLanguages().contains(tag) ? "downloading"
                    : support.getSupportedOnDeviceLanguages().contains(tag) ? "downloadable" : "unavailable";
                result.send("ready", state);
                engine.destroy();
            }
            @Override public void onError(int code) {
                result.send("unsupported", "The system recognizer could not report model support");
                engine.destroy();
            }
        });
    }

    private void listen(long window, String tag, SystemServices.Result result) {
        stop();
        SpeechRecognizer engine = SpeechRecognizer.createOnDeviceSpeechRecognizer(activity);
        recognizer = engine;
        owner = window;
        engine.setRecognitionListener(new RecognitionListener() {
            @Override public void onReadyForSpeech(Bundle settings) {}
            @Override public void onBeginningOfSpeech() {}
            @Override public void onRmsChanged(float volume) {}
            @Override public void onBufferReceived(byte[] bytes) {}
            @Override public void onEndOfSpeech() {}
            @Override public void onEvent(int kind, Bundle event) {}
            @Override public void onPartialResults(Bundle values) { transcript(values, false); }
            @Override public void onResults(Bundle values) {
                if (recognizer == engine) { transcript(values, true); result.send("ready", "ended"); stop(); }
            }
            @Override public void onError(int code) {
                if (recognizer != engine) return;
                result.send(code == SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS ? "denied" : "failed",
                    "Recognition ended (" + code + ")");
                stop();
            }
            private void transcript(Bundle values, boolean last) {
                if (recognizer != engine) return;
                ArrayList<String> alternatives = values.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
                if (alternatives == null || alternatives.isEmpty()) return;
                float[] confidence = values.getFloatArray(SpeechRecognizer.CONFIDENCE_SCORES);
                result.send("ready", last ? "final" : "partial", alternatives.get(0),
                    confidence != null && confidence.length != 0 ? Float.toString(confidence[0]) : "");
            }
        });
        engine.startListening(language(tag));
        result.send("ready", "listening");
    }

    private void stop() {
        SpeechRecognizer old = recognizer;
        recognizer = null;
        if (old != null) old.destroy();
    }
    void close(long window) { if (owner == window) stop(); }
    void dispose() {
        stop();
        pending = null;
        waiting.clear();
        if (tts != null) tts.shutdown();
        tts = null;
        ready = false;
    }
}
