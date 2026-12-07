package dev.ffcrate;

import android.content.Context;
import android.net.Uri;
import android.view.View;
import android.webkit.CookieManager;
import android.webkit.WebMessage;
import android.webkit.WebMessagePort;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.UUID;

final class WebSurfaces {
    interface Message {
        void receive(long window, long key, long action, byte[] value);
    }

    static final class Placement {
        final long key, action;
        final float[] bounds;
        final String source, title;
        final String[] origins;
        final int flags;

        Placement(long key, long action, float[] bounds, String source, String[] origins, String title, int flags) {
            this.key = key;
            this.action = action;
            this.bounds = bounds;
            this.source = source;
            this.origins = origins;
            this.title = title;
            this.flags = flags;
        }
    }

    private final FrameLayout host;
    private final Message message;
    private final HashMap<Long, HashMap<Long, Page>> windows = new HashMap<>();
    private long active;

    WebSurfaces(FrameLayout host, Message message) {
        this.host = host;
        this.message = message;
    }

    void activate(long window) {
        if (window == active) return;
        HashMap<Long, Page> previous = windows.get(active);
        if (previous != null) for (Page page : previous.values()) page.clip.setVisibility(View.GONE);
        active = window;
    }

    void close(long window) {
        HashMap<Long, Page> pages = windows.remove(window);
        if (pages != null) for (Page page : pages.values()) page.close();
    }

    void destroy() {
        active = 0;
        for (long window : new ArrayList<>(windows.keySet())) close(window);
    }

    void sync(long window, ArrayList<Placement> placements, float density) {
        if (window != active) return;
        HashMap<Long, Page> pages = windows.get(window);
        if (placements.isEmpty() && pages == null) return;
        if (pages == null) {
            pages = new HashMap<>();
            windows.put(window, pages);
        }
        HashSet<Long> seen = new HashSet<>();
        for (Placement item : placements) {
            seen.add(item.key);
            Page page = pages.get(item.key);
            float[] bounds = item.bounds;
            if (bounds[6] <= 0 || bounds[7] <= 0) {
                if (page != null) page.clip.setVisibility(View.GONE);
                continue;
            }
            if (page == null || !page.matches(item)) {
                if (page != null) page.close();
                page = new Page(host.getContext(), window, item);
                pages.put(item.key, page);
                host.addView(page.clip, Math.min(1, host.getChildCount()));
            }
            page.action = item.action;
            page.browser.setContentDescription(item.title);
            place(page.clip, bounds[4], bounds[5], bounds[6], bounds[7], density);
            place(page.browser, bounds[0] - bounds[4], bounds[1] - bounds[5], bounds[2], bounds[3], density);
            page.clip.setVisibility(View.VISIBLE);
        }
        pages.entrySet().removeIf(entry -> {
            if (seen.contains(entry.getKey())) return false;
            entry.getValue().close();
            return true;
        });
    }

    private static void place(View view, float x, float y, float width, float height, float density) {
        int left = Math.round(x * density), top = Math.round(y * density);
        int w = Math.max(1, Math.round(width * density)), h = Math.max(1, Math.round(height * density));
        android.view.ViewGroup.LayoutParams previous = view.getLayoutParams();
        if (previous instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams old = (FrameLayout.LayoutParams) previous;
            if (old.width == w && old.height == h && old.leftMargin == left && old.topMargin == top) return;
        }
        FrameLayout.LayoutParams frame = new FrameLayout.LayoutParams(w, h);
        frame.leftMargin = left;
        frame.topMargin = top;
        view.setLayoutParams(frame);
    }

    private static String origin(String source) {
        if (source == null) return "";
        Uri uri = Uri.parse(source);
        String scheme = uri.getScheme(), host = uri.getHost();
        if (host == null || uri.getUserInfo() != null) return "";
        host = host.toLowerCase(java.util.Locale.ROOT);
        boolean secure = "https".equals(scheme);
        if (!secure && !("http".equals(scheme) && (host.equals("localhost") || host.equals("127.0.0.1") || host.equals("[::1]"))))
            return "";
        int port = uri.getPort();
        return scheme + "://" + host + (port == -1 || port == (secure ? 443 : 80) ? "" : ":" + port);
    }

    private final class Page extends WebViewClient {
        final FrameLayout clip;
        final WebView browser;
        final long window;
        final Placement initial;
        long action;
        long navigation;
        long bridgeNavigation = -1;
        WebMessagePort port;
        boolean closed;

        Page(Context context, long window, Placement item) {
            this.window = window;
            this.initial = item;
            this.action = item.action;
            clip = new FrameLayout(context);
            clip.setClipChildren(true);
            browser = new WebView(context);
            browser.setWebViewClient(this);
            WebSettings settings = browser.getSettings();
            settings.setJavaScriptEnabled((item.flags & 2) != 0);
            settings.setAllowFileAccess(false);
            settings.setAllowContentAccess(false);
            settings.setJavaScriptCanOpenWindowsAutomatically(false);
            settings.setSupportMultipleWindows(true);
            settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
            settings.setMediaPlaybackRequiresUserGesture(true);
            CookieManager.getInstance().setAcceptThirdPartyCookies(browser, false);
            clip.addView(browser);
            if ((item.flags & 1) != 0) browser.loadDataWithBaseURL(null, item.source, "text/html", "UTF-8", null);
            else browser.loadUrl(item.source);
        }

        boolean matches(Placement item) {
            return item.flags == initial.flags && (item.action != 0) == (initial.action != 0)
                && item.source.equals(initial.source) && Arrays.equals(item.origins, initial.origins);
        }

        @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            if ((initial.flags & 1) != 0 && request.isForMainFrame()) return true;
            String target = origin(request.getUrl().toString());
            return target.isEmpty() || (request.isForMainFrame() && !Arrays.asList(initial.origins).contains(target));
        }

        @Override public void onPageStarted(WebView view, String url, android.graphics.Bitmap icon) {
            navigation++;
            closePort();
            if ((initial.flags & 1) == 0 && !Arrays.asList(initial.origins).contains(origin(url))) browser.stopLoading();
        }

        @Override public void onPageFinished(WebView view, String url) {
            if (closed || action == 0 || (initial.flags & 2) == 0 || initial.origins.length == 0 || !initial.origins[0].equals(origin(url))) return;
            long revision = navigation;
            if (bridgeNavigation == revision) return;
            bridgeNavigation = revision;
            String connection = "ffcrate.connection." + UUID.randomUUID();
            // The OS delivers the port only to the expected top-level origin.
            browser.evaluateJavascript(
                "(() => { let port;"
                + "window.addEventListener('message', e => {"
                + "if (e.data === '" + connection + "') {"
                + "if (!port && e.ports.length === 1) port = e.ports[0]; return; }"
                + "if (!port || e.source !== window || e.origin !== location.origin || e.ports.length) return;"
                + "try { const data = typeof e.data === 'string' ? e.data : JSON.stringify(e.data);"
                + "if (typeof data === 'string' && data.length <= 16384) port.postMessage(data);"
                + "} catch (_) {} }); })()", ignored -> {
                if (closed || revision != navigation || !initial.origins[0].equals(origin(browser.getUrl()))) return;
                closePort();
                WebMessagePort[] channel = browser.createWebMessageChannel();
                port = channel[0];
                port.setWebMessageCallback(new WebMessagePort.WebMessageCallback() {
                    @Override public void onMessage(WebMessagePort sender, WebMessage packet) {
                        if (closed || sender != port || active != window || clip.getVisibility() != View.VISIBLE || packet.getData() == null
                            || packet.getData().length() > 16384 || revision != navigation) return;
                        byte[] data = packet.getData().getBytes(StandardCharsets.UTF_8);
                        if (data.length <= 16384) message.receive(window, initial.key, action, data);
                    }
                });
                browser.postWebMessage(new WebMessage(connection, new WebMessagePort[]{channel[1]}), Uri.parse(initial.origins[0]));
            });
        }

        void closePort() {
            if (port != null) port.close();
            port = null;
        }

        void close() {
            closed = true;
            closePort();
            host.removeView(clip);
            clip.removeView(browser);
            browser.destroy();
        }
    }
}
