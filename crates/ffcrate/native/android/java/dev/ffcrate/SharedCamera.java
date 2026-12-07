package dev.ffcrate;

import android.Manifest;
import android.app.Dialog;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.graphics.YuvImage;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.media.MediaCodec;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.media.MediaRecorder;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Size;
import android.view.Surface;
import android.widget.ImageView;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** Camera2 sends each exposure to a latest-frame reader and, while recording, to the OS encoder. */
final class SharedCamera {
    static final int PERMISSION = 0x7f3a;
    private static final long FILE_LIMIT = 96 * 1024 * 1024;
    private final MobileActivity activity;
    private final Handler main;
    private Capture current;

    SharedCamera(MobileActivity activity, Handler main) { this.activity = activity; this.main = main; }
    boolean owns(long window, String id) { return current != null && current.window == window && current.id.equals(id); }

    void command(long window, String[] fields, SystemServices.Result result) throws Exception {
        String verb = fields[1], id = fields[2];
        if (!id.matches("[1-9][0-9]{0,19}")) throw new IllegalArgumentException("Invalid media stream identity");
        if ("capture".equals(verb)) {
            if (current != null) throw new IllegalStateException("A shared camera is already active");
            if ("1".equals(fields[4])) { result.send("unsupported", "This camera source supports video capture"); return; }
            current = new Capture(window, id, !"back".equals(fields[5]), result);
            if (activity.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) permission();
            else activity.requestPermissions(new String[]{Manifest.permission.CAMERA}, PERMISSION);
            return;
        }
        Capture capture = current;
        if ("close".equals(verb)) { close(window); result.send("ready"); return; }
        if (!owns(window, id) || !capture.open) { result.send("failed", "The shared camera is unavailable"); return; }
        String value = fields.length > 3 ? fields[3] : "";
        switch (verb) {
            case "preview": capture.preview(); break;
            case "frame": capture.snapshot(Integer.parseInt(value), Integer.parseInt(fields[4]), result); return;
            case "video":
                int rate = Integer.parseInt(value);
                if (rate < 1 || rate > 60) throw new IllegalArgumentException("Invalid video event rate");
                capture.interval = 1_000_000_000L / rate;
                capture.observer = result;
                return;
            case "stop_video": capture.observer = null; break;
            case "recording_formats":
                if (capture.encoder != null) result.send("ready", "recording_formats", "mp4-h264");
                else result.send("ready", "recording_formats");
                return;
            case "record":
                if (capture.encoder == null || (!value.isEmpty() && !"mp4-h264".equals(value))) {
                    result.send("unsupported", "This source cannot record in the requested format"); return;
                }
                capture.record(result, false); return;
            case "finish_recording": capture.record(result, true); return;
            default: result.send("unsupported", "This camera source has no audio track"); return;
        }
        result.send("ready");
    }

    void permission() {
        Capture capture = current;
        if (capture == null || capture.work != null) return;
        if (activity.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            current = null;
            capture.ready.send("denied", "Camera permission was denied");
        } else {
            capture.start();
        }
    }

    void close(long window) { if (current != null && current.window == window) dispose(); }
    void dispose() {
        Capture capture = current;
        current = null;
        if (capture != null) capture.close();
    }

    private final class Capture {
        final long window;
        final String id;
        final boolean front;
        final SystemServices.Result ready;
        ImageReader reader;
        CameraDevice device;
        CameraCaptureSession session;
        HandlerThread thread;
        Handler work;
        volatile Surface encoder;
        MediaRecorder recorder;
        File output;
        Dialog dialog;
        volatile ImageView preview;
        volatile boolean previewPending;
        volatile SystemServices.Result observer;
        volatile long interval;
        volatile boolean open;
        boolean recording;
        volatile boolean closed;
        int width, height;
        long sequence, startStamp, lastEvent, lastPreview;
        byte[] latest;

        Capture(long window, String id, boolean front, SystemServices.Result ready) {
            this.window = window; this.id = id; this.front = front; this.ready = ready;
        }

        void start() {
            thread = new HandlerThread("ffcrate-camera-frames"); thread.start();
            work = new Handler(thread.getLooper());
            work.post(() -> {
                if (closed) return;
                try { openCamera(); } catch (Exception error) { fail(SystemServices.message(error)); }
            });
        }

        private void openCamera() throws Exception {
            CameraManager manager = activity.getSystemService(CameraManager.class);
            int facing = front ? CameraCharacteristics.LENS_FACING_FRONT : CameraCharacteristics.LENS_FACING_BACK;
            String selected = null;
            StreamConfigurationMap settings = null;
            for (String id : manager.getCameraIdList()) {
                CameraCharacteristics info = manager.getCameraCharacteristics(id);
                if (Integer.valueOf(facing).equals(info.get(CameraCharacteristics.LENS_FACING))) {
                    selected = id; settings = info.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP); break;
                }
            }
            if (settings == null) throw new IOException("The requested camera is unavailable");
            Size[] sizes = settings.getOutputSizes(ImageFormat.YUV_420_888);
            if (sizes == null) throw new IOException("The camera has no YUV stream");
            Set<Size> recordSizes = new HashSet<>();
            Size[] outputs = settings.getOutputSizes(MediaRecorder.class);
            if (outputs != null) recordSizes.addAll(Arrays.asList(outputs));
            List<Size> candidates = new ArrayList<>();
            for (Size size : sizes) {
                if (size.getWidth() % 2 == 0 && size.getHeight() % 2 == 0 && size.getWidth() <= 1280 && size.getHeight() <= 720)
                    candidates.add(size);
            }
            candidates.sort(Comparator.comparingInt(size -> Math.abs(size.getWidth() * size.getHeight() - 640 * 480)));
            if (candidates.isEmpty()) throw new IOException("The camera has no supported frame size");
            Size size = candidates.get(0);
            for (Size candidate : candidates) {
                if (recordSizes.contains(candidate) && canEncode(candidate)) {
                    encoder = MediaCodec.createPersistentInputSurface(); size = candidate; break;
                }
            }
            width = size.getWidth(); height = size.getHeight();
            if (encoder != null) {
                try { prepare(); }
                catch (Exception error) { encoder.release(); encoder = null; }
            }
            reader = ImageReader.newInstance(width, height, ImageFormat.YUV_420_888, 3);
            reader.setOnImageAvailableListener(this::receive, work);
            manager.openCamera(selected, new CameraDevice.StateCallback() {
                @Override public void onOpened(CameraDevice camera) {
                    if (closed) { camera.close(); return; }
                    device = camera; configure();
                }
                @Override public void onDisconnected(CameraDevice camera) { camera.close(); fail("Camera disconnected"); }
                @Override public void onError(CameraDevice camera, int error) { camera.close(); fail("Camera device error " + error); }
            }, work);
        }

        private boolean canEncode(Size size) {
            MediaFormat format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.getWidth(), size.getHeight());
            format.setInteger(MediaFormat.KEY_COLOR_FORMAT, android.media.MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
            format.setInteger(MediaFormat.KEY_BIT_RATE, 2_000_000);
            format.setInteger(MediaFormat.KEY_FRAME_RATE, 30);
            format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);
            return new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(format) != null;
        }

        private void configure() {
            List<Surface> outputs = new ArrayList<>();
            outputs.add(reader.getSurface());
            if (encoder != null) outputs.add(encoder);
            try {
                device.createCaptureSession(outputs, new CameraCaptureSession.StateCallback() {
                    @Override public void onConfigured(CameraCaptureSession configured) {
                        if (closed) { configured.close(); return; }
                        try {
                            session = configured; repeat(false); open = true;
                            main.post(() -> { if (!closed) ready.send("ready", "stream", id, "0", "1"); });
                        } catch (Exception error) { fail(SystemServices.message(error)); }
                    }
                    @Override public void onConfigureFailed(CameraCaptureSession session) {
                        session.close();
                        if (closed) return;
                        if (encoder != null) { releaseRecorder(); encoder.release(); encoder = null; configure(); }
                        else fail("Camera outputs could not be configured");
                    }
                }, work);
            } catch (Exception error) { fail(SystemServices.message(error)); }
        }

        private void repeat(boolean record) throws Exception {
            CaptureRequest.Builder request = device.createCaptureRequest(record ? CameraDevice.TEMPLATE_RECORD : CameraDevice.TEMPLATE_PREVIEW);
            request.addTarget(reader.getSurface());
            if (record) request.addTarget(encoder);
            session.setRepeatingRequest(request.build(), null, work);
        }

        private void receive(ImageReader source) {
            try (Image image = source.acquireLatestImage()) {
                if (closed || image == null) return;
                long stamp = image.getTimestamp(), frame = ++sequence;
                if (startStamp == 0) startStamp = stamp;
                SystemServices.Result callback = observer;
                if (callback != null && stamp - lastEvent >= interval) {
                    lastEvent = stamp;
                    String time = Double.toString(Math.max(0, stamp - startStamp) / 1e9);
                    main.post(() -> {
                        if (!closed && observer == callback) callback.send("ready", "video_frame", id,
                            Long.toString(frame), time, Integer.toString(width), Integer.toString(height));
                    });
                }
                ImageView view = preview;
                if (latest != null && stamp - lastPreview < 66_000_000L) return;
                lastPreview = stamp;
                latest = nv21(image, latest);
                if (view == null || previewPending) return;
                previewPending = true;
                Bitmap bitmap = bitmap();
                main.post(() -> {
                    previewPending = false;
                    if (preview == view && bitmap != null) view.setImageBitmap(bitmap);
                });
            } catch (IllegalStateException error) { if (!closed) main.post(() -> fail(SystemServices.message(error))); }
        }

        private byte[] nv21(Image image, byte[] reuse) {
            byte[] data = reuse == null ? new byte[width * height * 3 / 2] : reuse;
            Image.Plane[] planes = image.getPlanes();
            copyPlane(planes[0], data, 0, width, height, 1);
            copyPlane(planes[2], data, width * height, width / 2, height / 2, 2);
            copyPlane(planes[1], data, width * height + 1, width / 2, height / 2, 2);
            return data;
        }

        private void copyPlane(Image.Plane plane, byte[] dest, int offset, int cols, int rows, int stride) {
            ByteBuffer data = plane.getBuffer();
            int origin = data.position();
            for (int row = 0; row < rows; row++) {
                int input = origin + row * plane.getRowStride();
                for (int col = 0; col < cols; col++) {
                    dest[offset] = data.get(input + col * plane.getPixelStride());
                    offset += stride;
                }
            }
        }

        private Bitmap bitmap() {
            if (latest == null) return null;
            ByteArrayOutputStream jpeg = new ByteArrayOutputStream();
            if (!new YuvImage(latest, ImageFormat.NV21, width, height, null).compressToJpeg(new Rect(0, 0, width, height), 84, jpeg)) return null;
            byte[] bytes = jpeg.toByteArray();
            return BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
        }

        void snapshot(int w, int h, SystemServices.Result reply) {
            if (w < 1 || h < 1 || w > 4096 || h > 4096) throw new IllegalArgumentException("Invalid frame dimensions");
            work.post(() -> {
                if (closed) { main.post(() -> reply.send("cancelled", "Camera closed")); return; }
                try {
                    Bitmap bitmap = bitmap();
                    if (bitmap == null) throw new IOException("No frame is ready");
                    File path = File.createTempFile("ffcrate-camera-", ".png", activity.getCacheDir());
                    try (FileOutputStream stream = new FileOutputStream(path)) {
                        if (!Bitmap.createScaledBitmap(bitmap, w, h, true).compress(Bitmap.CompressFormat.PNG, 100, stream))
                            throw new IOException("Could not save the capture frame");
                    } catch (IOException error) { path.delete(); throw error; }
                    main.post(() -> reply.send("ready", path.getAbsolutePath(), "image/png"));
                } catch (Exception error) { main.post(() -> reply.send("failed", SystemServices.message(error))); }
            });
        }

        void preview() {
            if (dialog != null) return;
            dialog = new Dialog(activity);
            ImageView image = new ImageView(activity);
            image.setContentDescription("Live camera preview");
            image.setAdjustViewBounds(true);
            image.setScaleType(ImageView.ScaleType.FIT_CENTER);
            dialog.setContentView(image);
            dialog.setOnDismissListener(ignored -> { preview = null; dialog = null; });
            preview = image;
            dialog.show();
            dialog.getWindow().setLayout(android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                Math.round(activity.getResources().getDisplayMetrics().widthPixels * 0.75f));
        }

        void record(SystemServices.Result reply, boolean finish) {
            work.post(() -> {
                if (closed) { main.post(() -> reply.send("cancelled", "Camera closed")); return; }
                try {
                    if (finish) {
                        String path = finish().getAbsolutePath();
                        main.post(() -> reply.send("ready", path, "video/mp4"));
                    } else {
                        begin();
                        main.post(() -> reply.send("ready"));
                    }
                } catch (Exception error) { main.post(() -> reply.send("failed", SystemServices.message(error))); }
            });
        }

        private void prepare() throws Exception {
            MediaRecorder next = Build.VERSION.SDK_INT >= 31 ? new MediaRecorder(activity) : new MediaRecorder();
            File file = File.createTempFile("ffcrate-recording-", ".mp4", activity.getCacheDir());
            try {
                next.setVideoSource(MediaRecorder.VideoSource.SURFACE);
                next.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
                next.setInputSurface(encoder);
                next.setVideoEncoder(MediaRecorder.VideoEncoder.H264);
                next.setVideoSize(width, height);
                next.setVideoFrameRate(30);
                next.setVideoEncodingBitRate(2_000_000);
                next.setMaxFileSize(FILE_LIMIT);
                next.setOutputFile(file.getAbsolutePath());
                next.prepare();
                recorder = next; output = file;
            } catch (Exception error) { next.release(); file.delete(); throw error; }
        }

        void begin() throws Exception {
            if (recording) throw new IOException("This stream is already recording");
            if (recorder == null) prepare();
            try {
                recorder.start();
                repeat(true);
                recording = true;
            } catch (Exception error) { releaseRecorder(); throw error; }
        }

        File finish() throws Exception {
            if (!recording) throw new IOException("There is no recording to finish");
            MediaRecorder active = recorder; File file = output;
            recorder = null; output = null; recording = false;
            try {
                active.stop();
                if (file.length() == 0) throw new IOException("No frames were recorded");
                return file;
            } catch (Exception error) { file.delete(); throw error; }
            finally {
                active.release();
                if (!closed) {
                    try { repeat(false); }
                    catch (Exception error) { fail(SystemServices.message(error)); }
                }
            }
        }

        private void releaseRecorder() {
            if (recorder != null) recorder.release();
            if (output != null) output.delete();
            recorder = null; output = null; recording = false;
        }

        void fail(String reason) {
            main.post(() -> {
                if (closed) return;
                if (open) ready.send("ready", "track_ended", id, "video");
                else ready.send("failed", reason);
                if (current == this) current = null;
                close();
            });
        }

        void close() {
            if (closed) return;
            closed = true;
            if (dialog != null) dialog.dismiss();
            if (work != null) work.post(() -> {
                if (session != null) session.close();
                if (device != null) device.close();
                releaseRecorder();
                if (encoder != null) encoder.release();
                if (reader != null) reader.close();
                thread.quitSafely();
            });
        }
    }
}
