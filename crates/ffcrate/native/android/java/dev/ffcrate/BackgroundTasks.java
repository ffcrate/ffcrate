package dev.ffcrate;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.os.Handler;
import android.os.Looper;
import android.os.PersistableBundle;
import java.io.DataInputStream;
import java.io.File;
import java.io.IOException;
import java.util.HashMap;
import java.util.Iterator;
import java.util.Map;
import java.util.concurrent.atomic.AtomicLong;

public final class BackgroundTasks extends JobService {
    private static final String TASK = "ffcrate.task";
    private static final AtomicLong tickets = new AtomicLong(1);
    private static final Map<Long, Job> running = new HashMap<>();

    private static native void initialize(String assets, String cache);
    private static native boolean start(String name, long ticket);
    private static native void cancel(long ticket);

    static void schedule(DataInputStream input) throws IOException {
        int operation = input.readUnsignedByte();
        String identifier = HostServices.string(input);
        Context context = HostServices.context();
        if (context == null) throw new IOException("The Android app host is unavailable");
        JobScheduler schedule = context.getSystemService(JobScheduler.class);
        int id = identifier.hashCode() & Integer.MAX_VALUE;
        JobInfo existing = schedule.getPendingJob(id);
        if (existing != null && !identifier.equals(existing.getExtras().getString(TASK)))
            throw new IOException("Android job identifier collision");
        if (operation == 1) {
            schedule.cancel(id);
            return;
        }
        PersistableBundle arguments = new PersistableBundle();
        arguments.putString(TASK, identifier);
        long delay = input.readLong();
        long repeat = input.readLong();
        int network = input.readUnsignedByte();
        int flags = input.readUnsignedByte();
        JobInfo.Builder job = new JobInfo.Builder(id, new ComponentName(context, BackgroundTasks.class))
            .setRequiredNetworkType(network == 2 ? JobInfo.NETWORK_TYPE_UNMETERED :
                network == 1 ? JobInfo.NETWORK_TYPE_ANY : JobInfo.NETWORK_TYPE_NONE)
            .setRequiresCharging((flags & 1) != 0).setRequiresDeviceIdle((flags & 2) != 0)
            .setExtras(arguments);
        if (repeat > 0) job.setPeriodic(repeat);
        else job.setMinimumLatency(delay);
        if (schedule.schedule(job.build()) != JobScheduler.RESULT_SUCCESS) throw new IOException("Android rejected the background job");
    }

    @Override public void onCreate() {
        super.onCreate();
        HostServices.attach(this);
        try {
            ApplicationInfo app = getPackageManager().getApplicationInfo(getPackageName(), PackageManager.GET_META_DATA);
            String library = app.metaData == null ? "ffcrate_mobile_storybook"
                : app.metaData.getString("dev.ffcrate.nativeLibrary", "ffcrate_mobile_storybook");
            System.loadLibrary(library);
            initialize(new File(getFilesDir(), "assets").getAbsolutePath(), getCacheDir().getAbsolutePath());
        } catch (PackageManager.NameNotFoundException error) {
            throw new IllegalStateException("Cannot load the FFCrate job host", error);
        }
    }

    @Override public boolean onStartJob(JobParameters parameters) {
        String name = parameters.getExtras().getString(TASK);
        if (name == null) return false;
        long ticket = tickets.getAndIncrement();
        running.put(ticket, new Job(this, parameters));
        if (start(name, ticket)) return true;
        running.remove(ticket);
        return false;
    }

    @Override public boolean onStopJob(JobParameters parameters) {
        Iterator<Map.Entry<Long, Job>> entries = running.entrySet().iterator();
        while (entries.hasNext()) {
            Map.Entry<Long, Job> entry = entries.next();
            if (entry.getValue().parameters.getJobId() != parameters.getJobId()) continue;
            cancel(entry.getKey());
            entries.remove();
        }
        return true;
    }

    static void complete(long ticket, boolean success) {
        new Handler(Looper.getMainLooper()).post(() -> {
            Job job = running.remove(ticket);
            if (job != null) job.service.jobFinished(job.parameters, !success);
        });
    }

    private static final class Job {
        final BackgroundTasks service;
        final JobParameters parameters;
        Job(BackgroundTasks service, JobParameters parameters) { this.service = service; this.parameters = parameters; }
    }
}
