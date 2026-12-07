package dev.ffcrate;

import android.Manifest;
import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.CalendarContract;
import android.provider.ContactsContract;
import android.view.WindowManager;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

final class ApplicationServices {
    private static final int PERMISSION = 0x7f60;
    private final MobileActivity activity;
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    private final HashMap<Long, SystemServices.Result> lifecycle = new HashMap<>();
    private final HashMap<Long, SystemServices.Result> screens = new HashMap<>();
    private final SpeechServices speech;
    private String phase = "inactive";
    private SystemServices.Result permissionResult;
    private String pendingPermission;
    private Activity.ScreenCaptureCallback screenshot;

    ApplicationServices(MobileActivity activity) {
        this.activity = activity;
        speech = new SpeechServices(activity);
    }

    void capabilities(ArrayList<String> names) {
        java.util.Collections.addAll(names, "permission", "lifecycle", "contacts", "calendar",
            "composer", "screen_capture", "store_review", "clipboard", "speech", "share_inbox");
        if (Build.VERSION.SDK_INT >= 30) names.add("exit_diagnostics");
        names.add("app_shortcuts");
        if (StatusWidget.provider(activity, "status") != null) names.add("widgets");
    }

    boolean dispatch(long window, String[] args, SystemServices.Result result) {
        switch (args[0]) {
            case "speech": speech.dispatch(window, args, result); return true;
            case "permission": permission(args[1], args[2], result); return true;
            case "lifecycle":
                if ("watch".equals(args[1])) lifecycle.put(window, result);
                if ("stop".equals(args[1])) { lifecycle.remove(window); result.send("ready"); }
                else result.send("ready", phase);
                return true;
            case "contacts": contacts(args, result); return true;
            case "calendar": calendar(args, result); return true;
            case "composer": compose(args, result); return true;
            case "screen_capture": capture(window, args, result); return true;
            case "store_review":
                if ("listing".equals(args[1]) && args[2].startsWith("https://")) {
                    present(new Intent(Intent.ACTION_VIEW, Uri.parse(args[2])), result);
                } else result.send("unsupported", "The Android in-app review dialog requires a Play review provider");
                return true;
            case "clipboard": clipboard(args, result); return true;
            case "exit_diagnostics": exitReports(args, result); return true;
            case "app_shortcuts": shortcuts(args, result); return true;
            case "widgets": widget(args, result); return true;
            default: return false;
        }
    }

    private void widget(String[] args, SystemServices.Result result) {
        String kind = args[2];
        if (!kind.matches("[A-Za-z0-9_-]{1,64}")) { result.send("failed", "Invalid widget kind"); return; }
        android.content.ComponentName component = StatusWidget.provider(activity, kind);
        if (component == null) { result.send("unsupported", "This widget provider is not registered"); return; }
        if ("pin".equals(args[1])) {
            android.appwidget.AppWidgetManager manager = android.appwidget.AppWidgetManager.getInstance(activity);
            if (!manager.isRequestPinAppWidgetSupported() || !manager.requestPinAppWidget(component, null, null)) {
                result.send("unsupported", "This launcher does not accept a widget pin request"); return;
            }
        } else if ("publish".equals(args[1])) {
            StatusWidget.appRoute(activity, args[5]);
            io.execute(() -> {
                boolean saved = StatusWidget.state(activity).edit().putString(kind + ".title", args[3])
                    .putString(kind + ".detail", args[4]).putString(kind + ".url", args[5])
                    .putString(kind + ".timestamp", args[6]).commit();
                if (saved) { StatusWidget.refresh(activity, component); result.send("ready"); }
                else result.send("failed", "Unable to save widget state");
            });
            return;
        } else if ("refresh".equals(args[1])) StatusWidget.refresh(activity, component);
        else { result.send("failed", "Unknown widget command"); return; }
        result.send("ready");
    }

    private void shortcuts(String[] args, SystemServices.Result result) {
        android.content.pm.ShortcutManager manager = activity.getSystemService(android.content.pm.ShortcutManager.class);
        if (manager == null) { result.send("unsupported", "Launcher shortcuts"); return; }
        ArrayList<android.content.pm.ShortcutInfo> actions = new ArrayList<>();
        for (int i = 2; i + 2 < args.length; i += 3) {
            if (!args[i].matches("[A-Za-z0-9_.-]{1,64}") || args[i+1].isEmpty()) throw new IllegalArgumentException("Invalid shortcut");
            Intent target = StatusWidget.appRoute(activity, args[i+2]);
            actions.add(new android.content.pm.ShortcutInfo.Builder(activity, args[i])
                .setShortLabel(args[i+1]).setIntent(target).build());
        }
        if ("pin".equals(args[1]) && actions.size() == 1) {
            if (!manager.isRequestPinShortcutSupported() || !manager.requestPinShortcut(actions.get(0), null)) {
                result.send("unsupported", "This launcher does not accept a shortcut pin request"); return;
            }
        } else if ("replace".equals(args[1])) {
            if (!manager.setDynamicShortcuts(actions)) { result.send("failed", "Launcher shortcut update was rate-limited"); return; }
        } else { result.send("failed", "Invalid shortcut command"); return; }
        result.send("ready");
    }

    private void exitReports(String[] args, SystemServices.Result result) {
        if (Build.VERSION.SDK_INT < 30) { result.send("unsupported", "Historical process exits require Android 11"); return; }
        int limit = Math.max(1, Math.min(16, Integer.parseInt(args[1])));
        io.execute(() -> {
            try {
                android.app.ActivityManager manager = activity.getSystemService(android.app.ActivityManager.class);
                ArrayList<String> fields = new ArrayList<>();
                for (android.app.ApplicationExitInfo exit : manager.getHistoricalProcessExitReasons(null, 0, limit)) {
                    java.util.Collections.addAll(fields, "android", Long.toString(exit.getTimestamp()),
                        Integer.toString(exit.getReason()), Integer.toString(exit.getStatus()));
                }
                result.send("ready", fields.toArray(new String[0]));
            } catch (RuntimeException error) { result.send("failed", "Could not read historical process exits"); }
        });
    }

    void phase(String state) {
        if (phase.equals(state)) return;
        phase = state;
        for (SystemServices.Result listener : new ArrayList<>(lifecycle.values())) listener.send("ready", state);
    }

    private String androidPermission(String kind) {
        switch (kind) {
            case "camera": return Manifest.permission.CAMERA;
            case "microphone": case "speech": return Manifest.permission.RECORD_AUDIO;
            case "location": return Manifest.permission.ACCESS_COARSE_LOCATION;
            case "contacts": return Manifest.permission.READ_CONTACTS;
            case "calendar": return Manifest.permission.READ_CALENDAR;
            case "notifications": return Build.VERSION.SDK_INT >= 33 ? Manifest.permission.POST_NOTIFICATIONS : "";
            case "screen_capture": return Build.VERSION.SDK_INT >= 34 ? "android.permission.DETECT_SCREEN_CAPTURE" : null;
            default: return null;
        }
    }

    private void permission(String verb, String kind, SystemServices.Result result) {
        String permission = androidPermission(kind);
        if (permission == null) { result.send("ready", "unsupported", "0"); return; }
        if (permission.isEmpty() || activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) {
            result.send("ready", "granted", "0"); return;
        }
        boolean declared;
        try {
            String[] requested = activity.getPackageManager().getPackageInfo(activity.getPackageName(),
                PackageManager.GET_PERMISSIONS).requestedPermissions;
            declared = requested != null && java.util.Arrays.asList(requested).contains(permission);
        } catch (PackageManager.NameNotFoundException error) { declared = false; }
        android.content.SharedPreferences previous = activity.getSharedPreferences("ffcrate.permissions", Activity.MODE_PRIVATE);
        boolean asked = previous.getBoolean(permission, false);
        boolean canAsk = declared && !"screen_capture".equals(kind) &&
            (!asked || activity.shouldShowRequestPermissionRationale(permission));
        if (!"request".equals(verb) || !canAsk) {
            result.send("ready", asked || !declared ? "denied" : "undetermined", canAsk ? "1" : "0"); return;
        }
        if (permissionResult != null) { result.send("failed", "A permission request is already open"); return; }
        permissionResult = result;
        pendingPermission = kind;
        previous.edit().putBoolean(permission, true).apply();
        activity.requestPermissions(new String[] { permission }, PERMISSION);
    }

    boolean permission(int code) {
        if (speech.permission(code)) return true;
        if (code != PERMISSION) return false;
        SystemServices.Result result = permissionResult;
        String kind = pendingPermission;
        permissionResult = null;
        pendingPermission = null;
        if (result != null) permission("status", kind, result);
        return true;
    }

    private void contacts(String[] args, SystemServices.Result result) {
        if ("compose".equals(args[1])) {
            present(new Intent(Intent.ACTION_INSERT, ContactsContract.Contacts.CONTENT_URI)
                .putExtra(ContactsContract.Intents.Insert.NAME, args[2])
                .putExtra(ContactsContract.Intents.Insert.PHONE, args[3])
                .putExtra(ContactsContract.Intents.Insert.EMAIL, args[4]), result);
            return;
        }
        int offset = Math.max(0, Integer.parseInt(args[2]));
        int limit = Math.max(1, Math.min(200, Integer.parseInt(args[3])));
        io.execute(() -> {
            ContentResolver resolver = activity.getContentResolver();
            ArrayList<String> values = new ArrayList<>();
            try (Cursor cursor = resolver.query(ContactsContract.Contacts.CONTENT_URI,
                new String[] { ContactsContract.Contacts._ID, ContactsContract.Contacts.DISPLAY_NAME_PRIMARY },
                null, null, ContactsContract.Contacts.DISPLAY_NAME_PRIMARY + " COLLATE LOCALIZED ASC")) {
                if (cursor != null && cursor.moveToPosition(offset - 1)) appendContacts(resolver, cursor, values, limit);
                else if (cursor != null && offset == 0) appendContacts(resolver, cursor, values, limit);
                result.send("ready", values.toArray(new String[0]));
            } catch (SecurityException error) { result.send("denied", "Contacts permission is required"); }
            catch (Exception error) { result.send("failed", "Could not read contacts"); }
        });
    }

    private static void appendContacts(ContentResolver resolver, Cursor cursor, ArrayList<String> values, int limit) {
        while (values.size() < limit * 4 && cursor.moveToNext()) {
            String id = field(cursor, 0), name = field(cursor, 1);
            values.add(id); values.add(name);
            values.add(detail(resolver, ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
                ContactsContract.CommonDataKinds.Phone.NUMBER, ContactsContract.CommonDataKinds.Phone.CONTACT_ID, id));
            values.add(detail(resolver, ContactsContract.CommonDataKinds.Email.CONTENT_URI,
                ContactsContract.CommonDataKinds.Email.ADDRESS, ContactsContract.CommonDataKinds.Email.CONTACT_ID, id));
        }
    }

    private static String detail(ContentResolver resolver, Uri source, String column, String key, String id) {
        try (Cursor cursor = resolver.query(source, new String[] {column}, key + "=?", new String[] {id}, null)) {
            return cursor != null && cursor.moveToFirst() ? field(cursor, 0) : "";
        }
    }

    private void calendar(String[] args, SystemServices.Result result) {
        boolean compose = "compose".equals(args[1]);
        int first = compose ? 3 : 2;
        long start = Long.parseLong(args[first]), end = Long.parseLong(args[first + 1]);
        if (end <= start || Math.subtractExact(end, start) > 366L * 86400000L) {
            result.send("failed", "Invalid calendar interval"); return;
        }
        if (compose) {
            present(new Intent(Intent.ACTION_INSERT, CalendarContract.Events.CONTENT_URI)
                .putExtra(CalendarContract.Events.TITLE, args[2])
                .putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, start)
                .putExtra(CalendarContract.EXTRA_EVENT_END_TIME, end), result);
            return;
        }
        int limit = Math.max(1, Math.min(200, Integer.parseInt(args[4])));
        io.execute(() -> {
            Uri.Builder uri = CalendarContract.Instances.CONTENT_URI.buildUpon();
            ContentUris.appendId(uri, start);
            ContentUris.appendId(uri, end);
            ArrayList<String> values = new ArrayList<>();
            try (Cursor cursor = activity.getContentResolver().query(uri.build(),
                new String[] { "event_id", "title", "begin", "end" }, null, null, "begin ASC")) {
                if (cursor != null) while (values.size() < 4 * limit && cursor.moveToNext()) {
                    for (int i = 0; i < 4; i++) values.add(field(cursor, i));
                }
                result.send("ready", values.toArray(new String[0]));
            } catch (SecurityException error) { result.send("denied", "Calendar permission is required"); }
            catch (Exception error) { result.send("failed", "Could not read calendar events"); }
        });
    }

    private static String field(Cursor cursor, int index) { return cursor.isNull(index) ? "" : cursor.getString(index); }

    private void present(Intent intent, SystemServices.Result result) {
        try { activity.startActivity(intent); result.send("ready", "presented"); }
        catch (android.content.ActivityNotFoundException ignored) { result.send("unsupported", "No system application handles this action"); }
    }

    private void compose(String[] args, SystemServices.Result result) {
        boolean mail = "mail".equals(args[1]);
        Intent intent = new Intent(Intent.ACTION_SENDTO, Uri.fromParts(mail ? "mailto" : "smsto", args[2], null));
        if (mail) intent.putExtra(Intent.EXTRA_SUBJECT, args[3]).putExtra(Intent.EXTRA_TEXT, args[4]);
        else intent.putExtra("sms_body", args[3]);
        present(intent, result);
    }

    private void capture(long owner, String[] args, SystemServices.Result result) {
        if ("protect".equals(args[1])) {
            if ("1".equals(args[2])) activity.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            else activity.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
            result.send("ready");
            return;
        }
        if (Build.VERSION.SDK_INT < 34) { result.send("unsupported", "Screenshot observation requires Android 14"); return; }
        if ("stop".equals(args[1])) {
            screens.remove(owner);
            removeScreenObserver();
            result.send("ready");
            return;
        }
        if (screenshot == null) {
            Activity.ScreenCaptureCallback observer = () -> {
                for (SystemServices.Result listener : new ArrayList<>(screens.values())) listener.send("ready", "screenshot");
            };
            activity.registerScreenCaptureCallback(activity.getMainExecutor(), observer);
            screenshot = observer;
        }
        screens.put(owner, result);
        result.send("ready", "idle");
    }

    private void removeScreenObserver() {
        if (Build.VERSION.SDK_INT >= 34 && screenshot != null && screens.isEmpty()) {
            activity.unregisterScreenCaptureCallback(screenshot);
            screenshot = null;
        }
    }

    private void clipboard(String[] args, SystemServices.Result result) {
        ClipboardManager manager = activity.getSystemService(ClipboardManager.class);
        if (manager == null) { result.send("unsupported", "Clipboard is unavailable"); return; }
        if ("read".equals(args[1])) {
            ClipData clip = manager.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0) { result.send("ready"); return; }
            ClipData.Item item = clip.getItemAt(0);
            if (item.getHtmlText() != null) {
                result.send("ready", "html", item.getHtmlText(), item.getText() == null ? "" : item.getText().toString());
            } else if (item.getText() != null) {
                result.send("ready", "text", item.getText().toString());
            } else if (item.getUri() != null && clip.getDescription().hasMimeType("image/*")) {
                readClipboardImage(item.getUri(), result);
            } else result.send("ready");
        } else {
            if ("html".equals(args[2])) manager.setPrimaryClip(ClipData.newHtmlText("", args[4], args[3]));
            else if ("text".equals(args[2])) manager.setPrimaryClip(ClipData.newPlainText("", args[3]));
            else if ("image".equals(args[2])) manager.setPrimaryClip(ClipData.newUri(activity.getContentResolver(), args[3],
                ShareFiles.grant(activity, new File(args[5]), args[4], false)));
            else { result.send("unsupported", "Unknown clipboard format"); return; }
            result.send("ready");
        }
    }

    private void readClipboardImage(Uri uri, SystemServices.Result result) {
        io.execute(() -> {
            ContentResolver resolver = activity.getContentResolver();
            String mime = resolver.getType(uri);
            if (mime == null || !mime.startsWith("image/")) { result.send("unsupported", "Clipboard image format"); return; }
            File file = new File(activity.getCacheDir(), "clipboard-" + UUID.randomUUID() + (mime.equals("image/png") ? ".png" : ".jpg"));
            try (InputStream input = resolver.openInputStream(uri); FileOutputStream output = new FileOutputStream(file)) {
                if (input == null) throw new java.io.IOException("No clipboard image bytes");
                byte[] bytes = new byte[32768];
                int total = 0;
                for (int n; (n = input.read(bytes)) >= 0; ) {
                    total += n;
                    if (total > 16 * 1024 * 1024) throw new java.io.IOException("Clipboard image exceeds its size limit");
                    output.write(bytes, 0, n);
                }
            } catch (Exception error) { file.delete(); result.send("failed", "Could not read clipboard image"); return; }
            result.send("ready", "image", file.getName(), mime, file.getAbsolutePath());
        });
    }

    void close(long window) {
        lifecycle.remove(window);
        screens.remove(window);
        removeScreenObserver();
        speech.close(window);
    }

    void dispose() {
        lifecycle.clear();
        screens.clear();
        removeScreenObserver();
        speech.dispose();
        io.shutdownNow();
    }
}
