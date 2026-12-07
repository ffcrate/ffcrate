package dev.ffcrate;

import android.os.Handler;
import android.os.Looper;
import android.util.Base64;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URI;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/** RFC 6455 over Android's socket and certificate validation APIs. */
final class WebSockets {
    private static final int LIMIT = 48 * 1024;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final SecureRandom RANDOM = new SecureRandom();
    private final Map<String, Client> sockets = new HashMap<>();

    void close(long window) {
        String prefix = Long.toUnsignedString(window) + ":";
        for (String key : new ArrayList<>(sockets.keySet())) {
            if (key.startsWith(prefix)) sockets.remove(key).abort();
        }
    }

    void dispose() {
        for (Client client : sockets.values()) client.abort();
        sockets.clear();
    }

    void command(long window, String[] fields, SystemServices.Result reply) throws Exception {
        String verb = fields[1], id = fields[2], value = fields[3];
        if (!id.matches("[1-9][0-9]{0,19}")) throw new IllegalArgumentException("Invalid WebSocket identity");
        String key = Long.toUnsignedString(window) + ":" + id;
        Client client = sockets.get(key);
        if ("open".equals(verb)) {
            if (client != null || sockets.size() >= 32) throw new IllegalArgumentException("Duplicate WebSocket or connection limit reached");
            URI uri = URI.create(value);
            String host = uri.getHost(), scheme = uri.getScheme();
            if (value.length() > 4096 || host == null || uri.getRawUserInfo() != null || uri.getRawFragment() != null
                || !("wss".equals(scheme) || ("ws".equals(scheme) && ("localhost".equals(host) || "127.0.0.1".equals(host) || "[::1]".equals(host))))
                || uri.getPort() == 0 || uri.getPort() > 65535) throw new IllegalArgumentException("WebSocket requires WSS or a loopback WS endpoint");
            client = new Client(key, id, uri, reply);
            sockets.put(key, client);
            new Thread(client::read, "ffcrate-websocket-read").start();
            return;
        }
        if ("close".equals(verb)) {
            if (client != null) client.close();
            reply.send("ready");
            return;
        }
        if (client == null || !client.open || client.closing) throw new IOException("WebSocket is not open");
        boolean binary = "binary".equals(verb);
        if (!binary && !"text".equals(verb)) throw new IllegalArgumentException("Unknown WebSocket operation");
        byte[] data = binary ? unhex(value) : value.getBytes(StandardCharsets.UTF_8);
        if (data.length > LIMIT || !client.writes.offer(new Write(binary ? 2 : 1, data, reply))) throw new IOException("WebSocket send queue is full or message too large");
    }

    private final class Client {
        final String key, id;
        final URI uri;
        final SystemServices.Result events;
        final ArrayBlockingQueue<Write> writes = new ArrayBlockingQueue<>(10);
        volatile Socket peer;
        volatile boolean open, stopped, closing;
        OutputStream output;

        Client(String key, String id, URI uri, SystemServices.Result events) {
            this.key = key; this.id = id; this.uri = uri; this.events = events;
        }

        void read() {
            int code = 1006;
            String reason = "";
            try {
                boolean secure = "wss".equals(uri.getScheme());
                String host = uri.getHost();
                int port = uri.getPort() < 0 ? (secure ? 443 : 80) : uri.getPort();
                Socket socket = new Socket();
                peer = socket;
                if (stopped) return;
                socket.connect(new InetSocketAddress(host, port), 12_000);
                socket.setSoTimeout(12_000);
                if (secure) {
                    SSLSocketFactory factory = (SSLSocketFactory)SSLSocketFactory.getDefault();
                    SSLSocket tls = (SSLSocket)factory.createSocket(socket, host, port, true);
                    peer = socket = tls;
                    if (stopped) return;
                    SSLParameters parameters = tls.getSSLParameters();
                    parameters.setEndpointIdentificationAlgorithm("HTTPS");
                    tls.setSSLParameters(parameters);
                    tls.startHandshake();
                }
                InputStream input = new BufferedInputStream(socket.getInputStream());
                output = new BufferedOutputStream(socket.getOutputStream());
                handshake(input);
                socket.setSoTimeout(0);
                if (stopped) return;
                open = true;
                event("open", id);
                new Thread(this::writeLoop, "ffcrate-websocket-write").start();
                ByteArrayOutputStream message = new ByteArrayOutputStream();
                int type = 0;
                for (;;) {
                    int flags = octet(input), info = octet(input), verb = flags & 15;
                    boolean last = (flags & 128) != 0, control = (verb & 8) != 0;
                    if ((flags & 112) != 0 || (info & 128) != 0 || (control && (!last || info > 125)))
                        throw new Protocol(1002, "Invalid WebSocket frame");
                    int size = info;
                    if (info == 126) {
                        size = octet(input) * 256 + octet(input);
                        if (size < 126) throw new Protocol(1002, "Invalid WebSocket length");
                    }
                    if (info == 127 || size > LIMIT || (!control && message.size() + size > LIMIT))
                        throw new Protocol(1009, "WebSocket message is too large");
                    byte[] data = bytes(input, size);
                    if (verb == 8) {
                        if (size == 1) throw new Protocol(1002, "Invalid close frame");
                        code = size > 1 ? ((data[0] & 255) << 8) | (data[1] & 255) : 1005;
                        if (size > 1 && (code < 1000 || code > 4999 || (code >= 1016 && code < 3000)
                            || code == 1004 || code == 1005 || code == 1006 || code == 1015))
                            throw new Protocol(1002, "Invalid close status");
                        reason = size > 2 ? utf8(data, 2, size - 2) : "";
                        if (!closing) send(8, data);
                        break;
                    }
                    if (verb == 9) { send(10, data); continue; }
                    if (verb == 10) continue;
                    if ((verb == 0 && type == 0) || (verb != 0 && (type != 0 || (verb != 1 && verb != 2))))
                        throw new Protocol(1002, "Unexpected WebSocket continuation");
                    if (verb != 0) type = verb;
                    message.write(data);
                    if (last) {
                        byte[] body = message.toByteArray();
                        event(type == 1 ? "text" : "binary", id, type == 1 ? utf8(body, 0, body.length) : hex(body));
                        message.reset();
                        type = 0;
                    }
                }
            } catch (Protocol error) {
                code = error.status; reason = error.getMessage();
                if (open) try { send(8, new byte[] {(byte)(code >>> 8), (byte)code}); } catch (IOException ignored) {}
            } catch (Exception error) {
                code = closing ? 1000 : 1006;
                reason = closing ? "" : "WebSocket connection closed";
            } finally {
                abort();
                final int status = code;
                final String message = reason;
                MAIN.post(() -> {
                    if (sockets.get(key) == this) {
                        sockets.remove(key);
                        events.send("ready", "closed", id, Integer.toString(status), message);
                    }
                });
            }
        }

        private void handshake(InputStream input) throws Exception {
            byte[] nonce = new byte[16];
            RANDOM.nextBytes(nonce);
            String challenge = Base64.encodeToString(nonce, Base64.NO_WRAP);
            String path = uri.getRawPath();
            if (path == null || path.isEmpty()) path = "/";
            if (uri.getRawQuery() != null) path += "?" + uri.getRawQuery();
            String request = "GET " + path + " HTTP/1.1\r\nHost: " + uri.getRawAuthority()
                + "\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: "
                + challenge + "\r\n\r\n";
            output.write(request.getBytes(StandardCharsets.US_ASCII));
            output.flush();
            ByteArrayOutputStream answer = new ByteArrayOutputStream();
            int ending = 0;
            while (ending != 0x0d0a0d0a && answer.size() < 16 * 1024) {
                int next = octet(input);
                ending = (ending << 8) | next;
                answer.write(next);
            }
            if (ending != 0x0d0a0d0a) throw new IOException("WebSocket handshake headers exceed their limit");
            String[] lines = new String(answer.toByteArray(), StandardCharsets.US_ASCII).split("\r\n");
            if (lines.length < 2 || !lines[0].matches("HTTP/1\\.1 101(?: .*)?")) throw new IOException("WebSocket requires HTTP 101");
            Map<String, String> headers = new HashMap<>();
            for (int i = 1; i < lines.length; i++) {
                int colon = lines[i].indexOf(':');
                if (colon < 1) throw new IOException("Invalid WebSocket handshake");
                String key = lines[i].substring(0, colon).toLowerCase(Locale.ROOT);
                headers.merge(key, lines[i].substring(colon + 1).trim(), (left, right) -> left + "," + right);
            }
            byte[] check = MessageDigest.getInstance("SHA-1").digest((challenge + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").getBytes(StandardCharsets.US_ASCII));
            if (!header(headers, "upgrade", "websocket") || !header(headers, "connection", "upgrade")
                || !Base64.encodeToString(check, Base64.NO_WRAP).equals(headers.get("sec-websocket-accept"))
                || headers.containsKey("sec-websocket-protocol") || headers.containsKey("sec-websocket-extensions"))
                throw new IOException("WebSocket handshake verification failed");
        }

        private void writeLoop() {
            try {
                while (!stopped) {
                    Write next = writes.poll(250, TimeUnit.MILLISECONDS);
                    if (next != null) {
                        try { send(next.opcode, next.bytes); if (next.reply != null) result(next.reply, true); }
                        catch (IOException error) { if (next.reply != null) result(next.reply, false); throw error; }
                    }
                }
            } catch (Exception ignored) { abort(); }
        }

        private synchronized void send(int opcode, byte[] payload) throws IOException {
            if (stopped) throw new EOFException();
            byte[] mask = new byte[4];
            RANDOM.nextBytes(mask);
            output.write(128 | opcode);
            if (payload.length < 126) output.write(128 | payload.length);
            else { output.write(254); output.write(payload.length >>> 8); output.write(payload.length); }
            output.write(mask);
            byte[] masked = payload.clone();
            for (int i = 0; i < masked.length; i++) masked[i] ^= mask[i % 4];
            output.write(masked);
            output.flush();
        }

        void close() {
            if (!open) { closing = true; abort(); return; }
            if (closing) return;
            closing = true;
            if (!writes.offer(new Write(8, new byte[] {3, (byte)232}, null))) abort();
            MAIN.postDelayed(this::abort, 2500);
        }

        void abort() {
            stopped = true;
            open = false;
            Socket socket = peer;
            if (socket != null) try { socket.close(); } catch (IOException ignored) {}
            Write pending;
            while ((pending = writes.poll()) != null) if (pending.reply != null) result(pending.reply, false);
        }

        private void event(String... values) {
            MAIN.post(() -> { if (sockets.get(key) == this) events.send("ready", values); });
        }
    }

    private static String utf8(byte[] input, int offset, int size) throws Protocol {
        try { return StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(input, offset, size)).toString(); }
        catch (java.nio.charset.CharacterCodingException error) { throw new Protocol(1007, "Invalid WebSocket UTF-8"); }
    }
    private static int octet(InputStream input) throws IOException {
        int value = input.read();
        if (value < 0) throw new EOFException();
        return value;
    }
    private static byte[] bytes(InputStream input, int size) throws IOException {
        byte[] result = new byte[size];
        int offset = 0;
        while (offset < size) {
            int read = input.read(result, offset, size - offset);
            if (read < 0) throw new EOFException();
            offset += read;
        }
        return result;
    }
    private static boolean header(Map<String, String> headers, String name, String expected) {
        for (String value : headers.getOrDefault(name, "").split(",")) if (value.trim().equalsIgnoreCase(expected)) return true;
        return false;
    }
    private static void result(SystemServices.Result reply, boolean success) {
        MAIN.post(() -> { if (success) reply.send("ready"); else reply.send("failed", "WebSocket write failed"); });
    }
    private static String hex(byte[] data) {
        final String digits = "0123456789abcdef";
        StringBuilder text = new StringBuilder(data.length * 2);
        for (byte value : data) text.append(digits.charAt((value & 255) >>> 4)).append(digits.charAt(value & 15));
        return text.toString();
    }
    private static byte[] unhex(String text) {
        if (text.length() % 2 != 0 || text.length() > LIMIT * 2) throw new IllegalArgumentException("Invalid binary data");
        byte[] result = new byte[text.length() / 2];
        for (int i = 0; i < result.length; i++) {
            int high = Character.digit(text.charAt(i * 2), 16), low = Character.digit(text.charAt(i * 2 + 1), 16);
            if (high < 0 || low < 0) throw new IllegalArgumentException("Invalid binary data");
            result[i] = (byte)((high << 4) | low);
        }
        return result;
    }
    private static final class Write {
        final int opcode; final byte[] bytes; final SystemServices.Result reply;
        Write(int opcode, byte[] bytes, SystemServices.Result reply) { this.opcode = opcode; this.bytes = bytes; this.reply = reply; }
    }
    private static final class Protocol extends IOException {
        final int status;
        Protocol(int status, String reason) { super(reason); this.status = status; }
    }
}
