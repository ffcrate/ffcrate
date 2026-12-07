package dev.ffcrate;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

final class SecretStore {
    private static final Set<String> ACTIVE = ConcurrentHashMap.newKeySet();

    static void call(DataInputStream input, DataOutputStream output) throws Exception {
        int operation = input.readUnsignedByte(), protection = input.readUnsignedByte();
        String service = HostServices.string(input), key = HostServices.string(input);
        Context context = HostServices.context();
        if (context == null || (protection == 2 && Build.VERSION.SDK_INT < 28)) {
            output.writeByte(1);
            return;
        }
        byte[] identity = (service + "\0" + key).getBytes(StandardCharsets.UTF_8);
        String slot = Base64.encodeToString(MessageDigest.getInstance("SHA-256").digest(identity),
            Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
        if (!ACTIVE.add(slot)) {
            allowed(output, 6);
            return;
        }
        try {
            access(context, input, output, operation, protection, identity, slot);
        } finally {
            ACTIVE.remove(slot);
        }
    }

    private static void access(Context context, DataInputStream input, DataOutputStream output,
        int operation, int protection, byte[] identity, String slot) throws Exception {
        SharedPreferences contents = context.getSharedPreferences("ffcrate-secure-store", Context.MODE_PRIVATE);
        String alias = "ffcrate/" + slot;
        KeyStore keys = KeyStore.getInstance("AndroidKeyStore");
        keys.load(null);
        String secret = contents.getString(slot, null);
        if (operation == 2) {
            if (!contents.edit().remove(slot).commit()) throw new java.io.IOException("Could not remove encrypted secret");
            keys.deleteEntry(alias);
            output.writeByte(0);
            output.writeBoolean(secret != null);
            return;
        }
        if (operation == 1 && secret == null) {
            output.writeByte(0);
            output.writeBoolean(false);
            return;
        }
        byte[] plaintext = operation == 0 ? HostServices.bytes(input) : null;
        try {
            String reason = operation == 1 ? HostServices.string(input) : "Save protected FFCrate content";
            if (reason.trim().isEmpty()) reason = "Open protected FFCrate content";
            if (protection == 1 && !allowed(output, LocalAuthentication.prompt(reason, false, null))) return;
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            SecretKey material = operation == 0 ? createKey(keys, alias, protection) : (SecretKey)keys.getKey(alias, null);
            if (material == null) throw new java.io.IOException("The secret's Android Keystore key is unavailable");
            byte[] encrypted = operation == 1 ? Base64.decode(secret, Base64.NO_WRAP) : null;
            if (operation == 0) cipher.init(Cipher.ENCRYPT_MODE, material);
            else {
                if (encrypted.length < 29 || encrypted[0] != 1) throw new java.io.IOException("Invalid encrypted secret");
                cipher.init(Cipher.DECRYPT_MODE, material, new GCMParameterSpec(128, encrypted, 1, 12));
            }
            if (protection == 2 && !allowed(output, LocalAuthentication.prompt(reason, true, cipher))) return;
            cipher.updateAAD(identity);
            if (operation == 0) {
                byte[] ciphertext = cipher.doFinal(plaintext), nonce = cipher.getIV();
                if (nonce.length != 12) throw new java.io.IOException("Unexpected GCM nonce length");
                byte[] encoded = new byte[13 + ciphertext.length];
                encoded[0] = 1;
                System.arraycopy(nonce, 0, encoded, 1, 12);
                System.arraycopy(ciphertext, 0, encoded, 13, ciphertext.length);
                if (!contents.edit().putString(slot, Base64.encodeToString(encoded, Base64.NO_WRAP)).commit())
                    throw new java.io.IOException("Could not save encrypted secret");
                output.writeByte(0);
            } else {
                byte[] value = cipher.doFinal(encrypted, 13, encrypted.length - 13);
                try {
                    output.writeByte(0);
                    output.writeBoolean(true);
                    HostServices.bytes(output, value);
                } finally {
                    Arrays.fill(value, (byte)0);
                }
            }
        } finally {
            if (plaintext != null) Arrays.fill(plaintext, (byte)0);
        }
    }

    private static boolean allowed(DataOutputStream output, int status) throws java.io.IOException {
        if (status == 0) return true;
        output.writeByte(status <= 2 ? 1 : status == 4 ? 2 : status + 10);
        return false;
    }

    private static synchronized SecretKey createKey(KeyStore store, String name, int protection) throws Exception {
        SecretKey existing = (SecretKey)store.getKey(name, null);
        if (existing != null) return existing;
        KeyGenParameterSpec.Builder options = new KeyGenParameterSpec.Builder(name,
            KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE);
        if (protection != 0) {
            options.setUserAuthenticationRequired(true).setInvalidatedByBiometricEnrollment(protection == 2);
            if (Build.VERSION.SDK_INT >= 30) {
                int types = protection == 2 ? KeyProperties.AUTH_BIOMETRIC_STRONG
                    : KeyProperties.AUTH_BIOMETRIC_STRONG | KeyProperties.AUTH_DEVICE_CREDENTIAL;
                options.setUserAuthenticationParameters(protection == 2 ? 0 : 15, types);
            } else options.setUserAuthenticationValidityDurationSeconds(protection == 2 ? -1 : 15);
        }
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        generator.init(options.build());
        return generator.generateKey();
    }
}
