package dev.ffcrate;

import android.app.Activity;
import android.app.Dialog;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.PixelFormat;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.DisplayMetrics;
import android.util.Size;
import android.widget.ImageView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;

/** The projection's one virtual display feeds preview, snapshots, frame observation and recording. */
final class SharedDisplay {
    private final MobileActivity activity;
    private final Handler main;
    private Capture current;

    SharedDisplay(MobileActivity activity, Handler main) {
        this.activity = activity;
        this.main = main;
    }

    boolean owns(long window, String id) {
        return current != null && current.window == window && current.id.equals(id);
    }

    void command(long window, String[] fields, SystemServices.Result result) throws Exception {
        String verb = fields[1], id = fields[2];
        if (!id.matches("[1-9][0-9]{0,19}")) throw new IllegalArgumentException("Invalid media stream identity");
        if ("capture".equals(verb)) {
            if (current != null) throw new IllegalStateException("A screen capture is already active");
            if ("1".equals(fields[4])) { result.send("unsupported", "This display source records video only"); return; }
            MediaProjectionManager manager = activity.getSystemService(MediaProjectionManager.class);
            if (manager == null || !declared()) { result.send("unsupported", "Declare the mediaProjection foreground service to capture the screen"); return; }
            Capture capture = new Capture(window, id, result);
            ScreenCaptureConsent.open(activity, capture);
            current = capture;
            return;
        }
        if (!owns(window, id)) { result.send("failed", "The screen capture is unavailable"); return; }
        Capture capture = current;
        if ("close".equals(verb)) { dispose(); result.send("ready"); return; }
        if (!capture.open) { result.send("failed", "The screen capture is still opening"); return; }
        switch (verb) {
            case "preview": capture.showPreview(); break;
            case "frame":
                int width = Integer.parseInt(fields[3]), height = Integer.parseInt(fields[4]);
                if (width < 1 || height < 1 || width > 4096 || height > 4096)
                    throw new IllegalArgumentException("Invalid frame dimensions");
                capture.run(result, () -> result.send("ready", capture.snapshot(width, height), "image/png"));
                return;
            case "video":
                int rate = Integer.parseInt(fields[3]);
                if (rate < 1 || rate > 60) throw new IllegalArgumentException("Invalid video event rate");
                capture.interval = 1_000_000_000L / rate;
                capture.observer = result;
                return;
            case "stop_video": capture.observer = null; break;
            case "recording_formats":
                capture.run(result, () -> {
                    if (ScreenRecorder.supports(capture.size)) result.send("ready", "recording_formats", "mp4-h264");
                    else result.send("ready", "recording_formats");
                });
                return;
            case "record":
                if (fields.length > 3 && !"mp4-h264".equals(fields[3])) {
                    result.send("unsupported", "The screen recorder encodes H.264 MP4"); return;
                }
                capture.run(result, () -> capture.begin(result));
                return;
            case "finish_recording":
                capture.run(result, () -> result.send("ready", capture.finish(), "video/mp4"));
                return;
            default: result.send("unsupported", "This display source has no audio track"); return;
        }
        result.send("ready");
    }

    private boolean declared() {
        try {
            PackageManager packages = activity.getPackageManager();
            packages.getActivityInfo(new ComponentName(activity, ScreenCaptureConsent.class), 0);
            ServiceInfo service = packages.getServiceInfo(new ComponentName(activity, ScreenCaptureService.class), 0);
            return Build.VERSION.SDK_INT < 29 ||
                (service.getForegroundServiceType() & ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION) != 0;
        } catch (PackageManager.NameNotFoundException absent) { return false; }
    }

    void close(long window) { if (current != null && current.window == window) dispose(); }

    void dispose() {
        Capture capture = current;
        current = null;
        if (capture != null) {
            if (!capture.open) capture.ready.send("cancelled", "Screen capture was closed");
            capture.close();
        }
    }

    private interface Job { void run() throws Exception; }

    private final class Capture implements ScreenCaptureService.Client, ScreenCaptureConsent.Result {
        final long window;
        final String id;
        final SystemServices.Result ready;
        Intent permission;
        HandlerThread thread;
        Handler work;
        Dialog dialog;
        volatile ImageView preview;
        volatile boolean previewPending, open, closed;
        volatile long interval;
        volatile SystemServices.Result observer;
        MediaProjection projection;
        VirtualDisplay display;
        ImageReader reader;
        ScreenRecorder recording;
        String recordingError;
        Size size;
        ByteBuffer pixels;
        Bitmap frame;
        long sequence, origin, lastFrame, lastEvent, lastPreview;

        Capture(long window, String id, SystemServices.Result ready) {
            this.window = window;
            this.id = id;
            this.ready = ready;
        }

        @Override public void consent(int code, Intent data) {
            if (current != this || closed) return;
            if (code != Activity.RESULT_OK || data == null) {
                current = null;
                ready.send("denied", "Screen capture permission was denied");
                close();
                return;
            }
            permission = data;
            try { ScreenCaptureService.start(activity, this); }
            catch (RuntimeException error) { stopped(SystemServices.message(error)); }
        }

        @Override public void foreground() {
            if (closed) return;
            DisplayMetrics metrics = new DisplayMetrics();
            activity.getWindowManager().getDefaultDisplay().getRealMetrics(metrics);
            Intent token = permission;
            permission = null;
            thread = new HandlerThread("ffcrate-display-frames");
            thread.start();
            work = new Handler(thread.getLooper());
            work.post(() -> {
                if (closed) return;
                try { start(token, metrics); }
                catch (Exception error) { main.post(() -> stopped(SystemServices.message(error))); }
            });
        }

        private void start(Intent token, DisplayMetrics metrics) throws IOException {
            MediaProjectionManager manager = activity.getSystemService(MediaProjectionManager.class);
            projection = manager.getMediaProjection(Activity.RESULT_OK, token);
            if (projection == null) throw new IOException("Android could not open the screen capture");
            projection.registerCallback(new MediaProjection.Callback() {
                @Override public void onStop() { main.post(() -> stopped("Screen sharing ended")); }
                @Override public void onCapturedContentResize(int width, int height) {
                    if (display == null || closed) return;
                    Size next = captureSize(width, height);
                    if (next.equals(size)) return;
                    ImageReader replacement = reader(next);
                    try {
                        display.resize(next.getWidth(), next.getHeight(), metrics.densityDpi);
                        display.setSurface(replacement.getSurface());
                    } catch (RuntimeException error) {
                        replacement.close();
                        main.post(() -> stopped(SystemServices.message(error)));
                        return;
                    }
                    reader.close();
                    size = next;
                    reader = replacement;
                    frame = null;
                    pixels = null;
                }
            }, work);
            size = captureSize(metrics.widthPixels, metrics.heightPixels);
            reader = reader(size);
            display = projection.createVirtualDisplay("FFCrate Screen Capture", size.getWidth(), size.getHeight(),
                metrics.densityDpi, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, reader.getSurface(), null, work);
            if (display == null) throw new IOException("Android could not create the virtual display");
            main.post(() -> {
                if (current == this && !closed) { open = true; ready.send("ready", "stream", id, "0", "1"); }
            });
        }

        private ImageReader reader(Size size) {
            ImageReader result = ImageReader.newInstance(size.getWidth(), size.getHeight(), PixelFormat.RGBA_8888, 3);
            result.setOnImageAvailableListener(this::receive, work);
            return result;
        }

        private void receive(ImageReader source) {
            if (closed || source != reader) return;
            try (Image image = source.acquireLatestImage()) {
                if (image == null) return;
                long now = System.nanoTime();
                if (origin == 0) origin = now;
                long index = ++sequence;
                SystemServices.Result callback = observer;
                if (callback != null && now - lastEvent >= interval) {
                    lastEvent = now;
                    String time = Double.toString((now - origin) / 1e9);
                    String width = Integer.toString(size.getWidth()), height = Integer.toString(size.getHeight());
                    main.post(() -> {
                        if (!closed && observer == callback)
                            callback.send("ready", "video_frame", id, Long.toString(index), time, width, height);
                    });
                }
                if (frame != null && now - lastFrame < (recording == null ? 66_000_000L : 32_000_000L)) return;
                lastFrame = now;
                copy(image);
                if (recording != null) {
                    try { recording.draw(frame); }
                    catch (RuntimeException error) {
                        recordingError = SystemServices.message(error);
                        recording.close();
                        recording = null;
                    }
                }
                ImageView view = preview;
                if (now - lastPreview >= 100_000_000L && view != null && !previewPending) {
                    lastPreview = now;
                    updatePreview(view);
                }
            } catch (RuntimeException error) { main.post(() -> stopped(SystemServices.message(error))); }
        }

        private void copy(Image image) {
            int width = size.getWidth(), height = size.getHeight();
            Image.Plane plane = image.getPlanes()[0];
            ByteBuffer source = plane.getBuffer();
            int offset = source.position(), stride = plane.getRowStride(), rowBytes = width * 4;
            if (plane.getPixelStride() != 4) throw new IllegalStateException("Unexpected screen pixel layout");
            if (frame == null) {
                frame = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
                frame.setHasAlpha(false);
            }
            if (stride == rowBytes) { frame.copyPixelsFromBuffer(source); return; }
            if (pixels == null) pixels = ByteBuffer.allocateDirect(rowBytes * height);
            pixels.clear();
            for (int row = 0; row < height; row++) {
                int start = offset + row * stride;
                source.limit(start + rowBytes).position(start);
                pixels.put(source);
            }
            pixels.flip();
            frame.copyPixelsFromBuffer(pixels);
        }

        private String snapshot(int width, int height) throws IOException {
            if (frame == null) throw new IOException("No frame is ready");
            File path = File.createTempFile("ffcrate-display-", ".png", activity.getCacheDir());
            try (FileOutputStream stream = new FileOutputStream(path)) {
                if (!Bitmap.createScaledBitmap(frame, width, height, true).compress(Bitmap.CompressFormat.PNG, 100, stream))
                    throw new IOException("Could not save the capture frame");
            } catch (IOException error) { path.delete(); throw error; }
            return path.getAbsolutePath();
        }

        void showPreview() {
            if (dialog != null) return;
            dialog = new Dialog(activity);
            ImageView image = new ImageView(activity);
            image.setContentDescription("Live screen preview");
            image.setScaleType(ImageView.ScaleType.FIT_CENTER);
            dialog.setContentView(image);
            dialog.setOnDismissListener(ignored -> { preview = null; dialog = null; });
            preview = image;
            dialog.show();
            dialog.getWindow().setLayout(-1, Math.round(activity.getResources().getDisplayMetrics().heightPixels * 0.6f));
            work.post(() -> { if (!closed && !previewPending && preview == image) updatePreview(image); });
        }

        private void updatePreview(ImageView target) {
            if (frame == null) return;
            float scale = Math.min(1f, 480f / Math.max(frame.getWidth(), frame.getHeight()));
            Bitmap bitmap = Bitmap.createScaledBitmap(frame, Math.max(1, Math.round(frame.getWidth() * scale)),
                Math.max(1, Math.round(frame.getHeight() * scale)), true);
            if (bitmap == frame) bitmap = frame.copy(Bitmap.Config.ARGB_8888, false);
            Bitmap display = bitmap;
            previewPending = true;
            main.post(() -> {
                previewPending = false;
                if (!closed && preview == target) target.setImageBitmap(display);
            });
        }

        void begin(SystemServices.Result result) throws Exception {
            if (recording != null) throw new IOException("This stream is already recording");
            if (!ScreenRecorder.supports(size)) { result.send("unsupported", "No H.264 encoder supports this capture size"); return; }
            if (frame == null) throw new IOException("No frame is ready");
            recordingError = null;
            ScreenRecorder started = new ScreenRecorder(activity, size);
            try {
                started.draw(frame);
                recording = started;
                result.send("ready");
            } catch (RuntimeException error) { started.close(); throw error; }
        }

        String finish() throws IOException {
            if (recordingError != null) { String error = recordingError; recordingError = null; throw new IOException(error); }
            if (recording == null) throw new IOException("There is no recording to finish");
            ScreenRecorder active = recording;
            recording = null;
            try { return active.finish(); }
            finally { active.close(); }
        }

        void run(SystemServices.Result result, Job job) {
            work.post(() -> {
                if (closed) { result.send("cancelled", "Screen capture was closed"); return; }
                try { job.run(); }
                catch (Exception error) { result.send("failed", SystemServices.message(error)); }
            });
        }

        @Override public void stopped(String reason) {
            if (current != this || closed) return;
            current = null;
            if (open) ready.send("ready", "track_ended", id, "video");
            else ready.send("failed", reason);
            close();
        }

        void close() {
            if (closed) return;
            closed = true;
            ScreenCaptureConsent.cancel(this);
            permission = null;
            if (dialog != null) dialog.dismiss();
            if (work == null) { ScreenCaptureService.stop(activity, this); return; }
            work.post(() -> {
                try {
                    if (recording != null) recording.close();
                    if (display != null) display.release();
                    if (reader != null) reader.close();
                    if (projection != null) projection.stop();
                } finally {
                    main.post(() -> ScreenCaptureService.stop(activity, this));
                    thread.quitSafely();
                }
            });
        }
    }

    private static Size captureSize(int width, int height) {
        float scale = Math.min(1f, Math.min(1280f / Math.max(width, height), 720f / Math.min(width, height)));
        return new Size(Math.max(16, 2 * (int)(width * scale / 2)), Math.max(16, 2 * (int)(height * scale / 2)));
    }
}
