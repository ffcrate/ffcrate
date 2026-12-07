package dev.ffcrate;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.res.AssetManager;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.ColorFilter;
import android.graphics.drawable.Drawable;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.provider.MediaStore;
import android.provider.Settings;
import android.util.LruCache;
import android.util.Log;
import android.view.Choreographer;
import android.view.DisplayCutout;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.text.InputType;
import android.widget.ImageButton;
import android.widget.FrameLayout;
import android.webkit.MimeTypeMap;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** An Android Activity hosting the first-party Rust scene and Canvas adapter. */
public class MobileActivity extends Activity implements SensorEventListener {
    private static final String TAG = "FFCrate";
    private static final int DOCUMENT_REQUEST = 311;
    private static final long MAX_IMPORT_BYTES = 64L * 1024 * 1024;
    private static final ConcurrentHashMap<String, Typeface> fonts = new ConcurrentHashMap<>();
    private final LinkedHashMap<Long, Boolean> windows = new LinkedHashMap<>();
    private final ExecutorService documentIo = Executors.newSingleThreadExecutor();
    private final Paint pen = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Path outline = new Path();
    private final RectF rect = new RectF();
    private final Rect ink = new Rect();
    private int imageTotalBudget = 64 * 1024 * 1024;
    private int imageItemBudget = 24 * 1024 * 1024;
    private long imageEpoch;
    private final LruCache<String, Bitmap> images = new LruCache<String, Bitmap>(imageTotalBudget) {
        @Override protected int sizeOf(String key, Bitmap value) { return value.getAllocationByteCount(); }
    };
    private DrawingView surface;
    private ImageButton back;
    private long active;
    private boolean running;
    private boolean destroyed;
    private int imeKind;
    private byte pose;
    private SensorManager sensors;
    private WindowInsets insets;
    private Canvas canvas;
    private Bitmap raster;
    private DocumentRequest document;
    private final SystemServices systemServices = new SystemServices(this);

    protected String sceneLibrary() { return "ffcrate_mobile_storybook"; }
    /** A native host can place this view inside its own Activity layout. */
    protected void mountFFCrate(View content) { setContentView(content); }
    private native long createScene(String assets, String cache);
    private native void destroyScene();
    private native byte[] accessibilitySnapshot(long id);
    private native boolean accessibilityAction(long id, long node, int action, byte[] text);

    void videoBegin(long window) { systemServices.videoBegin(window); }
    View snapshotSurface() { return surface; }
    void videoPlace(long window, long player, float x, float y, float width, float height,
        float left, float top, float clipWidth, float clipHeight) {
        systemServices.videoPlace(window, player, density(), x, y, width, height, left, top, clipWidth, clipHeight);
    }
    private native boolean initialFullscreen();
    private native void sendEvent(long id, int kind, int code, int flags, float x, float y, float a, float b, String value);
    private native void sendImage(long id, int format, byte[] bytes);
    native void completeNotice(long window, long callback, String packet);
    native void completeSystem(long window, long callback, String packet);
    native String scanBarcode(byte[] pixels, int width, int height, String formats);
    private native void finishDocuments(long id, long action, String result, boolean failure);
    private native int inputKind(long id);
    private native boolean needsBlur(long id);
    private native int canvasColor(long id);
    private native void webMessage(long window, long key, long action, byte[] data);
    private WebSurfaces webSurfaces;
    private java.util.ArrayList<WebSurfaces.Placement> webFrame;
    private boolean webFrameQueued;
    private long webFrameWindow;

    private boolean hasEmbeddedBrowser() {
        return android.webkit.WebView.getCurrentWebViewPackage() != null;
    }

    private void beginWebFrame(long window) {
        webFrameWindow = window;
        webFrame = new java.util.ArrayList<>();
    }

    private void addWebFrame(long key, long action, float[] bounds, byte[] source, byte[] origins, byte[] title, int options) {
        java.nio.charset.Charset utf8 = java.nio.charset.StandardCharsets.UTF_8;
        webFrame.add(new WebSurfaces.Placement(key, action, bounds, new String(source, utf8),
            new String(origins, utf8).split("\n"), new String(title, utf8), options));
    }

    private void endWebFrame() {
        if (webFrameQueued) return;
        webFrameQueued = true;
        surface.post(() -> {
            webFrameQueued = false;
            if (webSurfaces == null || webFrameWindow != active) return;
            webSurfaces.activate(active);
            webSurfaces.sync(active, webFrame, density());
        });
    }
    private native void paintScene(long id, float width, float height, float density,
        float screenWidth, float screenHeight, float top, float right, float bottom, float left, int rotation,
        float systemTop, float systemRight, float systemBottom, float systemLeft, float visibleHeight,
        float keyboardInset);
    private native void blurPixels(Bitmap bitmap, float x, float y, float width, float height,
        float clipX, float clipY, float clipW, float clipH, float radius, float corners, int color);

    private final Choreographer.FrameCallback clock = this::frame;
    private void frame(long frameTimeNanos) {
        if (!running || active == 0) return;
        sendEvent(active, 8, 0, 1, 0, 0, 0, 0, null);
        if (running) Choreographer.getInstance().postFrameCallback(clock);
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        HostServices.attach(this);
        LocalAuthentication.attach(this);
        MediaLibrary.attach(this);
        System.loadLibrary(sceneLibrary());
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        else getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE |
            View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        FrameLayout layout = new FrameLayout(this);
        webSurfaces = new WebSurfaces(layout, this::webMessage);
        surface = new DrawingView();
        layout.addView(surface, new FrameLayout.LayoutParams(-1, -1));
        back = new ImageButton(this);
        back.setImageDrawable(new BackChevron(Math.round(20 * density())));
        back.setContentDescription("Close current window");
        back.setOnClickListener(view -> windowCommand(active, 2, "", false));
        back.setVisibility(View.GONE);
        layout.addView(back, new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.LEFT));
        layout.setOnApplyWindowInsetsListener((view, value) -> {
            insets = value;
            updateBack();
            surface.invalidate();
            return value;
        });
        if (Build.VERSION.SDK_INT >= 30) layout.setWindowInsetsAnimationCallback(new ImeAnimation());
        mountFFCrate(layout);
        try {
            File assets = new File(getFilesDir(), "assets");
            unpack(getAssets(), "ffcrate", assets);
            active = createScene(assets.getAbsolutePath(), getCacheDir().getAbsolutePath());
        } catch (IOException error) {
            throw new IllegalStateException("Could not unpack FFCrate app assets", error);
        }
        if (active == 0) throw new IllegalStateException("Could not start the FFCrate scene");
        windows.put(active, false);
        if (initialFullscreen()) windowCommand(active, 4, "", false);
        sensors = getSystemService(SensorManager.class);
        Notices.attach(this);
        launchLink(getIntent());
        receiveShare(getIntent());
    }

    private void unpack(AssetManager manager, String name, File destination) throws IOException {
        String[] children = manager.list(name);
        if (children == null) throw new IOException("Missing asset " + name);
        if (children.length == 0) {
            try (InputStream source = manager.open(name); OutputStream target = new FileOutputStream(destination)) {
                transfer(source, target, Long.MAX_VALUE);
            }
            return;
        }
        if (!destination.isDirectory() && !destination.mkdirs()) throw new IOException("Could not create asset directory");
        for (String child : children) unpack(manager, name + "/" + child, new File(destination, child));
    }

    @Override protected void onResume() {
        super.onResume();
        systemServices.application.phase("foreground");
        running = true;
        sendEvent(active, 21, 0, 0, 0, 0, 0, 0, null);
        Choreographer.getInstance().postFrameCallback(clock);
        Sensor gravity = sensors == null ? null : sensors.getDefaultSensor(Sensor.TYPE_GRAVITY);
        if (gravity != null) sensors.registerListener(this, gravity, SensorManager.SENSOR_DELAY_NORMAL);
        surface.invalidate();
    }

    @Override public void onPictureInPictureModeChanged(boolean enabled, android.content.res.Configuration config) {
        super.onPictureInPictureModeChanged(enabled, config);
        systemServices.pictureInPictureChanged(enabled);
    }

    @Override protected void onPause() {
        systemServices.application.phase("inactive");
        running = false;
        Choreographer.getInstance().removeFrameCallback(clock);
        if (sensors != null) sensors.unregisterListener(this);
        sendEvent(active, 10, 0, 0, 0, 0, 0, 0, null);
        super.onPause();
    }

    @Override protected void onStop() {
        systemServices.application.phase("background");
        super.onStop();
    }

    @Override protected void onDestroy() {
        destroyed = true;
        systemServices.dispose();
        Notices.detach(this);
        LocalAuthentication.detach(this);
        MediaLibrary.detach(this);
        documentIo.shutdownNow();
        webSurfaces.destroy();
        webSurfaces = null;
        destroyScene();
        super.onDestroy();
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        launchLink(intent);
        receiveShare(intent);
    }

    private void receiveShare(Intent intent) {
        if (!ShareIngress.accepts(intent)) return;
        setIntent(new Intent(this, getClass()));
        documentIo.execute(() -> {
            try {
                ShareIngress.receive(this, intent);
                runOnUiThread(() -> {
                    if (destroyed) return;
                    try {
                        android.os.Bundle data = getPackageManager().getActivityInfo(getComponentName(),
                            android.content.pm.PackageManager.GET_META_DATA).metaData;
                        String route = data == null ? null : data.getString("dev.ffcrate.shareRoute");
                        if (route != null) launchLink(new Intent(Intent.ACTION_VIEW, android.net.Uri.parse(route)));
                    } catch (android.content.pm.PackageManager.NameNotFoundException ignored) {}
                });
            } catch (Exception error) {
                runOnUiThread(() -> android.widget.Toast.makeText(this, "Could not receive the shared files", android.widget.Toast.LENGTH_SHORT).show());
            }
        });
    }

    private void launchLink(Intent intent) {
        if (Notices.activate(this, intent)) return;
        if (intent != null && Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData() != null)
            sendEvent(active, 18, 0, 0, 0, 0, 0, 0, intent.getDataString());
    }

    @Override public void onSensorChanged(SensorEvent event) {
        float x = -event.values[0], y = event.values[1], z = event.values[2];
        float ax = Math.abs(x), ay = Math.abs(y);
        boolean wasLandscape = pose == 3 || pose == 4;
        boolean landscape = wasLandscape ? ax * 1.16f >= ay : ax >= ay * 1.16f;
        byte next = (byte) (Math.abs(z) > Math.max(ax, ay) * 1.55
            ? (z > 0 ? 5 : 6) : landscape ? (x > 0 ? 3 : 4) : (y > 0 ? 1 : 2));
        if (pose != next) {
            pose = next;
            surface.invalidate();
        }
    }

    @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}
    private byte deviceOrientation() { return pose; }

    private float density() { return getResources().getDisplayMetrics().density; }

    private int[] safeInsets() {
        if (insets == null) return new int[4];
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            return new int[]{bars.top, bars.right, bars.bottom, bars.left};
        }
        // Legacy system insets can include the IME. Stable insets bound them to the bars.
        int top = Math.min(insets.getSystemWindowInsetTop(), insets.getStableInsetTop());
        int right = Math.min(insets.getSystemWindowInsetRight(), insets.getStableInsetRight());
        int bottom = Math.min(insets.getSystemWindowInsetBottom(), insets.getStableInsetBottom());
        int left = Math.min(insets.getSystemWindowInsetLeft(), insets.getStableInsetLeft());
        if (Build.VERSION.SDK_INT >= 28) {
            DisplayCutout cutout = insets.getDisplayCutout();
            if (cutout != null) {
                top = Math.max(top, cutout.getSafeInsetTop());
                right = Math.max(right, cutout.getSafeInsetRight());
                bottom = Math.max(bottom, cutout.getSafeInsetBottom());
                left = Math.max(left, cutout.getSafeInsetLeft());
            }
        }
        return new int[]{top, right, bottom, left};
    }

    private int animatedImeBottom = -1;

    private static int imeBottom(WindowInsets insets) {
        return insets == null ? 0 : insets.getInsets(WindowInsets.Type.ime()).bottom;
    }

    private final class ImeAnimation extends WindowInsetsAnimation.Callback {
        private WindowInsetsAnimation ime;

        ImeAnimation() { super(DISPATCH_MODE_CONTINUE_ON_SUBTREE); }

        @Override public void onPrepare(WindowInsetsAnimation animation) {
            if ((animation.getTypeMask() & WindowInsets.Type.ime()) == 0) return;
            ime = animation;
            if (animatedImeBottom < 0) animatedImeBottom = imeBottom(insets);
        }

        @Override public WindowInsets onProgress(WindowInsets frame, List<WindowInsetsAnimation> running) {
            if (ime != null && running.contains(ime)) {
                animatedImeBottom = imeBottom(frame);
                surface.invalidate();
            }
            return frame;
        }

        @Override public void onEnd(WindowInsetsAnimation animation) {
            if (ime != animation) return;
            ime = null;
            animatedImeBottom = -1;
            surface.invalidate();
        }
    }

    private static final class BackChevron extends Drawable {
        private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();
        private final int size;

        BackChevron(int size) {
            this.size = size;
            stroke.setColor(0xff46566b);
            stroke.setStyle(Paint.Style.STROKE);
            stroke.setStrokeWidth(2.2f);
            stroke.setStrokeJoin(Paint.Join.ROUND);
            stroke.setStrokeCap(Paint.Cap.ROUND);
            path.moveTo(14.5f, 6.5f);
            path.lineTo(9, 12);
            path.lineTo(14.5f, 17.5f);
        }

        @Override public void draw(Canvas surface) {
            Rect area = getBounds();
            float scale = Math.min(area.width(), area.height()) / 24f;
            surface.save();
            surface.translate(area.exactCenterX(), area.exactCenterY());
            surface.scale(getLayoutDirection() == View.LAYOUT_DIRECTION_RTL ? -scale : scale, scale);
            surface.translate(-12, -12);
            surface.drawPath(path, stroke);
            surface.restore();
        }

        @Override public int getIntrinsicWidth() { return size; }
        @Override public int getIntrinsicHeight() { return size; }
        @Override public void setAlpha(int alpha) { stroke.setAlpha(alpha); invalidateSelf(); }
        @Override public void setColorFilter(ColorFilter filter) { stroke.setColorFilter(filter); invalidateSelf(); }
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }

    private void updateBack() {
        int[] edges = safeInsets();
        FrameLayout.LayoutParams bounds = (FrameLayout.LayoutParams) back.getLayoutParams();
        bounds.topMargin = edges[0];
        bounds.leftMargin = edges[3];
        bounds.width = bounds.height = Math.round(42 * density());
        back.setLayoutParams(bounds);
        back.setVisibility(windows.size() > 1 ? View.VISIBLE : View.GONE);
    }

    private long previousWindow() {
        long last = 0;
        for (Long id : windows.keySet()) last = id;
        return last;
    }

    private void windowCommand(long id, int operation, String title, boolean full) {
        final long before = active;
        switch (operation) {
            case 0:
                windows.put(id, full);
                active = id;
                break;
            case 1:
                if (active == id || !windows.containsKey(id)) return;
                windows.put(id, windows.remove(id));
                active = id;
                break;
            case 2:
                webSurfaces.close(id);
                if (windows.remove(id) == null) return;
                if (id == active) active = previousWindow();
                sendEvent(id, 9, 0, 0, 0, 0, 0, 0, null);
                if (active == 0) { finish(); return; }
                break;
            case 3:
                if (id == active) surface.invalidate();
                return;
            case 4:
                if (!windows.containsKey(id)) return;
                windows.put(id, !windows.get(id));
                if (id != active) return;
                break;
            case 5:
                if (id == active) moveTaskToBack(true);
                return;
            case 6:
                finish();
                return;
            case 7:
            case 8:
                if (id == active && running) syncIme(operation == 7);
                return;
            default:
                return;
        }
        if (before != active) {
            webSurfaces.activate(active);
            sendEvent(before, 10, 0, 0, 0, 0, 0, 0, null);
            if (running) sendEvent(active, 21, 0, 0, 0, 0, 0, 0, null);
            surface.clearPointers();
            syncIme(false);
        }
        updateBack();
        boolean fullscreen = Boolean.TRUE.equals(windows.get(active));
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                if (fullscreen) controller.hide(WindowInsets.Type.systemBars());
                else controller.show(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN |
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
            if (fullscreen) flags |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION |
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            getWindow().getDecorView().setSystemUiVisibility(flags);
        }
        surface.invalidate();
    }

    @Override public void onBackPressed() {
        if (windows.size() > 1) windowCommand(active, 2, "", false);
        else super.onBackPressed();
    }

    private void syncIme(boolean show) {
        int target = show ? inputKind(active) : 0;
        InputMethodManager keyboard = getSystemService(InputMethodManager.class);
        if (target == 0) {
            if (imeKind != 0) keyboard.hideSoftInputFromWindow(surface.getWindowToken(), 0);
            imeKind = 0;
            return;
        }
        surface.requestFocus();
        if (imeKind != target) {
            imeKind = target;
            keyboard.restartInput(surface);
        }
        keyboard.showSoftInput(surface, InputMethodManager.SHOW_IMPLICIT);
    }

    private class DrawingView extends View {
        private boolean secondaryContext;
        private final CanvasAccessibility accessibility;

        DrawingView() {
            super(MobileActivity.this);
            setFocusableInTouchMode(true);
            setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
            accessibility = new CanvasAccessibility(this, new CanvasAccessibility.Bridge() {
                @Override public byte[] snapshot(long window) { return accessibilitySnapshot(window); }
                @Override public boolean action(long window, long node, int operation, byte[] text) {
                    boolean handled = accessibilityAction(window, node, operation, text);
                    if (handled && operation == 1) syncIme(true);
                    return handled;
                }
            });
        }

        @Override public android.view.accessibility.AccessibilityNodeProvider getAccessibilityNodeProvider() {
            if (accessibility != null && active != 0) accessibility.update(active, density());
            return accessibility;
        }

        @Override public boolean dispatchHoverEvent(MotionEvent event) {
            return accessibility.hover(event) || super.dispatchHoverEvent(event);
        }

        void clearPointers() {
            secondaryContext = false;
        }

        @Override public boolean onTouchEvent(MotionEvent input) {
            final float density = density();
            final float age = SystemClock.uptimeMillis() - input.getEventTime();
            final int action = input.getActionMasked(), index = input.getActionIndex();
            final float x = input.getX(index) / density, y = input.getY(index) / density;
            final int pointer = input.getPointerId(index);
            if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN) {
                if ((input.getButtonState() & MotionEvent.BUTTON_SECONDARY) != 0) {
                    sendEvent(active, 14, 0, 0, x, y, 0, 0, null);
                    secondaryContext = true;
                    return true;
                }
                if (action == MotionEvent.ACTION_DOWN) secondaryContext = false;
                sendEvent(active, 1, pointer, 0, x, y, age, 0, null);
                return true;
            }
            if (action == MotionEvent.ACTION_MOVE || action == MotionEvent.ACTION_CANCEL) {
                if (secondaryContext) {
                    if (action == MotionEvent.ACTION_CANCEL) clearPointers();
                    return true;
                }
                long id = active;
                for (int i = 0; i < input.getPointerCount() && id == active; i++) {
                    float px = input.getX(i) / density, py = input.getY(i) / density;
                    sendEvent(id, action == MotionEvent.ACTION_MOVE ? 2 : 4, input.getPointerId(i), 0, px, py, age, 0, null);
                }
                if (action == MotionEvent.ACTION_CANCEL) clearPointers();
                return true;
            }
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) {
                long id = active;
                if (!secondaryContext) sendEvent(id, 3, pointer, 0, x, y, age, 0, null);
                if (action == MotionEvent.ACTION_UP) {
                    clearPointers();
                    if (id == active) syncIme(true);
                    performClick();
                }
                return true;
            }
            return super.onTouchEvent(input);
        }

        @Override public boolean performClick() { super.performClick(); return true; }
        @Override public boolean onHoverEvent(MotionEvent input) {
            if (input.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE) {
                int kind = input.getActionMasked() == MotionEvent.ACTION_HOVER_EXIT ? 4 : 2;
                sendEvent(active, kind, 0, 0, input.getX() / density(), input.getY() / density(), 0, 0, null);
                return true;
            }
            return super.onHoverEvent(input);
        }
        @Override public boolean onGenericMotionEvent(MotionEvent input) {
            if (input.getActionMasked() != MotionEvent.ACTION_SCROLL) return super.onGenericMotionEvent(input);
            sendEvent(active, 5, 0, 0, input.getX() / density(), input.getY() / density(),
                -36 * input.getAxisValue(MotionEvent.AXIS_HSCROLL), -36 * input.getAxisValue(MotionEvent.AXIS_VSCROLL), null);
            return true;
        }
        @Override public boolean onCheckIsTextEditor() { return imeKind != 0; }
        @Override public InputConnection onCreateInputConnection(EditorInfo info) {
            if (imeKind == 0) return null;
            if (imeKind == 3) info.inputType = InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED;
            else if (imeKind == 4) info.inputType = InputType.TYPE_CLASS_DATETIME | InputType.TYPE_DATETIME_VARIATION_DATE;
            else if (imeKind == 5) info.inputType = InputType.TYPE_CLASS_PHONE;
            else if (imeKind == 6) info.inputType = InputType.TYPE_CLASS_NUMBER;
            else info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS |
                (imeKind == 2 ? InputType.TYPE_TEXT_FLAG_MULTI_LINE : 0);
            info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI |
                (imeKind == 2 ? EditorInfo.IME_ACTION_NONE : EditorInfo.IME_ACTION_DONE);
            info.initialSelStart = info.initialSelEnd = 0;
            final long window = active;
            return new BaseInputConnection(this, true) {
                private String composition = "";
                private void commit(CharSequence value) {
                    if (window == active && value != null && value.length() > 0)
                        sendEvent(window, 7, 0, 0, 0, 0, 0, 0, value.toString());
                }
                @Override public boolean setComposingText(CharSequence value, int cursor) {
                    composition = value == null ? "" : value.toString();
                    return super.setComposingText(value, cursor);
                }
                @Override public boolean commitText(CharSequence value, int cursor) {
                    composition = "";
                    super.commitText(value, cursor);
                    getEditable().clear();
                    commit(value);
                    return true;
                }
                @Override public boolean finishComposingText() {
                    String pending = composition;
                    composition = "";
                    super.finishComposingText();
                    getEditable().clear();
                    commit(pending);
                    return true;
                }
                @Override public boolean deleteSurroundingText(int before, int after) {
                    if (!composition.isEmpty()) {
                        super.deleteSurroundingText(before, after);
                        composition = getEditable().toString();
                    } else if (window == active) {
                        for (int i = 0; i < Math.min(before, 64); i++) key(11, 0);
                        for (int i = 0; i < Math.min(after, 64); i++) key(12, 0);
                    }
                    return true;
                }
                @Override public boolean deleteSurroundingTextInCodePoints(int before, int after) {
                    return deleteSurroundingText(before, after);
                }
                @Override public boolean performEditorAction(int action) {
                    if (window != active) return false;
                    finishComposingText();
                    key(2, 0);
                    if (imeKind != 2) syncIme(false);
                    return true;
                }
                @Override public boolean performContextMenuAction(int id) {
                    if (window != active) return false;
                    switch (id) {
                        case android.R.id.selectAll: key(13, 2); return true;
                        case android.R.id.cut: key(16, 2); return true;
                        case android.R.id.copy: key(14, 2); return true;
                        case android.R.id.paste: key(15, 2); return true;
                        default: return super.performContextMenuAction(id);
                    }
                }
            };
        }

        @Override protected void onDraw(Canvas output) {
            if (active == 0) return;
            float density = density();
            int[] safe = safeInsets();
            Rect display;
            int width = getWidth(), height = getHeight();
            int visibleHeight = height;
            int keyboardOverlap = 0;
            if (Build.VERSION.SDK_INT >= 30) {
                display = getWindowManager().getMaximumWindowMetrics().getBounds();
                if (insets != null) {
                    int windowHeight = getWindowManager().getCurrentWindowMetrics().getBounds().height();
                    int target = imeBottom(insets);
                    if (target > 0) visibleHeight = Math.min(height, Math.max(0, windowHeight - target));
                    int frame = animatedImeBottom < 0 ? target : animatedImeBottom;
                    if (frame > 0) keyboardOverlap = Math.max(0, height - Math.max(0, windowHeight - frame));
                }
            } else {
                android.graphics.Point screen = new android.graphics.Point();
                getWindowManager().getDefaultDisplay().getRealSize(screen);
                display = new Rect(0, 0, screen.x, screen.y);
                if (insets != null) {
                    int keyboard = Math.max(0, insets.getSystemWindowInsetBottom() - insets.getStableInsetBottom());
                    if (keyboard > 0) {
                        Rect frame = new Rect();
                        int[] origin = new int[2];
                        getWindowVisibleDisplayFrame(frame);
                        getLocationOnScreen(origin);
                        visibleHeight = Math.min(height, Math.max(0, frame.bottom - origin[1]));
                        keyboardOverlap = height - visibleHeight;
                    }
                }
            }
            int rotation = getWindowManager().getDefaultDisplay().getRotation();
            rotation = rotation == Surface.ROTATION_90 ? 90 : rotation == Surface.ROTATION_180 ? 180 : rotation == Surface.ROTATION_270 ? 270 : 0;
            boolean blur = needsBlur(active) && width > 0 && height > 0 && (long)width * height <= 16000000;
            if (blur && (raster == null || raster.getWidth() != width || raster.getHeight() != height))
                raster = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            canvas = blur ? new Canvas(raster) : output;
            int checkpoint = canvas.save();
            try {
                canvas.drawColor(canvasColor(active));
                canvas.scale(density, density);
                updateSystemBarContrast(canvasColor(active));
                paintScene(active, width / density, height / density, density,
                    display.width() / density, display.height() / density,
                    safe[0] / density + (windows.size() > 1 ? 42 : 0), safe[1] / density, safe[2] / density, safe[3] / density,
                    rotation, safe[0] / density, safe[1] / density, safe[2] / density, safe[3] / density,
                    visibleHeight / density, keyboardOverlap / density);
            } finally {
                canvas.restoreToCount(checkpoint);
                canvas = null;
            }
            if (blur) output.drawBitmap(raster, 0, 0, null);
            else raster = null;
            accessibility.update(active, density);
        }
    }

    private void updateSystemBarContrast(int background) {
        if (Build.VERSION.SDK_INT < 30) return;
        WindowInsetsController controller = getWindow().getInsetsController();
        if (controller == null) return;
        int luminance = (2 * (background >> 16 & 255) + 5 * (background >> 8 & 255) + (background & 255)) / 8;
        int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        int appearance = luminance > 128 ? mask : 0;
        if ((controller.getSystemBarsAppearance() & mask) != appearance) controller.setSystemBarsAppearance(appearance, mask);
    }

    private void key(int key, int flags) { sendEvent(active, 6, key, flags, 0, 0, 0, 0, null); }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        if (active == 0 || event.getAction() != KeyEvent.ACTION_DOWN) return super.dispatchKeyEvent(event);
        int flags = (event.isShiftPressed() ? 1 : 0) | (event.isCtrlPressed() || event.isMetaPressed() ? 2 : 0);
        int code;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_TAB: code = 1; break;
            case KeyEvent.KEYCODE_ENTER: case KeyEvent.KEYCODE_DPAD_CENTER: code = 2; break;
            case KeyEvent.KEYCODE_ESCAPE: code = 3; break;
            case KeyEvent.KEYCODE_DPAD_LEFT: code = 5; break;
            case KeyEvent.KEYCODE_DPAD_RIGHT: code = 6; break;
            case KeyEvent.KEYCODE_DPAD_UP: code = 7; break;
            case KeyEvent.KEYCODE_DPAD_DOWN: code = 8; break;
            case KeyEvent.KEYCODE_MOVE_HOME: code = 9; break;
            case KeyEvent.KEYCODE_MOVE_END: code = 10; break;
            case KeyEvent.KEYCODE_DEL: code = 11; break;
            case KeyEvent.KEYCODE_FORWARD_DEL: code = 12; break;
            case KeyEvent.KEYCODE_A: code = 13; break;
            case KeyEvent.KEYCODE_C: code = 14; break;
            case KeyEvent.KEYCODE_V: code = 15; break;
            case KeyEvent.KEYCODE_X: code = 16; break;
            case KeyEvent.KEYCODE_F11: code = 17; break;
            case KeyEvent.KEYCODE_Z: code = 18; break;
            case KeyEvent.KEYCODE_Y: code = 19; break;
            case KeyEvent.KEYCODE_PAGE_UP: code = 20; break;
            case KeyEvent.KEYCODE_PAGE_DOWN: code = 21; break;
            default: code = 0; break;
        }
        if (code > 0 && (code < 13 || code == 17 || code >= 20 || (flags & 2) != 0)) { key(code, flags); return true; }
        int unicode = event.getUnicodeChar();
        if (inputKind(active) > 0 && Character.isValidCodePoint(unicode) && !Character.isISOControl(unicode)) {
            sendEvent(active, 7, 0, 0, 0, 0, 0, 0, new String(Character.toChars(unicode)));
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    private void notificationCommand(long window, long callback, String packet) {
        Notices.command(this, window, callback, packet);
    }

    private void systemCommand(long window, long callback, String packet) {
        systemServices.dispatch(window, callback, packet);
    }

    private boolean openBrowser(String url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE));
            return true;
        } catch (RuntimeException unavailable) {
            Log.w(TAG, "No system browser handles URL", unavailable);
            return false;
        }
    }
    private boolean reducedMotion() {
        return Settings.Global.getFloat(getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1) == 0;
    }

    private ClipboardManager clipboard() { return getSystemService(ClipboardManager.class); }
    private long clipboardStamp() {
        ClipDescription description = clipboard().getPrimaryClipDescription();
        return description == null ? 0 : description.getTimestamp();
    }
    private long copyText(String value) {
        clipboard().setPrimaryClip(ClipData.newPlainText("FFCrate", value));
        return clipboardStamp();
    }
    private void pasteClipboard(long id, boolean rich) {
        ClipData data = clipboard().getPrimaryClip();
        if (data == null || data.getItemCount() == 0) return;
        ClipData.Item item = data.getItemAt(0);
        Uri uri = item.getUri();
        String type = uri == null ? null : getContentResolver().getType(uri);
        if (rich && type != null && type.startsWith("image/")) {
            documentIo.execute(() -> {
                try (InputStream input = getContentResolver().openInputStream(uri)) {
                    Bitmap bitmap = BitmapFactory.decodeStream(input);
                    if (bitmap == null) return;
                    ByteArrayOutputStream output = new ByteArrayOutputStream();
                    bitmap.compress(Bitmap.CompressFormat.PNG, 100, output);
                    byte[] bytes = output.toByteArray();
                    runOnUiThread(() -> { if (!destroyed && id == active) sendImage(id, 1, bytes); });
                } catch (IOException | RuntimeException error) {
                    Log.w(TAG, "Could not paste image", error);
                }
            });
            return;
        }
        CharSequence text = item.coerceToText(this);
        if (text != null) sendEvent(id, 12, 0, 0, 0, 0, 0, 0, text.toString());
    }

    private static class DocumentRequest {
        final long window, action;
        final String[] paths;
        final int limit;
        DocumentRequest(long window, long action, String[] paths) {
            this(window, action, paths, 512);
        }
        DocumentRequest(long window, long action, String[] paths, int limit) {
            this.window = window;
            this.action = action;
            this.paths = paths;
            this.limit = limit;
        }
    }

    private boolean choosePhotos(long window, long action, int kind, int limit) {
        String type = kind == 0 ? "image/*" : kind == 1 ? "video/*" : "*/*";
        DocumentRequest request = new DocumentRequest(window, action, null, limit);
        if (Build.VERSION.SDK_INT >= 33) {
            Intent nativePicker = new Intent(MediaStore.ACTION_PICK_IMAGES);
            if (kind != 2) nativePicker.setType(type);
            if (limit > 1) nativePicker.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX,
                Math.min(limit, MediaStore.getPickImagesMaxLimit()));
            if (showDocuments(nativePicker, request)) return true;
        }
        Intent fallback = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType(type).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, limit > 1);
        if (kind == 2) fallback.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"image/*", "video/*"});
        return showDocuments(fallback, request);
    }

    private boolean chooseDocuments(long window, long action, String title, String[] extensions, boolean multi) {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multi);
        LinkedHashSet<String> types = new LinkedHashSet<>();
        for (String extension : extensions) {
            String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
            if (type == null) { types.clear(); break; }
            types.add(type);
        }
        intent.setType(types.size() == 1 ? types.iterator().next() : "*/*");
        if (types.size() > 1) intent.putExtra(Intent.EXTRA_MIME_TYPES, types.toArray(new String[0]));
        return showDocuments(intent, new DocumentRequest(window, action, null));
    }

    private boolean exportDocuments(long window, long action, String[] paths) {
        Intent intent;
        if (paths.length > 1) {
            intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        } else {
            String filename = new File(paths[0]).getName();
            intent = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(mime(filename)).putExtra(Intent.EXTRA_TITLE, filename);
        }
        return showDocuments(intent, new DocumentRequest(window, action, paths));
    }

    private boolean showDocuments(Intent intent, DocumentRequest request) {
        if (document != null) return false;
        try {
            document = request;
            startActivityForResult(intent, DOCUMENT_REQUEST);
            return true;
        } catch (RuntimeException error) {
            document = null;
            return false;
        }
    }

    @Override protected void onActivityResult(int request, int status, Intent result) {
        super.onActivityResult(request, status, result);
        if (LocalAuthentication.onResult(this, request, status)) return;
        if (systemServices.result(request, status, result)) return;
        if (request != DOCUMENT_REQUEST || document == null) return;
        DocumentRequest chosen = document;
        document = null;
        if (status != RESULT_OK || result == null) {
            completeDocuments(chosen, "", false);
            return;
        }
        Uri target = result.getData();
        ArrayList<Uri> incoming = new ArrayList<>();
        if (result.getClipData() != null) {
            if (result.getClipData().getItemCount() > chosen.limit) {
                completeDocuments(chosen, "Selected too many files", true);
                return;
            }
            for (int i = 0; i < result.getClipData().getItemCount(); i++)
                incoming.add(result.getClipData().getItemAt(i).getUri());
        } else if (target != null) incoming.add(target);
        documentIo.execute(() -> {
            try {
                ArrayList<String> files = new ArrayList<>();
                if (chosen.paths == null) {
                    for (Uri uri : incoming) files.add(importDocument(uri));
                } else if (target != null && chosen.paths.length == 1) {
                    writeDocument(chosen.paths[0], target);
                    files.add(target.toString());
                } else if (target != null) {
                    Uri folder = DocumentsContract.buildDocumentUriUsingTree(target, DocumentsContract.getTreeDocumentId(target));
                    for (String path : chosen.paths) {
                        String name = new File(path).getName();
                        Uri created = DocumentsContract.createDocument(getContentResolver(), folder, mime(name), name);
                        if (created == null) throw new IOException("Provider could not create " + name);
                        writeDocument(path, created);
                        files.add(created.toString());
                    }
                }
                completeDocuments(chosen, String.join("\u0000", files), false);
            } catch (IOException | RuntimeException error) {
                completeDocuments(chosen, error.toString(), true);
            }
        });
    }

    @Override public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        Notices.finishPermission(request);
        MediaLibrary.finishPermission(request);
        systemServices.permission(request);
    }

    private void completeDocuments(DocumentRequest request, String result, boolean failure) {
        runOnUiThread(() -> {
            if (!destroyed) finishDocuments(request.window, request.action, result, failure);
        });
    }

    private String importDocument(Uri uri) throws IOException {
        String name = "document";
        try (Cursor cursor = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && cursor.getString(0) != null)
                name = new File(cursor.getString(0)).getName();
        }
        if (name.isEmpty() || name.equals(".") || name.equals("..")) name = "document";
        File directory = new File(getCacheDir(), "ffcrate-import-" + UUID.randomUUID());
        if (!directory.mkdir()) throw new IOException("Could not create a document cache");
        File destination = new File(directory, name);
        try (InputStream source = getContentResolver().openInputStream(uri); OutputStream output = new FileOutputStream(destination)) {
            transfer(source, output, MAX_IMPORT_BYTES);
        } catch (IOException error) {
            destination.delete();
            directory.delete();
            throw error;
        }
        return destination.getAbsolutePath();
    }

    private void writeDocument(String path, Uri uri) throws IOException {
        try (InputStream source = new FileInputStream(path); OutputStream target = getContentResolver().openOutputStream(uri, "w")) {
            transfer(source, target, Long.MAX_VALUE);
        }
    }

    private static void transfer(InputStream source, OutputStream output, long limit) throws IOException {
        if (source == null || output == null) throw new IOException("Provider did not open a document");
        byte[] buffer = new byte[65536];
        int read;
        long size = 0;
        while ((read = source.read(buffer)) != -1) {
            size += read;
            if (size > limit) throw new IOException("Document exceeds the import size limit");
            output.write(buffer, 0, read);
        }
    }

    private static String mime(String filename) {
        int dot = filename.lastIndexOf('.');
        String type = dot < 0 ? null : MimeTypeMap.getSingleton().getMimeTypeFromExtension(filename.substring(dot + 1));
        return type == null ? "application/octet-stream" : type;
    }

    private static boolean registerFontPath(String path) {
        try {
            Typeface font = Typeface.createFromFile(path);
            String filename = new File(path).getName();
            int dot = filename.lastIndexOf('.');
            fonts.put(dot > 0 ? filename.substring(0, dot) : filename, font);
            try (RandomAccessFile file = new RandomAccessFile(path, "r")) {
                file.skipBytes(4);
                int tables = file.readUnsignedShort();
                file.seek(12);
                for (int i = 0; i < tables && i < 4096; i++) {
                    int tag = file.readInt();
                    file.skipBytes(4);
                    long offset = Integer.toUnsignedLong(file.readInt());
                    long length = Integer.toUnsignedLong(file.readInt());
                    if (tag != 0x6e616d65 || length < 6 || offset + length > file.length()) continue;
                    readFontNames(file, font, offset, length);
                    break;
                }
            } catch (IOException unavailableNames) {
                Log.d(TAG, "Using filename for font", unavailableNames);
            }
            return true;
        } catch (RuntimeException error) {
            Log.w(TAG, "Could not register font", error);
            return false;
        }
    }

    private static void readFontNames(RandomAccessFile file, Typeface font, long start, long length) throws IOException {
        file.seek(start + 2);
        int records = file.readUnsignedShort();
        int storage = file.readUnsignedShort();
        for (int index = 0; index < records && 6L + (index + 1L) * 12 <= length; index++) {
            file.seek(start + 6 + index * 12L);
            int platform = file.readUnsignedShort();
            file.skipBytes(4);
            int kind = file.readUnsignedShort(), size = file.readUnsignedShort(), offset = file.readUnsignedShort();
            if ((platform != 0 && platform != 3) || (kind != 1 && kind != 4 && kind != 6 && kind != 16)
                || size == 0 || size > 1024 || storage + offset + size > length) continue;
            byte[] bytes = new byte[size];
            file.seek(start + storage + offset);
            file.readFully(bytes);
            fonts.put(new String(bytes, StandardCharsets.UTF_16BE), font);
        }
    }

    private void setText(String family, float size, int style) {
        Typeface selected = (style & 4) != 0 ? Typeface.MONOSPACE : fonts.get(family);
        if (selected == null) selected = Typeface.DEFAULT;
        pen.setTypeface((style & 3) == 0 ? selected : Typeface.create(selected, style & 3));
        pen.setTextSize(Math.max(1, size));
        pen.setStyle(Paint.Style.FILL);
    }

    private void drawShape(float x, float y, float width, float height, int color, float radius, boolean ellipse) {
        if (width <= 0 || height <= 0 || (color >>> 24) == 0) return;
        rect.set(x, y, x + width, y + height);
        pen.setColor(color);
        pen.setStyle(Paint.Style.FILL);
        if (ellipse) canvas.drawOval(rect, pen);
        else if (radius > 0) canvas.drawRoundRect(rect, radius, radius, pen);
        else canvas.drawRect(rect, pen);
    }
    private float measureText(String value, String family, float size, int style) {
        setText(family, size, style);
        return pen.measureText(value);
    }
    private void drawText(float x, float y, String value, String family, float size, int style, int color,
        float fx, float fy, float fw, float fh) {
        if ((color >>> 24) == 0) return;
        setText(family, size, style);
        pen.setColor(color);
        float baseline = y - pen.ascent();
        if (fw > 0 && fh > 0) {
            pen.getTextBounds(value, 0, value.length(), ink);
            x = fx + fw / 2 - ink.exactCenterX();
            baseline = fy + fh / 2 - ink.exactCenterY();
        }
        canvas.drawText(value, x, baseline, pen);
    }
    private Bitmap bitmap(String path) {
        Bitmap image = images.get(path);
        if (image == null) {
            image = BitmapFactory.decodeFile(path);
            if (image != null && image.getAllocationByteCount() <= Math.min(imageItemBudget, imageTotalBudget)) {
                images.put(path, image);
            }
        }
        return image;
    }
    private long imageSize(String path) {
        Bitmap image = bitmap(path);
        return image == null ? 0L : ((long) image.getWidth() << 32) | image.getHeight();
    }
    private void drawImage(float x, float y, float w, float h, String path, int fit,
        float cx, float cy, float cw, float ch, float opacity) {
        if (w <= 0 || h <= 0 || opacity <= 0) return;
        Bitmap image = bitmap(path);
        if (image == null) return;
        int iw = image.getWidth(), ih = image.getHeight();
        int left = Math.min(iw - 1, Math.max(0, Math.round(cx * iw)));
        int top = Math.min(ih - 1, Math.max(0, Math.round(cy * ih)));
        ink.set(left, top, Math.max(left + 1, Math.min(iw, Math.round((cx + cw) * iw))),
            Math.max(top + 1, Math.min(ih, Math.round((cy + ch) * ih))));
        float sx = w / ink.width(), sy = h / ink.height();
        if (fit < 2) sx = sy = fit == 1 ? Math.max(sx, sy) : Math.min(sx, sy);
        float dw = sx * ink.width(), dh = sy * ink.height();
        float dx = x + (w - dw) / 2, dy = y + (h - dh) / 2;
        rect.set(dx, dy, dx + dw, dy + dh);
        int checkpoint = canvas.save();
        canvas.clipRect(x, y, x + w, y + h);
        pen.setAlpha(Math.min(255, Math.round(opacity * 255)));
        canvas.drawBitmap(image, ink, rect, pen);
        canvas.restoreToCount(checkpoint);
    }

    private void imageBudget(long item, long total, long epoch) {
        if (imageItemBudget == item && imageTotalBudget == total && imageEpoch == epoch) return;
        imageItemBudget = (int)item;
        imageTotalBudget = (int)total;
        imageEpoch = epoch;
        images.evictAll();
        images.resize(Math.max(1, imageTotalBudget));
    }
    private void pushClip(float x, float y, float w, float h, float radius) {
        canvas.save();
        if (radius > 0 && w > 0 && h > 0) {
            outline.rewind();
            rect.set(x, y, x + w, y + h);
            outline.addRoundRect(rect, radius, radius, Path.Direction.CW);
            canvas.clipPath(outline);
        } else canvas.clipRect(x, y, x + w, y + h);
    }
    private void pushScale(float ax, float ay, float sx, float sy) {
        canvas.save();
        canvas.scale(sx, sy, ax, ay);
    }
    private void restoreCanvas() { canvas.restore(); }
    private final Matrix motionTransform = new Matrix();
    private final float[] motionValues = new float[] {1, 0, 0, 0, 1, 0, 0, 0, 1};

    private void pushTransform(float a, float b, float c, float d, float tx, float ty) {
        motionValues[0] = a;
        motionValues[1] = c;
        motionValues[2] = tx;
        motionValues[3] = b;
        motionValues[4] = d;
        motionValues[5] = ty;
        motionTransform.setValues(motionValues);
        canvas.save();
        canvas.concat(motionTransform);
    }
    private void drawStroke(float[] vertices, float width, int color) {
        outline.rewind();
        outline.moveTo(vertices[0], vertices[1]);
        for (int i = 2; i < vertices.length; i += 2) outline.lineTo(vertices[i], vertices[i + 1]);
        pen.setColor(color);
        pen.setStyle(width == 0 ? Paint.Style.FILL : Paint.Style.STROKE);
        if (width == 0) outline.close();
        outline.setFillType(Path.FillType.EVEN_ODD);
        pen.setStrokeWidth(width);
        pen.setStrokeCap(Paint.Cap.ROUND);
        pen.setStrokeJoin(Paint.Join.ROUND);
        canvas.drawPath(outline, pen);
    }
    private void drawBlur(float x, float y, float w, float h, float radius, float corners, int color) {
        if (raster == null || canvas.isHardwareAccelerated()) {
            drawShape(x, y, w, h, color, corners, false);
            return;
        }
        Matrix transform = new Matrix();
        canvas.getMatrix(transform);
        float[] values = new float[9];
        transform.getValues(values);
        rect.set(x, y, x + w, y + h);
        transform.mapRect(rect);
        RectF bounds = new RectF(canvas.getClipBounds());
        transform.mapRect(bounds);
        float absoluteScale = Math.abs(values[Matrix.MSCALE_X]);
        blurPixels(raster, rect.left, rect.top, rect.width(), rect.height(),
            bounds.left, bounds.top, bounds.width(), bounds.height(), radius * absoluteScale, corners * absoluteScale, color);
    }
}
