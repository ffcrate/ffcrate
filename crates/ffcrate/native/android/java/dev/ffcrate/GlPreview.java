package dev.ffcrate;

import android.graphics.SurfaceTexture;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.opengl.GLES20;
import android.os.Handler;
import android.os.HandlerThread;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;

final class GlPreview implements TextureView.SurfaceTextureListener {
    final long window, id;
    final FrameLayout clip;
    final TextureView texture;
    private final HandlerThread renderThread;
    private final Handler render;
    private final Handler main;
    private EGLDisplay display = EGL14.EGL_NO_DISPLAY;
    private EGLContext context = EGL14.EGL_NO_CONTEXT;
    private EGLSurface surface = EGL14.EGL_NO_SURFACE;
    private int width, height, program;
    private Batch batch;
    private boolean closed;
    private float[] frame = {0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};

    private static int activeDisplays;

    private static synchronized EGLDisplay acquireDisplay() {
        EGLDisplay candidate = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        if (candidate == EGL14.EGL_NO_DISPLAY || (activeDisplays == 0 && !EGL14.eglInitialize(candidate, new int[1], 0, new int[1], 0)))
            throw new IllegalStateException("Could not initialize EGL");
        activeDisplays++;
        return candidate;
    }

    private static synchronized void releaseDisplay(EGLDisplay candidate) {
        if (--activeDisplays == 0) EGL14.eglTerminate(candidate);
    }

    GlPreview(MobileActivity activity, Handler main, long window, long id) {
        this.window = window; this.id = id; this.main = main;
        renderThread = new HandlerThread("ffcrate-gles-" + Long.toUnsignedString(id));
        renderThread.start(); render = new Handler(renderThread.getLooper());
        clip = new FrameLayout(activity);
        clip.setClipChildren(true);
        clip.setVisibility(View.INVISIBLE);
        clip.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        texture = new TextureView(activity);
        texture.setOpaque(false);
        texture.setSurfaceTextureListener(this);
        clip.addView(texture, new FrameLayout.LayoutParams(-1, -1));
        ((FrameLayout)activity.findViewById(android.R.id.content)).addView(clip, new FrameLayout.LayoutParams(1, 1));
    }

    void upload(String vertex, String fragment, String data, SystemServices.Result result) {
        Batch candidate = new Batch(vertex, fragment, data);
        render.post(() -> {
            if (context == EGL14.EGL_NO_CONTEXT) {
                if (batch != null) batch.finish(main, "cancelled", "New geometry superseded the previous upload");
                batch = candidate; batch.ready = result;
                return;
            }
            candidate.ready = result;
            install(candidate);
        });
    }

    void draw(String data, SystemServices.Result result) {
        String[] parts = data.split(",", -1);
        if (parts.length != 20) throw new IllegalArgumentException("Invalid GL frame");
        float[] next = new float[20];
        for (int i = 0; i < next.length; i++) {
            next[i] = Float.parseFloat(parts[i]);
            if (!Float.isFinite(next[i])) throw new IllegalArgumentException("Invalid GL frame");
        }
        render.post(() -> { frame = next; paint(); main.post(() -> result.send("ready")); });
    }

    @Override public void onSurfaceTextureAvailable(SurfaceTexture texture, int width, int height) {
        if (closed) return;
        render.post(() -> {
            this.width = width; this.height = height;
            try {
                display = acquireDisplay();
                int[] attributes = {EGL14.EGL_SURFACE_TYPE, EGL14.EGL_WINDOW_BIT, EGL14.EGL_RENDERABLE_TYPE, 4,
                    EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8,
                    EGL14.EGL_ALPHA_SIZE, 8, EGL14.EGL_DEPTH_SIZE, 16, EGL14.EGL_NONE};
                EGLConfig[] configurations = new EGLConfig[1]; int[] count = new int[1];
                if (!EGL14.eglChooseConfig(display, attributes, 0, configurations, 0, 1, count, 0) || count[0] == 0)
                    throw new IllegalStateException("No RGBA GLES configuration");
                context = EGL14.eglCreateContext(display, configurations[0], EGL14.EGL_NO_CONTEXT,
                    new int[] { EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE }, 0);
                surface = EGL14.eglCreateWindowSurface(display, configurations[0], texture, new int[] {EGL14.EGL_NONE}, 0);
                if (context == EGL14.EGL_NO_CONTEXT || surface == EGL14.EGL_NO_SURFACE || !EGL14.eglMakeCurrent(display, surface, surface, context))
                    throw new IllegalStateException("Could not bind the GL surface");
                if (batch != null) install(batch);
            } catch (RuntimeException error) {
                if (batch != null) batch.finish(main, "failed", SystemServices.message(error));
                release();
            }
        });
    }

    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture texture, int width, int height) {
        if (!closed) render.post(() -> { this.width = width; this.height = height; paint(); });
    }

    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture texture) {
        if (render.post(() -> { release(); texture.release(); })) return false;
        return true;
    }

    @Override public void onSurfaceTextureUpdated(SurfaceTexture texture) {}

    private static int shader(int type, String source) {
        int shader = GLES20.glCreateShader(type);
        GLES20.glShaderSource(shader, source); GLES20.glCompileShader(shader);
        int[] compiled = new int[1];
        GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, compiled, 0);
        if (compiled[0] != 0) return shader;
        String error = GLES20.glGetShaderInfoLog(shader); GLES20.glDeleteShader(shader);
        throw new IllegalArgumentException(error);
    }

    private void install(Batch candidate) {
        int vertex = 0, fragment = 0, next = 0;
        try {
            vertex = shader(GLES20.GL_VERTEX_SHADER, candidate.vertex);
            fragment = shader(GLES20.GL_FRAGMENT_SHADER, candidate.fragment);
            next = GLES20.glCreateProgram();
            GLES20.glAttachShader(next, vertex); GLES20.glAttachShader(next, fragment);
            GLES20.glBindAttribLocation(next, 0, "a_position"); GLES20.glBindAttribLocation(next, 1, "a_color");
            GLES20.glLinkProgram(next);
            int[] linked = new int[1]; GLES20.glGetProgramiv(next, GLES20.GL_LINK_STATUS, linked, 0);
            if (linked[0] == 0) throw new IllegalArgumentException(GLES20.glGetProgramInfoLog(next));
            if (program != 0) GLES20.glDeleteProgram(program);
            program = next; next = 0; batch = candidate;
            paint(); candidate.finish(main, "ready", "");
        } catch (RuntimeException error) { candidate.finish(main, "failed", SystemServices.message(error)); }
        finally {
            if (vertex != 0) GLES20.glDeleteShader(vertex);
            if (fragment != 0) GLES20.glDeleteShader(fragment);
            if (next != 0) GLES20.glDeleteProgram(next);
        }
    }

    private void paint() {
        if (program == 0 || surface == EGL14.EGL_NO_SURFACE) return;
        GLES20.glViewport(0, 0, width, height);
        GLES20.glClearColor(frame[0], frame[1], frame[2], frame[3]);
        GLES20.glEnable(GLES20.GL_DEPTH_TEST);
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT | GLES20.GL_DEPTH_BUFFER_BIT);
        GLES20.glUseProgram(program);
        FloatBuffer vertices = batch.vertices;
        GLES20.glEnableVertexAttribArray(0);
        GLES20.glVertexAttribPointer(0, 3, GLES20.GL_FLOAT, false, 28, vertices.position(0));
        GLES20.glEnableVertexAttribArray(1);
        GLES20.glVertexAttribPointer(1, 4, GLES20.GL_FLOAT, false, 28, vertices.position(3));
        int matrix = GLES20.glGetUniformLocation(program, "u_transform");
        if (matrix >= 0) GLES20.glUniformMatrix4fv(matrix, 1, false, frame, 4);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, vertices.capacity() / 7);
        EGL14.eglSwapBuffers(display, surface);
    }

    private void release() {
        if (display == EGL14.EGL_NO_DISPLAY) return;
        if (program != 0) { GLES20.glDeleteProgram(program); program = 0; }
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
        if (surface != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, surface);
        if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context);
        releaseDisplay(display);
        surface = EGL14.EGL_NO_SURFACE; context = EGL14.EGL_NO_CONTEXT; display = EGL14.EGL_NO_DISPLAY;
    }

    void close() {
        if (closed) return;
        closed = true;
        if (clip.getParent() instanceof ViewGroup) ((ViewGroup)clip.getParent()).removeView(clip);
        render.post(() -> {
            if (batch != null) batch.finish(main, "cancelled", "GL surface closed");
            release(); renderThread.quitSafely();
        });
    }

    private static final class Batch {
        final String vertex, fragment;
        final FloatBuffer vertices;
        SystemServices.Result ready;

        Batch(String vertex, String fragment, String source) {
            if (vertex.length() > 4096 || fragment.length() > 4096 || source.isEmpty() || source.length() > 86016 || source.length() % 168 != 0)
                throw new IllegalArgumentException("Invalid GL triangle batch");
            this.vertex = vertex; this.fragment = fragment;
            ByteBuffer data = ByteBuffer.allocateDirect(source.length() / 2).order(ByteOrder.nativeOrder());
            for (int offset = 0; offset < source.length(); offset += 8) {
                int bits = 0;
                for (int byteOffset = 0; byteOffset < 4; byteOffset++) {
                    int high = Character.digit(source.charAt(offset + byteOffset * 2), 16);
                    int low = Character.digit(source.charAt(offset + byteOffset * 2 + 1), 16);
                    if (high < 0 || low < 0) throw new IllegalArgumentException("Invalid GL vertex encoding");
                    bits |= ((high << 4) | low) << (byteOffset * 8);
                }
                float component = Float.intBitsToFloat(bits);
                if (!Float.isFinite(component)) throw new IllegalArgumentException("Invalid GL vertex component");
                data.putFloat(component);
            }
            data.flip(); vertices = data.asFloatBuffer();
        }

        void finish(Handler main, String status, String message) {
            SystemServices.Result result = ready; ready = null;
            if (result != null) main.post(() -> { if (message.isEmpty()) result.send(status); else result.send(status, message); });
        }
    }
}
