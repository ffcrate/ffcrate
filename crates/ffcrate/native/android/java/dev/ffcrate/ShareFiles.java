package dev.ffcrate;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public final class ShareFiles extends ContentProvider {
    private static final class Grant {
        final File file;
        final String mime;
        final boolean write;
        final long expires = android.os.SystemClock.elapsedRealtime() + 30 * 60_000L;
        Grant(File file, String mime, boolean write) { this.file = file; this.mime = mime; this.write = write; }
    }

    private static final Map<String, Grant> grants = new ConcurrentHashMap<>();

    static Uri grant(Context context, File file, String mime, boolean write) {
        long now = android.os.SystemClock.elapsedRealtime();
        grants.entrySet().removeIf(entry -> entry.getValue().expires <= now);
        if (grants.size() >= 128) throw new IllegalStateException("Too many active shared files");
        String token = UUID.randomUUID().toString();
        grants.put(token, new Grant(file, mime, write));
        return new Uri.Builder().scheme("content").authority(context.getPackageName() + ".ffcrate.files")
            .appendPath(token).appendPath(file.getName()).build();
    }

    static void revoke(Context context, Uri uri) {
        if (uri == null) return;
        grants.remove(uri.getPathSegments().get(0));
        context.revokeUriPermission(uri, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION
            | android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
    }

    private Grant lookup(Uri uri) {
        if (uri.getPathSegments().size() != 2) throw new SecurityException("Invalid shared file");
        Grant result = grants.get(uri.getPathSegments().get(0));
        if (result == null || result.expires <= android.os.SystemClock.elapsedRealtime()
            || !result.file.getName().equals(uri.getLastPathSegment())) {
            throw new SecurityException("The shared file has expired");
        }
        return result;
    }

    @Override public boolean onCreate() { return true; }
    @Override public String getType(Uri uri) { return lookup(uri).mime; }
    @Override public Cursor query(Uri uri, String[] projection, String selection, String[] arguments, String order) {
        Grant item = lookup(uri);
        String[] columns = projection != null ? projection : new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        MatrixCursor cursor = new MatrixCursor(columns, 1);
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : columns) {
            if (OpenableColumns.DISPLAY_NAME.equals(column)) row.add(item.file.getName());
            else if (OpenableColumns.SIZE.equals(column)) row.add(item.file.length());
            else row.add(null);
        }
        return cursor;
    }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        Grant item = lookup(uri);
        if (!"r".equals(mode) && !item.write) throw new FileNotFoundException("The shared file is read-only");
        return ParcelFileDescriptor.open(item.file, ParcelFileDescriptor.parseMode(mode));
    }
    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String selection, String[] args) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String selection, String[] args) { throw new UnsupportedOperationException(); }
}
