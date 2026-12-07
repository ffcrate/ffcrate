package dev.ffcrate;

import android.app.Activity;
import android.content.Intent;
import android.media.projection.MediaProjectionManager;
import android.os.Bundle;

/** A separate task lets the system choose the app window that requested its own capture. */
public final class ScreenCaptureConsent extends Activity {
    interface Result { void consent(int code, Intent data); }

    private static final int REQUEST = 1;
    private static Result pending;
    private static ScreenCaptureConsent visible;
    private Result owner;

    static void open(Activity host, Result result) {
        if (pending != null) throw new IllegalStateException("A screen capture request is already open");
        pending = result;
        Intent intent = new Intent(host, ScreenCaptureConsent.class).addFlags(
            Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_MULTIPLE_TASK | Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS);
        try { host.startActivity(intent); }
        catch (RuntimeException error) { pending = null; throw error; }
    }

    static void cancel(Result result) {
        if (pending != result) return;
        pending = null;
        if (visible != null) visible.finishAndRemoveTask();
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        owner = pending;
        if (owner == null || state != null) { complete(RESULT_CANCELED, null); return; }
        visible = this;
        try {
            MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
            startActivityForResult(manager.createScreenCaptureIntent(), REQUEST);
        } catch (RuntimeException error) { complete(RESULT_CANCELED, null); }
    }

    @Override protected void onActivityResult(int request, int code, Intent data) {
        super.onActivityResult(request, code, data);
        if (request == REQUEST) complete(code, data);
    }

    private void complete(int code, Intent data) {
        Result result = owner;
        owner = null;
        if (result != null && pending == result) {
            pending = null;
            result.consent(code, data);
        }
        finishAndRemoveTask();
    }

    @Override protected void onDestroy() {
        if (visible == this) visible = null;
        if (owner != null && pending == owner) {
            Result result = owner;
            owner = null;
            pending = null;
            result.consent(RESULT_CANCELED, null);
        }
        super.onDestroy();
    }
}
