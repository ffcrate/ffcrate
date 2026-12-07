package dev.ffcrate;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.URI;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Locale;
import java.util.Set;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

final class PushPresentation {
    private static final String CHANNEL = "ffcrate.remote-notifications";
    private static final int LIMIT = 4 * 1024 * 1024;

    private static SharedPreferences settings(Context context) {
        return context.getSharedPreferences("ffcrate-push-presentation", Context.MODE_PRIVATE);
    }

    static void configure(Context context, String calls, String[] hosts) {
        Set<String> allowed = new HashSet<>();
        if (hosts.length > 12) throw new IllegalArgumentException("Too many push attachment hosts");
        for (String host : hosts) {
            if (host.length() > 200 || !host.matches("[A-Za-z0-9-]+(?:\\.[A-Za-z0-9-]+)+"))
                throw new IllegalArgumentException("Invalid attachment host");
            allowed.add(host.toLowerCase(Locale.ROOT));
        }
        if (!settings(context).edit().putBoolean("calls", "1".equals(calls)).putStringSet("hosts", allowed).commit())
            throw new IllegalStateException("Could not save push presentation settings");
    }

    static boolean configured(Context context) {
        SharedPreferences store = settings(context);
        return store.getBoolean("calls", false) || !store.getStringSet("hosts", java.util.Collections.emptySet()).isEmpty();
    }

    static void deliver(Context context, byte[] ciphertext, String receipt) throws Exception {
        byte[] clear = PushContent.decrypt(context, ciphertext);
        try {
            String text = StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(clear)).toString();
            JSONObject payload = new JSONObject(text);
            String kind = payload.optString("kind", "");
            SharedPreferences config = settings(context);
            if ("call".equals(kind) && config.getBoolean("calls", false) && CallService.available(context)) {
                long sent = payload.optLong("sent_at_ms", 0), now = System.currentTimeMillis();
                if (sent < now - 60_000 || sent > now + 15_000) return;
                String id = CallService.checkedId(payload.optString("call_id", ""));
                String caller = payload.optString("caller", "").trim();
                if (caller.isEmpty() || caller.getBytes(StandardCharsets.UTF_8).length > 256 || caller.codePoints().anyMatch(Character::isISOControl)) return;
                if (!rememberCall(config, id, now)) return;
                CallService.request(context, id, caller, payload.optBoolean("video", false), true);
            } else if ("notice".equals(kind)) {
                Set<String> hosts = config.getStringSet("hosts", java.util.Collections.emptySet());
                if (hosts.isEmpty()) return;
                show(context, payload, receipt, hosts);
            }
        } finally { Arrays.fill(clear, (byte)0); }
    }

    private static synchronized boolean rememberCall(SharedPreferences config, String id, long now) {
        String key = "call:" + id;
        if (config.getLong(key, 0) > now - 120_000) return false;
        SharedPreferences.Editor change = config.edit();
        int remaining = 0;
        for (java.util.Map.Entry<String, ?> entry : config.getAll().entrySet()) {
            if (!entry.getKey().startsWith("call:") || !(entry.getValue() instanceof Long)) continue;
            if ((Long)entry.getValue() <= now - 120_000) change.remove(entry.getKey());
            else remaining++;
        }
        if (remaining >= 64) return false;
        return change.putLong(key, now).commit();
    }

    private static void show(Context context, JSONObject payload, String receipt, Set<String> hosts) {
        String title = payload.optString("title", ""), message = payload.optString("body", "");
        if (title.isEmpty() || title.length() > 120 || message.length() > 2000) return;
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null || !manager.areNotificationsEnabled()) return;
        manager.createNotificationChannel(new NotificationChannel(CHANNEL, "Remote notifications", NotificationManager.IMPORTANCE_DEFAULT));
        Notification.Builder builder = new Notification.Builder(context, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle(title).setContentText(message)
            .setVisibility(Notification.VISIBILITY_PRIVATE).setAutoCancel(true);
        Bitmap attachment = null;
        try { attachment = image(payload.optString("attachment", ""), hosts); } catch (Exception ignored) {}
        if (attachment != null) builder.setStyle(new Notification.BigPictureStyle().bigPicture(attachment).setSummaryText(message));
        else builder.setStyle(new Notification.BigTextStyle().bigText(message));
        manager.notify("ffcrate.remote:" + receipt, 0, builder.build());
    }

    private static Bitmap image(String url, Set<String> hosts) throws Exception {
        if (url.isEmpty() || url.length() > 2048) return null;
        URI uri = URI.create(url);
        if (!"https".equals(uri.getScheme()) || uri.getRawUserInfo() != null || uri.getRawFragment() != null
            || uri.getHost() == null || !hosts.contains(uri.getHost().toLowerCase(Locale.ROOT))) return null;
        HttpsURLConnection connection = (HttpsURLConnection)uri.toURL().openConnection(java.net.Proxy.NO_PROXY);
        try {
            connection.setInstanceFollowRedirects(false);
            connection.setConnectTimeout(2500);
            connection.setReadTimeout(2500);
            if (connection.getResponseCode() != 200 || connection.getContentLengthLong() > LIMIT) return null;
            String type = connection.getContentType();
            if (type == null || !Arrays.asList("image/jpeg", "image/png", "image/webp").contains(type.split(";", 2)[0].trim())) return null;
            byte[] data;
            long deadline = android.os.SystemClock.elapsedRealtime() + 4500;
            try (InputStream input = connection.getInputStream(); ByteArrayOutputStream output = new ByteArrayOutputStream()) {
                byte[] buffer = new byte[8192];
                int count;
                while ((count = input.read(buffer)) != -1) {
                    if (count > LIMIT - output.size() || android.os.SystemClock.elapsedRealtime() > deadline) return null;
                    output.write(buffer, 0, count);
                }
                data = output.toByteArray();
            }
            BitmapFactory.Options info = new BitmapFactory.Options();
            info.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(data, 0, data.length, info);
            if (info.outWidth <= 0 || info.outHeight <= 0 || info.outWidth > 10000 || info.outHeight > 10000) return null;
            info.inJustDecodeBounds = false;
            info.inSampleSize = 1;
            while (Math.max(info.outWidth, info.outHeight) / info.inSampleSize > 1200) info.inSampleSize *= 2;
            return BitmapFactory.decodeByteArray(data, 0, data.length, info);
        } finally { connection.disconnect(); }
    }
}
