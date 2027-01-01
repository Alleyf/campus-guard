package com.campusguard.mobile;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.os.Process;
import android.util.Log;

import org.json.JSONObject;

/**
 * 前台守护服务：在独立后台线程按配置周期调用共享核心探测/自愈。
 * 注意：Core.call 是同步 JNI 网络调用，绝不能在主线程执行，否则会触发 ANR（卡退）。
 * enabled / keepalive / wifi_reconnect / notify 四个总览开关均在此真实生效。
 */
public class GuardService extends Service {
    private static final String TAG = "CampusGuard.Service";
    private static final String CHANNEL_ID = "campus_guard_channel";
    private static final String RESULT_CHANNEL_ID = "campus_guard_result";
    private static final int NOTIFY_ID = 1001;
    private static final int RESULT_NOTIFY_ID = 1002;
    private static final long TICK_INTERVAL_MS = 15_000L;
    public static final String ACTION_WAKE = "com.campusguard.mobile.WAKE_PROBE";
    private static final String PREFS = "campusguard";
    private static final String KEY_GUARD_DESIRED = "campusguard.guard_desired";
    private static final long WAKE_LOCK_TIMEOUT_MS = 10 * 60 * 1000L;
    private static long lastWakeProbeMs = 0L;
    private static volatile boolean running = false;
    /** 界面在前台时由 Activity 的定时探测负责，服务不再并发抢核心锁，避免点击操作被长探测阻塞。 */
    private static volatile boolean uiForeground = false;

    public static void setUiForeground(boolean foreground) {
        uiForeground = foreground;
    }

    private HandlerThread workerThread;
    private Handler worker;
    private final Handler main = new Handler(Looper.getMainLooper());
    private volatile boolean stopped = false;
    private boolean initialized = false;
    private volatile boolean pendingWake = false;
    private long lastHeals = -1L;
    private String lastStatus = "";
    private Runnable tick;
    private PowerManager.WakeLock wakeLock;
    private WifiManager.WifiLock wifiLock;
    private volatile boolean foregroundStarted = false;

    /** 用户是否期望后台守护常驻。手动停止后置 false，重启/重开 App 不强制拉起。 */
    public static boolean isDesired(Context ctx) {
        try {
            SharedPreferences sp = ctx.getApplicationContext()
                    .getSharedPreferences(PREFS, Context.MODE_PRIVATE);
            return sp.getBoolean(KEY_GUARD_DESIRED, true);
        } catch (Exception e) {
            return true;
        }
    }

    public static void setDesired(Context ctx, boolean desired) {
        try {
            ctx.getApplicationContext().getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                    .edit().putBoolean(KEY_GUARD_DESIRED, desired).apply();
        } catch (Exception ignored) {
        }
    }

    public static boolean isRunning() {
        return running;
    }

    /** 返回是否成功发起启动；系统前台服务限制等异常由调用方友好提示，不冒泡到界面导致闪退 */
    public static boolean start(Context ctx) {
        try {
            setDesired(ctx, true);
            Intent i = new Intent(ctx, GuardService.class);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(i);
            } else {
                ctx.startService(i);
            }
            return true;
        } catch (Exception e) {
            Log.w(TAG, "start foreground service failed", e);
            return false;
        }
    }

    /** 手动停止：同时记录用户意图，避免下次亮屏/重开 App 自动拉起。 */
    public static void stop(Context ctx) {
        setDesired(ctx, false);
        try {
            ctx.stopService(new Intent(ctx, GuardService.class));
        } catch (Exception e) {
            Log.w(TAG, "stop service failed", e);
        }
    }

    /** 休眠唤醒即时补探：30 秒内去重，探测在独立线程执行 */
    public static void wakeProbe(Context ctx) {
        if (!isDesired(ctx)) return;
        long now = System.currentTimeMillis();
        if (now - lastWakeProbeMs < 30_000L) return;
        lastWakeProbeMs = now;
        try {
            Intent i = new Intent(ctx, GuardService.class);
            i.setAction(ACTION_WAKE);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(i);
            } else {
                ctx.startService(i);
            }
        } catch (Exception e) {
            Log.w(TAG, "wake probe start failed", e);
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        stopped = false;
        running = true;
        boolean fgOk = false;
        try {
            createChannels();
            fgOk = startForegroundCompat(buildNotification(
                    "CampusGuard · 锁屏守护", "正在读取守护配置", false));
        } catch (Throwable e) {
            Log.w(TAG, "startForeground failed", e);
        }
        if (!fgOk) {
            // 绝不能在前台服务未成功转前台时继续运行：系统会在数秒后以
            // "did not then call startForeground" 直接杀掉整个进程（表现为打开即卡死退出）。
            Log.w(TAG, "foreground service could not start; stopping safely");
            stopped = true;
            running = false;
            stopSelf();
            return;
        }
        // 前台服务只保证进程优先级；锁屏后 CPU/Wi‑Fi 休眠仍需显式持锁，才能真正按周期探测与保活。
        acquireLocks();
        workerThread = new HandlerThread("campus-guard-worker", Process.THREAD_PRIORITY_BACKGROUND);
        workerThread.start();
        worker = new Handler(workerThread.getLooper());
        tick = new Runnable() {
            @Override
            public void run() {
                if (stopped) return;
                try {
                    acquireLocks();
                    if (!initialized) {
                        Core.init(GuardService.this);
                        initialized = true;
                    }
                    if (uiForeground) {
                        // App 在前台：探测交给总览页定时器，服务只维持前台保活与持锁，避免重复探测。
                        if (!stopped) worker.postDelayed(this, TICK_INTERVAL_MS);
                        return;
                    }
                    JSONObject snap = Core.call("snapshot");
                    JSONObject data = snap != null ? snap.optJSONObject("data") : null;
                    JSONObject cfg = data != null ? data.optJSONObject("config") : null;
                    JSONObject st = data != null ? data.optJSONObject("state") : null;
                    boolean guardOn = cfg == null || cfg.optBoolean("enabled", true);
                    boolean quiet = data != null && data.optBoolean("quiet_active", false);
                    boolean notifyOn = (cfg == null || cfg.optBoolean("notify", true)) && !quiet;
                    boolean wifiReconnect = cfg == null || cfg.optBoolean("wifi_reconnect", true);
                    String wifiSsid = cfg != null ? cfg.optString("wifi_ssid", "") : "";
                    int wifiCooldown = cfg != null ? cfg.optInt("wifi_reconnect_cooldown_sec", 60) : 60;

                    NetworkState.sync(GuardService.this);
                    String wifiNote = "";
                    if (guardOn && wifiReconnect) {
                        wifiNote = NetworkState.ensureWifi(
                                GuardService.this, true, wifiSsid, wifiCooldown);
                    }

                    JSONObject probe = null;
                    if (guardOn) {
                        probe = Core.call("auto_probe");
                        data = probe != null ? probe.optJSONObject("data") : data;
                        if (data != null) {
                            cfg = data.optJSONObject("config");
                            st = data.optJSONObject("state");
                            quiet = data.optBoolean("quiet_active", false);
                            notifyOn = (cfg == null || cfg.optBoolean("notify", true)) && !quiet;
                        }
                    }

                    String label = data != null ? data.optString("status_label", "待探测") : "待探测";
                    String status = data != null ? data.optString("status", "") : "";
                    String action = data != null ? data.optString("action", "") : "";
                    long checks = st != null ? st.optLong("checks") : 0;
                    long heals = st != null ? st.optLong("heals") : 0;

                    final String title = !guardOn
                            ? "CampusGuard · 守护已暂停"
                            : (quiet ? "CampusGuard · 勿扰时段" : ("CampusGuard · " + label));
                    final String text;
                    if (!guardOn) {
                        text = "自动探测与自愈已关闭，可在总览页重新开启";
                    } else if (quiet) {
                        text = "勿扰时段暂停自动探测与通知，手动操作不受影响";
                    } else if (notifyOn) {
                        text = String.format("探测 %d 次 · 自愈 %d 次%s%s", checks, heals,
                                action.isEmpty() ? "" : " · " + action,
                                wifiNote.isEmpty() ? "" : " · " + wifiNote);
                    } else {
                        text = "系统通知已关闭，后台探测仍在运行";
                    }
                    final boolean resultNotify = notifyOn;
                    final boolean healed = notifyOn && lastHeals >= 0 && heals > lastHeals;
                    final boolean linkLost = notifyOn && "linkdown".equals(status)
                            && !"linkdown".equals(lastStatus);
                    final String resultBody = action.isEmpty() ? "网络状态发生变化" : action;
                    lastHeals = heals;
                    lastStatus = status;

                    main.post(() -> {
                        if (stopped) return;
                        try {
                            startForegroundCompat(buildNotification(title, text, false));
                            NotificationManager nm = getSystemService(NotificationManager.class);
                            if (nm != null) {
                                if (!resultNotify) {
                                    nm.cancel(RESULT_NOTIFY_ID);
                                } else if (healed || linkLost) {
                                    nm.notify(RESULT_NOTIFY_ID, buildNotification(
                                            healed ? "CampusGuard · 自愈完成" : "CampusGuard · 网络异常",
                                            resultBody, true));
                                }
                            }
                        } catch (Exception ignored) {
                        }
                    });
                } catch (Throwable t) {
                    Log.w(TAG, "probe tick failed", t);
                }
                if (!stopped) worker.postDelayed(this, TICK_INTERVAL_MS);
            }
        };
        worker.post(this::postWakeProbe);
        worker.postDelayed(tick, 1_000L);
    }

    private boolean startForegroundCompat(Notification notification) {
        if (Build.VERSION.SDK_INT >= 34) {
            try {
                startForeground(NOTIFY_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
                foregroundStarted = true;
                return true;
            } catch (Throwable t) {
                Log.w(TAG, "specialUse startForeground failed, fallback to dataSync", t);
            }
            try {
                startForeground(NOTIFY_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
                foregroundStarted = true;
                return true;
            } catch (Throwable t) {
                Log.w(TAG, "dataSync startForeground failed", t);
            }
        }
        try {
            startForeground(NOTIFY_ID, notification);
            foregroundStarted = true;
            return true;
        } catch (Throwable t) {
            Log.w(TAG, "startForeground failed", t);
            return false;
        }
    }

    @SuppressWarnings("deprecation")
    private void acquireLocks() {
        try {
            if (wakeLock == null) {
                PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
                if (pm != null) {
                    wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,
                            "CampusGuard:GuardWakeLock");
                    wakeLock.setReferenceCounted(false);
                }
            }
            if (wakeLock != null) {
                // 每次 tick 续期；若进程/线程意外卡死，最多 10 分钟后自动释放，避免异常耗电。
                wakeLock.acquire(WAKE_LOCK_TIMEOUT_MS);
            }
        } catch (Throwable t) {
            Log.w(TAG, "acquire wake lock failed", t);
        }
        try {
            if (wifiLock == null) {
                WifiManager wm = (WifiManager) getApplicationContext()
                        .getSystemService(Context.WIFI_SERVICE);
                if (wm != null) {
                    wifiLock = wm.createWifiLock(WifiManager.WIFI_MODE_FULL,
                            "CampusGuard:GuardWifiLock");
                    wifiLock.setReferenceCounted(false);
                }
            }
            if (wifiLock != null && !wifiLock.isHeld()) {
                wifiLock.acquire();
            }
        } catch (Throwable t) {
            Log.w(TAG, "acquire wifi lock failed", t);
        }
    }

    private void releaseLocks() {
        try {
            if (wakeLock != null && wakeLock.isHeld()) wakeLock.release();
        } catch (Throwable ignored) {
        }
        wakeLock = null;
        try {
            if (wifiLock != null && wifiLock.isHeld()) wifiLock.release();
        } catch (Throwable ignored) {
        }
        wifiLock = null;
    }

    private void postWakeProbe() {
        if (!pendingWake || worker == null) return;
        pendingWake = false;
        worker.post(() -> {
            try {
                if (!initialized) {
                    Core.init(GuardService.this);
                    initialized = true;
                }
                Core.call("auto_probe", "{\"after_wake\":true}");
            } catch (Throwable t) {
                Log.w(TAG, "wake probe failed", t);
            }
        });
    }

    private void createChannels() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationManager nm = getSystemService(NotificationManager.class);
            if (nm == null) return;
            NotificationChannel ch = new NotificationChannel(
                    CHANNEL_ID, getString(R.string.channel_guard), NotificationManager.IMPORTANCE_LOW);
            ch.setDescription("CampusGuard 后台守护状态");
            nm.createNotificationChannel(ch);
            NotificationChannel result = new NotificationChannel(
                    RESULT_CHANNEL_ID, "CampusGuard 自愈提醒", NotificationManager.IMPORTANCE_DEFAULT);
            result.setDescription("自愈结果与网络异常提醒，可在总览页关闭");
            nm.createNotificationChannel(result);
        }
    }

    private Notification buildNotification(String title, String text, boolean alert) {
        Notification.Builder b = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                ? new Notification.Builder(this, alert ? RESULT_CHANNEL_ID : CHANNEL_ID)
                : new Notification.Builder(this);
        Intent open = new Intent(this, MainActivity.class);
        PendingIntent pi = PendingIntent.getActivity(
                this, 0, open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return b.setContentTitle(title)
                .setContentText(text)
                .setStyle(new Notification.BigTextStyle().bigText(text))
                .setSmallIcon(R.drawable.ic_stat_guard)
                .setContentIntent(pi)
                .setOngoing(!alert)
                .setAutoCancel(alert)
                .build();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACTION_WAKE.equals(intent.getAction())) {
            pendingWake = true;
            postWakeProbe();
        }
        return START_STICKY;
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        // 用户从最近任务划掉 App 时，只要仍期望守护就立即拉回服务（START_STICKY 的补充）。
        if (isDesired(this)) {
            try {
                Intent i = new Intent(this, GuardService.class);
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    startForegroundService(i);
                } else {
                    startService(i);
                }
            } catch (Exception e) {
                Log.w(TAG, "restart after task removed failed", e);
            }
        }
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onTimeout(int startId, int fgsType) {
        // Android 15+ 前台服务超时兜底：主动停止，避免系统 ANR；specialUse 类型通常不会触发。
        Log.w(TAG, "foreground service timeout, fgsType=" + fgsType);
        stopSelf();
    }

    @Override
    public void onDestroy() {
        stopped = true;
        running = false;
        if (worker != null && tick != null) worker.removeCallbacks(tick);
        if (workerThread != null) workerThread.quitSafely();
        releaseLocks();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
