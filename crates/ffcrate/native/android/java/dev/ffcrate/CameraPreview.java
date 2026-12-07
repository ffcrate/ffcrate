package dev.ffcrate;

import android.Manifest;
import android.content.pm.PackageManager;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.os.Handler;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import java.util.Collections;

final class CameraPreview implements TextureView.SurfaceTextureListener {
    final long window, id;
    final FrameLayout clip;
    final TextureView texture;
    private final CameraManager manager;
    private final String deviceId;
    private final Handler main;
    private SystemServices.Result pending;
    private CameraDevice device;
    private CameraCaptureSession session;
    private Surface target;
    private boolean closed;

    CameraPreview(MobileActivity activity, Handler main, long window, long id, boolean front,
        SystemServices.Result result) throws CameraAccessException {
        if (activity.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED)
            throw new SecurityException("Camera permission is required");
        this.window = window; this.id = id; this.main = main; pending = result;
        manager = activity.getSystemService(CameraManager.class);
        int facing = front ? CameraCharacteristics.LENS_FACING_FRONT : CameraCharacteristics.LENS_FACING_BACK;
        String selected = null;
        for (String camera : manager.getCameraIdList()) {
            Integer lens = manager.getCameraCharacteristics(camera).get(CameraCharacteristics.LENS_FACING);
            if (lens != null && lens == facing) { selected = camera; break; }
        }
        if (selected == null) throw new IllegalStateException("The requested camera is unavailable");
        deviceId = selected;
        clip = new FrameLayout(activity);
        clip.setClipChildren(true);
        clip.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        texture = new TextureView(activity);
        texture.setSurfaceTextureListener(this);
        clip.addView(texture, new FrameLayout.LayoutParams(-1, -1));
        clip.setVisibility(View.INVISIBLE);
        ((FrameLayout)activity.findViewById(android.R.id.content)).addView(clip, new FrameLayout.LayoutParams(1, 1));
    }

    @Override public void onSurfaceTextureAvailable(SurfaceTexture incoming, int width, int height) {
        if (closed) return;
        incoming.setDefaultBufferSize(640, 480);
        target = new Surface(incoming);
        try {
            manager.openCamera(deviceId, new CameraDevice.StateCallback() {
                @Override public void onOpened(CameraDevice camera) {
                    if (closed || target == null) { camera.close(); return; }
                    device = camera;
                    startPreview(camera, target);
                }
                @Override public void onDisconnected(CameraDevice camera) { camera.close(); fail("Camera disconnected"); }
                @Override public void onError(CameraDevice camera, int error) { camera.close(); fail("Camera device error " + error); }
            }, main);
        } catch (CameraAccessException | SecurityException error) { fail(SystemServices.message(error)); }
    }

    private void startPreview(CameraDevice camera, Surface surface) {
        try {
            CaptureRequest.Builder request = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            request.addTarget(surface);
            camera.createCaptureSession(Collections.singletonList(surface), new CameraCaptureSession.StateCallback() {
                @Override public void onConfigured(CameraCaptureSession configured) {
                    if (closed || target != surface) { configured.close(); return; }
                    try {
                        session = configured;
                        configured.setRepeatingRequest(request.build(), null, main);
                        complete("ready", "");
                    } catch (CameraAccessException | IllegalStateException error) { fail(SystemServices.message(error)); }
                }
                @Override public void onConfigureFailed(CameraCaptureSession configured) { configured.close(); fail("Camera preview configuration failed"); }
            }, main);
        } catch (CameraAccessException | IllegalStateException error) { fail(SystemServices.message(error)); }
    }

    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture incoming, int width, int height) {}
    @Override public void onSurfaceTextureUpdated(SurfaceTexture incoming) {}
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture incoming) { release(); return true; }

    private void complete(String status, String message) {
        if (pending == null) return;
        SystemServices.Result result = pending; pending = null;
        if (message.isEmpty()) result.send(status); else result.send(status, message);
    }

    private void fail(String message) { complete("failed", message); close(); }

    private void release() {
        if (session != null) { session.close(); session = null; }
        if (device != null) { device.close(); device = null; }
        if (target != null) { target.release(); target = null; }
    }

    void close() {
        if (closed) return;
        closed = true;
        release();
        if (clip.getParent() instanceof ViewGroup) ((ViewGroup) clip.getParent()).removeView(clip);
        complete("cancelled", "Camera preview closed");
    }
}
