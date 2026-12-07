package dev.ffcrate;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Rect;
import android.graphics.pdf.PdfRenderer;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.Uri;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;
import android.print.PrintManager;
import android.telephony.TelephonyManager;
import android.view.HapticFeedbackConstants;
import android.view.PixelCopy;
import android.view.View;
import android.view.WindowManager;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

final class PlatformServices {
    private static final int STEP_PERMISSION = 0x7f34;
    private final MobileActivity activity;
    private final Handler main;
    private final HashMap<Long, NetworkWatch> watches = new HashMap<>();
    private final ExecutorService io = Executors.newFixedThreadPool(2);
    private StepRead pendingSteps;
    private boolean stepPermissionPending;

    PlatformServices(MobileActivity activity, Handler main) {
        this.activity = activity; this.main = main;
    }

    void capabilities(ArrayList<String> names) {
        java.util.Collections.addAll(names, "application", "network", "network_watch", "network_stop",
            "network_probe", "brightness", "haptics", "pdf", "print", "snapshot");
        if (activity.getPackageManager().hasSystemFeature(PackageManager.FEATURE_TELEPHONY)) names.add("cellular");
        SensorManager sensors = activity.getSystemService(SensorManager.class);
        if (sensors != null && sensors.getDefaultSensor(Sensor.TYPE_STEP_COUNTER) != null) names.add("pedometer");
    }

    boolean dispatch(long window, String[] args, SystemServices.Result result) throws Exception {
        switch (args[0]) {
            case "application": {
                PackageManager packages = activity.getPackageManager();
                PackageInfo info = packages.getPackageInfo(activity.getPackageName(), 0);
                result.send("ready", info.packageName, info.applicationInfo.loadLabel(packages).toString(),
                    info.versionName == null ? "" : info.versionName,
                    Long.toString(Build.VERSION.SDK_INT >= 28 ? info.getLongVersionCode() : info.versionCode));
                return true;
            }
            case "network": result.send("ready", network()); return true;
            case "network_watch": watch(window, result); return true;
            case "network_stop": stop(window); result.send("ready"); return true;
            case "network_probe": background(result, () -> probe(args)); return true;
            case "brightness": brightness(args, result); return true;
            case "cellular": cellular(result); return true;
            case "pedometer": steps(window, Long.parseLong(args[1]), result); return true;
            case "haptics": haptics(args[1], result); return true;
            case "pdf": background(result, () -> pdf(args)); return true;
            case "print": print(args, result); return true;
            case "snapshot": snapshot(args, result); return true;
            default: return false;
        }
    }

    private interface Job { String[] run() throws Exception; }
    private void background(SystemServices.Result result, Job job) {
        io.execute(() -> {
            try { result.send("ready", job.run()); }
            catch (SecurityException error) { result.send("denied", SystemServices.message(error)); }
            catch (Exception error) { result.send("failed", SystemServices.message(error)); }
        });
    }

    private ConnectivityManager connectivity() { return activity.getSystemService(ConnectivityManager.class); }
    private static String flag(boolean enabled) { return enabled ? "1" : "0"; }

    private String[] network() {
        ConnectivityManager manager = connectivity();
        Network active = manager.getActiveNetwork();
        NetworkCapabilities caps = active == null ? null : manager.getNetworkCapabilities(active);
        if (caps == null) return new String[]{"0", "0", "", "", ""};
        String kind = caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) ? "vpn"
            : caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ? "wifi"
            : caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ? "cellular"
            : caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) ? "ethernet"
            : caps.hasTransport(NetworkCapabilities.TRANSPORT_BLUETOOTH) ? "bluetooth" : "other";
        return new String[]{"1", flag(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)),
            flag(!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)),
            flag(manager.getRestrictBackgroundStatus() == ConnectivityManager.RESTRICT_BACKGROUND_STATUS_ENABLED), kind};
    }

    private final class NetworkWatch extends ConnectivityManager.NetworkCallback {
        final long window;
        final SystemServices.Result result;
        String[] last;
        NetworkWatch(long window, SystemServices.Result result) { this.window = window; this.result = result; }
        void publish() {
            if (watches.get(window) != this) return;
            String[] current = network();
            if (!Arrays.equals(current, last)) { last = current; result.send("ready", current); }
        }
        @Override public void onCapabilitiesChanged(Network network, NetworkCapabilities caps) { publish(); }
        @Override public void onLost(Network network) { publish(); }
    }
    private void watch(long window, SystemServices.Result result) {
        stop(window);
        NetworkWatch watch = new NetworkWatch(window, result);
        connectivity().registerDefaultNetworkCallback(watch, main);
        watches.put(window, watch);
        watch.publish();
    }
    private void stop(long window) {
        NetworkWatch watch = watches.remove(window);
        if (watch != null) connectivity().unregisterNetworkCallback(watch);
    }

    private static String[] probe(String[] args) throws Exception {
        URI uri = URI.create(args[1]);
        if (!"https".equals(uri.getScheme()) || uri.getHost() == null || uri.getRawUserInfo() != null || uri.getRawFragment() != null)
            throw new IllegalArgumentException("Expected an HTTPS endpoint");
        int timeout = Math.min(30000, Math.max(250, Integer.parseInt(args[2])));
        boolean graphql = "graphql".equals(args[3]);
        long start = SystemClock.elapsedRealtime();
        HttpsURLConnection connection = (HttpsURLConnection)uri.toURL().openConnection();
        try {
            connection.setInstanceFollowRedirects(false);
            connection.setUseCaches(false);
            connection.setConnectTimeout(timeout);
            connection.setReadTimeout(timeout);
            connection.setRequestMethod(graphql ? "POST" : "HEAD");
            if (graphql) {
                connection.setDoOutput(true);
                connection.setRequestProperty("Content-Type", "application/json");
                connection.setRequestProperty("Accept", "application/graphql-response+json, application/json");
                byte[] query = "{\"query\":\"query FFCrateConnectionProbe { __typename }\"}".getBytes(StandardCharsets.UTF_8);
                connection.setFixedLengthStreamingMode(query.length);
                try (java.io.OutputStream output = connection.getOutputStream()) { output.write(query); }
            }
            int status = connection.getResponseCode();
            boolean ready = false;
            if (graphql && status >= 200 && status < 300) {
                try (InputStream input = connection.getInputStream()) {
                    ByteArrayOutputStream body = new ByteArrayOutputStream();
                    byte[] buffer = new byte[2048];
                    for (int count; (count = input.read(buffer)) != -1;) {
                        if (body.size() + count > 16384 || SystemClock.elapsedRealtime() - start > timeout) break;
                        body.write(buffer, 0, count);
                    }
                    JSONObject json = new JSONObject(new String(body.toByteArray(), StandardCharsets.UTF_8));
                    JSONObject data = json.optJSONObject("data");
                    ready = data != null && data.opt("__typename") instanceof String
                        && (!json.has("errors") || (json.optJSONArray("errors") != null && json.optJSONArray("errors").length() == 0));
                } catch (Exception ignored) { /* HTTP reached the server. */ }
            }
            return new String[]{Integer.toString(status), Long.toString(SystemClock.elapsedRealtime() - start), graphql ? flag(ready) : ""};
        } finally { connection.disconnect(); }
    }

    private void brightness(String[] args, SystemServices.Result result) {
        WindowManager.LayoutParams settings = activity.getWindow().getAttributes();
        if ("set".equals(args[1])) {
            float value = Float.parseFloat(args[2]);
            if (!Float.isFinite(value) || value < 0 || value > 1) throw new IllegalArgumentException("Invalid brightness");
            settings.screenBrightness = value;
            activity.getWindow().setAttributes(settings);
        } else if ("restore".equals(args[1])) {
            settings.screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE;
            activity.getWindow().setAttributes(settings);
        }
        float current = settings.screenBrightness;
        if (current < 0) current = android.provider.Settings.System.getInt(activity.getContentResolver(),
            android.provider.Settings.System.SCREEN_BRIGHTNESS, 0) / 255f;
        result.send("ready", Float.toString(Math.min(1, Math.max(0, current))));
    }

    private void haptics(String kind, SystemServices.Result result) {
        int effect;
        switch (kind) {
            case "selection": effect = HapticFeedbackConstants.CLOCK_TICK; break;
            case "light": effect = HapticFeedbackConstants.KEYBOARD_TAP; break;
            case "medium": effect = HapticFeedbackConstants.VIRTUAL_KEY; break;
            case "heavy": effect = HapticFeedbackConstants.LONG_PRESS; break;
            case "success": effect = Build.VERSION.SDK_INT >= 30 ? HapticFeedbackConstants.CONFIRM : HapticFeedbackConstants.LONG_PRESS; break;
            case "warning": effect = HapticFeedbackConstants.CONTEXT_CLICK; break;
            case "error": effect = Build.VERSION.SDK_INT >= 30 ? HapticFeedbackConstants.REJECT : HapticFeedbackConstants.LONG_PRESS; break;
            default: throw new IllegalArgumentException("Invalid haptic effect");
        }
        if (activity.getWindow().getDecorView().performHapticFeedback(effect)) result.send("ready");
        else result.send("unsupported", "The requested haptic effect is unavailable");
    }

    private void cellular(SystemServices.Result result) {
        TelephonyManager phone = activity.getSystemService(TelephonyManager.class);
        if (phone == null || !activity.getPackageManager().hasSystemFeature(PackageManager.FEATURE_TELEPHONY)) {
            result.send("unsupported", "No cellular service"); return;
        }
        String radio = "";
        try {
            switch (phone.getDataNetworkType()) {
                case TelephonyManager.NETWORK_TYPE_NR: radio = "nr"; break;
                case TelephonyManager.NETWORK_TYPE_LTE: radio = "lte"; break;
                case TelephonyManager.NETWORK_TYPE_HSPAP: case TelephonyManager.NETWORK_TYPE_HSPA: radio = "hspa"; break;
                case TelephonyManager.NETWORK_TYPE_UMTS: radio = "umts"; break;
                case TelephonyManager.NETWORK_TYPE_EDGE: radio = "edge"; break;
                case TelephonyManager.NETWORK_TYPE_GPRS: radio = "gprs"; break;
                default: break;
            }
        } catch (SecurityException ignored) { /* Other fields are available without phone-state access. */ }
        result.send("ready", radio, phone.getNetworkCountryIso(), flag(phone.isNetworkRoaming()));
    }

    private final class StepRead implements SensorEventListener {
        final long window;
        final SystemServices.Result result;
        final Runnable timeout = () -> end("failed", "No step count was reported");
        StepRead(long window, SystemServices.Result result) { this.window = window; this.result = result; }
        @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}
        @Override public void onSensorChanged(SensorEvent event) {
            end("ready", Long.toString((long)event.values[0]), "");
        }
        void end(String status, String... fields) {
            if (pendingSteps != this) return;
            pendingSteps = null;
            main.removeCallbacks(timeout);
            activity.getSystemService(SensorManager.class).unregisterListener(this);
            result.send(status, fields);
        }
        void start() {
            SensorManager manager = activity.getSystemService(SensorManager.class);
            if (!manager.registerListener(this, manager.getDefaultSensor(Sensor.TYPE_STEP_COUNTER), SensorManager.SENSOR_DELAY_NORMAL, main))
                end("failed", "Could not read the step counter");
            else main.postDelayed(timeout, 12_000);
        }
    }
    private void steps(long window, long since, SystemServices.Result result) {
        SensorManager manager = activity.getSystemService(SensorManager.class);
        if (since != 0 || manager == null || manager.getDefaultSensor(Sensor.TYPE_STEP_COUNTER) == null) {
            result.send("unsupported", "Android supplies a cumulative hardware step count"); return;
        }
        if (pendingSteps != null || stepPermissionPending) { result.send("failed", "A step request is already active"); return; }
        pendingSteps = new StepRead(window, result);
        if (Build.VERSION.SDK_INT >= 29 && activity.checkSelfPermission(Manifest.permission.ACTIVITY_RECOGNITION) != PackageManager.PERMISSION_GRANTED) {
            stepPermissionPending = true;
            try { activity.requestPermissions(new String[]{Manifest.permission.ACTIVITY_RECOGNITION}, STEP_PERMISSION); }
            catch (RuntimeException error) { stepPermissionPending = false; pendingSteps = null; throw error; }
        } else pendingSteps.start();
    }
    boolean permission(int request) {
        if (request != STEP_PERMISSION) return false;
        stepPermissionPending = false;
        StepRead steps = pendingSteps;
        if (steps != null) {
            if (activity.checkSelfPermission(Manifest.permission.ACTIVITY_RECOGNITION) == PackageManager.PERMISSION_GRANTED) steps.start();
            else steps.end("denied", "Activity recognition permission was denied");
        }
        return true;
    }

    private ParcelFileDescriptor document(String source) throws Exception {
        Uri uri = Uri.parse(source);
        if ("content".equals(uri.getScheme())) return activity.getContentResolver().openFileDescriptor(uri, "r");
        if ("file".equals(uri.getScheme())) source = uri.getPath();
        if (source == null || !new File(source).isAbsolute()) throw new IllegalArgumentException("Expected a local PDF");
        return ParcelFileDescriptor.open(new File(source), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    private String[] pdf(String[] args) throws Exception {
        try (ParcelFileDescriptor file = document(args[2]); PdfRenderer pdf = new PdfRenderer(file.dup())) {
            if ("info".equals(args[1])) return new String[]{Integer.toString(pdf.getPageCount())};
            try (PdfRenderer.Page page = pdf.openPage(Integer.parseInt(args[3]))) {
                double scale = Math.min(Math.min(4096, Integer.parseInt(args[4])) / (double)page.getWidth(),
                    Math.min(4096, Integer.parseInt(args[5])) / (double)page.getHeight());
                Bitmap image = Bitmap.createBitmap(Math.max(1, (int)Math.round(page.getWidth() * scale)),
                    Math.max(1, (int)Math.round(page.getHeight() * scale)), Bitmap.Config.ARGB_8888);
                File output = File.createTempFile("ffcrate-pdf-", ".png", activity.getCacheDir());
                try (FileOutputStream stream = new FileOutputStream(output)) {
                    image.eraseColor(Color.WHITE);
                    page.render(image, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                    if (!image.compress(Bitmap.CompressFormat.PNG, 100, stream)) throw new java.io.IOException("Could not encode the PDF page");
                } catch (Exception error) { output.delete(); throw error; }
                finally { image.recycle(); }
                return new String[]{output.getAbsolutePath(), "image/png"};
            }
        }
    }

    private void print(String[] args, SystemServices.Result result) {
        String source = args[1], title = args[2].isEmpty() ? "Document" : args[2];
        PrintManager manager = activity.getSystemService(PrintManager.class);
        manager.print(title, new PrintDocumentAdapter() {
            @Override public void onLayout(PrintAttributes before, PrintAttributes after, CancellationSignal cancellation,
                LayoutResultCallback callback, android.os.Bundle extras) {
                if (cancellation.isCanceled()) { callback.onLayoutCancelled(); return; }
                callback.onLayoutFinished(new PrintDocumentInfo.Builder(title).setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build(), !after.equals(before));
            }
            @Override public void onWrite(PageRange[] pages, ParcelFileDescriptor destination, CancellationSignal cancellation, WriteResultCallback callback) {
                io.execute(() -> {
                    try (InputStream input = new ParcelFileDescriptor.AutoCloseInputStream(document(source));
                         FileOutputStream output = new ParcelFileDescriptor.AutoCloseOutputStream(destination)) {
                        byte[] bytes = new byte[32768];
                        for (int count; !cancellation.isCanceled() && (count = input.read(bytes)) != -1;) output.write(bytes, 0, count);
                        if (cancellation.isCanceled()) callback.onWriteCancelled();
                        else callback.onWriteFinished(new PageRange[]{PageRange.ALL_PAGES});
                    } catch (Exception error) { callback.onWriteFailed(SystemServices.message(error)); }
                });
            }
        }, null);
        result.send("ready");
    }

    private void snapshot(String[] args, SystemServices.Result result) {
        View view = activity.snapshotSurface();
        if (view == null || !view.isShown()) { result.send("failed", "No visible canvas"); return; }
        float scale = view.getResources().getDisplayMetrics().density;
        float x = Float.parseFloat(args[1]), y = Float.parseFloat(args[2]);
        float width = Float.parseFloat(args[3]), height = Float.parseFloat(args[4]);
        Rect bounds = new Rect((int)Math.floor(x * scale), (int)Math.floor(y * scale),
            (int)Math.ceil((x + width) * scale), (int)Math.ceil((y + height) * scale));
        if (!bounds.intersect(0, 0, view.getWidth(), view.getHeight())
            || (long)bounds.width() * bounds.height() > 16_000_000) {
            result.send("failed", "Snapshot area is unavailable or too large"); return;
        }
        int[] origin = new int[2];
        view.getLocationInWindow(origin);
        bounds.offset(origin[0], origin[1]);
        Bitmap pixels = Bitmap.createBitmap(bounds.width(), bounds.height(), Bitmap.Config.ARGB_8888);
        try {
            PixelCopy.request(activity.getWindow(), bounds, pixels, status -> {
                if (status != PixelCopy.SUCCESS) {
                    pixels.recycle();
                    result.send("failed", "Could not capture the window pixels");
                    return;
                }
                if (io.isShutdown()) { pixels.recycle(); return; }
                background(result, () -> {
                    File output = File.createTempFile("ffcrate-snapshot-", ".png", activity.getCacheDir());
                    try (FileOutputStream stream = new FileOutputStream(output)) {
                        if (!pixels.compress(Bitmap.CompressFormat.PNG, 100, stream)) throw new java.io.IOException("Could not encode the snapshot");
                        return new String[]{output.getAbsolutePath(), Integer.toString(pixels.getWidth()), Integer.toString(pixels.getHeight())};
                    } catch (Exception error) { output.delete(); throw error; }
                    finally { pixels.recycle(); }
                });
            }, main);
        } catch (RuntimeException error) { pixels.recycle(); throw error; }
    }

    void close(long window) {
        stop(window);
        if (pendingSteps != null && pendingSteps.window == window) pendingSteps.end("cancelled", "Window closed");
    }
    void dispose() {
        for (Long window : new ArrayList<>(watches.keySet())) stop(window);
        if (pendingSteps != null) pendingSteps.end("cancelled", "Host closed");
        io.shutdownNow();
    }
}
