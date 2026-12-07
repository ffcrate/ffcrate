package dev.ffcrate;

import android.Manifest;
import android.app.Activity;
import android.app.ActivityManager;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.ImageView;
import java.io.File;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

final class SystemServices {
    interface Result { void send(String status, String... fields); }
    private static final int LOCATION_PERMISSION = 0x7f30;
    private static final int INTENT_RESULT = 0x7f31;
    static final int CAMERA_RESULT = 0x7f32;
    static final int AUDIO_PERMISSION = 0x7f33;

    private final MobileActivity activity;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Map<Long, Set<String>> awake = new HashMap<>();
    private final Map<String, Stream> streams = new HashMap<>();
    private final SystemMedia media;
    private final WebSockets sockets = new WebSockets();
    private final SharedMicrophone microphone;
    private final SharedCamera sharedCamera;
    private final SharedDisplay sharedDisplay;
    private final PlatformServices platform;
    final ApplicationServices application;
    private FrameLayout splash;
    private Runnable pendingLocation;
    private Result locationPermission;
    private LocationListener locationListener;
    private Runnable locationTimeout;
    private Result locationResult;
    private long locationWindow;
    private Result intentResult;
    private long intentWindow;

    SystemServices(MobileActivity activity) {
        this.activity = activity;
        media = new SystemMedia(activity, main);
        microphone = new SharedMicrophone(activity, main);
        sharedCamera = new SharedCamera(activity, main);
        sharedDisplay = new SharedDisplay(activity, main);
        platform = new PlatformServices(activity, main);
        application = new ApplicationServices(activity);
    }

    void videoBegin(long window) { media.videoBegin(window); }
    void pictureInPictureChanged(boolean enabled) { media.pictureInPictureChanged(enabled); }
    void videoPlace(long window, long player, float scale, float x, float y, float width, float height,
        float left, float top, float clipWidth, float clipHeight) {
        media.videoPlace(window, player, scale, x, y, width, height, left, top, clipWidth, clipHeight);
    }

    void dispatch(long window, long callback, String packet) {
        Result result = (status, fields) -> activity.completeSystem(window, callback, SystemPacket.send(status, fields));
        try {
            String[] args = SystemPacket.read(packet);
            switch (args[0]) {
                case "close_window": close(window); return;
                case "capabilities": capabilities(result); return;
                case "media_stream": mediaStream(window, args, result); return;
                case "websocket": sockets.command(window, args, result); return;
                case "remote_push": RemotePush.command(activity, window, args, result); return;
                case "call_integration": CallService.command(activity, window, args, result); return;
                case "battery": battery(result); return;
                case "device": device(result); return;
                case "display_acquire": wake(window, args[1], true); break;
                case "display_release": wake(window, args[1], false); break;
                case "system_bars": bars(args); break;
                case "orientation": orientation(args[1]); break;
                case "intent": intent(window, args, result); return;
                case "share": share(args); break;
                case "sensor_start": startSensor(window, args[1], Integer.parseInt(args[2]), result); return;
                case "sensor_read": readSensor(window, args[1], result); return;
                case "sensor_stop": stopSensor(window, args[1]); break;
                case "location": case "location_watch": location(window, args, result); return;
                case "location_stop": stopLocation(window); break;
                case "splash": splash("1".equals(args[1])); break;
                case "vibration": vibrate(args[1]); break;
                default:
                    if (application.dispatch(window, args, result)) return;
                    if (platform.dispatch(window, args, result)) return;
                    if (media.dispatch(window, args, result)) return;
                    result.send("unsupported", args[0] + " is unavailable on Android");
                    return;
            }
            result.send("ready");
        } catch (SecurityException error) {
            result.send("denied", message(error));
        } catch (Exception error) {
            result.send("failed", message(error));
        }
    }

    private void mediaStream(long window, String[] args, Result result) throws Exception {
        String id = args[2];
        boolean display = sharedDisplay.owns(window, id), camera = sharedCamera.owns(window, id);
        if ("capture".equals(args[1])) {
            if (display || camera || microphone.owns(window, id)) {
                result.send("failed", "Close this media stream before choosing a new source"); return;
            }
            display = "display".equals(args[3]);
            camera = "camera".equals(args[3]);
        }
        if (display) sharedDisplay.command(window, args, result);
        else if (camera) sharedCamera.command(window, args, result);
        else microphone.command(window, args, result);
    }

    private void capabilities(Result result) {
        ArrayList<String> supported = new ArrayList<>();
        java.util.Collections.addAll(supported, "battery", "device", "display_acquire", "display_release",
            "system_bars", "orientation", "intent", "share", "location", "location_watch", "location_stop", "splash", "vibration", "random");
        SensorManager sensors = activity.getSystemService(SensorManager.class);
        if (sensors != null && !sensors.getSensorList(Sensor.TYPE_ALL).isEmpty())
            java.util.Collections.addAll(supported, "sensor_start", "sensor_read", "sensor_stop");
        supported.add("remote_push");
        supported.add("websocket");
        supported.add("media_stream");
        if (CallService.available(activity)) supported.add("call_integration");
        media.capabilities(supported);
        platform.capabilities(supported);
        application.capabilities(supported);
        result.send("ready", supported.toArray(new String[0]));
    }

    private void battery(Result result) {
        Intent status = activity.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (status == null) { result.send("unsupported", "Battery status is unavailable"); return; }
        int level = status.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
        int scale = status.getIntExtra(BatteryManager.EXTRA_SCALE, 0);
        int phase = status.getIntExtra(BatteryManager.EXTRA_STATUS, BatteryManager.BATTERY_STATUS_UNKNOWN);
        boolean present = status.getBooleanExtra(BatteryManager.EXTRA_PRESENT, true);
        String charge = level >= 0 && scale > 0 && level <= scale && present ? Double.toString((double)level / scale) : "";
        String state = !present ? "none" : phase == BatteryManager.BATTERY_STATUS_FULL ? "full"
            : phase == BatteryManager.BATTERY_STATUS_CHARGING ? "charging"
            : phase == BatteryManager.BATTERY_STATUS_DISCHARGING ? "discharging" : "unknown";
        PowerManager manager = activity.getSystemService(PowerManager.class);
        result.send("ready", charge, state, manager == null ? "" : manager.isPowerSaveMode() ? "1" : "0");
    }

    private void device(Result result) {
        ActivityManager manager = activity.getSystemService(ActivityManager.class);
        ActivityManager.MemoryInfo memory = new ActivityManager.MemoryInfo();
        if (manager != null) manager.getMemoryInfo(memory);
        result.send("ready", "android", Build.VERSION.RELEASE, Build.MANUFACTURER, Build.MODEL,
            Build.SUPPORTED_ABIS.length == 0 ? "" : Build.SUPPORTED_ABIS[0],
            Integer.toString(Runtime.getRuntime().availableProcessors()), Long.toString(memory.totalMem));
    }

    private void wake(long window, String owner, boolean enabled) {
        if (enabled) awake.computeIfAbsent(window, ignored -> new HashSet<>()).add(owner);
        else if (awake.containsKey(window)) {
            Set<String> owners = awake.get(window);
            owners.remove(owner);
            if (owners.isEmpty()) awake.remove(window);
        }
        updateWake();
    }

    private void updateWake() {
        if (awake.isEmpty()) activity.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else activity.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    private void bars(String[] args) {
        boolean status = "1".equals(args[1]), navigation = "1".equals(args[2]) || "1".equals(args[3]);
        boolean dark = "dark".equals(args[4]);
        View decor = activity.getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = decor.getWindowInsetsController();
            if (controller != null) {
                controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(dark ? mask : 0, mask);
                if (status) controller.hide(WindowInsets.Type.statusBars()); else controller.show(WindowInsets.Type.statusBars());
                if (navigation) controller.hide(WindowInsets.Type.navigationBars()); else controller.show(WindowInsets.Type.navigationBars());
                return;
            }
        }
        int flags = decor.getSystemUiVisibility() & ~(View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
            | View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        if (status) flags |= View.SYSTEM_UI_FLAG_FULLSCREEN;
        if (navigation) flags |= View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        if (dark) flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        decor.setSystemUiVisibility(flags);
    }

    private void orientation(String value) {
        int mode;
        switch (value) {
            case "portrait": mode = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT; break;
            case "portrait-reverse": mode = ActivityInfo.SCREEN_ORIENTATION_REVERSE_PORTRAIT; break;
            case "landscape": mode = ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE; break;
            case "landscape-reverse": mode = ActivityInfo.SCREEN_ORIENTATION_REVERSE_LANDSCAPE; break;
            case "any": mode = ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR; break;
            case "system": mode = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED; break;
            default: throw new IllegalArgumentException("Unknown orientation");
        }
        activity.setRequestedOrientation(mode);
    }

    private void intent(long window, String[] args, Result result) {
        Intent target;
        if ("settings".equals(args[1])) {
            switch (args[2]) {
                case "application": target = new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.parse("package:" + activity.getPackageName())); break;
                case "location": target = new Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS); break;
                case "network": target = new Intent(Settings.ACTION_WIRELESS_SETTINGS); break;
                case "bluetooth": target = new Intent(Settings.ACTION_BLUETOOTH_SETTINGS); break;
                case "battery": target = new Intent(Settings.ACTION_BATTERY_SAVER_SETTINGS); break;
                case "notifications": target = new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, activity.getPackageName()); break;
                default: throw new IllegalArgumentException("Unknown settings page");
            }
        } else if ("custom".equals(args[1]) && !args[2].isEmpty() && (args.length - 6) % 3 == 0) {
            target = new Intent(args[2]);
            Uri data = args[3].isEmpty() ? null : Uri.parse(args[3]);
            String mime = args[4].isEmpty() ? null : args[4];
            target.setDataAndType(data, mime);
            if (!args[5].isEmpty()) target.setPackage(args[5]);
            for (int i = 6; i < args.length; i += 3) {
                String name = args[i], value = args[i + 2];
                switch (args[i + 1]) {
                    case "text": target.putExtra(name, value); break;
                    case "integer": target.putExtra(name, Long.parseLong(value)); break;
                    case "number": target.putExtra(name, Double.parseDouble(value)); break;
                    case "bool": target.putExtra(name, "1".equals(value)); break;
                    default: throw new IllegalArgumentException("Unknown intent extra");
                }
            }
        } else throw new IllegalArgumentException("Invalid intent request");
        if (intentResult != null) throw new IllegalStateException("Another system activity is active");
        intentResult = result;
        intentWindow = window;
        try { activity.startActivityForResult(target, INTENT_RESULT); }
        catch (RuntimeException error) { intentResult = null; throw error; }
    }

    private void share(String[] args) throws Exception {
        ArrayList<Uri> files = new ArrayList<>();
        if (args.length > 36) throw new IllegalArgumentException("Too many shared files");
        for (int i = 4; i < args.length; i++) {
            Uri uri = Uri.parse(args[i]);
            if ("content".equals(uri.getScheme())) { files.add(uri); continue; }
            File file = new File("file".equals(uri.getScheme()) ? uri.getPath() : args[i]).getCanonicalFile();
            if (!file.isFile()) throw new IllegalArgumentException("A shared file does not exist");
            String extension = android.webkit.MimeTypeMap.getFileExtensionFromUrl(file.getName());
            String mime = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
            files.add(ShareFiles.grant(activity, file, mime == null ? "application/octet-stream" : mime, false));
        }
        String text = args[2] + (!args[2].isEmpty() && !args[3].isEmpty() ? "\n" : "") + args[3];
        Intent target = new Intent(files.size() > 1 ? Intent.ACTION_SEND_MULTIPLE : Intent.ACTION_SEND);
        target.putExtra(Intent.EXTRA_SUBJECT, args[1]);
        target.putExtra(Intent.EXTRA_TEXT, text);
        target.setType(files.isEmpty() ? "text/plain" : "*/*");
        if (!files.isEmpty()) {
            ClipData grants = ClipData.newRawUri("Attachment", files.get(0));
            for (int i = 1; i < files.size(); i++) grants.addItem(new ClipData.Item(files.get(i)));
            target.setClipData(grants);
            target.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            if (files.size() == 1) target.putExtra(Intent.EXTRA_STREAM, files.get(0));
            else target.putParcelableArrayListExtra(Intent.EXTRA_STREAM, files);
        }
        activity.startActivity(Intent.createChooser(target, args[1]));
    }

    private final class Stream implements SensorEventListener {
        final long window;
        final long intervalNanos;
        String[] sample;
        long last;
        Stream(long window, int interval) { this.window = window; intervalNanos = interval * 1_000_000L; }
        @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}
        @Override public void onSensorChanged(SensorEvent event) {
            if (sample != null && event.timestamp - last < intervalNanos) return;
            last = event.timestamp;
            sample = new String[]{Double.toString(event.timestamp / 1_000_000.0),
                Float.toString(event.values[0]), event.values.length > 1 ? Float.toString(event.values[1]) : "0",
                event.values.length > 2 ? Float.toString(event.values[2]) : "0"};
        }
    }

    private String streamKey(long window, String kind) { return window + ":" + kind; }

    private void startSensor(long window, String kind, int interval, Result result) {
        SensorManager manager = activity.getSystemService(SensorManager.class);
        int type;
        switch (kind) {
            case "accelerometer": type = Sensor.TYPE_ACCELEROMETER; break;
            case "gyroscope": type = Sensor.TYPE_GYROSCOPE; break;
            case "magnetometer": type = Sensor.TYPE_MAGNETIC_FIELD; break;
            case "light": type = Sensor.TYPE_LIGHT; break;
            case "pressure": type = Sensor.TYPE_PRESSURE; break;
            case "hinge": type = Sensor.TYPE_HINGE_ANGLE; break;
            case "steps": type = Sensor.TYPE_STEP_COUNTER; break;
            default: result.send("unsupported", "Unknown sensor"); return;
        }
        Sensor sensor = manager == null ? null : manager.getDefaultSensor(type);
        if (sensor == null) { result.send("unsupported", "The sensor is not available on this device"); return; }
        stopSensor(window, kind);
        interval = Math.max(16, Math.min(10_000, interval));
        Stream stream = new Stream(window, interval);
        if (manager.registerListener(stream, sensor, interval * 1000, main)) {
            streams.put(streamKey(window, kind), stream);
            result.send("ready");
        } else result.send("failed", "Android could not start the sensor");
    }

    private void readSensor(long window, String kind, Result result) {
        Stream stream = streams.get(streamKey(window, kind));
        if (stream == null || stream.sample == null) result.send("failed", "No sensor sample is available");
        else result.send("ready", stream.sample);
    }

    private void stopSensor(long window, String kind) {
        Stream stream = streams.remove(streamKey(window, kind));
        SensorManager manager = activity.getSystemService(SensorManager.class);
        if (stream != null && manager != null) manager.unregisterListener(stream);
    }

    private void location(long window, String[] args, Result result) {
        if (locationResult != null || pendingLocation != null) { result.send("failed", "Another location request is active"); return; }
        locationWindow = window;
        if (activity.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) != PackageManager.PERMISSION_GRANTED) {
            pendingLocation = () -> locate(args, result);
            locationPermission = result;
            try {
                activity.requestPermissions(new String[]{Manifest.permission.ACCESS_COARSE_LOCATION,
                    Manifest.permission.ACCESS_FINE_LOCATION}, LOCATION_PERMISSION);
            } catch (RuntimeException error) { pendingLocation = null; locationPermission = null; throw error; }
            return;
        }
        locate(args, result);
    }

    private void locate(String[] args, Result result) {
        try {
            boolean watch = "location_watch".equals(args[0]);
            LocationManager manager = activity.getSystemService(LocationManager.class);
            if (manager == null) { result.send("unsupported", "Location service is unavailable"); return; }
            boolean fine = activity.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED;
            String provider = "1".equals(args[1]) && fine && manager.isProviderEnabled(LocationManager.GPS_PROVIDER)
                ? LocationManager.GPS_PROVIDER : LocationManager.NETWORK_PROVIDER;
            if (!manager.isProviderEnabled(provider) && fine) provider = LocationManager.GPS_PROVIDER;
            if (!manager.isProviderEnabled(provider)) { result.send("failed", "Location services are disabled"); return; }
            Location last = manager.getLastKnownLocation(provider);
            long age = last == null ? Long.MAX_VALUE : (android.os.SystemClock.elapsedRealtimeNanos() - last.getElapsedRealtimeNanos()) / 1_000_000;
            boolean cached = last != null && age >= 0 && age <= Long.parseLong(args[3]);
            if (cached && !watch) { fix(result, last); return; }
            locationResult = result;
            locationListener = new LocationListener() {
                @Override public void onLocationChanged(Location location) {
                    if (locationListener != this) return;
                    if (!watch) clearLocation();
                    else if (locationTimeout != null) { main.removeCallbacks(locationTimeout); locationTimeout = null; }
                    fix(result, location);
                }
                @Override public void onProviderEnabled(String provider) {}
                @Override public void onProviderDisabled(String provider) {
                    if (locationListener == this) { clearLocation(); result.send("failed", "Location provider was disabled"); }
                }
                @Override public void onStatusChanged(String provider, int status, android.os.Bundle extras) {}
            };
            if (watch) {
                long interval = Math.max(250, Math.min(60_000, Long.parseLong(args[4])));
                manager.requestLocationUpdates(provider, interval, 0, locationListener, Looper.getMainLooper());
            } else manager.requestSingleUpdate(provider, locationListener, Looper.getMainLooper());
            if (cached) fix(result, last);
            else {
                locationTimeout = () -> { clearLocation(); result.send("failed", "Location timed out"); };
                main.postDelayed(locationTimeout, Math.max(1000, Math.min(120_000, Long.parseLong(args[2]))));
            }
        } catch (SecurityException error) { clearLocation(); result.send("denied", message(error)); }
        catch (RuntimeException error) { clearLocation(); result.send("failed", message(error)); }
    }

    private void clearLocation() {
        LocationManager manager = activity.getSystemService(LocationManager.class);
        if (manager != null && locationListener != null) manager.removeUpdates(locationListener);
        if (locationTimeout != null) main.removeCallbacks(locationTimeout);
        locationResult = null; locationListener = null; locationTimeout = null;
    }

    private void stopLocation(long window) {
        if (locationWindow != window) return;
        Result result = locationResult != null ? locationResult : locationPermission;
        clearLocation();
        pendingLocation = null;
        locationPermission = null;
        if (result != null) result.send("cancelled", "Location request stopped");
    }

    private void fix(Result result, Location location) {
        result.send("ready", Double.toString(location.getLatitude()), Double.toString(location.getLongitude()),
            Float.toString(location.getAccuracy()), location.hasAltitude() ? Double.toString(location.getAltitude()) : "",
            location.hasSpeed() ? Float.toString(location.getSpeed()) : "", location.hasBearing() ? Float.toString(location.getBearing()) : "",
            Long.toString(location.getTime()));
    }

    private void splash(boolean visible) {
        if (visible && splash == null) {
            splash = new FrameLayout(activity);
            splash.setBackgroundColor(0xff15212e);
            splash.setClickable(true);
            ImageView image = new ImageView(activity);
            image.setImageDrawable(activity.getApplicationInfo().loadIcon(activity.getPackageManager()));
            int side = Math.round(72 * activity.getResources().getDisplayMetrics().density);
            splash.addView(image, new FrameLayout.LayoutParams(side, side, Gravity.CENTER));
            activity.addContentView(splash, new FrameLayout.LayoutParams(-1, -1));
        } else if (!visible && splash != null) {
            if (splash.getParent() instanceof android.view.ViewGroup) ((android.view.ViewGroup)splash.getParent()).removeView(splash);
            splash = null;
        }
    }

    private void vibrate(String value) {
        Vibrator vibrator = activity.getSystemService(Vibrator.class);
        if (vibrator == null || !vibrator.hasVibrator()) throw new IllegalStateException("No vibrator is available");
        int duration = Math.max(0, Math.min(1000, Integer.parseInt(value)));
        if (duration == 0) vibrator.cancel();
        else vibrator.vibrate(VibrationEffect.createOneShot(duration, VibrationEffect.DEFAULT_AMPLITUDE));
    }

    boolean result(int request, int code, Intent data) {
        if (request == CAMERA_RESULT) return media.cameraResult(code);
        if (request != INTENT_RESULT) return false;
        Result result = intentResult;
        intentResult = null;
        if (result != null) result.send(code == Activity.RESULT_CANCELED ? "cancelled" : "ready",
            Integer.toString(code), data == null || data.getData() == null ? "" : data.getData().toString());
        return true;
    }

    void permission(int request) {
        if (application.permission(request)) return;
        if (platform.permission(request)) return;
        if (request == SharedMicrophone.PERMISSION) { microphone.permission(); return; }
        if (request == SharedCamera.PERMISSION) { sharedCamera.permission(); return; }
        if (request == AUDIO_PERMISSION) { media.audioPermission(); return; }
        if (request != LOCATION_PERMISSION || pendingLocation == null) return;
        Runnable pending = pendingLocation;
        Result result = locationPermission;
        pendingLocation = null; locationPermission = null;
        if (activity.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED) pending.run();
        else result.send("denied", "Location permission was denied");
    }

    void close(long window) {
        CallService.close(window);
        RemotePush.close(window);
        sockets.close(window);
        microphone.close(window);
        sharedCamera.close(window);
        sharedDisplay.close(window);
        application.close(window);
        stopLocation(window);
        awake.remove(window);
        updateWake();
        SensorManager manager = activity.getSystemService(SensorManager.class);
        streams.entrySet().removeIf(entry -> {
            if (entry.getValue().window != window) return false;
            if (manager != null) manager.unregisterListener(entry.getValue());
            return true;
        });
        if (intentWindow == window) intentResult = null;
        media.close(window);
        platform.close(window);
    }

    void dispose() {
        sockets.dispose();
        microphone.dispose();
        sharedCamera.dispose();
        sharedDisplay.dispose();
        application.dispose();
        clearLocation();
        pendingLocation = null;
        locationPermission = null;
        intentResult = null;
        awake.clear(); updateWake();
        SensorManager manager = activity.getSystemService(SensorManager.class);
        if (manager != null) for (Stream stream : streams.values()) manager.unregisterListener(stream);
        streams.clear();
        splash(false);
        media.dispose();
        platform.dispose();
    }

    static String message(Exception error) { return error.getMessage() == null ? error.getClass().getSimpleName() : error.getMessage(); }
}
