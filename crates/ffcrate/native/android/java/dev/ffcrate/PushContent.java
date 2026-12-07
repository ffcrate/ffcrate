package dev.ffcrate;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.math.BigInteger;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.AlgorithmParameters;
import java.security.KeyFactory;
import java.security.KeyPairGenerator;
import java.security.KeyStore;
import java.security.PrivateKey;
import java.security.SecureRandom;
import java.security.interfaces.ECPublicKey;
import java.security.spec.ECGenParameterSpec;
import java.security.spec.ECParameterSpec;
import java.security.spec.ECPoint;
import java.security.spec.ECPublicKeySpec;
import java.util.Arrays;
import javax.crypto.Cipher;
import javax.crypto.KeyAgreement;
import javax.crypto.KeyGenerator;
import javax.crypto.Mac;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

final class PushContent {
    private static final String ECDH = "dev.ffcrate.webpush.ecdh";
    private static final String AUTH = "dev.ffcrate.webpush.authentication";
    private static final int URL64 = Base64.URL_SAFE | Base64.NO_PADDING | Base64.NO_WRAP;

    private static SharedPreferences state(Context context) {
        return context.getSharedPreferences("ffcrate-webpush-keys", Context.MODE_PRIVATE);
    }

    private static KeyStore keyStore() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        return store;
    }

    static synchronized String[] keys(Context context) throws Exception {
        if (Build.VERSION.SDK_INT < 31) throw new UnsupportedOperationException("Web Push content keys need Android 12");
        SharedPreferences state = state(context);
        KeyStore store = keyStore();
        if (!store.containsAlias(ECDH)) {
            KeyPairGenerator generator = KeyPairGenerator.getInstance("EC", "AndroidKeyStore");
            generator.initialize(new KeyGenParameterSpec.Builder(ECDH, KeyProperties.PURPOSE_AGREE_KEY)
                .setAlgorithmParameterSpec(new ECGenParameterSpec("secp256r1")).build());
            generator.generateKeyPair();
        }
        if (!store.containsAlias(AUTH)) {
            KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
            generator.init(new KeyGenParameterSpec.Builder(AUTH, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
            generator.generateKey();
            state.edit().remove("secret").commit();
        }
        SecretKey key = (SecretKey)store.getKey(AUTH, null);
        byte[] auth = state.contains("secret") ? authenticate(state, key) : new byte[16];
        try {
            if (!state.contains("secret")) {
                new SecureRandom().nextBytes(auth);
                Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
                cipher.init(Cipher.ENCRYPT_MODE, key);
                byte[] encrypted = combine(cipher.getIV(), cipher.doFinal(auth));
                if (!state.edit().putString("secret", Base64.encodeToString(encrypted, URL64)).commit())
                    throw new java.io.IOException("Could not save Web Push credentials");
            }
            byte[] publicKey = point((ECPublicKey)store.getCertificate(ECDH).getPublicKey());
            return new String[] {"keys", Base64.encodeToString(publicKey, URL64), Base64.encodeToString(auth, URL64)};
        } finally { Arrays.fill(auth, (byte)0); }
    }

    static byte[] decrypt(Context context, byte[] payload) throws Exception {
        if (Build.VERSION.SDK_INT < 31) throw new UnsupportedOperationException("Web Push content keys need Android 12");
        KeyStore store = keyStore();
        PrivateKey key = (PrivateKey)store.getKey(ECDH, null);
        SecretKey authKey = (SecretKey)store.getKey(AUTH, null);
        if (key == null || authKey == null || store.getCertificate(ECDH) == null)
            throw new java.io.IOException("Web Push content keys were not created");
        byte[] auth = authenticate(state(context), authKey);
        try {
            return decrypt(key, point((ECPublicKey)store.getCertificate(ECDH).getPublicKey()), auth, payload);
        } finally { Arrays.fill(auth, (byte)0); }
    }

    private static byte[] authenticate(SharedPreferences state, SecretKey key) throws Exception {
        String stored = state.getString("secret", "");
        byte[] bytes = Base64.decode(stored, URL64);
        if (bytes.length != 44) throw new java.io.IOException("Missing Web Push authentication secret");
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, key, new GCMParameterSpec(128, bytes, 0, 12));
        return cipher.doFinal(bytes, 12, bytes.length - 12);
    }

    static byte[] decrypt(PrivateKey recipientKey, byte[] recipientPublic, byte[] secret, byte[] body) throws Exception {
        if (body.length < 21 + 65 + 17 || body.length > 4096 || (body[20] & 255) != 65 || body[21] != 4)
            throw new java.io.IOException("Invalid aes128gcm Web Push body");
        int header = 86;
        long recordSize = Integer.toUnsignedLong(ByteBuffer.wrap(body, 16, 4).getInt());
        if (recordSize < 18 || body.length - header >= recordSize)
            throw new java.io.IOException("Web Push requires one final encrypted record");
        byte[] salt = Arrays.copyOf(body, 16), sender = Arrays.copyOfRange(body, 21, header);
        ECPoint point = new ECPoint(new BigInteger(1, Arrays.copyOfRange(sender, 1, 33)), new BigInteger(1, Arrays.copyOfRange(sender, 33, 65)));
        AlgorithmParameters parameters = AlgorithmParameters.getInstance("EC");
        parameters.init(new ECGenParameterSpec("secp256r1"));
        ECPublicKeySpec senderKey = new ECPublicKeySpec(point, parameters.getParameterSpec(ECParameterSpec.class));
        KeyAgreement agreement = KeyAgreement.getInstance("ECDH");
        agreement.init(recipientKey);
        agreement.doPhase(KeyFactory.getInstance("EC").generatePublic(senderKey), true);
        byte[] shared = agreement.generateSecret(), input = null, prk = null, cek = null, nonce = null;
        try {
            byte[] authenticated = hmac(secret, shared);
            try { input = expand(authenticated, combine(ascii("WebPush: info\0"), recipientPublic, sender), 32); }
            finally { Arrays.fill(authenticated, (byte)0); }
            prk = hmac(salt, input);
            cek = expand(prk, ascii("Content-Encoding: aes128gcm\0"), 16);
            nonce = expand(prk, ascii("Content-Encoding: nonce\0"), 12);
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.DECRYPT_MODE, new SecretKeySpec(cek, "AES"), new GCMParameterSpec(128, nonce));
            byte[] plain = cipher.doFinal(body, header, body.length - header);
            try {
                int end = plain.length;
                while (end > 0 && plain[end - 1] == 0) end--;
                if (end == 0 || plain[end - 1] != 2) throw new java.io.IOException("Invalid final Web Push record");
                return Arrays.copyOf(plain, end - 1);
            } finally { Arrays.fill(plain, (byte)0); }
        } finally {
            for (byte[] bytes : new byte[][] {shared, input, prk, cek, nonce}) if (bytes != null) Arrays.fill(bytes, (byte)0);
        }
    }

    private static byte[] point(ECPublicKey key) {
        byte[] x = key.getW().getAffineX().toByteArray(), y = key.getW().getAffineY().toByteArray();
        byte[] point = new byte[65];
        point[0] = 4;
        for (byte[] value : new byte[][] {x, y}) {
            int length = Math.min(32, value.length);
            int end = value == x ? 33 : 65;
            System.arraycopy(value, value.length - length, point, end - length, length);
        }
        return point;
    }

    private static byte[] ascii(String value) { return value.getBytes(StandardCharsets.US_ASCII); }
    private static byte[] hmac(byte[] key, byte[] input) throws Exception {
        Mac mac = Mac.getInstance("HmacSHA256");
        mac.init(new SecretKeySpec(key, "HmacSHA256"));
        return mac.doFinal(input);
    }
    private static byte[] expand(byte[] key, byte[] context, int length) throws Exception {
        byte[] value = hmac(key, combine(context, new byte[] {1}));
        try { return Arrays.copyOf(value, length); }
        finally { Arrays.fill(value, (byte)0); }
    }
    private static byte[] combine(byte[]... parts) {
        int length = 0;
        for (byte[] part : parts) length += part.length;
        byte[] bytes = new byte[length];
        int offset = 0;
        for (byte[] part : parts) {
            System.arraycopy(part, 0, bytes, offset, part.length);
            offset += part.length;
        }
        return bytes;
    }
}
