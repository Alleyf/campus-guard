package com.campusguard.mobile;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.IBinder;
import android.os.Looper;
import android.os.Process;
import android.util.Log;

import org.json.JSONObject;

/**
 * 前台守护服务：在独立后台线程按配置周期调用共享核心探测/自愈。
 * 注意：Core.call 是同步 JNI 网络调用，绝不能在主线程执行，否则会触发 ANR（卡退）。
 */
public class GuardService extends Service {
    private static final String TAG = "CampusGuard.Service";
    private static final String CHANNEL_ID = "campus_guard_channel";
    private static final int NOTIFY_ID = 1001;
    private static final long TICK_INTERVAL_MS = 15_000L;

    private HandlerThread workerThread;
    private Handler worker;
    private final Handler main = new Handler(Looper.getMainLooper());
    private volatile boolean stopped = false;
    private boolean initialized = false;
    private Runnable tick;

    /** 返回是否成功发起启动；系统前台服务限制等异常由调用方友好提示，不冒泡到界面导致闪退 */
    public static boolean start(Context ctx) {
        try {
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

    public static void stop(Context ctx) {
        try {
            ctx.stopService(new Intent(ctx, GuardService.class));
        } catch (Exception e) {
            Log.w(TAG, "stop service failed", e);
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        stopped = false;
        try {
            createChannel();
            startForeground(NOTIFY_ID, buildNotification("校园网守护已启动", "正在周期探测网络状态"));
        } catch (Exception e) {
            Log.w(TAG, "startForeground failed", e);
        }
        workerThread = new HandlerThread("campus-guard-worker", Process.THREAD_PRIORITY_BACKGROUND);
        workerThread.start();
        worker = new Handler(workerThread.getLooper());
        tick = new Runnable() {
            @Override
            public void run() {
                if (stopped) return;
                try {
                    if (!initialized) {
                        Core.init(GuardService.this);
                        initialized = true;
                    }
                    NetworkState.sync(GuardService.this);
                    JSONObject resp = Core.call("auto_probe");
                    JSONObject data = resp != null ? resp.optJSONObject("data") : null;
                    if (data != null) {
                        String label = data.optString("status_label", "待探测");
                        String action = data.optString("action", "");
                        JSONObject st = data.optJSONObject("state");
                        long checks = st != null ? st.optLong("checks") : 0;
                        long heals = st != null ? st.optLong("heals") : 0;
                        final String title = "校园网守护 · " + label;
                        final String text = String.format("探测 %d 次 · 自愈 %d 次%s",
                                checks, heals, action.isEmpty() ? "" : " · " + action);
                        main.post(() -> {
                            if (stopped) return;
                            try {
                                startForeground(NOTIFY_ID, buildNotification(title, text));
                            } catch (Exception ignored) {
                            }
                        });
                    }
                } catch (Throwable t) {
                    Log.w(TAG, "probe tick failed", t);
                }
                if (!stopped) worker.postDelayed(this, TICK_INTERVAL_MS);
            }
        };
        worker.postDelayed(tick, 1_000L);
    }

    private void createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationChannel ch = new NotificationChannel(
                    CHANNEL_ID, getString(R.string.channel_guard), NotificationManager.IMPORTANCE_LOW);
            ch.setDescription("校园网后台探测与自愈状态");
            NotificationManager nm = getSystemService(NotificationManager.class);
            if (nm != null) nm.createNotificationChannel(ch);
        }
    }

    private Notification buildNotification(String title, String text) {
        Notification.Builder b = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                ? new Notification.Builder(this, CHANNEL_ID)
                : new Notification.Builder(this);
        Intent open = new Intent(this, MainActivity.class);
        PendingIntent pi = PendingIntent.getActivity(
                this, 0, open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return b.setContentTitle(title)
                .setContentText(text)
                .setSmallIcon(R.drawable.ic_stat_guard)
                .setContentIntent(pi)
                .setOngoing(true)
                .build();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        stopped = true;
        if (worker != null && tick != null) worker.removeCallbacks(tick);
        if (workerThread != null) workerThread.quitSafely();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
