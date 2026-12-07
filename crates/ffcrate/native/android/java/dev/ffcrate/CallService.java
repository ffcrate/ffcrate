package dev.ffcrate;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.telecom.CallAudioState;
import android.telecom.Connection;
import android.telecom.ConnectionRequest;
import android.telecom.ConnectionService;
import android.telecom.DisconnectCause;
import android.telecom.PhoneAccount;
import android.telecom.PhoneAccountHandle;
import android.telecom.TelecomManager;
import android.telecom.VideoProfile;
import android.app.Person;
import android.content.pm.PackageManager;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;

public final class CallService extends ConnectionService {
    private static final String CHANNEL = "ffcrate.incoming-calls";
    private static final String ID = "dev.ffcrate.call.id";
    private static final String NAME = "dev.ffcrate.call.name";
    private static final String VIDEO = "dev.ffcrate.call.video";
    private static final int NOTICE = 1;
    private static final int MAX_EVENTS = 48;
    private static final Map<String, ActiveCall> calls = new LinkedHashMap<>();
    private static SystemServices.Result listener;
    private static long listenerWindow;

    static boolean available(Context context) {
        return Build.VERSION.SDK_INT >= 26 && context.getSystemService(TelecomManager.class) != null
            && context.getPackageManager().hasSystemFeature(PackageManager.FEATURE_TELECOM);
    }

    private static PhoneAccountHandle account(Context context) {
        return new PhoneAccountHandle(new ComponentName(context, CallService.class), "ffcrate-calls");
    }

    private static TelecomManager manager(Context context) {
        return context.getSystemService(TelecomManager.class);
    }

    static void register(Context context) {
        PhoneAccount target = PhoneAccount.builder(account(context), context.getApplicationInfo().loadLabel(context.getPackageManager()))
            .setCapabilities(PhoneAccount.CAPABILITY_SELF_MANAGED | PhoneAccount.CAPABILITY_VIDEO_CALLING)
            .addSupportedUriScheme(PhoneAccount.SCHEME_SIP).build();
        manager(context).registerPhoneAccount(target);
    }

    static void close(long window) {
        if (listenerWindow == window) { listener = null; listenerWindow = 0; }
    }

    static void command(Context context, long window, String[] args, SystemServices.Result result) {
        if (!available(context)) { result.send("unsupported", "Android Telecom is unavailable"); return; }
        String verb = args[1];
        SharedPreferences store = ledger(context);
        switch (verb) {
            case "register":
                register(context);
                result.send("ready");
                return;
            case "watch":
                listener = result;
                listenerWindow = window;
                result.send("ready", "registered", "");
                store.getAll().entrySet().stream().filter(entry -> entry.getKey().startsWith("event:"))
                    .sorted(Map.Entry.comparingByKey()).forEach(entry -> result.send("ready", SystemPacket.read((String)entry.getValue())));
                return;
            case "stop":
                close(window);
                result.send("ready");
                return;
            case "voip":
                result.send("unsupported", "Use an Android push transport for VoIP");
                return;
        }
        String id = checkedId(args[2]);
        if ("ack".equals(verb)) {
            SharedPreferences.Editor editor = store.edit();
            for (String key : store.getAll().keySet()) if (key.startsWith("event:") && key.endsWith(":" + id)) editor.remove(key);
            editor.apply();
            result.send("ready");
            return;
        }
        if ("incoming".equals(verb) || "outgoing".equals(verb)) {
            request(context, id, args[3], "1".equals(args[4]), "incoming".equals(verb));
            result.send("ready");
            return;
        }
        ActiveCall call = calls.get(id);
        if (call == null) { result.send("failed", "Unknown call"); return; }
        switch (verb) {
            case "accept": call.onAnswer(); break;
            case "decline": call.onReject(); break;
            case "end": call.onDisconnect(); break;
            case "connected": call.setActive(); break;
            case "hold":
                if ("1".equals(args[3])) call.onHold(); else call.onUnhold();
                break;
            case "mute":
                emit(context, false, "mute", id, "1".equals(args[3]) ? "1" : "0");
                break;
            case "route":
                int route;
                switch (args[3]) {
                    case "speaker": route = CallAudioState.ROUTE_SPEAKER; break;
                    case "earpiece": route = CallAudioState.ROUTE_EARPIECE; break;
                    case "wired": route = CallAudioState.ROUTE_WIRED_HEADSET; break;
                    case "bluetooth": route = CallAudioState.ROUTE_BLUETOOTH; break;
                    case "system": route = CallAudioState.ROUTE_WIRED_OR_EARPIECE; break;
                    default: result.send("failed", "Unknown call audio route"); return;
                }
                call.setAudioRoute(route);
                break;
            default: result.send("failed", "Unknown call operation"); return;
        }
        result.send("ready");
    }

    static void request(Context context, String id, String name, boolean video, boolean incoming) {
        id = checkedId(id);
        if (name.isEmpty() || name.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 256)
            throw new IllegalArgumentException("Invalid caller name");
        register(context);
        Bundle data = new Bundle();
        data.putString(ID, id);
        data.putString(NAME, name);
        data.putBoolean(VIDEO, video);
        if (incoming) {
            manager(context).addNewIncomingCall(account(context), data);
        } else {
            Bundle extras = new Bundle();
            extras.putParcelable(TelecomManager.EXTRA_PHONE_ACCOUNT_HANDLE, account(context));
            extras.putBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS, data);
            manager(context).placeCall(Uri.fromParts("sip", id + "@ffcrate.invalid", null), extras);
        }
    }

    @Override public Connection onCreateIncomingConnection(PhoneAccountHandle account, ConnectionRequest request) {
        return create(request, true);
    }
    @Override public Connection onCreateOutgoingConnection(PhoneAccountHandle account, ConnectionRequest request) {
        return create(request, false);
    }
    @Override public void onCreateIncomingConnectionFailed(PhoneAccountHandle account, ConnectionRequest request) { failed(request); }
    @Override public void onCreateOutgoingConnectionFailed(PhoneAccountHandle account, ConnectionRequest request) { failed(request); }

    private Connection create(ConnectionRequest request, boolean incoming) {
        Bundle extras = metadata(request);
        String id = extras.getString(ID);
        if (id == null || calls.containsKey(id)) return Connection.createFailedConnection(new DisconnectCause(DisconnectCause.ERROR));
        String name = extras.getString(NAME, "Call");
        ActiveCall call = new ActiveCall(this, id, name, extras.getBoolean(VIDEO));
        calls.put(id, call);
        if (incoming) call.setRinging(); else call.setDialing();
        emit(this, true, incoming ? "incoming" : "start", id);
        return call;
    }

    private void failed(ConnectionRequest request) {
        String id = metadata(request).getString(ID);
        if (id != null) emit(this, true, "failed", id);
    }

    private static Bundle metadata(ConnectionRequest request) {
        Bundle extras = request.getExtras();
        if (extras == null) return Bundle.EMPTY;
        Bundle nested = extras.getBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS);
        return nested == null ? extras : nested;
    }

    private static SharedPreferences ledger(Context context) {
        return context.getSharedPreferences("ffcrate-call-actions", Context.MODE_PRIVATE);
    }

    static String checkedId(String text) {
        if (text == null || !text.matches("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}"))
            throw new IllegalArgumentException("Invalid call ID");
        return text.toLowerCase(Locale.ROOT);
    }

    private static void emit(Context context, boolean durable, String kind, String... args) {
        String[] parts = new String[args.length + 2];
        parts[0] = kind;
        parts[1] = durable ? UUID.randomUUID().toString() : "";
        System.arraycopy(args, 0, parts, 2, args.length);
        if (durable) {
            SharedPreferences store = ledger(context);
            SharedPreferences.Editor editor = store.edit();
            String[] keys = store.getAll().keySet().stream().filter(key -> key.startsWith("event:")).sorted().toArray(String[]::new);
            for (int i = 0; i <= keys.length - MAX_EVENTS; i++) editor.remove(keys[i]);
            long sequence = store.getLong("sequence", 0) + 1;
            editor.putLong("sequence", sequence).putString(String.format(Locale.ROOT, "event:%020d:%s", sequence, parts[1]),
                SystemPacket.send(kind, Arrays.copyOfRange(parts, 1, parts.length))).apply();
        }
        if (listener != null) listener.send("ready", parts);
    }

    private static final class ActiveCall extends Connection {
        final Context context;
        final String id, label;
        boolean answered;
        Boolean muted;
        ActiveCall(Context context, String id, String label, boolean video) {
            this.context = context.getApplicationContext();
            this.id = id;
            this.label = label;
            setConnectionProperties(PROPERTY_SELF_MANAGED);
            setConnectionCapabilities(CAPABILITY_SUPPORT_HOLD | CAPABILITY_HOLD | CAPABILITY_MUTE);
            setAudioModeIsVoip(true);
            setCallerDisplayName(label, TelecomManager.PRESENTATION_ALLOWED);
            setVideoState(video ? VideoProfile.STATE_BIDIRECTIONAL : VideoProfile.STATE_AUDIO_ONLY);
        }

        @Override public void onShowIncomingCallUi() {
            NotificationManager notifications = context.getSystemService(NotificationManager.class);
            if (notifications == null) return;
            NotificationChannel channel = new NotificationChannel(CHANNEL, "Incoming calls", NotificationManager.IMPORTANCE_HIGH);
            notifications.createNotificationChannel(channel);
            PendingIntent reject = button("decline"), accept = button("answer");
            Notification.Builder builder = new Notification.Builder(context, CHANNEL)
                .setSmallIcon(android.R.drawable.sym_call_incoming).setCategory(Notification.CATEGORY_CALL)
                .setVisibility(Notification.VISIBILITY_PRIVATE).setOngoing(true).setTimeoutAfter(60_000);
            if (Build.VERSION.SDK_INT >= 31) {
                builder.setStyle(Notification.CallStyle.forIncomingCall(new Person.Builder().setName(label).build(), reject, accept));
            } else {
                builder.setContentTitle(label).setContentText("Incoming call")
                    .addAction(new Notification.Action.Builder(null, "Decline", reject).build())
                    .addAction(new Notification.Action.Builder(null, "Answer", accept).build());
            }
            notifications.notify(id, NOTICE, builder.build());
        }

        private PendingIntent button(String command) {
            Intent intent = new Intent(context, Buttons.class).setAction(command).setData(Uri.fromParts("ffcrate-call", id, null)).putExtra(ID, id);
            return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        }
        private void dismiss() {
            NotificationManager notifications = context.getSystemService(NotificationManager.class);
            if (notifications != null) notifications.cancel(id, NOTICE);
        }
        @Override public void onAnswer() {
            if (!answered) { answered = true; dismiss(); emit(context, true, "answer", id); }
        }
        @Override public void onAnswer(int state) { setVideoState(state); onAnswer(); }
        @Override public void onReject() { end(DisconnectCause.REJECTED); }
        @Override public void onDisconnect() { end(DisconnectCause.LOCAL); }
        @Override public void onAbort() { end(DisconnectCause.CANCELED); }
        @Override public void onHold() { setOnHold(); emit(context, false, "hold", id, "1"); }
        @Override public void onUnhold() { setActive(); emit(context, false, "hold", id, "0"); }
        @Override public void onCallAudioStateChanged(CallAudioState state) {
            String route;
            switch (state.getRoute()) {
                case CallAudioState.ROUTE_SPEAKER: route = "speaker"; break;
                case CallAudioState.ROUTE_EARPIECE: route = "earpiece"; break;
                case CallAudioState.ROUTE_WIRED_HEADSET: route = "wired"; break;
                case CallAudioState.ROUTE_BLUETOOTH: route = "bluetooth"; break;
                default: route = "system"; break;
            }
            emit(context, false, "route", id, route);
            if (muted == null || muted != state.isMuted()) {
                muted = state.isMuted();
                emit(context, false, "mute", id, muted ? "1" : "0");
            }
        }
        private void end(int cause) {
            dismiss();
            setDisconnected(new DisconnectCause(cause));
            destroy();
            calls.remove(id);
            emit(context, true, "end", id);
        }
    }

    public static final class Buttons extends BroadcastReceiver {
        @Override public void onReceive(Context context, Intent intent) {
            ActiveCall call = calls.get(intent.getStringExtra(ID));
            if (call != null) {
                if ("answer".equals(intent.getAction())) call.onAnswer();
                else if ("decline".equals(intent.getAction())) call.onReject();
            }
        }
    }
}
