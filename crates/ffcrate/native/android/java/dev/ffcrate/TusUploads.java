package dev.ffcrate;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.content.SharedPreferences;
import android.os.PersistableBundle;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/** Durable background jobs use the same tus offset protocol as foreground writes. */
public final class TusUploads extends JobService {
    private static final ConcurrentHashMap<Integer, AtomicBoolean> live = new ConcurrentHashMap<>();

    private static SharedPreferences state(Context context) {
        return context.getSharedPreferences("ffcrate-background-uploads", MODE_PRIVATE);
    }

    private static URI endpoint(String value) {
        URI uri = URI.create(URI.create(value).toASCIIString());
        if (value.length() > 4096 || uri.getHost() == null || uri.getPort() > 65535 || uri.getPort() == 0
            || uri.getRawUserInfo() != null || uri.getRawFragment() != null || !"https".equals(uri.getScheme()))
            throw new IllegalArgumentException("Invalid tus HTTPS URL");
        return uri;
    }

    private static final class Checkpoint {
        final int status;
        final long offset, length;
        Checkpoint(int status, long offset, long length) { this.status = status; this.offset = offset; this.length = length; }
    }

    // Android's public HttpURLConnection only guarantees a fixed set of verbs.
    // Use the platform TLS stack for both HEAD and tus PATCH.
    private static Checkpoint exchange(URI url, long offset, byte[] payload) throws Exception {
        int port = url.getPort() < 0 ? 443 : url.getPort();
        try (Socket raw = new Socket()) {
            raw.connect(new InetSocketAddress(url.getHost(), port), 12_000);
            raw.setSoTimeout(12_000);
            SSLSocketFactory factory = (SSLSocketFactory)SSLSocketFactory.getDefault();
            try (SSLSocket tls = (SSLSocket)factory.createSocket(raw, url.getHost(), port, true)) {
                SSLParameters parameters = tls.getSSLParameters();
                parameters.setEndpointIdentificationAlgorithm("HTTPS");
                tls.setSSLParameters(parameters);
                tls.startHandshake();
                String path = url.getRawPath();
                if (path == null || path.isEmpty()) path = "/";
                if (url.getRawQuery() != null) path += "?" + url.getRawQuery();
                String request = (payload == null ? "HEAD " : "PATCH ") + path + " HTTP/1.1\r\nHost: " + url.getRawAuthority()
                    + "\r\nConnection: close\r\nTus-Resumable: 1.0.0\r\n";
                if (payload != null) request += "Upload-Offset: " + offset + "\r\nContent-Type: application/offset+octet-stream\r\n"
                    + "Content-Length: " + payload.length + "\r\n";
                BufferedOutputStream output = new BufferedOutputStream(tls.getOutputStream());
                output.write((request + "\r\n").getBytes(StandardCharsets.US_ASCII));
                if (payload != null) output.write(payload);
                output.flush();
                BufferedInputStream input = new BufferedInputStream(tls.getInputStream());
                Map<String, String> headers = new HashMap<>();
                ByteArrayOutputStream response = new ByteArrayOutputStream();
                int suffix = 0;
                while (response.size() < 16 * 1024 && suffix != 0x0d0a0d0a) {
                    int next = input.read();
                    if (next < 0) throw new EOFException("Incomplete upload response");
                    suffix = (suffix << 8) | next;
                    response.write(next);
                }
                if (suffix != 0x0d0a0d0a) throw new IOException("Upload response headers exceed their size limit");
                String[] lines = new String(response.toByteArray(), StandardCharsets.US_ASCII).split("\r\n");
                if (!lines[0].matches("HTTP/1\\.[01] [1-5][0-9][0-9](?: .*)?")) throw new IOException("Invalid upload response status");
                for (int index = 1; index < lines.length; index++) {
                    int colon = lines[index].indexOf(':');
                    if (colon < 1) throw new IOException("Invalid upload header");
                    String key = lines[index].substring(0, colon).toLowerCase(Locale.ROOT);
                    headers.merge(key, lines[index].substring(colon + 1).trim(), (left, right) -> left + "," + right);
                }
                int status = Integer.parseInt(lines[0].substring(9, 12));
                if (!"1.0.0".equals(headers.get("tus-resumable"))) throw new IOException("Server did not confirm tus 1.0");
                long acknowledged = number(headers.get("upload-offset")), length = number(headers.get("upload-length"));
                return new Checkpoint(status, acknowledged, length);
            }
        }
    }

    private static long number(String text) {
        return text != null && text.matches("[0-9]{1,18}") ? Long.parseLong(text) : -1;
    }

    static void direct(DataInputStream input, DataOutputStream output) throws Exception {
        URI uri = endpoint(HostServices.string(input));
        long offset = input.readLong();
        byte[] bytes = HostServices.bytes(input);
        if (bytes.length > 8 * 1024 * 1024 || (offset >= 0) != (bytes.length > 0) || input.available() != 0)
            throw new IllegalArgumentException("Invalid upload chunk");
        Checkpoint result = exchange(uri, offset, offset < 0 ? null : bytes);
        output.writeShort(result.status);
        output.writeLong(result.offset);
        output.writeLong(result.length);
    }

    static synchronized void command(Context context, DataInputStream input, DataOutputStream reply) throws Exception {
        String verb = HostServices.string(input), token = HostServices.string(input), source = HostServices.string(input), stage = HostServices.string(input);
        long total = input.readLong(), offset = input.readLong();
        int chunk = input.readInt();
        URI uri = endpoint(source);
        if (!token.matches("[0-9a-f]{64}") || !stage.startsWith("/") || total < 0 || offset < 0 || offset > total
            || chunk <= 0 || chunk > 8 * 1024 * 1024 || input.available() != 0) throw new IllegalArgumentException("Invalid background upload");
        SharedPreferences store = state(context);
        JobScheduler scheduler = context.getSystemService(JobScheduler.class);
        if (scheduler == null) throw new IOException("Android JobScheduler is unavailable");
        int id = store.getInt(token + ":job", 0);
        String status = store.getString(token + ":state", "missing");
        long sent = Math.max(store.getLong(token + ":offset", 0), offset);
        if ("cancel".equals(verb) || "pause".equals(verb)) {
            if (id > 0) {
                AtomicBoolean stop = live.get(id);
                if (stop != null) stop.set(true);
                scheduler.cancel(id);
            }
            if ("cancel".equals(verb)) {
                store.edit().putString(token + ":state", "cancelled").commit();
                status = "missing";
            } else if (!"complete".equals(status)) {
                store.edit().putString(token + ":state", "paused").commit();
                status = "pending";
            }
        } else if ("ensure".equals(verb) && !"complete".equals(status)) {
            if (id == 0) {
                // Pick an unused app-local JobScheduler ID in the upload range.
                id = 0x51000000 + (token.hashCode() & 0x00ffffff);
                while (store.contains("job:" + id) && !token.equals(store.getString("job:" + id, ""))) id = id == 0x51ffffff ? 0x51000000 : id + 1;
            }
            JobInfo previous = scheduler.getPendingJob(id);
            if (previous == null || !"pending".equals(status)) {
                PersistableBundle extras = new PersistableBundle();
                extras.putString("token", token);
                extras.putString("url", uri.toASCIIString());
                extras.putString("stage", stage);
                extras.putLong("total", total);
                extras.putInt("chunk", chunk);
                JobInfo job = new JobInfo.Builder(id, new ComponentName(context, TusUploads.class)).setExtras(extras)
                    .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true)
                    .setBackoffCriteria(30_000, JobInfo.BACKOFF_POLICY_EXPONENTIAL).build();
                if (!store.edit().putString(token + ":state", "pending").putLong(token + ":offset", sent)
                    .putInt(token + ":job", id).putString("job:" + id, token).commit()
                    || scheduler.schedule(job) != JobScheduler.RESULT_SUCCESS) throw new IOException("Could not schedule background upload");
            }
            status = "pending";
        } else if (!"inspect".equals(verb) && !"ensure".equals(verb)) {
            throw new IllegalArgumentException("Unknown background upload operation");
        }
        if ("paused".equals(status)) status = "pending";
        if ("cancelled".equals(status)) status = "missing";
        HostServices.string(reply, status);
        if ("pending".equals(status) || "failed".equals(status)) HostServices.string(reply, Long.toString(sent));
        if ("failed".equals(status)) HostServices.string(reply, store.getString(token + ":error", "Upload failed"));
    }

    @Override public boolean onStartJob(JobParameters args) {
        int id = args.getJobId();
        AtomicBoolean stop = new AtomicBoolean();
        AtomicBoolean prior = live.put(id, stop);
        if (prior != null) prior.set(true);
        new Thread(() -> {
            boolean retry = false;
            try { retry = progress(args, stop); }
            catch (Exception error) { retry = true; }
            finally {
                if (live.remove(id, stop) && !stop.get()) jobFinished(args, retry);
            }
        }, "ffcrate-background-upload").start();
        return true;
    }

    @Override public boolean onStopJob(JobParameters args) {
        AtomicBoolean stop = live.remove(args.getJobId());
        if (stop != null) stop.set(true);
        return "pending".equals(state(this).getString(args.getExtras().getString("token") + ":state", ""));
    }

    private boolean progress(JobParameters args, AtomicBoolean stop) throws Exception {
        PersistableBundle data = args.getExtras();
        String token = data.getString("token"), stage = data.getString("stage");
        URI uri = endpoint(data.getString("url"));
        SharedPreferences store = state(this);
        long total = data.getLong("total"), minimum = store.getLong(token + ":offset", 0);
        long deadline = android.os.SystemClock.elapsedRealtime() + 40_000;
        Checkpoint initial = exchange(uri, -1, null);
        long offset = initial.offset;
        if ((initial.status != 200 && initial.status != 204) || initial.length != total || offset < minimum || offset > total) {
            fail(store, token, stop, "Server upload checkpoint is inconsistent");
            return false;
        }
        try (RandomAccessFile file = new RandomAccessFile(stage, "r")) {
            if (file.length() != total) { fail(store, token, stop, "Upload staging file changed"); return false; }
            while (offset < total && android.os.SystemClock.elapsedRealtime() < deadline) {
                if (stop.get()) return false;
                byte[] chunk = new byte[(int)Math.min(data.getInt("chunk"), total - offset)];
                file.seek(offset);
                file.readFully(chunk);
                Checkpoint append = exchange(uri, offset, chunk);
                if (append.status != 204 || append.offset != offset + chunk.length) return true;
                offset = append.offset;
                if (!checkpoint(store, token, stop, offset, "pending")) return false;
            }
        }
        if (offset != total) return true;
        checkpoint(store, token, stop, offset, "complete");
        return false;
    }

    private static synchronized void fail(SharedPreferences store, String token, AtomicBoolean stop, String message) {
        if (!stop.get() && "pending".equals(store.getString(token + ":state", "")))
            store.edit().putString(token + ":state", "failed").putString(token + ":error", message).commit();
    }

    private static synchronized boolean checkpoint(SharedPreferences store, String token, AtomicBoolean stop, long offset, String phase) {
        return !stop.get() && "pending".equals(store.getString(token + ":state", ""))
            && store.edit().putString(token + ":state", phase).putLong(token + ":offset", offset).commit();
    }
}
