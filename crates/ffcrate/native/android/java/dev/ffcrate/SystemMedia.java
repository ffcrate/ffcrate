package dev.ffcrate;

import android.Manifest;
import android.app.Activity;
import android.app.Dialog;
import android.content.ClipData;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Matrix;
import android.media.AudioAttributes;
import android.media.MediaMetadataRetriever;
import android.media.MediaPlayer;
import android.media.MediaRecorder;
import android.media.PlaybackParams;
import android.graphics.SurfaceTexture;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.provider.MediaStore;
import android.widget.MediaController;
import android.widget.VideoView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

final class SystemMedia {
    private final MobileActivity activity;
    private final Handler main;
    private final ExecutorService files = Executors.newSingleThreadExecutor();
    private final Map<String, Player> players = new HashMap<>();
    private final Map<String, GlPreview> graphics = new HashMap<>();
    private final Map<String, Recorder> recorders = new HashMap<>();
    private Capture capture;
    private PendingAudio pendingAudio;
    private CameraPreview preview;
    private boolean scanning;
    private android.media.session.MediaSession session;
    private Player mediaOwner;
    private Player pipPlayer;
    private boolean disposed;

    SystemMedia(MobileActivity activity, Handler main) { this.activity = activity; this.main = main; }

    void capabilities(ArrayList<String> target) {
        java.util.Collections.addAll(target, "player_open", "player_control", "player_status", "player_close",
            "camera", "barcodes", "record", "thumbnail", "image_transform", "gl_surface");
    }

    boolean dispatch(long window, String[] arguments, SystemServices.Result result) throws Exception {
        switch (arguments[0]) {
            case "player_open": openPlayer(window, arguments); result.send("ready"); return true;
            case "player_control": control(window, arguments, result); return true;
            case "player_status": status(window, arguments[1], result); return true;
            case "player_close": closePlayer(key(window, arguments[1])); result.send("ready"); return true;
            case "camera": camera(window, arguments, result); return true;
            case "barcodes": scan(window, arguments, result); return true;
            case "gl_surface": gl(window, arguments, result); return true;
            case "record": record(window, arguments, result); return true;
            case "thumbnail": perform(() -> thumbnail(arguments), result); return true;
            case "image_transform": perform(() -> image(arguments), result); return true;
            default: return false;
        }
    }

    private interface FileJob { String[] run() throws Exception; }
    private void perform(FileJob job, SystemServices.Result result) {
        files.execute(() -> {
            try {
                String[] output = job.run();
                main.post(() -> {
                    if (disposed) new File(output[0]).delete();
                    else result.send("ready", output);
                });
            } catch (Exception error) {
                main.post(() -> { if (!disposed) result.send("failed", SystemServices.message(error)); });
            }
        });
    }

    private String key(long window, String id) {
        Long.parseUnsignedLong(id);
        return window + ":" + id;
    }

    private static Uri source(String source) {
        Uri uri = Uri.parse(source);
        String scheme = uri.getScheme();
        if (scheme == null) return Uri.fromFile(new File(source));
        if ("file".equals(scheme) || "content".equals(scheme) || "https".equals(scheme)) return uri;
        throw new IllegalArgumentException("Expected a file, content URI or HTTPS media URL");
    }

    private final class Player {
        final long window;
        final boolean video;
        MediaPlayer media;
        VideoView view;
        Dialog dialog;
        FrameLayout clip;
        TextureView texture;
        Surface target;
        boolean inline;
        boolean play, loop, muted, ready, ended, failed;
        float volume = 1, rate = 1;
        int seek = -1;
        Player(long window, boolean video) { this.window = window; this.video = video; }
    }

    private void openPlayer(long window, String[] args) throws IOException {
        String key = key(window, args[1]);
        Uri uri = source(args[3]);
        if (!"video".equals(args[2]) && !"audio".equals(args[2])) throw new IllegalArgumentException("Invalid media kind");
        closePlayer(key);
        Player player = new Player(window, "video".equals(args[2]));
        player.inline = player.video && args.length > 8 && "inline".equals(args[8]);
        player.play = "1".equals(args[4]); player.loop = "1".equals(args[5]); player.muted = "1".equals(args[6]);
        if (args.length > 7 && !args[7].isEmpty()) player.seek = (int)Math.min(Integer.MAX_VALUE, Math.max(0, Long.parseLong(args[7])));
        players.put(key, player);
        try {
            if (player.video && !player.inline) {
                Dialog dialog = new Dialog(activity);
                VideoView video = new VideoView(activity);
                MediaController controller = new MediaController(activity);
                controller.setAnchorView(video);
                video.setMediaController(controller);
                video.setOnPreparedListener(media -> prepared(player, media));
                video.setOnCompletionListener(media -> player.ended = true);
                video.setOnErrorListener((media, what, extra) -> { player.failed = true; return true; });
                player.view = video;
                player.dialog = dialog;
                dialog.setTitle("Video playback");
                dialog.setContentView(video);
                dialog.setOnDismissListener(ignored -> { if (players.get(key) == player) closePlayer(key); });
                dialog.show();
                dialog.getWindow().setLayout(android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                    android.view.ViewGroup.LayoutParams.WRAP_CONTENT);
                video.setVideoURI(uri);
            } else {
                MediaPlayer media = new MediaPlayer();
                player.media = media;
                media.setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build());
                media.setDataSource(activity, uri);
                media.setOnPreparedListener(value -> prepared(player, value));
                media.setOnCompletionListener(value -> player.ended = true);
                media.setOnErrorListener((value, what, extra) -> { player.failed = true; return true; });
                if (player.inline) attachInline(player);
                media.prepareAsync();
            }
        } catch (IOException | RuntimeException error) { closePlayer(key); throw error; }
    }

    private FrameLayout content() { return activity.findViewById(android.R.id.content); }

    private void attachInline(Player player) {
        player.clip = new FrameLayout(activity);
        player.clip.setClipChildren(true);
        player.clip.setVisibility(View.GONE);
        player.texture = new TextureView(activity);
        player.texture.setSurfaceTextureListener(new TextureView.SurfaceTextureListener() {
            @Override public void onSurfaceTextureAvailable(SurfaceTexture texture, int width, int height) {
                if (!players.containsValue(player)) return;
                player.target = new Surface(texture);
                player.media.setSurface(player.target);
                fit(player, width, height);
            }
            @Override public void onSurfaceTextureSizeChanged(SurfaceTexture texture, int width, int height) {
                fit(player, width, height);
            }
            @Override public void onSurfaceTextureUpdated(SurfaceTexture texture) {}
            @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture texture) {
                if (players.containsValue(player)) player.media.setSurface(null);
                if (player.target != null) { player.target.release(); player.target = null; }
                return true;
            }
        });
        player.clip.addView(player.texture, new FrameLayout.LayoutParams(-1, -1));
        content().addView(player.clip, new FrameLayout.LayoutParams(1, 1));
    }

    private void fit(Player player, int viewWidth, int viewHeight) {
        if (!player.ready || viewWidth <= 0 || viewHeight <= 0) return;
        int width = player.media.getVideoWidth(), height = player.media.getVideoHeight();
        if (width <= 0 || height <= 0) return;
        float scale = Math.min(viewWidth / (float)width, viewHeight / (float)height);
        android.graphics.Matrix transform = new android.graphics.Matrix();
        transform.setScale(width * scale / viewWidth, height * scale / viewHeight, viewWidth * 0.5f, viewHeight * 0.5f);
        player.texture.setTransform(transform);
    }

    void videoBegin(long window) {
        for (GlPreview view : graphics.values()) if (view.window == window) view.clip.setVisibility(View.INVISIBLE);
        if (preview != null && preview.window == window) preview.clip.setVisibility(View.INVISIBLE);
        for (Player player : players.values()) {
            if (player.window == window && player.inline && player.dialog == null && pipPlayer != player)
                player.clip.setVisibility(View.INVISIBLE);
        }
    }

    void videoPlace(long window, long id, float density, float x, float y, float width, float height,
        float left, float top, float clipWidth, float clipHeight) {
        GlPreview gl = graphics.get(key(window, Long.toUnsignedString(id)));
        if (gl != null) {
            layout(gl.clip, left, top, clipWidth, clipHeight, density);
            layout(gl.texture, x - left, y - top, width, height, density);
            gl.clip.setVisibility(View.VISIBLE);
            return;
        }
        if (preview != null && preview.window == window && preview.id == id) {
            layout(preview.clip, left, top, clipWidth, clipHeight, density);
            layout(preview.texture, x - left, y - top, width, height, density);
            preview.clip.setVisibility(View.VISIBLE);
            return;
        }
        Player player = players.get(key(window, Long.toUnsignedString(id)));
        if (player == null || !player.inline || player.dialog != null) return;
        if (pipPlayer == player) {
            player.clip.setVisibility(View.VISIBLE);
            return;
        }
        layout(player.clip, left, top, clipWidth, clipHeight, density);
        layout(player.texture, x - left, y - top, width, height, density);
        player.clip.setVisibility(View.VISIBLE);
    }

    private void gl(long window, String[] args, SystemServices.Result result) {
        String key = key(window, args[1]);
        GlPreview view = graphics.get(key);
        if ("upload".equals(args[2])) {
            if (view == null) {
                if (graphics.size() >= 8) { result.send("failed", "The GL surface limit was reached"); return; }
                view = new GlPreview(activity, main, window, Long.parseUnsignedLong(args[1]));
                graphics.put(key, view);
                content().invalidate();
            }
            view.upload(args[3], args[4], args[5], result);
        } else if ("draw".equals(args[2]) && view != null) view.draw(args[3], result);
        else if ("close".equals(args[2])) {
            if (view != null) { graphics.remove(key); view.close(); }
            result.send("ready");
        } else result.send("failed", "The GL surface is closed");
    }

    private static void layout(View child, float x, float y, float width, float height, float scale) {
        int left = Math.round(x * scale), top = Math.round(y * scale);
        int w = Math.max(1, Math.round(width * scale)), h = Math.max(1, Math.round(height * scale));
        if (child.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams old = (FrameLayout.LayoutParams)child.getLayoutParams();
            if (old.leftMargin == left && old.topMargin == top && old.width == w && old.height == h) return;
        }
        FrameLayout.LayoutParams next = new FrameLayout.LayoutParams(w, h);
        next.leftMargin = left; next.topMargin = top;
        child.setLayoutParams(next);
    }

    private void fullscreen(Player player, boolean enabled) {
        if (!player.video) throw new IllegalStateException("Expected a video player");
        if (!player.inline) return;
        if (!enabled) { if (player.dialog != null) player.dialog.dismiss(); return; }
        if (player.dialog != null) return;
        Dialog dialog = new Dialog(activity, android.R.style.Theme_Material_NoActionBar_Fullscreen);
        ((ViewGroup)player.clip.getParent()).removeView(player.clip);
        player.texture.setLayoutParams(new FrameLayout.LayoutParams(-1, -1));
        player.clip.setVisibility(View.VISIBLE);
        dialog.setContentView(player.clip);
        player.dialog = dialog;
        dialog.setOnDismissListener(ignored -> {
            player.dialog = null;
            if (!players.containsValue(player)) return;
            ((ViewGroup)player.clip.getParent()).removeView(player.clip);
            content().addView(player.clip, new FrameLayout.LayoutParams(1, 1));
            player.clip.setVisibility(View.GONE);
            content().invalidate();
        });
        dialog.show();
        dialog.getWindow().setLayout(-1, -1);
    }

    private void prepared(Player player, MediaPlayer media) {
        if (!players.containsValue(player)) return;
        try {
            player.media = media; player.ready = true;
            if (player.inline) fit(player, player.texture.getWidth(), player.texture.getHeight());
            media.setLooping(player.loop);
            media.setVolume(player.muted ? 0 : player.volume, player.muted ? 0 : player.volume);
            if (player.seek >= 0) media.seekTo(player.seek);
            if (player.play) play(player);
            publishMediaState(player);
        } catch (RuntimeException error) { player.failed = true; }
    }

    private void play(Player player) {
        player.ended = false;
        if (player.view != null) player.view.start();
        else player.media.start();
        PlaybackParams parameters = player.media.getPlaybackParams();
        if (parameters.getSpeed() != player.rate) player.media.setPlaybackParams(parameters.setSpeed(player.rate));
    }

    private void control(long window, String[] args, SystemServices.Result result) {
        Player player = players.get(key(window, args[1]));
        if (player == null || player.failed) throw new IllegalStateException("Player is unavailable");
        MediaPlayer media = player.ready ? player.media : null;
        switch (args[2]) {
            case "play": player.play = true; if (media != null) play(player); break;
            case "pause":
                player.play = false;
                if (media != null) { if (player.view == null) media.pause(); else player.view.pause(); }
                break;
            case "seek":
                player.seek = (int)Math.min(Integer.MAX_VALUE, Math.max(0, Long.parseLong(args[3])));
                player.ended = false;
                if (media != null) media.seekTo(player.seek);
                break;
            case "volume": player.volume = Math.max(0, Math.min(1, Float.parseFloat(args[3]))); break;
            case "mute": player.muted = "1".equals(args[3]); break;
            case "loop": player.loop = "1".equals(args[3]); if (media != null) media.setLooping(player.loop); break;
            case "rate":
                player.rate = Math.max(0.25f, Math.min(4, Float.parseFloat(args[3])));
                if (media != null && media.isPlaying()) media.setPlaybackParams(media.getPlaybackParams().setSpeed(player.rate));
                break;
            case "fullscreen": fullscreen(player, "1".equals(args[3])); break;
            case "pip": pictureInPicture(player, "1".equals(args[3]), result); return;
            case "media_session": mediaSession(player, args); break;
            case "subtitle_language":
                if (!subtitle(player, args[3])) { result.send("unsupported", "The requested subtitle track is unavailable"); return; }
                break;
            case "web_vtt": result.send("unsupported", "Use the FFCrate WebVTT timeline for external subtitles on Android"); return;
            default: throw new IllegalArgumentException("Unknown playback action");
        }
        if (media != null && ("volume".equals(args[2]) || "mute".equals(args[2])))
            media.setVolume(player.muted ? 0 : player.volume, player.muted ? 0 : player.volume);
        publishMediaState(player);
        result.send("ready");
    }

    private boolean subtitle(Player player, String language) {
        if (!player.video || !player.ready) return false;
        MediaPlayer.TrackInfo[] tracks = player.media.getTrackInfo();
        String approximate = language;
        try { approximate = java.util.Locale.forLanguageTag(language).getISO3Language(); }
        catch (java.util.MissingResourceException ignored) {}
        for (int index = 0; index < tracks.length; index++) {
            MediaPlayer.TrackInfo track = tracks[index];
            if (track.getTrackType() != MediaPlayer.TrackInfo.MEDIA_TRACK_TYPE_SUBTITLE) continue;
            if (language.equalsIgnoreCase(track.getLanguage()) || approximate.equalsIgnoreCase(track.getLanguage())) {
                if (player.view == null) return false; // VideoView supplies the subtitle rendering widget.
                player.media.selectTrack(index); return true;
            }
            if (language.isEmpty() && player.media.getSelectedTrack(track.getTrackType()) == index) player.media.deselectTrack(index);
        }
        return language.isEmpty();
    }

    private void pictureInPicture(Player player, boolean enabled, SystemServices.Result result) {
        if (!enabled) {
            if (activity.isInPictureInPictureMode()) result.send("unsupported", "Use the system PiP controls to return to the app");
            else result.send("ready");
            return;
        }
        if (!player.inline || !player.ready || player.dialog != null || !activity.getPackageManager()
            .hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            result.send("unsupported", "Picture in picture requires a ready inline video and platform support"); return;
        }
        android.graphics.Rect bounds = new android.graphics.Rect();
        if (!player.clip.getGlobalVisibleRect(bounds)) { result.send("failed", "The inline video is not visible"); return; }
        android.app.PictureInPictureParams parameters = new android.app.PictureInPictureParams.Builder()
            .setSourceRectHint(bounds).build();
        pipPlayer = player;
        if (!activity.enterPictureInPictureMode(parameters)) { pipPlayer = null; result.send("failed", "Android declined picture in picture"); }
        else result.send("ready");
    }

    void pictureInPictureChanged(boolean enabled) {
        Player player = pipPlayer;
        if (player == null) return;
        if (enabled) {
            player.clip.setLayoutParams(new FrameLayout.LayoutParams(-1, -1));
            player.texture.setLayoutParams(new FrameLayout.LayoutParams(-1, -1));
            player.clip.setBackgroundColor(android.graphics.Color.BLACK);
            player.clip.bringToFront();
        } else {
            pipPlayer = null;
            player.clip.setBackgroundColor(android.graphics.Color.TRANSPARENT);
            content().invalidate();
        }
    }

    private void mediaSession(Player player, String[] args) {
        if (!"1".equals(args[3])) { if (mediaOwner == player) clearMediaSession(); return; }
        clearMediaSession();
        mediaOwner = player;
        session = new android.media.session.MediaSession(activity, "FFCrate playback");
        session.setMetadata(new android.media.MediaMetadata.Builder()
            .putString(android.media.MediaMetadata.METADATA_KEY_TITLE, args[4])
            .putString(android.media.MediaMetadata.METADATA_KEY_ARTIST, args[5])
            .putString(android.media.MediaMetadata.METADATA_KEY_ALBUM, args[6]).build());
        session.setCallback(new android.media.session.MediaSession.Callback() {
            @Override public void onPlay() { if (mediaOwner == player && player.ready) { player.play = true; play(player); publishMediaState(player); } }
            @Override public void onPause() { if (mediaOwner == player && player.ready) { player.play = false; player.media.pause(); publishMediaState(player); } }
            @Override public void onStop() { onPause(); }
            @Override public void onSeekTo(long ms) { if (mediaOwner == player && player.ready) {
                player.media.seekTo((int)Math.min(Integer.MAX_VALUE, Math.max(0, ms))); publishMediaState(player);
            } }
        }, main);
        publishMediaState(player);
        session.setActive(true);
    }

    private void publishMediaState(Player player) {
        if (mediaOwner != player || session == null) return;
        boolean playing = player.ready && player.media.isPlaying();
        session.setPlaybackState(new android.media.session.PlaybackState.Builder()
            .setActions(android.media.session.PlaybackState.ACTION_PLAY | android.media.session.PlaybackState.ACTION_PAUSE
                | android.media.session.PlaybackState.ACTION_PLAY_PAUSE | android.media.session.PlaybackState.ACTION_SEEK_TO
                | android.media.session.PlaybackState.ACTION_STOP)
            .setState(playing ? android.media.session.PlaybackState.STATE_PLAYING : android.media.session.PlaybackState.STATE_PAUSED,
                player.ready ? player.media.getCurrentPosition() : 0, playing ? player.rate : 0).build());
    }

    private void clearMediaSession() {
        if (session != null) { session.setActive(false); session.release(); }
        session = null; mediaOwner = null;
    }

    private void status(long window, String id, SystemServices.Result result) {
        Player player = players.get(key(window, id));
        if (player == null) { result.send("failed", "Player is closed"); return; }
        if (player.failed) { result.send("ready", "failed", "0", "", ""); return; }
        if (!player.ready) { result.send("ready", "loading", "0", "", ""); return; }
        MediaPlayer media = player.media;
        int duration = media.getDuration();
        String phase = player.ended ? "ended" : media.isPlaying() ? "playing" : "paused";
        result.send("ready", phase, Integer.toString(Math.max(0, media.getCurrentPosition())),
            duration < 0 ? "" : Integer.toString(duration), "");
    }

    private void closePlayer(String key) {
        Player player = players.remove(key);
        if (player == null) return;
        if (mediaOwner == player) clearMediaSession();
        if (pipPlayer == player) pipPlayer = null;
        if (player.clip != null && player.clip.getParent() instanceof ViewGroup)
            ((ViewGroup)player.clip.getParent()).removeView(player.clip);
        if (player.view != null) player.view.stopPlayback();
        else if (player.media != null) player.media.release();
        if (player.dialog != null) player.dialog.dismiss();
    }

    private static final class Capture {
        final long window;
        final File file;
        final Uri grant;
        final String mime;
        final SystemServices.Result result;
        boolean cancelled;
        Capture(long window, File file, Uri grant, String mime, SystemServices.Result result) {
            this.window = window; this.file = file; this.grant = grant; this.mime = mime; this.result = result;
        }
    }

    private void camera(long window, String[] args, SystemServices.Result result) throws IOException, android.hardware.camera2.CameraAccessException {
        if ("inline".equals(args[1])) {
            closePreview();
            preview = new CameraPreview(activity, main, window, Long.parseUnsignedLong(args[3]), "front".equals(args[2]), result);
            content().invalidate();
            return;
        }
        if ("close_inline".equals(args[1])) {
            if (preview != null && preview.window == window && preview.id == Long.parseUnsignedLong(args[3])) closePreview();
            result.send("ready"); return;
        }
        if ("close".equals(args[1])) {
            cancelCapture(window);
            result.send("ready");
            return;
        }
        boolean video = "video".equals(args[1]);
        if (!video && !"photo".equals(args[1])) { result.send("unsupported", "The Android capture app provides photo and video capture"); return; }
        if (capture != null) throw new IllegalStateException("A camera capture is already active");
        File file = File.createTempFile("ffcrate-camera-", video ? ".mp4" : ".jpg", activity.getCacheDir());
        String mime = video ? "video/mp4" : "image/jpeg";
        Uri uri = ShareFiles.grant(activity, file, mime, true);
        Intent intent = new Intent(video ? MediaStore.ACTION_VIDEO_CAPTURE : MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        intent.setClipData(ClipData.newRawUri("Capture", uri));
        capture = new Capture(window, file, uri, mime, result);
        try { activity.startActivityForResult(intent, SystemServices.CAMERA_RESULT); }
        catch (RuntimeException error) {
            capture = null;
            ShareFiles.revoke(activity, uri);
            file.delete();
            throw error;
        }
    }

    private void closePreview() { if (preview != null) preview.close(); preview = null; }

    private void scan(long window, String[] arguments, SystemServices.Result result) {
        long id = Long.parseUnsignedLong(arguments[1]);
        CameraPreview active = preview;
        if (active == null || active.window != window || active.id != id || !active.texture.isAvailable() || !active.texture.isShown()) {
            result.send("failed", "This camera preview is inactive"); return;
        }
        if (scanning) { result.send("failed", "Barcode recognition is already running"); return; }
        int sourceWidth = active.texture.getWidth(), sourceHeight = active.texture.getHeight();
        if (sourceWidth < 24 || sourceHeight < 24) { result.send("failed", "The camera frame is too small"); return; }
        float factor = Math.min(1, 960f / Math.max(sourceWidth, sourceHeight));
        int width = Math.max(24, Math.round(sourceWidth * factor)), height = Math.max(24, Math.round(sourceHeight * factor));
        Bitmap frame = active.texture.getBitmap(width, height);
        if (frame == null) { result.send("failed", "No camera frame is available"); return; }
        String formats = String.join(",", java.util.Arrays.copyOfRange(arguments, 2, arguments.length));
        scanning = true;
        files.execute(() -> {
            String[] answer;
            try {
                int[] pixels = new int[width * height]; byte[] luma = new byte[pixels.length];
                frame.getPixels(pixels, 0, width, 0, 0, width, height);
                for (int i = 0; i < pixels.length; i++) {
                    int color = pixels[i];
                    luma[i] = (byte)((77 * (color >> 16 & 255) + 150 * (color >> 8 & 255) + 29 * (color & 255)) >> 8);
                }
                String packet = activity.scanBarcode(luma, width, height, formats);
                answer = packet == null ? new String[] {"failed", "The camera frame could not be decoded"} : SystemPacket.read(packet);
            } catch (RuntimeException error) { answer = new String[] {"failed", SystemServices.message(error)}; }
            finally { frame.recycle(); }
            String[] reply = answer;
            main.post(() -> {
                scanning = false;
                if (!disposed && preview == active) result.send(reply[0], java.util.Arrays.copyOfRange(reply, 1, reply.length));
                else result.send("cancelled", "Camera preview closed");
            });
        });
    }

    boolean cameraResult(int code) {
        Capture pending = capture;
        capture = null;
        if (pending == null || pending.cancelled) return true;
        ShareFiles.revoke(activity, pending.grant);
        if (code != Activity.RESULT_OK) { pending.file.delete(); pending.result.send("cancelled", "Capture cancelled"); }
        else if (pending.file.length() == 0) { pending.file.delete(); pending.result.send("failed", "Camera returned no file"); }
        else pending.result.send("ready", pending.file.getAbsolutePath(), pending.mime);
        return true;
    }

    private void cancelCapture(long window) {
        Capture pending = capture;
        if (pending == null || pending.window != window || pending.cancelled) return;
        pending.cancelled = true;
        ShareFiles.revoke(activity, pending.grant);
        pending.file.delete();
        pending.result.send("cancelled", "Capture cancelled");
        // Keep the result slot until Android reports that the capture activity exited.
        activity.finishActivity(SystemServices.CAMERA_RESULT);
    }

    private static final class Recorder {
        final long window;
        final MediaRecorder media;
        final File file;
        Recorder(long window, MediaRecorder media, File file) { this.window = window; this.media = media; this.file = file; }
    }

    private static final class PendingAudio {
        final long window;
        final String id;
        final SystemServices.Result result;
        boolean cancelled;
        PendingAudio(long window, String id, SystemServices.Result result) { this.window = window; this.id = id; this.result = result; }

        void cancel() {
            if (cancelled) return;
            cancelled = true;
            result.send("cancelled", "Recording cancelled");
        }
    }

    private void record(long window, String[] args, SystemServices.Result result) throws IOException {
        String key = key(window, args[1]);
        if ("start".equals(args[2])) {
            if (recorders.containsKey(key) || pendingAudio != null) throw new IllegalStateException("Audio recording is already being prepared");
            if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                pendingAudio = new PendingAudio(window, key, result);
                try {
                    activity.requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, SystemServices.AUDIO_PERMISSION);
                } catch (RuntimeException error) {
                    pendingAudio = null;
                    throw error;
                }
            } else startAudio(window, key, result);
            return;
        }
        if (!"stop".equals(args[2]) && !"cancel".equals(args[2])) throw new IllegalArgumentException("Unknown recording action");
        boolean keep = "stop".equals(args[2]);
        if (!keep && pendingAudio != null && pendingAudio.id.equals(key)) {
            pendingAudio.cancel();
            result.send("ready");
            return;
        }
        Recorder recorder = recorders.remove(key);
        if (recorder == null) throw new IllegalStateException("Recorder is inactive");
        try { recorder.media.stop(); }
        catch (RuntimeException error) { recorder.file.delete(); if (keep) throw error; }
        finally { recorder.media.release(); }
        if (keep) result.send("ready", recorder.file.getAbsolutePath(), "audio/mp4");
        else { recorder.file.delete(); result.send("ready"); }
    }

    private void startAudio(long window, String id, SystemServices.Result result) throws IOException {
        File file = File.createTempFile("ffcrate-audio-", ".m4a", activity.getCacheDir());
        MediaRecorder media = Build.VERSION.SDK_INT >= 31 ? new MediaRecorder(activity) : new MediaRecorder();
        try {
            media.setAudioSource(MediaRecorder.AudioSource.MIC);
            media.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
            media.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
            media.setMaxFileSize(96L * 1024 * 1024);
            media.setOutputFile(file.getAbsolutePath());
            media.prepare();
            media.start();
            recorders.put(id, new Recorder(window, media, file));
            result.send("ready", "recording");
        } catch (IOException | RuntimeException error) { media.release(); file.delete(); throw error; }
    }

    void audioPermission() {
        PendingAudio pending = pendingAudio;
        pendingAudio = null;
        if (pending == null || pending.cancelled) return;
        if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            pending.result.send("denied", "Microphone permission was denied");
            return;
        }
        try { startAudio(pending.window, pending.id, pending.result); }
        catch (Exception error) { pending.result.send("failed", SystemServices.message(error)); }
    }

    private String[] thumbnail(String[] args) throws IOException {
        Uri uri = source(args[1]);
        long micros = Math.multiplyExact(Math.max(0, Long.parseLong(args[2])), 1000L);
        int width = Math.max(1, Math.min(4096, Integer.parseInt(args[3])));
        int height = Math.max(1, Math.min(4096, Integer.parseInt(args[4])));
        MediaMetadataRetriever metadata = new MediaMetadataRetriever();
        Bitmap bitmap;
        try {
            if ("https".equals(uri.getScheme())) metadata.setDataSource(uri.toString(), new HashMap<String, String>());
            else metadata.setDataSource(activity, uri);
            if (Build.VERSION.SDK_INT >= 27) {
                int w = integer(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH), width);
                int h = integer(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT), height);
                int rotate = integer(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION), 0);
                if (rotate % 180 != 0) { int original = w; w = h; h = original; }
                double scale = Math.min(1, Math.min(width / (double)Math.max(1, w), height / (double)Math.max(1, h)));
                bitmap = metadata.getScaledFrameAtTime(micros, MediaMetadataRetriever.OPTION_CLOSEST,
                    Math.max(1, (int)Math.round(w * scale)), Math.max(1, (int)Math.round(h * scale)));
            } else bitmap = metadata.getFrameAtTime(micros, MediaMetadataRetriever.OPTION_CLOSEST);
        } finally { metadata.release(); }
        if (bitmap == null) throw new IOException("No video frame is available at this time");
        try { return saveImage(bitmap); } finally { bitmap.recycle(); }
    }

    private String[] image(String[] args) throws IOException {
        Uri uri = source(args[1]);
        if ("https".equals(uri.getScheme())) throw new IOException("Materialize a remote image to a local file first");
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        try (InputStream input = activity.getContentResolver().openInputStream(uri)) {
            BitmapFactory.decodeStream(input, null, options);
        }
        if (options.outWidth <= 0 || options.outHeight <= 0 || (long)options.outWidth * options.outHeight > 16_777_216L)
            throw new IOException("Image exceeds its pixel limit or is corrupt");
        Bitmap original;
        try (InputStream input = activity.getContentResolver().openInputStream(uri)) { original = BitmapFactory.decodeStream(input); }
        if (original == null) throw new IOException("Image is corrupt");
        Bitmap transformed = original, scaled = original;
        try {
            int left = integer(args[6], 0), top = integer(args[7], 0);
            int width = integer(args[8], original.getWidth()), height = integer(args[9], original.getHeight());
            if (left < 0 || top < 0 || width < 1 || height < 1 || (long)left + width > original.getWidth()
                || (long)top + height > original.getHeight()) throw new IOException("Crop is outside the image");
            int rotation = integer(args[2], 0);
            if (rotation < 0 || rotation > 270 || rotation % 90 != 0) throw new IOException("Invalid image rotation");
            Matrix matrix = new Matrix();
            matrix.setRotate(rotation);
            matrix.postScale(args[3].contains("x") ? -1 : 1, args[3].contains("y") ? -1 : 1);
            transformed = Bitmap.createBitmap(original, left, top, width, height, matrix, true);
            double scale = Math.min(1, Math.min(Integer.parseInt(args[4]) / (double)transformed.getWidth(),
                Integer.parseInt(args[5]) / (double)transformed.getHeight()));
            if (!(scale > 0)) throw new IOException("Invalid output dimensions");
            scaled = Bitmap.createScaledBitmap(transformed, Math.max(1, (int)Math.round(transformed.getWidth() * scale)),
                Math.max(1, (int)Math.round(transformed.getHeight() * scale)), true);
            return saveImage(scaled);
        } finally {
            if (scaled != original && scaled != transformed) scaled.recycle();
            if (transformed != original) transformed.recycle();
            original.recycle();
        }
    }

    private String[] saveImage(Bitmap image) throws IOException {
        File destination = File.createTempFile("ffcrate-image-", ".png", activity.getCacheDir());
        try (FileOutputStream stream = new FileOutputStream(destination)) {
            if (!image.compress(Bitmap.CompressFormat.PNG, 100, stream)) throw new IOException("PNG encoding failed");
        } catch (IOException error) { destination.delete(); throw error; }
        return new String[]{destination.getAbsolutePath(), "image/png"};
    }

    private static int integer(String value, int fallback) {
        return value == null || value.isEmpty() ? fallback : Integer.parseInt(value);
    }

    void close(long window) {
        for (String id : new ArrayList<>(graphics.keySet()))
            if (graphics.get(id).window == window) graphics.remove(id).close();
        if (preview != null && preview.window == window) closePreview();
        for (String id : new ArrayList<>(players.keySet())) if (players.get(id).window == window) closePlayer(id);
        recorders.entrySet().removeIf(entry -> {
            Recorder recorder = entry.getValue();
            if (recorder.window != window) return false;
            recorder.media.release(); recorder.file.delete(); return true;
        });
        if (pendingAudio != null && pendingAudio.window == window) pendingAudio.cancel();
        cancelCapture(window);
    }

    void dispose() {
        for (GlPreview view : graphics.values()) view.close();
        graphics.clear();
        closePreview();
        disposed = true;
        for (String id : new ArrayList<>(players.keySet())) closePlayer(id);
        for (Recorder recorder : recorders.values()) {
            recorder.media.release(); recorder.file.delete();
        }
        recorders.clear();
        pendingAudio = null;
        if (capture != null) { ShareFiles.revoke(activity, capture.grant); capture.file.delete(); capture = null; }
        files.shutdownNow();
    }
}
