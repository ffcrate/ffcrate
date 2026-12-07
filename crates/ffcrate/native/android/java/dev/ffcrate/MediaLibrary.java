package dev.ffcrate;

import android.Manifest;
import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Looper;
import android.provider.MediaStore;
import android.webkit.MimeTypeMap;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

final class MediaLibrary {
    private static final int PERMISSION_REQUEST = 314;
    private static final String SELECTED = "android.permission.READ_MEDIA_VISUAL_USER_SELECTED";
    private static final AtomicReference<CompletableFuture<Integer>> permission = new AtomicReference<>();
    private static volatile WeakReference<Activity> activity = new WeakReference<>(null);

    private MediaLibrary() {}

    static void attach(Activity attached) { activity = new WeakReference<>(attached); }

    static void detach(Activity attached) {
        if (activity.get() == attached) {
            activity.clear();
            finishPermission(PERMISSION_REQUEST);
        }
    }

    static boolean finishPermission(int code) {
        if (code != PERMISSION_REQUEST) return false;
        CompletableFuture<Integer> pending = permission.getAndSet(null);
        if (pending != null) pending.complete(access());
        return true;
    }

    static void call(DataInputStream input, DataOutputStream output) throws Exception {
        switch (input.readUnsignedByte()) {
            case 0: output.writeByte(access()); break;
            case 1: output.writeByte(requestPermission(input.readUnsignedByte())); break;
            case 2: list(input, output); break;
            case 3: albums(output); break;
            case 4: HostServices.string(output, save(input)); break;
            case 5: export(input); break;
            default: throw new IOException("Unknown media library operation");
        }
    }

    private static boolean allowed(String name) {
        Context context = HostServices.context();
        return context != null && context.checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED;
    }

    private static int access() {
        if (Build.VERSION.SDK_INT < 33) return allowed(Manifest.permission.READ_EXTERNAL_STORAGE) ? 3 : 0;
        int access = allowed(Manifest.permission.READ_MEDIA_IMAGES) ? 1 : 0;
        if (allowed(Manifest.permission.READ_MEDIA_VIDEO)) access |= 2;
        if (Build.VERSION.SDK_INT >= 34 && allowed(SELECTED)) access |= 4;
        return access;
    }

    private static int requestPermission(int kind) throws Exception {
        int mask = kind == 0 ? 3 : kind;
        if ((access() & mask) == mask) return access();
        Activity attached = activity.get();
        if (attached == null || Looper.myLooper() == Looper.getMainLooper()) return access();
        ArrayList<String> request = new ArrayList<>();
        if (Build.VERSION.SDK_INT < 33) {
            request.add(Manifest.permission.READ_EXTERNAL_STORAGE);
        } else {
            if ((mask & 1) != 0) request.add(Manifest.permission.READ_MEDIA_IMAGES);
            if ((mask & 2) != 0) request.add(Manifest.permission.READ_MEDIA_VIDEO);
            if (Build.VERSION.SDK_INT >= 34) request.add(SELECTED);
        }
        CompletableFuture<Integer> result = new CompletableFuture<>();
        if (!permission.compareAndSet(null, result)) throw new IOException("A media permission request is already active");
        attached.runOnUiThread(() -> {
            if (activity.get() != attached || attached.isFinishing()) {
                finishPermission(PERMISSION_REQUEST);
                return;
            }
            try {
                attached.requestPermissions(request.toArray(new String[0]), PERMISSION_REQUEST);
            } catch (RuntimeException error) {
                finishPermission(PERMISSION_REQUEST);
            }
        });
        try {
            return result.get(120, TimeUnit.SECONDS);
        } finally {
            permission.compareAndSet(result, null);
        }
    }

    private static ContentResolver resolver() throws IOException {
        Context context = HostServices.context();
        if (context == null) throw new IOException("Android app context is unavailable");
        return context.getContentResolver();
    }

    private static Uri collection(int kind) {
        return kind == 1 ? MediaStore.Images.Media.EXTERNAL_CONTENT_URI : MediaStore.Video.Media.EXTERNAL_CONTENT_URI;
    }

    private static class MediaCursor implements AutoCloseable {
        final int kind;
        final Cursor rows;
        boolean valid;

        MediaCursor(int kind, int selected, String album) throws IOException {
            this.kind = kind;
            int permission = access();
            if ((selected != 0 && selected != kind) || (permission & (kind | 4)) == 0) {
                rows = null;
                return;
            }
            String[] columns = {
                "_id", "_display_name", "bucket_id", "bucket_display_name", "_size", "width", "height",
                "date_added", kind == 2 ? "duration" : "date_added"
            };
            rows = resolver().query(collection(kind), columns, album.isEmpty() ? null : "bucket_id = ?",
                album.isEmpty() ? null : new String[]{album}, "date_added DESC, _id DESC");
            valid = rows != null && rows.moveToFirst();
        }

        long created() { return rows.getLong(7); }
        void next() { valid = rows.moveToNext(); }
        @Override public void close() { if (rows != null) rows.close(); }

        void write(DataOutputStream output) throws IOException {
            HostServices.string(output, ContentUris.withAppendedId(collection(kind), rows.getLong(0)).toString());
            HostServices.string(output, string(rows, 1));
            HostServices.string(output, string(rows, 2));
            output.writeByte(kind);
            output.writeLong(rows.getLong(4));
            output.writeInt(Math.max(0, rows.getInt(5)));
            output.writeInt(Math.max(0, rows.getInt(6)));
            output.writeLong(kind == 2 ? rows.getLong(8) : 0);
            output.writeLong(created());
        }
    }

    private static String string(Cursor cursor, int column) {
        String value = cursor.getString(column);
        return value == null ? "" : value;
    }

    private static MediaCursor newest(MediaCursor first, MediaCursor second) {
        if (!first.valid) return second.valid ? second : null;
        if (!second.valid || first.created() >= second.created()) return first;
        return second;
    }

    private static void list(DataInputStream input, DataOutputStream output) throws IOException {
        int kind = input.readUnsignedByte();
        int offset = input.readInt(), limit = input.readInt();
        String album = HostServices.string(input);
        if (kind > 2 || offset < 0 || limit < 1 || limit > 500) throw new IOException("Invalid media page");
        if (access() == 0) throw new IOException("Media library permission is required");
        try (MediaCursor images = new MediaCursor(1, kind, album);
             MediaCursor videos = new MediaCursor(2, kind, album);
             java.io.ByteArrayOutputStream buffer = new java.io.ByteArrayOutputStream();
             DataOutputStream records = new DataOutputStream(buffer)) {
            MediaCursor row;
            for (int skipped = 0; skipped < offset && (row = newest(images, videos)) != null; skipped++) row.next();
            int count = 0;
            while (count < limit && (row = newest(images, videos)) != null) {
                row.write(records);
                row.next();
                count++;
            }
            output.writeBoolean(images.valid || videos.valid);
            output.writeInt(count);
            buffer.writeTo(output);
        }
    }

    private static class Album {
        final String name;
        long items;
        long bytes;

        Album(String name) { this.name = name; }
    }

    private static void albums(DataOutputStream output) throws IOException {
        if (access() == 0) throw new IOException("Media library permission is required");
        LinkedHashMap<String, Album> albums = new LinkedHashMap<>();
        for (int kind = 1; kind <= 2; kind++) {
            try (MediaCursor cursor = new MediaCursor(kind, 0, "")) {
                while (cursor.valid) {
                    String id = string(cursor.rows, 2);
                    Album album = albums.computeIfAbsent(id, key -> new Album(string(cursor.rows, 3)));
                    album.items++;
                    album.bytes += Math.max(0, cursor.rows.getLong(4));
                    cursor.next();
                }
            }
        }
        output.writeInt(albums.size());
        for (String id : albums.keySet()) {
            Album album = albums.get(id);
            HostServices.string(output, id);
            HostServices.string(output, album.name);
            output.writeLong(album.items);
            output.writeLong(album.bytes);
        }
    }

    private static String save(DataInputStream input) throws IOException {
        if (Build.VERSION.SDK_INT < 29) throw new IOException("Saving to MediaStore requires Android 10");
        int kind = input.readUnsignedByte();
        File source = new File(HostServices.string(input));
        String album = HostServices.string(input);
        if (!source.isFile() || kind < 1 || kind > 2 || album.isEmpty() || album.contains("/")
            || album.contains("\\") || album.equals(".") || album.equals("..")) throw new IOException("Invalid media file or album");
        String name = source.getName();
        String extension = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        String mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
        if (mime == null || !mime.startsWith(kind == 1 ? "image/" : "video/")) throw new IOException("Unsupported media type");
        ContentValues values = new ContentValues();
        values.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        values.put(MediaStore.MediaColumns.MIME_TYPE, mime);
        values.put(MediaStore.MediaColumns.RELATIVE_PATH,
            (kind == 1 ? Environment.DIRECTORY_PICTURES : Environment.DIRECTORY_MOVIES) + "/" + album);
        values.put(MediaStore.MediaColumns.IS_PENDING, 1);
        ContentResolver resolver = resolver();
        Uri entry = resolver.insert(collection(kind), values);
        if (entry == null) throw new IOException("Could not create media entry");
        try {
            try (InputStream from = new FileInputStream(source); OutputStream to = resolver.openOutputStream(entry, "w")) {
                copy(from, to, Long.MAX_VALUE);
            }
            ContentValues published = new ContentValues();
            published.put(MediaStore.MediaColumns.IS_PENDING, 0);
            if (resolver.update(entry, published, null, null) != 1) throw new IOException("Could not publish media");
            return entry.toString();
        } catch (IOException | RuntimeException error) {
            resolver.delete(entry, null, null);
            throw error;
        }
    }

    private static void export(DataInputStream input) throws IOException {
        Uri uri = Uri.parse(HostServices.string(input));
        String path = HostServices.string(input);
        long limit = input.readLong();
        if (!"content".equals(uri.getScheme()) || !"media".equals(uri.getAuthority()) || limit < 0) {
            throw new IOException("Expected a MediaStore URI");
        }
        try (InputStream from = resolver().openInputStream(uri); OutputStream to = new FileOutputStream(path)) {
            copy(from, to, limit);
        }
    }

    private static void copy(InputStream from, OutputStream to, long remaining) throws IOException {
        if (from == null || to == null) throw new IOException("Could not open media stream");
        byte[] buffer = new byte[64 * 1024];
        for (int count; (count = from.read(buffer)) != -1; ) {
            if (count > remaining) throw new IOException("Media exceeds the byte limit");
            to.write(buffer, 0, count);
            remaining -= count;
        }
    }
}
