package com.campusguard.mobile;

import android.content.Context;
import org.json.JSONObject;

/** JNI 桥接：所有业务逻辑都在 Rust 共享核心 campus-core 中实现 */
public final class Core {
    static {
        System.loadLibrary("campus_mobile");
    }

    private static native void nativeInit(String dataDir);
    private static native String nativeCall(String method, String payload);

    private Core() {}

    public static synchronized void init(Context ctx) {
        NetworkState.bindWifi(ctx.getApplicationContext());
        SecretVault.init(ctx.getApplicationContext());
        nativeInit(ctx.getFilesDir().getAbsolutePath());
    }

    public static synchronized JSONObject call(String method, String payload) throws Exception {
        String raw = nativeCall(method, payload == null ? "{}" : payload);
        return new JSONObject(raw == null ? "{\"ok\":false,\"error\":\"空响应\"}" : raw);
    }

    public static JSONObject call(String method) throws Exception {
        return call(method, "{}");
    }
}
