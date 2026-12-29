package com.campusguard.mobile;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** 开机后拉起前台守护服务 */
public class BootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (Intent.ACTION_BOOT_COMPLETED.equals(intent.getAction())) {
            try {
                Core.init(context.getApplicationContext());
            } catch (Throwable ignored) {
            }
            GuardService.start(context.getApplicationContext());
        }
    }
}
