package dev.ffcrate;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.media.MediaRecorder;
import android.os.Build;
import android.util.Size;
import android.view.Surface;
import java.io.File;
import java.io.IOException;

/** Writes projection frames to Android's H.264 encoder without opening another virtual display. */
final class ScreenRecorder implements AutoCloseable {
    private static final int BIT_RATE = 2_000_000;
    private static final int FPS = 30;
    private static final long FILE_LIMIT = 96 * 1024 * 1024;
    private final MediaRecorder recorder;
    private final Surface surface;
    private final File file;
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF target = new RectF();
    private final Size size;
    private boolean finalized;

    static boolean supports(Size size) {
        MediaFormat format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.getWidth(), size.getHeight());
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
        format.setInteger(MediaFormat.KEY_BIT_RATE, BIT_RATE);
        format.setInteger(MediaFormat.KEY_FRAME_RATE, FPS);
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);
        return new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(format) != null;
    }

    ScreenRecorder(Context context, Size size) throws IOException {
        this.size = size;
        file = File.createTempFile("ffcrate-screen-", ".mp4", context.getCacheDir());
        MediaRecorder next = null;
        Surface input = null;
        try {
            next = Build.VERSION.SDK_INT >= 31 ? new MediaRecorder(context) : new MediaRecorder();
            next.setVideoSource(MediaRecorder.VideoSource.SURFACE);
            next.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
            next.setVideoEncoder(MediaRecorder.VideoEncoder.H264);
            next.setVideoSize(size.getWidth(), size.getHeight());
            next.setVideoFrameRate(FPS);
            next.setVideoEncodingBitRate(BIT_RATE);
            next.setMaxFileSize(FILE_LIMIT);
            next.setOutputFile(file.getAbsolutePath());
            next.prepare();
            input = next.getSurface();
            next.start();
            recorder = next;
            surface = input;
        } catch (IOException | RuntimeException error) {
            if (input != null) input.release();
            if (next != null) next.release();
            file.delete();
            throw error;
        }
    }

    void draw(Bitmap frame) {
        float scale = Math.min((float)size.getWidth() / frame.getWidth(), (float)size.getHeight() / frame.getHeight());
        float width = frame.getWidth() * scale, height = frame.getHeight() * scale;
        float x = (size.getWidth() - width) / 2, y = (size.getHeight() - height) / 2;
        target.set(x, y, x + width, y + height);
        Canvas canvas = surface.lockHardwareCanvas();
        try { canvas.drawColor(Color.BLACK); canvas.drawBitmap(frame, null, target, paint); }
        finally { surface.unlockCanvasAndPost(canvas); }
    }

    String finish() throws IOException {
        recorder.stop();
        if (file.length() == 0) throw new IOException("No screen frames were recorded");
        finalized = true;
        return file.getAbsolutePath();
    }

    @Override public void close() {
        try { recorder.release(); }
        finally {
            surface.release();
            if (!finalized) file.delete();
        }
    }
}
