package dev.ffcrate;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import javax.net.ssl.HttpsURLConnection;

final class HostServices {
    private HostServices() {}

    private static volatile Context context;
    static void attach(Context app) { context = app.getApplicationContext(); }
    static Context context() { return context; }

    static byte[] call(int service, byte[] request) {
        ByteArrayOutputStream response = new ByteArrayOutputStream();
        DataInputStream input = new DataInputStream(new ByteArrayInputStream(request));
        DataOutputStream output = new DataOutputStream(response);
        try {
            output.writeByte(0);
            switch (service) {
                case 1: download(input); break;
                case 2: bitmap(input, output); break;
                case 3: SqliteService.call(input, output); break;
                case 4: PackageUpdates.call(input, output); break;
                case 5: SecretStore.call(input, output); break;
                case 6: LocalAuthentication.call(input, output); break;
                case 7: BackgroundTasks.schedule(input); break;
                case 8: MediaLibrary.call(input, output); break;
                case 9: locales(output); break;
                case 10: receiveDownload(input, output); break;
                case 11: BackgroundDownloads.call(input, output); break;
                case 12: TusUploads.direct(input, output); break;
                case 13: TusUploads.command(context(), input, output); break;
                default: throw new IOException("Android framework service " + service + " is unavailable");
            }
            return response.toByteArray();
        } catch (Exception error) {
            response.reset();
            response.write(1);
            byte[] message = error.toString().getBytes(StandardCharsets.UTF_8);
            response.write(message, 0, message.length);
            return response.toByteArray();
        }
    }

    static byte[] bytes(DataInputStream input) throws IOException {
        int length = input.readInt();
        if (length < 0 || length > input.available()) throw new IOException("Invalid service request field");
        byte[] value = new byte[length];
        input.readFully(value);
        return value;
    }

    static String string(DataInputStream input) throws IOException {
        return new String(bytes(input), StandardCharsets.UTF_8);
    }

    static void bytes(DataOutputStream output, byte[] value) throws IOException {
        output.writeInt(value.length);
        output.write(value);
    }

    static void string(DataOutputStream output, String value) throws IOException {
        bytes(output, value.getBytes(StandardCharsets.UTF_8));
    }

    private static void locales(DataOutputStream output) throws IOException {
        Context app = context();
        android.os.LocaleList locales = app == null ? android.os.LocaleList.getDefault()
            : app.getResources().getConfiguration().getLocales();
        StringBuilder tags = new StringBuilder();
        for (int i = 0; i < locales.size(); i++) {
            tags.append(locales.get(i).toLanguageTag()).append('\n');
        }
        string(output, tags.toString());
    }

    private static void download(DataInputStream request) throws IOException {
        receiveDownload(request, null);
    }

    private static void receiveDownload(DataInputStream request, DataOutputStream metadata) throws IOException {
        URL url = new URL(string(request));
        String destination = string(request);
        long limit = request.readLong();
        boolean quick = metadata == null && request.readBoolean();
        String range = metadata == null ? "" : string(request);
        String tag = metadata == null ? "" : string(request);
        long deadline = System.nanoTime() + (quick ? 15L : 600L) * 1_000_000_000L;
        for (int redirects = 0; redirects < 10; redirects++) {
            if (!"https".equals(url.getProtocol()) || url.getUserInfo() != null)
                throw new IOException("Expected an HTTPS URL without embedded credentials");
            HttpsURLConnection connection = (HttpsURLConnection) url.openConnection();
            try {
                long milliseconds = (deadline - System.nanoTime()) / 1_000_000;
                if (milliseconds <= 0) throw new IOException("Download timed out");
                int timeout = (int)Math.min(milliseconds, 15_000L);
                connection.setConnectTimeout(timeout);
                connection.setReadTimeout(timeout);
                connection.setInstanceFollowRedirects(false);
                if (metadata != null) {
                    connection.setRequestProperty("Accept-Encoding", "identity");
                    connection.setRequestProperty("Range", range);
                    if (!tag.isEmpty()) connection.setRequestProperty("If-Range", tag);
                }
                int result = connection.getResponseCode();
                if (result >= 300 && result < 400) {
                    String target = connection.getHeaderField("Location");
                    if (target == null) throw new IOException("Redirect has no destination");
                    url = new URL(url, target);
                    continue;
                }
                if (result < 200 || result >= 300) throw new IOException("HTTPS status " + result);
                if (connection.getContentLengthLong() > limit) throw new IOException("Download exceeds its size limit");
                try (InputStream source = connection.getInputStream(); FileOutputStream output = new FileOutputStream(destination, false)) {
                    byte[] buffer = new byte[64 * 1024];
                    long size = 0;
                    for (int n; (n = source.read(buffer)) >= 0; ) {
                        if (n > limit - size) throw new IOException("Download exceeds its size limit");
                        size += n;
                        if (System.nanoTime() >= deadline) throw new IOException("Download timed out");
                        output.write(buffer, 0, n);
                    }
                }
                if (metadata != null) {
                    string(metadata, Integer.toString(result));
                    appendHeader(metadata, connection.getHeaderField("Content-Range"));
                    appendHeader(metadata, connection.getHeaderField("ETag"));
                }
                return;
            } finally {
                connection.disconnect();
            }
        }
        throw new IOException("Too many HTTPS redirects");
    }

    private static void appendHeader(DataOutputStream output, String value) throws IOException {
        string(output, value == null || value.length() > 512 ? "" : value);
    }

    private static void bitmap(DataInputStream input, DataOutputStream output) throws IOException {
        String path = string(input);
        int side = input.readInt();
        if (side <= 0 || side > 1024) throw new IOException("Invalid bitmap size");
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(path, options);
        if (options.outWidth <= 0 || options.outHeight <= 0) throw new IOException("Unsupported image");
        options.inSampleSize = Math.max(1, Integer.highestOneBit(Math.max(options.outWidth, options.outHeight) / side));
        options.inJustDecodeBounds = false;
        options.inPreferredConfig = Bitmap.Config.ARGB_8888;
        Bitmap source = BitmapFactory.decodeFile(path, options);
        if (source == null) throw new IOException("Could not decode image");
        Bitmap square = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
        try {
            float scale = (0.92f * side) / Math.max(source.getWidth(), source.getHeight());
            float w = source.getWidth() * scale, h = source.getHeight() * scale;
            RectF target = new RectF((side - w) / 2, (side - h) / 2, (side + w) / 2, (side + h) / 2);
            new Canvas(square).drawBitmap(source, null, target, new Paint(Paint.FILTER_BITMAP_FLAG));
            int[] pixels = new int[side * side];
            square.getPixels(pixels, 0, side, 0, 0, side, side);
            for (int color : pixels) output.writeInt((color << 8) | (color >>> 24));
        } finally {
            source.recycle();
            square.recycle();
        }
    }
}
