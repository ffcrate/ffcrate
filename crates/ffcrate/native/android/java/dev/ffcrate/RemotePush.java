package dev.ffcrate;

import android.app.BroadcastOptions;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ResolveInfo;
import android.net.Uri;
import android.os.Binder;
import android.os.Build;
import android.os.IBinder;
import android.os.Handler;
import android.os.Looper;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.ArrayBlockingQueue;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.UUID;

/** UnifiedPush connector. The application receives encrypted content unchanged. */
public final class RemotePush extends BroadcastReceiver {
    private static final String DISTRIBUTOR = "org.unifiedpush.android.distributor.";
    private static final String CONNECTOR = "org.unifiedpush.android.connector.";
    private static final String MESSAGE = "message:";
    private static final String SEEN = "seen:";
    private static final int CAPACITY = 64;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final ThreadPoolExecutor CONTENT = new ThreadPoolExecutor(1, 2, 15, TimeUnit.SECONDS,
        new ArrayBlockingQueue<>(8), task -> new Thread(task, "ffcrate-push-content"));
    private static SystemServices.Result listener;
    private static long listenerWindow;

    private static SharedPreferences state(Context context) {
        return context.getSharedPreferences("ffcrate-unifiedpush", Context.MODE_PRIVATE);
    }

    static void close(long window) {
        if (listenerWindow == window) { listener = null; listenerWindow = 0; }
    }

    private static Map<String, String> distributors(Context context) {
        Map<String, String> packages = new LinkedHashMap<>();
        for (ResolveInfo receiver : context.getPackageManager().queryBroadcastReceivers(new Intent(DISTRIBUTOR + "REGISTER"), 0)) {
            if (receiver.activityInfo != null && receiver.activityInfo.exported) {
                packages.put(receiver.activityInfo.packageName, receiver.loadLabel(context.getPackageManager()).toString());
            }
        }
        return packages;
    }

    static void command(Context context, long window, String[] args, SystemServices.Result reply) {
        SharedPreferences store = state(context);
        String verb = args[1], token = store.getString("token", ""), distributor = store.getString("distributor", "");
        switch (verb) {
            case "key_material": case "decrypt": {
                if (Build.VERSION.SDK_INT < 31) { reply.send("unsupported", "Web Push content keys need Android 12"); return; }
                byte[] encrypted = "decrypt".equals(verb) && args.length == 3 ? unhex(args[2]) : null;
                if ("decrypt".equals(verb) && encrypted == null) { reply.send("failed", "Invalid encrypted Web Push payload"); return; }
                CONTENT.execute(() -> {
                    try {
                        String[] result;
                        if (encrypted == null) result = PushContent.keys(context);
                        else {
                            byte[] clear = PushContent.decrypt(context, encrypted);
                            try { result = new String[] {"decrypted", hex(clear)}; }
                            finally { Arrays.fill(clear, (byte)0); }
                        }
                        MAIN.post(() -> reply.send("ready", result));
                    } catch (Exception error) { MAIN.post(() -> reply.send("failed", "Could not read authenticated Web Push content")); }
                });
                return;
            }
            case "presentation": {
                if (args.length < 3 || Build.VERSION.SDK_INT < 31) { reply.send("unsupported", "Background presentation needs Android 12"); return; }
                PushPresentation.configure(context, args[2], Arrays.copyOfRange(args, 3, args.length));
                reply.send("ready");
                return;
            }
            case "distributors": {
                ArrayList<String> values = new ArrayList<>();
                values.add("distributors");
                distributors(context).forEach((name, title) -> { values.add(name); values.add(title); });
                reply.send("ready", values.toArray(new String[0]));
                return;
            }
            case "register": {
                String selected = args[2], vapid = args[3], purpose = args[4];
                if (!distributors(context).containsKey(selected) || (!vapid.isEmpty() && !vapid.matches("[A-Za-z0-9_-]{87}"))
                    || purpose.getBytes(StandardCharsets.UTF_8).length > 100) {
                    reply.send("failed", "Invalid UnifiedPush registration");
                    return;
                }
                boolean changed = !selected.equals(distributor) || !vapid.equals(store.getString("vapid", ""));
                if (changed && !token.isEmpty()) dispatch(context, distributor, "UNREGISTER", token, "", "", "");
                if (changed || token.isEmpty()) {
                    token = UUID.randomUUID().toString();
                    boolean written = store.edit().clear().putString("token", token).putString("distributor", selected).putString("vapid", vapid).commit();
                    if (!written) { reply.send("failed", "Could not persist push registration"); return; }
                }
                dispatch(context, selected, "REGISTER", token, "", vapid, purpose);
                reply.send("ready", "pending");
                return;
            }
            case "watch": {
                listenerWindow = window;
                listener = reply;
                String endpoint = store.getString("endpoint", "");
                if (endpoint.isEmpty()) send("pending"); else send("endpoint", endpoint);
                store.getAll().entrySet().stream().filter(entry -> entry.getKey().startsWith(MESSAGE))
                    .sorted(Map.Entry.comparingByKey()).forEach(entry -> send(SystemPacket.read((String)entry.getValue())));
                return;
            }
            case "stop":
                close(window);
                break;
            case "unregister":
                if (!token.isEmpty()) dispatch(context, distributor, "UNREGISTER", token, "", "", "");
                if (!store.edit().clear().commit()) { reply.send("failed", "Could not remove push registration"); return; }
                send("unregistered");
                break;
            case "ack": {
                String receipt = args[2];
                if (!receipt.matches("[0-9a-f]{64}")) { reply.send("failed", "Invalid push receipt"); return; }
                SharedPreferences.Editor change = store.edit();
                for (String key : store.getAll().keySet()) if (key.startsWith(MESSAGE) && key.endsWith(":" + receipt)) change.remove(key);
                change.apply();
                break;
            }
            default: reply.send("failed", "Unknown push operation"); return;
        }
        reply.send("ready");
    }

    private static void dispatch(Context context, String distributor, String verb, String token, String id, String vapid, String purpose) {
        Intent request = new Intent(DISTRIBUTOR + verb).setPackage(distributor).putExtra("token", token);
        if (!id.isEmpty()) request.putExtra("id", id);
        if (!vapid.isEmpty()) request.putExtra("vapid", vapid);
        if (!purpose.isEmpty()) request.putExtra("message", purpose);
        if (Build.VERSION.SDK_INT >= 34) {
            BroadcastOptions options = BroadcastOptions.makeBasic();
            options.setShareIdentityEnabled(true);
            context.sendBroadcast(request, null, options.toBundle());
        } else {
            Intent dummy = new Intent(DISTRIBUTOR + "IDENTITY").setPackage("org.unifiedpush.dummy_app");
            PendingIntent source = PendingIntent.getBroadcast(context, 0, dummy, PendingIntent.FLAG_IMMUTABLE);
            context.sendBroadcast(request.putExtra("pi", source));
        }
    }

    private static void send(String... values) {
        if (listener != null) listener.send("ready", values);
    }

    @Override public void onReceive(Context context, Intent intent) {
        try {
            SharedPreferences store = state(context);
            String distributor = store.getString("distributor", ""), token = store.getString("token", "");
            String supplied = intent.getStringExtra("token"), action = intent.getAction();
            if (distributor.isEmpty() || token.isEmpty() || supplied == null || supplied.length() > 100 || action == null
                || !MessageDigest.isEqual(bytes(token), bytes(supplied))) return;
            if (Build.VERSION.SDK_INT >= 34) {
                String sender = getSentFromPackage();
                if (sender != null && !distributor.equals(sender)) return;
            }
            String id = intent.getStringExtra("id");
            if (id == null) id = "";
            if (bytes(id).length > 100) return;
            switch (action) {
                case CONNECTOR + "NEW_ENDPOINT": {
                    String endpoint = intent.getStringExtra("endpoint");
                    if (endpoint == null || bytes(endpoint).length > 1000) return;
                    Uri url = Uri.parse(endpoint);
                    if (!"https".equals(url.getScheme()) || url.getHost() == null || url.getUserInfo() != null || url.getFragment() != null) return;
                    if (!store.edit().putString("endpoint", endpoint).commit()) return;
                    send("endpoint", endpoint);
                    break;
                }
                case CONNECTOR + "MESSAGE": {
                    byte[] content = intent.getByteArrayExtra("bytesMessage");
                    if (content == null || content.length < 1 || content.length > 4096) return;
                    String receipt = digest(content);
                    if (!store.contains(SEEN + receipt)) {
                        String[] keys = store.getAll().keySet().stream().filter(key -> key.startsWith(MESSAGE)).sorted().toArray(String[]::new);
                        // Let the distributor retry when unread storage is at capacity.
                        if (keys.length >= CAPACITY) return;
                        long sequence = store.getLong("sequence", 0) + 1;
                        String key = String.format(java.util.Locale.ROOT, "%s%020d:%s", MESSAGE, sequence, receipt);
                        String encoded = hex(content);
                        SharedPreferences.Editor change = store.edit().putLong("sequence", sequence)
                            .putLong(SEEN + receipt, sequence).putString(key, SystemPacket.send("message", receipt, encoded));
                        for (Map.Entry<String, ?> seen : store.getAll().entrySet()) {
                            if (seen.getKey().startsWith(SEEN) && seen.getValue() instanceof Long && (Long)seen.getValue() <= sequence - 256) change.remove(seen.getKey());
                        }
                        if (!change.commit()) return;
                        send("message", receipt, encoded);
                        if (Build.VERSION.SDK_INT >= 31 && PushPresentation.configured(context)) {
                            PendingResult finished = goAsync();
                            try {
                                CONTENT.execute(() -> {
                                    try { PushPresentation.deliver(context.getApplicationContext(), content, receipt); }
                                    catch (Exception ignored) { /* Typed ingestion remains available for the application. */ }
                                    finally { finished.finish(); }
                                });
                            } catch (RuntimeException backpressure) { finished.finish(); }
                        }
                    }
                    break;
                }
                case CONNECTOR + "REGISTRATION_FAILED": {
                    String reason = intent.getStringExtra("reason");
                    if (reason == null || !Arrays.asList("INTERNAL_ERROR", "NETWORK", "ACTION_REQUIRED", "VAPID_REQUIRED").contains(reason)) return;
                    send("registration_failed", reason);
                    break;
                }
                case CONNECTOR + "TEMP_UNAVAILABLE": send("temporarily_unavailable"); break;
                case CONNECTOR + "UNREGISTERED":
                    if (store.edit().clear().commit()) send("unregistered");
                    break;
                default: return;
            }
            if (!id.isEmpty()) dispatch(context, distributor, "MESSAGE_ACK", token, id, "", "");
        } catch (RuntimeException ignored) {
            // Invalid or non-addressed broadcasts do not change app state.
        }
    }

    private static byte[] bytes(String text) { return text.getBytes(StandardCharsets.UTF_8); }
    private static String digest(byte[] bytes) {
        try { return hex(MessageDigest.getInstance("SHA-256").digest(bytes)); }
        catch (NoSuchAlgorithmException error) { throw new IllegalStateException(error); }
    }
    private static byte[] unhex(String text) {
        if (text.isEmpty() || text.length() > 8192 || (text.length() & 1) != 0) return null;
        byte[] result = new byte[text.length() / 2];
        for (int i = 0; i < result.length; i++) {
            int high = Character.digit(text.charAt(i * 2), 16), low = Character.digit(text.charAt(i * 2 + 1), 16);
            if (high < 0 || low < 0) return null;
            result[i] = (byte)((high << 4) | low);
        }
        return result;
    }

    private static String hex(byte[] bytes) {
        StringBuilder text = new StringBuilder(bytes.length * 2);
        for (byte value : bytes) {
            text.append(Character.forDigit((value & 255) >>> 4, 16)).append(Character.forDigit(value & 15, 16));
        }
        return text.toString();
    }

    public static final class Raise extends Service {
        private final Binder binder = new Binder();
        @Override public IBinder onBind(Intent intent) {
            return (CONNECTOR + "RAISE_TO_FOREGROUND").equals(intent.getAction()) ? binder : null;
        }
    }
}
