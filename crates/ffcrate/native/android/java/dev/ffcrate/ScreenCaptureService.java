package dev.ffcrate;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;

/** Keeps the user-approved projection alive and visibly active while frames are being captured. */
public final class ScreenCaptureService extends Service {
    interface Client {
        void foreground();
        void stopped(String reason);
    }

    private static final String CHANNEL = "ffcrate-screen-capture";
    private static final int NOTICE = 0x46464353;
    private static Client owner;
    private Client running;

    static void start(Context context, Client client) {
        if (owner != null) throw new IllegalStateException("A screen capture is already active");
        owner = client;
        Intent service = new Intent(context, ScreenCaptureService.class);
        try {
            if (Build.VERSION.SDK_INT >= 26) context.startForegroundService(service);
            else context.startService(service);
        } catch (RuntimeException error) { owner = null; throw error; }
    }

    static void stop(Context context, Client client) {
        if (owner != client) return;
        owner = null;
        context.stopService(new Intent(context, ScreenCaptureService.class));
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        Client requested = owner;
        try {
            Notification.Builder notice;
            if (Build.VERSION.SDK_INT >= 26) {
                getSystemService(NotificationManager.class).createNotificationChannel(
                    new NotificationChannel(CHANNEL, "Screen capture", NotificationManager.IMPORTANCE_LOW));
                notice = new Notification.Builder(this, CHANNEL);
            } else notice = new Notification.Builder(this);
            Notification notification = notice.setContentTitle("Screen capture is active")
                .setSmallIcon(android.R.drawable.ic_menu_camera).setOngoing(true).build();
            if (Build.VERSION.SDK_INT >= 29)
                startForeground(NOTICE, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            else startForeground(NOTICE, notification);
            if (requested == null) stopSelf(startId);
            else if (running != requested) { running = requested; running.foreground(); }
        } catch (RuntimeException error) {
            if (owner == requested) owner = null;
            if (requested != null) requested.stopped(SystemServices.message(error));
            stopSelf(startId);
        }
        return START_NOT_STICKY;
    }

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public void onDestroy() {
        if (running != null && owner == running) {
            owner = null;
            running.stopped("The screen capture service stopped");
        }
        super.onDestroy();
    }
}
