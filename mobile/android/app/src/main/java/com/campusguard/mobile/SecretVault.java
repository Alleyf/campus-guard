package com.campusguard.mobile;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;

import java.nio.charset.StandardCharsets;
import java.security.KeyStore;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * 凭据保险箱：使用 AndroidKeyStore 中不可导出的 AES-256-GCM 密钥加密后，
 * 将密文（IV + ciphertext）存入应用私有 SharedPreferences。
 * 任何明文都不会写入磁盘；密钥受设备锁屏/TEE/StrongBox 保护。
 */
public final class SecretVault {
    private static final String KEYSTORE = "AndroidKeyStore";
    private static final String KEY_ALIAS = "CampusGuard.Secrets.v1";
    private static final String PREFS = "campusguard_secret_vault";
    private static final String TRANSFORMATION = "AES/GCM/NoPadding";
    private static final int IV_BYTES = 12;
    private static final int TAG_BITS = 128;

    private static Context appContext;

    private SecretVault() {}

    public static synchronized void init(Context context) {
        appContext = context.getApplicationContext();
    }

    private static synchronized SharedPreferences prefs() {
        if (appContext == null) {
            throw new IllegalStateException("SecretVault 尚未初始化");
        }
        return appContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    private static synchronized SecretKey getOrCreateKey() throws Exception {
        KeyStore ks = KeyStore.getInstance(KEYSTORE);
        ks.load(null);
        if (ks.containsAlias(KEY_ALIAS)) {
            KeyStore.Entry entry = ks.getEntry(KEY_ALIAS, null);
            if (entry instanceof KeyStore.SecretKeyEntry) {
                return ((KeyStore.SecretKeyEntry) entry).getSecretKey();
            }
        }
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE);
        KeyGenParameterSpec spec = new KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT
        )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setRandomizedEncryptionRequired(true)
                .build();
        generator.init(spec);
        return generator.generateKey();
    }

    /** 返回 null 表示不存在或无法解密（由 Rust 侧回退为无凭据并在保存时重建）。 */
    public static synchronized String get(String key) {
        try {
            SharedPreferences sp = prefs();
            String stored = sp.getString(key, null);
            if (stored == null || stored.isEmpty()) {
                return null;
            }
            byte[] packed = Base64.decode(stored, Base64.NO_WRAP);
            if (packed.length <= IV_BYTES) {
                return null;
            }
            byte[] iv = new byte[IV_BYTES];
            System.arraycopy(packed, 0, iv, 0, IV_BYTES);
            Cipher cipher = Cipher.getInstance(TRANSFORMATION);
            SecretKey secretKey = getOrCreateKey();
            cipher.init(Cipher.DECRYPT_MODE, secretKey, new GCMParameterSpec(TAG_BITS, iv));
            byte[] plain = cipher.doFinal(packed, IV_BYTES, packed.length - IV_BYTES);
            return new String(plain, StandardCharsets.UTF_8);
        } catch (Exception e) {
            return null;
        }
    }

    public static synchronized boolean set(String key, String value) {
        try {
            if (key == null || key.isEmpty() || value == null) {
                return false;
            }
            SharedPreferences sp = prefs();
            if (value.isEmpty()) {
                sp.edit().remove(key).apply();
                return true;
            }
            Cipher cipher = Cipher.getInstance(TRANSFORMATION);
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey());
            byte[] iv = cipher.getIV();
            byte[] cipherText = cipher.doFinal(value.getBytes(StandardCharsets.UTF_8));
            byte[] packed = new byte[iv.length + cipherText.length];
            System.arraycopy(iv, 0, packed, 0, iv.length);
            System.arraycopy(cipherText, 0, packed, iv.length, cipherText.length);
            String encoded = Base64.encodeToString(packed, Base64.NO_WRAP);
            sp.edit().putString(key, encoded).apply();
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    public static synchronized boolean delete(String key) {
        try {
            if (key == null || key.isEmpty()) {
                return false;
            }
            prefs().edit().remove(key).apply();
            return true;
        } catch (Exception e) {
            return false;
        }
    }
}
