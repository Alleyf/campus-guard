package com.campusguard.mobile;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;

import org.json.JSONObject;

/** 把当前 Android 网络/Wi‑Fi 信息上报给共享核心，供自动认证前的校园网判断使用 */
final class NetworkState {
    private NetworkState() {}

    static void sync(Context ctx) {
        boolean wifi = false;
        String ssid = "";
        try {
            ConnectivityManager cm =
                    (ConnectivityManager) ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
            if (cm != null) {
                Network network = cm.getActiveNetwork();
                NetworkCapabilities caps =
                        network != null ? cm.getNetworkCapabilities(network) : null;
                wifi = caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI);
            }
            if (wifi) {
                WifiManager wm = (WifiManager) ctx.getApplicationContext()
                        .getSystemService(Context.WIFI_SERVICE);
                if (wm != null) {
                    WifiInfo info = wm.getConnectionInfo();
                    String raw = info != null ? info.getSSID() : "";
                    if (raw != null && !raw.startsWith("<")) {
                        if (raw.length() >= 2 && raw.startsWith("\"") && raw.endsWith("\"")) {
                            raw = raw.substring(1, raw.length() - 1);
                        }
                        ssid = raw;
                    }
                }
            }
        } catch (Exception ignored) {
        }
        try {
            JSONObject payload = new JSONObject();
            payload.put("wifi", wifi);
            payload.put("ssid", ssid);
            Core.call("set_network", payload.toString());
        } catch (Exception ignored) {
        }
    }
}
