package com.campusguard.mobile;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

import org.json.JSONObject;

/** 前台守护服务：按配置周期调用共享核心探测/自愈，保持后台稳定运行 */
public class GuardService extends Service {
    private static final String CHANNEL_ID = "campus_guard_channel";
    private static final int NOTIFY_ID = 1001;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private Runnable tick;

    public static void start(Context ctx) {
        Intent i = new Intent(ctx, GuardService.class);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            ctx.startForegroundService(i);
        } else {
            ctx.startService(i);
        }
    }

    public static void stop(Context ctx) {
        ctx.stopService(new Intent(ctx, GuardService.class));
    }

    @Override
    public void onCreate() {
        super.onCreate();
        Core.init(this);
        createChannel();
        startForeground(NOTIFY_ID, buildNotification("校园网守护已启动", "正在周期探测网络状态"));
        tick = new Runnable() {
            @Override
            public void run() {
                try {
                    NetworkState.sync(GuardService.this);
                    JSONObject resp = Core.call("auto_probe");
                    JSONObject data = resp.optJSONObject("data");
                    if (data != null) {
                        String label = data.optString("status_label", "待探测");
                        String action = data.optString("action", "");
                        JSONObject st = data.optJSONObject("state");
                        long checks = st != null ? st.optLong("checks") : 0;
                        long heals = st != null ? st.optLong("heals") : 0;
                        startForeground(NOTIFY_ID, buildNotification(
                                "校园网守护 · " + label,
                                String.format("探测 %d 次 · 自愈 %d 次 · %s", checks, heals, action)));
                    }
                } catch (Exception ignored) {
                }
                handler.postDelayed(this, 15_000L);
            }
        };
        handler.postDelayed(tick, 1_000L);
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
        android.app.PendingIntent pi = android.app.PendingIntent.getActivity(
                this, 0, open, android.app.PendingIntent.FLAG_IMMUTABLE | android.app.PendingIntent.FLAG_UPDATE_CURRENT);
        return b.setContentTitle(title)
                .setContentText(text)
                .setSmallIcon(R.drawable.ic_launcher)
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
        if (tick != null) handler.removeCallbacks(tick);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
