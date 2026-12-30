package com.campusguard.mobile;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.View;
import android.view.animation.DecelerateInterpolator;

/**
 * Material 3 开关。
 * 关闭：52×32dp 轨道（surface-highest 填充 + 2dp outline 描边）+ 16dp 滑块（左 8dp，outline 色）。
 * 开启：primary 填充轨道 + 24dp 滑块（左 4dp，on-primary 色）。
 */
public class M3SwitchView extends View {
    public interface OnCheckedChangeListener {
        void onCheckedChanged(M3SwitchView view, boolean isChecked);
    }

    private static int C_TRACK_OFF = Color.parseColor("#E9EDF1");
    private static int C_TRACK_ON = Color.parseColor("#0B7A86");
    private static int C_OUTLINE = Color.parseColor("#8E909A");
    private static int C_THUMB_ON = Color.parseColor("#FFFFFF");

    /** 由 MainActivity 在应用深浅主题时同步开关配色。 */
    public static void applyPalette(int trackOff, int trackOn, int outline, int thumbOn) {
        C_TRACK_OFF = trackOff;
        C_TRACK_ON = trackOn;
        C_OUTLINE = outline;
        C_THUMB_ON = thumbOn;
    }

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF rect = new RectF();
    private boolean checked;
    private float progress;
    private ValueAnimator animator;
    private OnCheckedChangeListener listener;

    public M3SwitchView(Context context) {
        super(context);
        setClickable(true);
        setFocusable(true);
    }

    public boolean isChecked() {
        return checked;
    }

    public void setOnCheckedChangeListener(OnCheckedChangeListener l) {
        this.listener = l;
    }

    /** 仅更新显示状态，不触发回调。 */
    public void setChecked(boolean value, boolean animate) {
        if (animator != null) {
            animator.cancel();
            animator = null;
        }
        checked = value;
        float target = value ? 1f : 0f;
        if (!animate || !isLaidOut() || progress == target) {
            progress = target;
            invalidate();
            return;
        }
        animator = ValueAnimator.ofFloat(progress, target);
        animator.setDuration(180L);
        animator.setInterpolator(new DecelerateInterpolator());
        animator.addUpdateListener(new ValueAnimator.AnimatorUpdateListener() {
            @Override
            public void onAnimationUpdate(ValueAnimator a) {
                progress = (Float) a.getAnimatedValue();
                invalidate();
            }
        });
        animator.start();
    }

    public void setChecked(boolean value) {
        setChecked(value, false);
    }

    @Override
    public boolean performClick() {
        boolean next = !checked;
        setChecked(next, true);
        if (listener != null) listener.onCheckedChanged(this, next);
        return super.performClick();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float w = getWidth();
        float h = getHeight();
        if (w <= 0f || h <= 0f) return;
        float p = progress;
        float r = h / 2f;

        // 轨道
        rect.set(0f, 0f, w, h);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(blend(C_TRACK_OFF, C_TRACK_ON, p));
        canvas.drawRoundRect(rect, r, r, paint);

        // 关闭态 2dp 描边，随进度淡出
        if (p < 1f) {
            float sw = Math.max(1f, getResources().getDisplayMetrics().density * 2f);
            float inset = sw / 2f;
            rect.set(inset, inset, w - inset, h - inset);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(sw);
            paint.setColor(withAlpha(C_OUTLINE, (int) (255 * (1f - p))));
            canvas.drawRoundRect(rect, r - inset, r - inset, paint);
            paint.setStyle(Paint.Style.FILL);
        }

        // 滑块：直径 16dp → 24dp；左边缘 8dp → (轨道宽 - 4dp - 24dp)
        float diameter = h * (0.5f + 0.25f * p);
        float leftOff = h * 0.25f;
        float leftOn = w - h * 0.125f - h * 0.75f;
        float left = leftOff + (leftOn - leftOff) * p;
        float top = (h - diameter) / 2f;
        paint.setColor(blend(C_OUTLINE, C_THUMB_ON, p));
        canvas.drawCircle(left + diameter / 2f, top + diameter / 2f, diameter / 2f, paint);
    }

    private static int blend(int from, int to, float t) {
        float u = Math.max(0f, Math.min(1f, t));
        return Color.argb(
                (int) (Color.alpha(from) + (Color.alpha(to) - Color.alpha(from)) * u),
                (int) (Color.red(from) + (Color.red(to) - Color.red(from)) * u),
                (int) (Color.green(from) + (Color.green(to) - Color.green(from)) * u),
                (int) (Color.blue(from) + (Color.blue(to) - Color.blue(from)) * u));
    }

    private static int withAlpha(int color, int alpha) {
        return Color.argb(Math.max(0, Math.min(255, alpha)), Color.red(color), Color.green(color), Color.blue(color));
    }
}
