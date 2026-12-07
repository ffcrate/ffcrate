package dev.ffcrate;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.os.Build;
import android.widget.Toast;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.math.BigInteger;
import java.security.KeyFactory;
import java.security.MessageDigest;
import java.security.Signature;
import java.security.spec.RSAPublicKeySpec;

public final class PackageUpdates extends BroadcastReceiver {
    static void call(DataInputStream input, DataOutputStream output) throws Exception {
        switch (input.readUnsignedByte()) {
            case 0: {
                BigInteger modulus = new BigInteger(1, HostServices.bytes(input));
                Signature verifier = Signature.getInstance("SHA256withRSA");
                verifier.initVerify(KeyFactory.getInstance("RSA").generatePublic(
                    new RSAPublicKeySpec(modulus, BigInteger.valueOf(65537))));
                verifier.update(HostServices.bytes(input));
                output.writeBoolean(verifier.verify(HostServices.bytes(input)));
                break;
            }
            case 1: {
                MessageDigest digest = MessageDigest.getInstance("SHA-256");
                int fd = input.readInt();
                try (InputStream apk = new FileInputStream("/proc/self/fd/" + fd)) {
                    byte[] block = new byte[64 * 1024];
                    for (int n; (n = apk.read(block)) != -1; ) digest.update(block, 0, n);
                }
                output.write(digest.digest());
                break;
            }
            case 2:
                install(new File(HostServices.string(input)));
                break;
            default: throw new IOException("Unknown package update operation");
        }
    }

    private static void install(File apk) throws IOException {
        Context context = HostServices.context();
        if (context == null || !context.getPackageManager().canRequestPackageInstalls())
            throw new IOException("Android has not enabled package installation for this app");
        PackageInstaller installer = context.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams options = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        options.setAppPackageName(context.getPackageName());
        options.setSize(apk.length());
        if (Build.VERSION.SDK_INT >= 31) options.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
        int id = installer.createSession(options);
        boolean committed = false;
        try (PackageInstaller.Session session = installer.openSession(id);
             InputStream source = new FileInputStream(apk);
             OutputStream target = session.openWrite("base.apk", 0, apk.length())) {
            byte[] block = new byte[64 * 1024];
            for (int n; (n = source.read(block)) != -1; ) target.write(block, 0, n);
            session.fsync(target);
            target.close();
            Intent result = new Intent(context, PackageUpdates.class);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 31) flags |= PendingIntent.FLAG_MUTABLE;
            session.commit(PendingIntent.getBroadcast(context, id, result, flags).getIntentSender());
            committed = true;
        } finally {
            if (!committed) installer.abandonSession(id);
        }
    }

    @Override public void onReceive(Context context, Intent intent) {
        int result = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (result == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent confirmation = intent.getParcelableExtra(Intent.EXTRA_INTENT);
            if (confirmation != null) context.startActivity(confirmation.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } else if (result != PackageInstaller.STATUS_SUCCESS) {
            Toast.makeText(context, "Android could not install the update", Toast.LENGTH_SHORT).show();
        }
    }
}
