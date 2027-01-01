package com.campusguard.mobile;

import android.content.Context;
import android.content.Intent;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.net.wifi.WifiConfiguration;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;
import android.net.wifi.WifiNetworkSpecifier;
import android.os.Build;
import android.os.Looper;
import android.provider.Settings;
import android.util.Log;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import org.json.JSONObject;

/** 把当前 Android 网络/Wi‑Fi 信息上报给共享核心，并把认证流量绑定到物理 Wi‑Fi */
final class NetworkState {
    private static final String TAG = "CampusGuard.Net";
    private static boolean bound = false;
    private static boolean vpnActive = false;
    private static long lastReconnectAt = 0L;
    private static ConnectivityManager.NetworkCallback activeCallback = null;
    /** 单线程上报网络状态；绝不能在主线程同步调用 Core（GuardService 的探测会长时间持有核心锁）。 */
    private static final ExecutorService SYNC_EXECUTOR = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "campusguard-network-sync");
        t.setDaemon(true);
        return t;
    });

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

    /** 物理 Wi‑Fi 的 IPv4，用于在自助服务设备列表中标识当前设备 */
    private static String wifiIpv4(Context ctx) {
        try {
            ConnectivityManager cm =
                    (ConnectivityManager) ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
            if (cm != null) {
                for (Network n : cm.getAllNetworks()) {
                    NetworkCapabilities caps = cm.getNetworkCapabilities(n);
                    if (caps == null
                            || !caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                            || caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) continue;
                    LinkProperties lp = cm.getLinkProperties(n);
                    if (lp == null) continue;
                    for (LinkAddress a : lp.getLinkAddresses()) {
                        InetAddress addr = a.getAddress();
                        if (addr instanceof Inet4Address && !addr.isLoopbackAddress()) {
                            return addr.getHostAddress();
                        }
                    }
                }
            }
        } catch (Exception ignored) {
        }
        try {
            WifiManager wm = (WifiManager) ctx.getApplicationContext()
                    .getSystemService(Context.WIFI_SERVICE);
            if (wm != null) {
                WifiInfo info = wm.getConnectionInfo();
                if (info != null) {
                    int v = info.getIpAddress();
                    if (v != 0) {
                        return String.format(Locale.ROOT, "%d.%d.%d.%d",
                                v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff, (v >> 24) & 0xff);
                    }
                }
            }
        } catch (Exception ignored) {
        }
        return "";
    }

    static void sync(Context ctx) {
        Context app = ctx.getApplicationContext();
        if (Looper.myLooper() == Looper.getMainLooper()) {
            // 主线程只做异步派发，避免 Core.call 的全局锁被后台探测占用时卡死 UI 触发 ANR。
            try {
                SYNC_EXECUTOR.execute(() -> syncBlocking(app));
            } catch (Exception e) {
                Log.w(TAG, "schedule network sync failed: " + e);
            }
            return;
        }
        syncBlocking(app);
    }

    private static void syncBlocking(Context ctx) {
        bindWifi(ctx);
        boolean wifi = false;
        String ssid = "";
        String ip = "";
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
                ip = wifiIpv4(ctx);
            }
        } catch (Exception ignored) {
        }
        try {
            JSONObject payload = new JSONObject();
            payload.put("wifi", wifi);
            payload.put("ssid", ssid);
            payload.put("local_ip", ip);
            payload.put("vpn_bypass", bound && vpnActive);
            Core.call("set_network", payload.toString());
        } catch (Exception ignored) {
        }
    }

    static boolean isWifiConnected(Context ctx) {
        try {
            ConnectivityManager cm =
                    (ConnectivityManager) ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
            if (cm != null) {
                for (Network n : cm.getAllNetworks()) {
                    NetworkCapabilities caps = cm.getNetworkCapabilities(n);
                    if (caps != null
                            && caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                            && !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                            && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
                        return true;
                    }
                }
            }
        } catch (Exception ignored) {
        }
        return false;
    }

    /**
     * 「Wi‑Fi 链路重连」开关的真实执行点：开关关闭时不作任何动作；
     * 开启且当前无 Wi‑Fi 时，按冷却时间尝试恢复/重连已保存的校园网。
     */
    static String ensureWifi(Context ctx, boolean enabled, String expectedSsid, int cooldownSec) {
        if (!enabled || isWifiConnected(ctx)) return "";
        long now = System.currentTimeMillis();
        long cooldownMs = Math.max(10, cooldownSec) * 1000L;
        if (now - lastReconnectAt < cooldownMs) return "";
        lastReconnectAt = now;
        WifiManager wm = (WifiManager) ctx.getApplicationContext()
                .getSystemService(Context.WIFI_SERVICE);
        if (wm == null) return "Wi‑Fi 服务不可用";
        try {
            if (!wm.isWifiEnabled()) wm.setWifiEnabled(true);
        } catch (Exception ignored) {
        }
        String target = expectedSsid == null ? "" : expectedSsid.trim().replace("\"", "");
        int best = -1;
        String bestSsid = "";
        try {
            List<WifiConfiguration> cfgs = wm.getConfiguredNetworks();
            if (cfgs != null) {
                for (WifiConfiguration c : cfgs) {
                    if (c == null || c.SSID == null) continue;
                    String ssid = c.SSID.replace("\"", "");
                    boolean match = !target.isEmpty()
                            ? ssid.equalsIgnoreCase(target)
                            : (ssid.toLowerCase(Locale.ROOT).contains("hust")
                                || ssid.toLowerCase(Locale.ROOT).contains("campus")
                                || ssid.contains("校园"));
                    if (match) {
                        best = c.networkId;
                        bestSsid = ssid;
                        break;
                    }
                }
            }
        } catch (Exception ignored) {
        }
        if (best >= 0 && Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            try {
                if (wm.enableNetwork(best, true)) {
                    return "已重连校园 Wi‑Fi（" + bestSsid + "）";
                }
            } catch (Exception ignored) {
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && !bestSsid.isEmpty()) {
            try {
                ConnectivityManager cm = (ConnectivityManager)
                        ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
                if (cm != null) {
                    if (activeCallback != null) {
                        try { cm.unregisterNetworkCallback(activeCallback); } catch (Exception ignored) {}
                        activeCallback = null;
                    }
                    final String targetSsid = bestSsid;
                    WifiNetworkSpecifier spec = new WifiNetworkSpecifier.Builder()
                            .setSsid(targetSsid).build();
                    NetworkRequest req = new NetworkRequest.Builder()
                            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                            .setNetworkSpecifier(spec).build();
                    activeCallback = new ConnectivityManager.NetworkCallback() {
                        @Override public void onAvailable(Network network) {
                            Log.i(TAG, "campus wifi reconnected: " + targetSsid);
                        }
                    };
                    cm.requestNetwork(req, activeCallback);
                    return "已请求重连校园 Wi‑Fi（" + bestSsid + "）";
                }
            } catch (Exception e) {
                Log.w(TAG, "requestNetwork failed: " + e);
            }
        }
        try {
            if (wm.reconnect()) return "已尝试恢复 Wi‑Fi 链路";
        } catch (Exception ignored) {
        }
        return "未找到可自动重连的校园 Wi‑Fi，请在系统设置中选择校园网";
    }

    /**
     * 主动断开并尽力忘记当前 Wi‑Fi，方便验证后台自愈。
     * Android 10+ 禁止 App 删除用户保存的网络配置，此时打开系统 Wi‑Fi 设置引导手动「忘记」。
     */
    static String forgetWifi(Context ctx) {
        String ssid = "";
        boolean removed = false;
        try {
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
                if (info != null && info.getNetworkId() >= 0) {
                    try {
                        removed = wm.removeNetwork(info.getNetworkId());
                    } catch (Exception ignored) {
                    }
                }
                if (!removed && Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                    try {
                        wm.disconnect();
                    } catch (Exception ignored) {
                    }
                }
            }
        } catch (Exception ignored) {
        }
        String name = ssid.isEmpty() ? "" : "（" + ssid + "）";
        if (removed) {
            return "已断开并忘记 Wi‑Fi 网络" + name;
        }
        try {
            Intent i = new Intent(Settings.ACTION_WIFI_SETTINGS);
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            ctx.startActivity(i);
        } catch (Exception ignored) {
        }
        return "已请求断开校园网" + name
                + "；Android 10+ 不允许 App 直接删除已保存网络，已打开系统 Wi‑Fi 设置，请点该网络选「忘记网络」";
    }
}
