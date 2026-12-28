package com.campusguard.mobile;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;
import android.util.Log;

import org.json.JSONObject;

/** 把当前 Android 网络/Wi‑Fi 信息上报给共享核心，并把认证流量绑定到物理 Wi‑Fi */
final class NetworkState {
    private static final String TAG = "CampusGuard.Net";
    private static boolean bound = false;
    private static boolean vpnActive = false;

    private NetworkState() {}

    /**
     * Android 上的全局 VPN（Clash/Tailscale 等 tun 模式）会接管所有应用的默认路由与 DNS，
     * 使校园门户的 HTTP 302 重定向失效，从而拿不到认证参数 queryString。
     * 将本进程显式绑定到物理 Wi‑Fi 后，Rust native socket 与 DNS 均直连校园网，
     * 同时不影响其它应用继续使用 VPN。无 Wi‑Fi 时恢复默认网络。
     */
    static synchronized void bindWifi(Context ctx) {
        try {
            ConnectivityManager cm =
                    (ConnectivityManager) ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
            if (cm == null) return;
            Network wifi = null;
            vpnActive = false;
            for (Network n : cm.getAllNetworks()) {
                NetworkCapabilities caps = cm.getNetworkCapabilities(n);
                if (caps == null) continue;
                if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                        && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
                    vpnActive = true;
                }
                if (!caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) continue;
                if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) continue;
                if (!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) continue;
                if (wifi == null) wifi = n;
            }
            boolean ok = cm.bindProcessToNetwork(wifi);
            if (bound != ok) {
                bound = ok;
                Log.i(TAG, "bindProcessToNetwork=" + ok + ", physicalWifi=" + (wifi != null));
            }
        } catch (Exception e) {
            Log.w(TAG, "bindWifi failed: " + e);
        }
    }

    static void sync(Context ctx) {
        bindWifi(ctx);
        boolean wifi = false;
        String ssid = "";
        try {
            ConnectivityManager cm =
                    (ConnectivityManager) ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
            if (cm != null) {
                for (Network n : cm.getAllNetworks()) {
                    NetworkCapabilities caps = cm.getNetworkCapabilities(n);
                    if (caps == null) continue;
                    if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                            && !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                        wifi = true;
                        break;
                    }
                }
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
            payload.put("vpn_bypass", bound && vpnActive);
            Core.call("set_network", payload.toString());
        } catch (Exception ignored) {
        }
    }
}
