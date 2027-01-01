package com.campusguard.mobile;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** 屏幕点亮 / 退出休眠时触发后台即时补探，唤醒逻辑在 GuardService 后台线程执行避免 ANR。 */
public class WakeReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        String action = intent == null ? "" : intent.getAction();
        if (Intent.ACTION_SCREEN_ON.equals(action)
                || Intent.ACTION_USER_PRESENT.equals(action)
                || "android.os.action.DEVICE_IDLE_MODE_CHANGED".equals(action)) {
            GuardService.wakeProbe(context.getApplicationContext());
        }
    }
}
