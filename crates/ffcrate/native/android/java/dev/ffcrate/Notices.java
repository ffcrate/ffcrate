package dev.ffcrate;

import android.Manifest;
import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.service.notification.StatusBarNotification;

import java.lang.ref.WeakReference;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Map;
import java.util.UUID;

/** First-party Android notification service. All ledger changes run on the main looper. */
public final class Notices extends BroadcastReceiver {
    private static final int PERMISSION_REQUEST = 9183;
    private static final int FLAGS = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
    private static final String TAG = "ffcrate:";
    private static final String DEFAULT_CHANNEL = "ffcrate.default";
    private static final String ACTIVATE = "dev.ffcrate.notice.ACTIVATE";
    private static final String DELIVER = "dev.ffcrate.notice.DELIVER";
    private static final String DISMISS = "dev.ffcrate.notice.DISMISS";
    private static final int MAX_RECORDS = 128;
    private static WeakReference<MobileActivity> activity = new WeakReference<>(null);
    private static long permissionWindow;
    private static long permissionCallback;

    static void attach(MobileActivity owner) { activity = new WeakReference<>(owner); }

    static void detach(MobileActivity owner) {
        if (activity.get() == owner) {
            activity.clear();
            permissionWindow = 0;
            permissionCallback = 0;
        }
    }

    private static SharedPreferences ledger(Context context) {
        return context.getSharedPreferences("ffcrate-notifications", Context.MODE_PRIVATE);
    }

    private static NotificationManager manager(Context context) {
        return context.getSystemService(NotificationManager.class);
    }

    private static AlarmManager alarms(Context context) {
        return context.getSystemService(AlarmManager.class);
    }

    private static String hex(String value) {
        StringBuilder output = new StringBuilder();
        for (byte item : value.getBytes(StandardCharsets.UTF_8)) {
            output.append(Character.forDigit((item & 255) >>> 4, 16));
            output.append(Character.forDigit(item & 15, 16));
        }
        return output.toString();
    }

    private static String text(String hex) {
        byte[] data = new byte[hex.length() / 2];
        for (int index = 0; index < data.length; index++) {
            int offset = 2 * index;
            data[index] = (byte)((Character.digit(hex.charAt(offset), 16) << 4)
                | Character.digit(hex.charAt(offset + 1), 16));
        }
        return new String(data, StandardCharsets.UTF_8);
    }

    private static String failure(String kind, String message) {
        return "error\t" + kind + "\t" + hex(message);
    }

    private static String permission(Context context) {
        if (manager(context).areNotificationsEnabled()) return "granted";
        if (Build.VERSION.SDK_INT >= 33 && !ledger(context).getBoolean("requested", false))
            return "prompt";
        return "denied";
    }

    static void command(MobileActivity owner, long window, long callback, String packet) {
        String[] fields = packet.split("\t", -1);
        try {
            if ("request".equals(fields[0]) && Build.VERSION.SDK_INT >= 33 &&
                owner.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                if (permissionCallback != 0) {
                    owner.completeNotice(window, callback, failure("busy", "A permission request is already open."));
                    return;
                }
                permissionWindow = window;
                permissionCallback = callback;
                owner.requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, PERMISSION_REQUEST);
                ledger(owner).edit().putBoolean("requested", true).apply();
                return;
            }
            owner.completeNotice(window, callback, execute(owner, packet, fields));
        } catch (RuntimeException error) {
            if (permissionCallback == callback && permissionWindow == window) {
                permissionWindow = 0;
                permissionCallback = 0;
            }
            owner.completeNotice(window, callback, failure("platform", error.toString()));
        }
    }

    static void finishPermission(int request) {
        MobileActivity owner = activity.get();
        if (request != PERMISSION_REQUEST || permissionCallback == 0 || owner == null) return;
        long callback = permissionCallback;
        long window = permissionWindow;
        permissionCallback = 0;
        permissionWindow = 0;
        owner.completeNotice(window, callback, "permission\t" + permission(owner));
    }

    private static String execute(Context context, String packet, String[] fields) {
        switch (fields[0]) {
            case "capabilities": return "caps\t" + (143 | (Build.VERSION.SDK_INT >= 26 ? 16 : 0));
            case "request": case "permission": return "permission\t" + permission(context);
            case "post": return post(context, packet, fields);
            case "inventory": return inventory(context);
            case "cancel":
                cancel(context, text(fields[1]));
                return "cancelled\t" + fields[1];
            case "clear":
                for (String key : ledger(context).getAll().keySet()) {
                    if (key.startsWith(TAG)) cancel(context, key.substring(TAG.length()));
                }
                for (StatusBarNotification entry : manager(context).getActiveNotifications()) {
                    if (entry.getTag() != null && entry.getTag().startsWith(TAG))
                        manager(context).cancel(entry.getTag(), entry.getId());
                }
                return "cleared";
            case "channel":
                if (Build.VERSION.SDK_INT >= 26) {
                    int importance = "0".equals(fields[4]) ? NotificationManager.IMPORTANCE_LOW :
                        "2".equals(fields[4]) ? NotificationManager.IMPORTANCE_HIGH : NotificationManager.IMPORTANCE_DEFAULT;
                    NotificationChannel channel = new NotificationChannel(text(fields[1]), text(fields[2]), importance);
                    channel.setDescription(text(fields[3]));
                    manager(context).createNotificationChannel(channel);
                    return "channel\t" + fields[1];
                }
                break;
        }
        return failure("unsupported", "This notification operation is unavailable on Android.");
    }

    private static final class Record {
        final String id, token, packet;
        final String[] fields;

        Record(String id, String token, String packet) {
            this.id = id; this.token = token; this.packet = packet;
            fields = packet.split("\t", -1);
        }

        static Record find(Context context, String id) {
            if (id == null || !id.matches("[A-Za-z0-9_-]{1,64}")) return null;
            String value = ledger(context).getString(TAG + id, null);
            if (value == null || value.length() < 38) return null;
            return new Record(id, value.substring(0, 36), value.substring(37));
        }

        long when() { return Long.parseLong(fields[8]); }
        boolean pending() { return when() != 0; }
        String channel() {
            String value = text(fields[4]);
            return value.isEmpty() ? DEFAULT_CHANNEL : value;
        }

        boolean accepts(String action) {
            if (action.isEmpty()) return true;
            for (int index = 9; index < fields.length; index += 2) {
                if (text(fields[index]).equals(action)) return true;
            }
            return false;
        }

        Record delivered() {
            ArrayList<String> values = new ArrayList<>(java.util.Arrays.asList(fields));
            values.set(8, "0");
            return new Record(id, token, String.join("\t", values));
        }

        boolean save(Context context) {
            return ledger(context).edit().putString(TAG + id, token + "\n" + packet).commit();
        }
    }

    private static Intent intent(Context context, String command, Record record, String action, Class<?> target) {
        return new Intent(command).setClass(context, target)
            .setData(new Uri.Builder().scheme("ffcrate-notice").authority(context.getPackageName())
                .appendPath(command).appendPath(record.id).appendPath(record.token).appendPath(action).build())
            .putExtra("notice", record.id).putExtra("token", record.token).putExtra("button", action);
    }

    private static Record validate(Context context, Intent intent) {
        Record record = Record.find(context, intent.getStringExtra("notice"));
        String token = intent.getStringExtra("token");
        return record != null && token != null && token.length() == 36 && MessageDigest.isEqual(
            token.getBytes(StandardCharsets.US_ASCII), record.token.getBytes(StandardCharsets.US_ASCII)) ? record : null;
    }

    static boolean activate(MobileActivity owner, Intent intent) {
        if (intent == null || !ACTIVATE.equals(intent.getAction())) return false;
        Record record = validate(owner, intent);
        String action = intent.getStringExtra("button");
        if (record == null || record.pending() || action == null || !record.accepts(action)) return true;
        cancel(owner, record.id);
        owner.completeNotice(0, 0, "activated\t" + hex(record.id) + "\t" + hex(action)
            + "\t" + record.fields[5] + "\t" + record.fields[6]);
        return true;
    }

    private static PendingIntent scheduleIntent(Context context, Record record, int flags) {
        return PendingIntent.getBroadcast(context, 0, intent(context, DELIVER, record, "", Notices.class), flags);
    }

    private static void schedule(Context context, Record record) {
        alarms(context).setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP,
            Math.max(record.when(), System.currentTimeMillis() + 500),
            scheduleIntent(context, record, FLAGS));
    }

    private static void cancelAlarm(Context context, Record record) {
        if (record == null || !record.pending()) return;
        PendingIntent alarm = scheduleIntent(context, record, PendingIntent.FLAG_NO_CREATE | PendingIntent.FLAG_IMMUTABLE);
        if (alarm != null) {
            alarms(context).cancel(alarm);
            alarm.cancel();
        }
    }

    private static void cancel(Context context, String id) {
        cancelAlarm(context, Record.find(context, id));
        ledger(context).edit().remove(TAG + id).apply();
        manager(context).cancel(TAG + id, 0);
    }

    private static void installDefaultChannel(Context context, String id) {
        if (Build.VERSION.SDK_INT >= 26 && DEFAULT_CHANNEL.equals(id)) {
            manager(context).createNotificationChannel(new NotificationChannel(id, "General", NotificationManager.IMPORTANCE_DEFAULT));
        }
    }

    private static String post(Context context, String packet, String[] fields) {
        if (!"granted".equals(permission(context))) return failure("denied", "Enable notifications for this app in system settings.");
        Record record = new Record(text(fields[1]), UUID.randomUUID().toString(), packet);
        if (record.pending() && record.when() <= System.currentTimeMillis())
            return failure("invalid", "Choose a delivery time in the future.");
        Record previous = Record.find(context, record.id);
        if (previous == null && ledger(context).getAll().size() >= MAX_RECORDS)
            return failure("busy", "The notification ledger is full. Cancel or clear earlier requests.");
        installDefaultChannel(context, record.channel());
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationChannel channel = manager(context).getNotificationChannel(record.channel());
            if (channel == null) return failure("invalid", "Create this Android notification channel first.");
            if (channel.getImportance() == NotificationManager.IMPORTANCE_NONE)
                return failure("denied", "Notifications for this channel are disabled.");
        }
        if (!record.save(context)) return failure("platform", "Could not persist the notification.");
        try {
            if (record.pending()) {
                schedule(context, record);
                manager(context).cancel(TAG + record.id, 0);
            } else {
                publish(context, record);
            }
        } catch (RuntimeException error) {
            if (previous == null) ledger(context).edit().remove(TAG + record.id).apply();
            else previous.save(context);
            throw error;
        }
        cancelAlarm(context, previous);
        return "posted\t" + fields[1] + "\t" + (record.pending() ? "pending" : "delivered");
    }

    @SuppressWarnings("deprecation")
    private static void publish(Context context, Record record) {
        Notification.Builder builder = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(context, record.channel()) : new Notification.Builder(context);
        int icon = context.getApplicationInfo().icon;
        builder.setSmallIcon(icon == 0 ? android.R.drawable.ic_dialog_info : icon)
            .setContentTitle(text(record.fields[2])).setContentText(text(record.fields[3]))
            .setStyle(new Notification.BigTextStyle().bigText(text(record.fields[3])))
            .setAutoCancel(true)
            .setContentIntent(open(context, record, ""))
            .setDeleteIntent(PendingIntent.getBroadcast(context, 0, intent(context, DISMISS, record, "", Notices.class), FLAGS));
        boolean silent = "1".equals(record.fields[7]);
        if (Build.VERSION.SDK_INT >= 26) {
            if (silent) builder.setGroup("ffcrate-silent")
                .setGroupAlertBehavior(Notification.GROUP_ALERT_SUMMARY);
        } else builder.setDefaults(silent ? 0 : Notification.DEFAULT_ALL);
        for (int index = 9; index < record.fields.length; index += 2) {
            builder.addAction(new Notification.Action.Builder(null, text(record.fields[index + 1]),
                open(context, record, text(record.fields[index]))).build());
        }
        manager(context).notify(TAG + record.id, 0, builder.build());
    }

    private static PendingIntent open(Context context, Record record, String action) {
        Intent open = intent(context, ACTIVATE, record, action, MobileActivity.class)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(context, 0, open, FLAGS);
    }

    private static String inventory(Context context) {
        StringBuilder output = new StringBuilder("inventory");
        for (Map.Entry<String, ?> entry : ledger(context).getAll().entrySet()) {
            if (!entry.getKey().startsWith(TAG)) continue;
            Record record = Record.find(context, entry.getKey().substring(TAG.length()));
            if (record != null && record.pending())
                output.append("\npending\t").append(record.fields[1]).append('\t').append(record.fields[2]);
        }
        for (StatusBarNotification entry : manager(context).getActiveNotifications()) {
            String tag = entry.getTag();
            if (tag == null || !tag.startsWith(TAG)) continue;
            CharSequence title = entry.getNotification().extras.getCharSequence(Notification.EXTRA_TITLE);
            output.append("\ndelivered\t").append(hex(tag.substring(TAG.length()))).append('\t')
                .append(hex(title == null ? "" : title.toString()));
        }
        return output.toString();
    }

    @Override public void onReceive(Context context, Intent intent) {
        if (Intent.ACTION_BOOT_COMPLETED.equals(intent.getAction())) {
            for (String key : ledger(context).getAll().keySet()) {
                if (!key.startsWith(TAG)) continue;
                Record record = Record.find(context, key.substring(TAG.length()));
                if (record != null && record.pending()) schedule(context, record);
            }
            return;
        }
        Record record = validate(context, intent);
        if (record == null) return;
        if (DELIVER.equals(intent.getAction()) && record.pending()) {
            Record delivered = record.delivered();
            if ("granted".equals(permission(context)) && delivered.save(context)) {
                try { publish(context, delivered); }
                catch (RuntimeException ignored) { cancel(context, record.id); }
            } else cancel(context, record.id);
        } else if (DISMISS.equals(intent.getAction()) && !record.pending()) {
            ledger(context).edit().remove(TAG + record.id).apply();
            MobileActivity owner = activity.get();
            if (owner != null) owner.completeNotice(0, 0, "dismissed\t" + hex(record.id));
        }
    }
}
