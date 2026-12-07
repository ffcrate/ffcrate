package dev.ffcrate;

import android.app.DownloadManager;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Environment;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.IOException;

/** DownloadManager retains the request and its file across activity and process restarts. */
final class BackgroundDownloads {
    private BackgroundDownloads() {}

    static synchronized void call(DataInputStream input, DataOutputStream output) throws IOException {
        String verb = HostServices.string(input);
        String token = HostServices.string(input);
        Uri url = Uri.parse(HostServices.string(input));
        long limit = input.readLong();
        if (!token.matches("[0-9a-f]{64}") || !"https".equals(url.getScheme()) || url.getHost() == null
                || url.getUserInfo() != null || limit <= 0) {
            throw new IOException("Invalid background download request");
        }
        Context context = HostServices.context();
        if (context == null) throw new IOException("Android application context is unavailable");
        DownloadManager manager = context.getSystemService(DownloadManager.class);
        File directory = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
        if (manager == null || directory == null) throw new IOException("Android DownloadManager is unavailable");

        String name = "ffcrate-" + token + ".download";
        String identity = "FFCrate download " + token;
        File destination = new File(directory, name);
        Job job = find(manager, identity);
        if ("cancel".equals(verb)) {
            if (job != null) manager.remove(job.id);
            if (destination.exists() && !destination.delete()) throw new IOException("Could not remove the background download");
            pending(output, 0, -1);
            return;
        }
        if (job != null && (job.received > limit || job.total > limit)) {
            manager.remove(job.id);
            result(output, "failed", "Background download exceeds its limit");
            return;
        }
        if (job != null && job.status == DownloadManager.STATUS_SUCCESSFUL) {
            if (!destination.isFile()) { result(output, "failed", "The background download file is missing"); return; }
            result(output, "file", destination.getCanonicalPath());
            return;
        }
        if ("pause".equals(verb)) {
            // DownloadManager exposes removal, not a public user-controlled suspend API.
            if (job != null) manager.remove(job.id);
            if (destination.exists() && !destination.delete()) throw new IOException("Could not pause the download");
            pending(output, 0, -1);
            return;
        }
        if (job != null && job.status == DownloadManager.STATUS_FAILED) {
            result(output, "failed", "Android background transfer failed (" + job.reason + ")");
            return;
        }
        if (job == null) {
            if (destination.exists() && !destination.delete()) throw new IOException("Could not clear stale download bytes");
            DownloadManager.Request request = new DownloadManager.Request(url)
                .setTitle("FFCrate download")
                .setDescription(identity)
                .setDestinationInExternalFilesDir(context, Environment.DIRECTORY_DOWNLOADS, name)
                .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
                .addRequestHeader("Accept-Encoding", "identity");
            if (manager.enqueue(request) < 0) throw new IOException("Android declined the background download");
            pending(output, 0, -1);
        } else {
            pending(output, Math.max(0, job.received), job.total);
        }
    }

    private static Job find(DownloadManager manager, String identity) {
        // Use the stable description to reattach even if the process died immediately after enqueue.
        try (Cursor rows = manager.query(new DownloadManager.Query())) {
            if (rows == null) return null;
            int description = rows.getColumnIndexOrThrow(DownloadManager.COLUMN_DESCRIPTION);
            int id = rows.getColumnIndexOrThrow(DownloadManager.COLUMN_ID);
            int status = rows.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS);
            int received = rows.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR);
            int total = rows.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES);
            int reason = rows.getColumnIndexOrThrow(DownloadManager.COLUMN_REASON);
            while (rows.moveToNext()) {
                if (identity.equals(rows.getString(description))) {
                    return new Job(rows.getLong(id), rows.getInt(status), rows.getLong(received), rows.getLong(total), rows.getInt(reason));
                }
            }
        }
        return null;
    }

    private static void pending(DataOutputStream output, long received, long total) throws IOException {
        result(output, "pending", Long.toString(received));
        HostServices.string(output, total >= 0 ? Long.toString(total) : "");
    }

    private static void result(DataOutputStream output, String status, String value) throws IOException {
        HostServices.string(output, status);
        HostServices.string(output, value);
    }

    private static final class Job {
        final long id, received, total;
        final int status, reason;
        Job(long id, int status, long received, long total, int reason) {
            this.id = id;
            this.status = status;
            this.received = received;
            this.total = total;
            this.reason = reason;
        }
    }
}
