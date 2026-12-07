package dev.ffcrate;

import android.app.Activity;
import android.app.KeyguardManager;
import android.content.Context;
import android.content.Intent;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.Looper;
import android.util.SparseArray;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.lang.ref.WeakReference;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import javax.crypto.Cipher;

final class LocalAuthentication {
    private static final int FIRST_CREDENTIAL_REQUEST = 0x6000;
    private static final int LAST_CREDENTIAL_REQUEST = 0x6fff;
    // Main-thread state. Retain the request code until Android returns its result.
    private static final SparseArray<Prompt> credentialRequests = new SparseArray<>();
    private static int nextCredentialRequest = FIRST_CREDENTIAL_REQUEST;
    private static final AtomicReference<Prompt> pending = new AtomicReference<>();
    private static volatile WeakReference<Activity> activity = new WeakReference<>(null);

    private static final class Prompt {
        final WeakReference<Activity> owner;
        final CompletableFuture<Integer> answer = new CompletableFuture<>();
        final CancellationSignal cancellation = new CancellationSignal();

        Prompt(Activity owner) { this.owner = new WeakReference<>(owner); }
    }

    static void attach(Activity owner) { activity = new WeakReference<>(owner); }

    static void detach(Activity owner) {
        if (activity.get() != owner) return;
        Prompt prompt = pending.get();
        if (prompt != null && prompt.owner.get() == owner) {
            prompt.answer.complete(4);
            prompt.cancellation.cancel();
        }
        activity = new WeakReference<>(null);
    }

    static boolean onResult(Activity owner, int request, int result) {
        if (request < FIRST_CREDENTIAL_REQUEST || request > LAST_CREDENTIAL_REQUEST) return false;
        Prompt prompt = credentialRequests.get(request);
        credentialRequests.remove(request);
        if (prompt != null) {
            boolean authenticated = prompt.owner.get() == owner && result == Activity.RESULT_OK;
            prompt.answer.complete(authenticated ? 0 : 4);
        }
        return true;
    }

    static void call(DataInputStream input, DataOutputStream output) throws IOException {
        int operation = input.readUnsignedByte();
        boolean biometric = input.readUnsignedByte() == 1;
        if (operation == 0) {
            int result = availability(biometric);
            output.writeByte(result == 3 ? 0 : result);
            output.writeBoolean(result == 3);
        } else {
            output.writeByte(prompt(HostServices.string(input), biometric, null));
        }
    }

    // 0 device credential, 1 unsupported, 2 not enrolled, 3 biometric available.
    private static int availability(boolean biometricOnly) {
        Context context = HostServices.context();
        if (context == null) return 1;
        if (Build.VERSION.SDK_INT >= 29) {
            BiometricManager manager = context.getSystemService(BiometricManager.class);
            if (manager != null) {
                int status = Build.VERSION.SDK_INT >= 30
                    ? manager.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG)
                    : manager.canAuthenticate();
                if (status == BiometricManager.BIOMETRIC_SUCCESS) return 3;
                if (biometricOnly) return status == BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED ? 2 : 1;
            }
        } else if (Build.VERSION.SDK_INT == 28) {
            android.hardware.fingerprint.FingerprintManager fingerprint =
                context.getSystemService(android.hardware.fingerprint.FingerprintManager.class);
            if (fingerprint != null && fingerprint.isHardwareDetected()) {
                if (fingerprint.hasEnrolledFingerprints()) return 3;
                if (biometricOnly) return 2;
            }
        }
        if (biometricOnly) return 1;
        KeyguardManager credentials = context.getSystemService(KeyguardManager.class);
        return credentials != null && credentials.isDeviceSecure() ? 0 : 2;
    }

    static int prompt(String reason, boolean biometricOnly, Cipher cipher) {
        if (Looper.myLooper() == Looper.getMainLooper()) return 6;
        Activity owner = activity.get();
        int available = availability(biometricOnly);
        if (available == 1 || available == 2) return available;
        if (owner == null || owner.isFinishing()) return 1;
        Prompt prompt = new Prompt(owner);
        if (!pending.compareAndSet(null, prompt)) return 6;
        owner.runOnUiThread(() -> {
            if (prompt.answer.isDone()) return;
            if (activity.get() != owner || owner.isFinishing()) {
                prompt.answer.complete(4);
                return;
            }
            try {
                if (Build.VERSION.SDK_INT >= 30 || (Build.VERSION.SDK_INT >= 28 && biometricOnly)) {
                    showBiometric(owner, prompt, reason, biometricOnly, cipher);
                } else {
                    KeyguardManager credentials = owner.getSystemService(KeyguardManager.class);
                    Intent screen = credentials.createConfirmDeviceCredentialIntent(reason, null);
                    if (screen == null) prompt.answer.complete(2);
                    else showCredentialScreen(owner, prompt, screen);
                }
            } catch (RuntimeException error) {
                prompt.answer.complete(5);
            }
        });
        try {
            return prompt.answer.get(120, TimeUnit.SECONDS);
        } catch (Exception expired) {
            prompt.answer.complete(4);
            prompt.cancellation.cancel();
            return 4;
        } finally {
            pending.compareAndSet(prompt, null);
        }
    }

    private static void showCredentialScreen(Activity owner, Prompt prompt, Intent screen) {
        int first = nextCredentialRequest;
        do {
            int request = nextCredentialRequest;
            nextCredentialRequest = request == LAST_CREDENTIAL_REQUEST ? FIRST_CREDENTIAL_REQUEST : request + 1;
            if (credentialRequests.get(request) != null) continue;
            credentialRequests.put(request, prompt);
            try {
                owner.startActivityForResult(screen, request);
            } catch (RuntimeException error) {
                credentialRequests.remove(request);
                throw error;
            }
            return;
        } while (nextCredentialRequest != first);
        prompt.answer.complete(6);
    }

    private static void showBiometric(Activity owner, Prompt prompt, String reason, boolean biometricOnly, Cipher cipher) {
        BiometricPrompt.Builder builder = new BiometricPrompt.Builder(owner).setTitle(reason);
        if (Build.VERSION.SDK_INT >= 30) builder.setAllowedAuthenticators(
            biometricOnly ? BiometricManager.Authenticators.BIOMETRIC_STRONG
                : BiometricManager.Authenticators.BIOMETRIC_STRONG | BiometricManager.Authenticators.DEVICE_CREDENTIAL);
        if (biometricOnly) builder.setNegativeButton("Cancel", owner.getMainExecutor(), (dialog, item) -> prompt.answer.complete(4));
        BiometricPrompt.AuthenticationCallback callback = new BiometricPrompt.AuthenticationCallback() {
            @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) { prompt.answer.complete(0); }
            @Override public void onAuthenticationError(int code, CharSequence message) {
                int status;
                switch (code) {
                    case 7: case 9: status = 3; break;
                    case 5: case 10: case 13: status = 4; break;
                    case 11: case 14: status = 2; break;
                    case 1: case 12: status = 1; break;
                    default: status = 5; break;
                }
                prompt.answer.complete(status);
            }
        };
        if (cipher == null) builder.build().authenticate(prompt.cancellation, owner.getMainExecutor(), callback);
        else builder.build().authenticate(new BiometricPrompt.CryptoObject(cipher), prompt.cancellation, owner.getMainExecutor(), callback);
    }
}
