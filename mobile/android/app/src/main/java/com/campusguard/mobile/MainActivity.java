package com.campusguard.mobile;

import android.Manifest;
import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.Dialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.Base64;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import com.google.zxing.integration.android.IntentIntegrator;
import com.google.zxing.integration.android.IntentResult;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * CampusGuard · Android 端（Material 3）
 * 纯代码 View 构建：TopAppBar（普通 / 上下文）→ 搜索条（设备、日志）→ 内容区 → 底部导航。
 * 业务调用全部走 Core.call JSON 桥接，不在此处重写门户逻辑。
 */
public class MainActivity extends Activity {
    private static final int TAB_OVERVIEW = 0;
    private static final int TAB_DEVICES = 1;
    private static final int TAB_PORTAL = 2;
    private static final int TAB_SERVICE = 3;
    private static final int TAB_LOGS = 4;
    private static final int TAB_ABOUT = 5;
    private static final int TAB_REPORTS = 6;
    private static final int TAB_MORE = 7;

    private static final String RELEASE_URL = "https://github.com/Alleyf/campus-guard/releases";
    private static final String LATEST_API = "https://api.github.com/repos/Alleyf/campus-guard/releases/latest";

    private static final String PREFS = "campusguard";
    private static final String KEY_LAST_DEVICE_SYNC = "campusguard.last_device_sync";
    private static final String KEY_BATTERY_PROMPTED = "campusguard.battery_prompted";
    private static final int WRAP = ViewGroup.LayoutParams.WRAP_CONTENT;
    private static final int MATCH = ViewGroup.LayoutParams.MATCH_PARENT;

    // Studio × Fintech 动态色板：浅色轻白 / 深色墨黑，随外观模式切换
    private static final String KEY_APPEARANCE = "campusguard.appearance";
    private static int C_PRIMARY;
    private static int C_ON_PRIMARY;
    private static int C_PRIMARY_CONTAINER;
    private static int C_ON_PRIMARY_CONTAINER;
    private static int C_SECONDARY_CONTAINER;
    private static int C_ON_SECONDARY_CONTAINER;
    private static int C_SURFACE;
    private static int C_ON_SURFACE;
    private static int C_SURFACE_LOW;
    private static int C_SURFACE_CONTAINER;
    private static int C_SURFACE_HIGH;
    private static int C_SURFACE_HIGHEST;
    private static int C_ON_SURFACE_VARIANT;
    private static int C_OUTLINE;
    private static int C_OUTLINE_VARIANT;
    private static int C_CARD;
    private static int C_BORDER;
    private static int C_ACCENT;
    private static int C_ACCENT_SOFT;
    private static int C_ERROR;
    private static int C_ERROR_CONTAINER;
    private static int C_ON_ERROR_CONTAINER;
    private static int C_SUCCESS;
    private static int C_WARN;
    private static int C_DOT_ONLINE;
    private static int C_HERO_TOP;
    private static int C_HERO_BOTTOM;
    private static int C_ACTION;
    private static int C_ON_ACTION;
    private static int C_CONSOLE_BG;
    private static int C_CONSOLE_SUB;
    private static int C_ON_CONSOLE;

    private int tab = TAB_OVERVIEW;
    private int reportRange = 0; // 0=日报 1=周报
    private JSONObject reportData = null;
    private JSONObject snapshot = new JSONObject();
    private JSONObject devices = new JSONObject();
    private boolean devicesSynced = false;
    private boolean serviceRunning = false;
    private JSONObject updateInfo = new JSONObject();
    private boolean checkingUpdate = false;

    // 搜索、排序、选择
    private String searchQuery = "";
    private String sortField = "time";
    private boolean sortAsc = true;
    private int deviceFilter = 0; // 0 全部 · 1 本机 · 2 无感认证 · 3 临时设备
    private int logFilter = 0;    // 0 全部 · 1 正常 · 2 提醒 · 3 异常
    private final Set<String> selectedIds = new HashSet<>();
    private boolean searchFocused = false;

    // 壳层引用
    private LinearLayout appBarHost;
    private LinearLayout searchHost;
    private LinearLayout searchBar;
    private EditText searchInput;
    private FrameLayout searchClear;
    private ScrollView contentScroll;
    private LinearLayout contentHost;
    private LinearLayout navHost;
    // 点击按钮后的非阻塞加载提示（底部悬浮胶囊，不拦截任何点击）
    private LinearLayout tapLoading;
    private TextView tapLoadingText;
    private Runnable tapHide;
    private final Handler tapHandler = new Handler(Looper.getMainLooper());

    // 配置草稿：重绘时保留未提交的输入
    private boolean draftLoaded = false;
    private String dPortal = "";
    private String dUser = "";
    private String dPwd = "";
    private String dCookie = "";
    private String dCaptcha = "";
    private String dCasPwd = "";
    private String dSchoolId = "";
    private Bitmap captchaBitmap;
    private String captchaMsg = "";

    private String lastDeviceSync = "";
    private String lastImportError = "";
    private boolean autoDeviceLoadTried = false;
    private int debugTapCount = 0;
    private long debugTapAt = 0L;

    // 总览页动态统计与倒计时
    private static final int OVERVIEW_TICK_MS = 1000;
    private static final int PROBE_INTERVAL_SEC = 15;
    private final Handler overviewHandler = new Handler(Looper.getMainLooper());
    private int overviewTickCount = 0;
    private long overviewTickerStart = 0L;
    private long lastAutoProbeMs = 0L;
    private int autoProbesSinceDevice = 0;
    private ConnectivityManager.NetworkCallback defaultNetCallback = null;
    private long lastNetEventProbeMs = 0L;
    private long countdownBaseMs = 0L;
    private long countdownTotalSec = 0L;
    private Runnable overviewTicker = null;
    private TextView liveCountdownText = null;
    private TextView liveProbeText = null;
    private TextView liveStatsMeta = null;
    private ProgressBar liveCountdownBar = null;
    private ProgressBar liveProbeBar = null;
    private ValueAnimator liveCountdownAnim = null;
    private ValueAnimator liveProbeAnim = null;

    // 当前学校高清校徽
    private Bitmap schoolLogoBitmap = null;
    private String schoolLogoForId = "";

    // 加密档案扫码导入
    private static final int REQ_SCAN_ARCHIVE = 4107;
    private static final int REQ_CAMERA_ARCHIVE = 4108;
    private Dialog archiveDialog = null;
    private EditText archivePayloadInput = null;

    @FunctionalInterface
    private interface CoreCall {
        JSONObject apply(String payload) throws Exception;
    }

    // ---------- 生命周期 ----------

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        applyTheme();
        Core.init(this);
        serviceRunning = queryServiceRunning();
        lastDeviceSync = prefs().getString(KEY_LAST_DEVICE_SYNC, "");
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 1001);
        }
        buildShell();
        renderAll();
        registerNetworkEvents();
        refresh();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == REQ_SCAN_ARCHIVE) {
            IntentResult result = IntentIntegrator.parseActivityResult(resultCode, data);
            if (result != null && result.getContents() != null) {
                String payload = result.getContents().trim();
                if (!payload.isEmpty()) {
                    if (archivePayloadInput != null) {
                        archivePayloadInput.setText(payload);
                        archivePayloadInput.setSelection(archivePayloadInput.getText().length());
                    }
                    toast("已识别档案二维码，请核对口令后点击导入档案");
                }
            } else if (resultCode != RESULT_OK) {
                toast("已取消扫码");
            }
        }
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == REQ_CAMERA_ARCHIVE) {
            boolean granted = grantResults.length > 0 && grantResults[0] == PackageManager.PERMISSION_GRANTED;
            if (granted) {
                launchArchiveScanner();
            } else {
                toast("需要相机权限才能扫描二维码；也可以手动粘贴档案文本");
            }
        }
    }

    private void requestArchiveScan() {
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.CAMERA}, REQ_CAMERA_ARCHIVE);
        } else {
            launchArchiveScanner();
        }
    }

    private void launchArchiveScanner() {
        IntentIntegrator integrator = new IntentIntegrator(this);
        integrator.setDesiredBarcodeFormats(IntentIntegrator.QR_CODE);
        integrator.setPrompt("将 CampusGuard 配置档案二维码置于取景框内");
        integrator.setBeepEnabled(false);
        integrator.setBarcodeImageEnabled(false);
        integrator.setOrientationLocked(true);
        integrator.setCaptureActivity(ArchiveScanActivity.class);
        integrator.setRequestCode(REQ_SCAN_ARCHIVE);
        integrator.initiateScan();
    }

    @Override
    protected void onResume() {
        super.onResume();
        GuardService.setUiForeground(true);
        refresh();
        if (guardEnabled()) autoProbe();
        startOverviewTicker();
    }

    @Override
    protected void onPause() {
        GuardService.setUiForeground(false);
        stopOverviewTicker();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        stopOverviewTicker();
        if (defaultNetCallback != null) {
            try {
                ConnectivityManager cm = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
                if (cm != null) cm.unregisterNetworkCallback(defaultNetCallback);
            } catch (Exception ignored) {}
            defaultNetCallback = null;
        }
        super.onDestroy();
    }

    /** 监听系统默认网络变化（连上/断开 Wi‑Fi、切换网络），立即补探而非等待固定周期。 */
    private void registerNetworkEvents() {
        if (Build.VERSION.SDK_INT < 24) return;
        try {
            ConnectivityManager cm = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
            if (cm == null) return;
            defaultNetCallback = new ConnectivityManager.NetworkCallback() {
                @Override public void onAvailable(Network network) { scheduleNetEventProbe(); }
                @Override public void onLost(Network network) { scheduleNetEventProbe(); }
            };
            cm.registerDefaultNetworkCallback(defaultNetCallback);
        } catch (Exception ignored) {}
    }

    private void scheduleNetEventProbe() {
        long now = SystemClock.elapsedRealtime();
        if (now - lastNetEventProbeMs < 1500L) return;
        lastNetEventProbeMs = now;
        overviewHandler.postDelayed(() -> {
            if (guardEnabled() && !isFinishing()) {
                NetworkState.sync(this);
                lastAutoProbeMs = SystemClock.elapsedRealtime();
                autoProbe();
            }
        }, 1200L);
    }

    private SharedPreferences prefs() {
        return getSharedPreferences(PREFS, MODE_PRIVATE);
    }

    // ---------- 外观主题 ----------

    private String appearancePref() {
        String v = prefs().getString(KEY_APPEARANCE, "auto");
        if (v == null || v.isEmpty()) return "auto";
        return v;
    }

    private boolean isTimeDark() {
        int hour = java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY);
        return hour < 7 || hour >= 19;
    }

    private boolean isAutoMode() {
        return "auto".equals(appearancePref());
    }

    private boolean isDarkTheme = false;

    private void applyTheme() {
        String mode = appearancePref();
        boolean systemDark = (getResources().getConfiguration().uiMode
                & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        boolean dark = "dark".equals(mode) || ("light".equals(mode) ? false
                : ("system".equals(mode) ? systemDark : isTimeDark()));
        isDarkTheme = dark;
        if (dark) {
            C_PRIMARY = Color.parseColor("#5AD8E6");
            C_ON_PRIMARY = Color.parseColor("#0B0C0F");
            C_PRIMARY_CONTAINER = Color.parseColor("#1F3338");
            C_ON_PRIMARY_CONTAINER = Color.parseColor("#F3F4F6");
            C_SECONDARY_CONTAINER = Color.parseColor("#1A3E46");
            C_ON_SECONDARY_CONTAINER = Color.parseColor("#B9F4FA");
            C_SURFACE = Color.parseColor("#0B0C0F");
            C_ON_SURFACE = Color.parseColor("#F3F4F6");
            C_SURFACE_LOW = Color.parseColor("#171A1F");
            C_SURFACE_CONTAINER = Color.parseColor("#1D2127");
            C_SURFACE_HIGH = Color.parseColor("#23272E");
            C_SURFACE_HIGHEST = Color.parseColor("#2A2F37");
            C_ON_SURFACE_VARIANT = Color.parseColor("#A0A3AD");
            C_OUTLINE = Color.parseColor("#6F727C");
            C_OUTLINE_VARIANT = Color.parseColor("#2A2E36");
            C_CARD = Color.parseColor("#15171B");
            C_BORDER = Color.parseColor("#262A31");
            C_ACCENT = Color.parseColor("#E2B680");
            C_ACCENT_SOFT = Color.parseColor("#2E271E");
            C_ERROR = Color.parseColor("#FF6B61");
            C_ERROR_CONTAINER = Color.parseColor("#3A1F1D");
            C_ON_ERROR_CONTAINER = Color.parseColor("#FFD5D0");
            C_SUCCESS = Color.parseColor("#3DD68C");
            C_WARN = Color.parseColor("#FFB340");
            C_DOT_ONLINE = Color.parseColor("#3DD68C");
            C_HERO_TOP = Color.parseColor("#1C2128");
            C_HERO_BOTTOM = Color.parseColor("#12161B");
            C_ACTION = Color.parseColor("#F2F3F5");
            C_ON_ACTION = Color.parseColor("#111113");
            C_CONSOLE_BG = Color.parseColor("#161B22");
            C_CONSOLE_SUB = Color.parseColor("#B9F4FA");
            C_ON_CONSOLE = Color.parseColor("#F3F4F6");
        } else {
            C_PRIMARY = Color.parseColor("#0B7A86");
            C_ON_PRIMARY = Color.parseColor("#FFFFFF");
            C_PRIMARY_CONTAINER = Color.parseColor("#E6F4F5");
            C_ON_PRIMARY_CONTAINER = Color.parseColor("#111113");
            C_SECONDARY_CONTAINER = Color.parseColor("#DDF5F8");
            C_ON_SECONDARY_CONTAINER = Color.parseColor("#0B5C66");
            C_SURFACE = Color.parseColor("#F5F5F7");
            C_ON_SURFACE = Color.parseColor("#111113");
            C_SURFACE_LOW = Color.parseColor("#F4F7F9");
            C_SURFACE_CONTAINER = Color.parseColor("#EFF2F5");
            C_SURFACE_HIGH = Color.parseColor("#E9EDF1");
            C_SURFACE_HIGHEST = Color.parseColor("#E2E6EB");
            C_ON_SURFACE_VARIANT = Color.parseColor("#60616A");
            C_OUTLINE = Color.parseColor("#8E909A");
            C_OUTLINE_VARIANT = Color.parseColor("#E3E5EA");
            C_CARD = Color.parseColor("#FFFFFF");
            C_BORDER = Color.parseColor("#E6E7EC");
            C_ACCENT = Color.parseColor("#A8763E");
            C_ACCENT_SOFT = Color.parseColor("#F7EFE5");
            C_ERROR = Color.parseColor("#D9382E");
            C_ERROR_CONTAINER = Color.parseColor("#FFE3E0");
            C_ON_ERROR_CONTAINER = Color.parseColor("#6B1610");
            C_SUCCESS = Color.parseColor("#15803D");
            C_WARN = Color.parseColor("#B25E00");
            C_DOT_ONLINE = Color.parseColor("#1FA668");
            C_HERO_TOP = Color.parseColor("#FFFFFF");
            C_HERO_BOTTOM = Color.parseColor("#EBF3F7");
            C_ACTION = Color.parseColor("#111113");
            C_ON_ACTION = Color.parseColor("#FFFFFF");
            C_CONSOLE_BG = Color.parseColor("#101820");
            C_CONSOLE_SUB = Color.parseColor("#B9F4FA");
            C_ON_CONSOLE = Color.parseColor("#F3F4F6");
        }
        M3SwitchView.applyPalette(C_SURFACE_CONTAINER, C_PRIMARY, C_OUTLINE, C_ON_PRIMARY);
        try {
            WindowManager.LayoutParams wp = getWindow().getAttributes();
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                android.view.WindowInsetsController c = getWindow().getInsetsController();
                if (c != null) {
                    int ap = dark ? 0 : android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                            | android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                    c.setSystemBarsAppearance(ap,
                            android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                                    | android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS);
                }
            } else {
                View decor = getWindow().getDecorView();
                int flags = decor.getSystemUiVisibility();
                if (dark) {
                    flags &= ~View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                    flags &= ~View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                } else {
                    flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                    flags |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                }
                decor.setSystemUiVisibility(flags);
            }
            getWindow().setStatusBarColor(C_SURFACE);
            getWindow().setNavigationBarColor(C_SURFACE);
        } catch (Exception ignored) {
        }
    }

    private int rippleTint() {
        return Color.argb(28, Color.red(C_PRIMARY), Color.green(C_PRIMARY), Color.blue(C_PRIMARY));
    }

    private int hintTint() {
        return Color.argb(140, Color.red(C_ON_SURFACE_VARIANT), Color.green(C_ON_SURFACE_VARIANT),
                Color.blue(C_ON_SURFACE_VARIANT));
    }

    private GradientDrawable heroBackground(float radiusDp) {
        GradientDrawable d = new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                new int[]{C_HERO_TOP, C_HERO_BOTTOM});
        d.setCornerRadius(dp(radiusDp));
        d.setStroke(Math.max(1, dp(1)), C_BORDER);
        return d;
    }

    private GradientDrawable consoleBackground(float radiusDp) {
        GradientDrawable d = new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                new int[]{C_CONSOLE_BG, C_HERO_BOTTOM});
        d.setCornerRadius(dp(radiusDp));
        d.setStroke(Math.max(1, dp(1)), C_BORDER);
        return d;
    }

    // ---------- 基础样式 ----------

    private int dp(float v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private GradientDrawable roundRect(int fillColor, float radiusDp, int strokeColor, float strokeDp) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fillColor);
        d.setCornerRadius(dp(radiusDp));
        if (strokeDp > 0f) d.setStroke(Math.max(1, dp(strokeDp)), strokeColor);
        return d;
    }

    private GradientDrawable circle(int fillColor) {
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);
        d.setColor(fillColor);
        return d;
    }

    private Drawable ripple(Drawable content, int rippleColor) {
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), content, null);
    }

    private Drawable circleRipple(int rippleColor) {
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), circle(Color.TRANSPARENT), circle(Color.WHITE));
    }

    private TextView tv(String s, float sp, int color, boolean medium) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        if (medium) t.setTypeface(Typeface.DEFAULT_BOLD);
        return t;
    }

    private TextView mono(String s, float sp, int color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        t.setTypeface(Typeface.MONOSPACE);
        return t;
    }

    private ImageView icon(int res, float sizeDp, int tint) {
        ImageView iv = new ImageView(this);
        iv.setImageResource(res);
        iv.setImageTintList(ColorStateList.valueOf(tint));
        iv.setScaleType(ImageView.ScaleType.FIT_CENTER);
        return iv;
    }

    private ImageView iconButton(int res, float sizeDp, int tint, String desc, View.OnClickListener l) {
        ImageView iv = icon(res, sizeDp, tint);
        iv.setContentDescription(desc);
        iv.setPadding(dp((44f - sizeDp) / 2f), dp((44f - sizeDp) / 2f), dp((44f - sizeDp) / 2f), dp((44f - sizeDp) / 2f));
        iv.setBackground(circleRipple(rippleTint()));
        bindTap(iv, desc, l);
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(44), dp(44)));
        return iv;
    }

    private void toast(String msg) {
        Toast.makeText(this, msg, Toast.LENGTH_SHORT).show();
    }

    // ---------- 壳层 ----------

    private void buildShell() {
        FrameLayout frame = new FrameLayout(this);
        frame.setBackgroundColor(C_SURFACE);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);

        appBarHost = new LinearLayout(this);
        appBarHost.setOrientation(LinearLayout.VERTICAL);
        root.addView(appBarHost, new LinearLayout.LayoutParams(MATCH, dp(60)));

        searchHost = new LinearLayout(this);
        searchHost.setOrientation(LinearLayout.VERTICAL);
        searchHost.setBackgroundColor(C_SURFACE);
        searchHost.setPadding(dp(16), dp(2), dp(16), dp(10));
        searchHost.setVisibility(View.GONE);
        buildSearchBar();
        root.addView(searchHost, new LinearLayout.LayoutParams(MATCH, WRAP));

        contentScroll = new ScrollView(this);
        contentScroll.setFillViewport(true);
        contentScroll.setBackgroundColor(C_SURFACE);
        contentScroll.setVerticalScrollBarEnabled(false);
        contentHost = new LinearLayout(this);
        contentHost.setOrientation(LinearLayout.VERTICAL);
        contentHost.setPadding(dp(16), dp(2), dp(16), dp(40));
        contentScroll.addView(contentHost, new FrameLayout.LayoutParams(MATCH, WRAP));
        root.addView(contentScroll, new LinearLayout.LayoutParams(MATCH, 0, 1f));

        navHost = new LinearLayout(this);
        navHost.setOrientation(LinearLayout.HORIZONTAL);
        navHost.setGravity(Gravity.TOP);
        navHost.setBackground(roundRect(C_CARD, 28, C_BORDER, 1f));
        navHost.setElevation(dp(10));
        navHost.setPadding(dp(6), dp(8), dp(6), dp(8));
        LinearLayout.LayoutParams navLp = new LinearLayout.LayoutParams(MATCH, dp(68));
        navLp.leftMargin = dp(14);
        navLp.rightMargin = dp(14);
        navLp.bottomMargin = dp(10);
        root.addView(navHost, navLp);

        frame.addView(root, new FrameLayout.LayoutParams(MATCH, MATCH));

        // 非阻塞加载动画：悬浮在底部导航上方，只做视觉反馈，不拦截触摸
        tapLoading = new LinearLayout(this);
        tapLoading.setOrientation(LinearLayout.HORIZONTAL);
        tapLoading.setGravity(Gravity.CENTER_VERTICAL);
        tapLoading.setPadding(dp(14), dp(9), dp(16), dp(9));
        tapLoading.setBackground(roundRect(C_CARD, 24, C_OUTLINE_VARIANT, 1f));
        tapLoading.setElevation(dp(10));
        ProgressBar tapSpin = new ProgressBar(this, null, android.R.attr.progressBarStyleSmall);
        tapSpin.setIndeterminate(true);
        tapSpin.setIndeterminateTintList(ColorStateList.valueOf(C_PRIMARY));
        tapLoading.addView(tapSpin, new LinearLayout.LayoutParams(dp(18), dp(18)));
        tapLoadingText = tv("正在处理…", 12.5f, C_ON_SURFACE, true);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(WRAP, WRAP);
        tlp.leftMargin = dp(8);
        tapLoading.addView(tapLoadingText, tlp);
        tapLoading.setVisibility(View.GONE);
        tapLoading.setAlpha(0f);
        tapLoading.setClickable(false);
        tapLoading.setFocusable(false);
        FrameLayout.LayoutParams tapLp = new FrameLayout.LayoutParams(WRAP, WRAP,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        tapLp.bottomMargin = dp(94);
        frame.addView(tapLoading, tapLp);
        tapHide = () -> {
            if (tapLoading == null) return;
            tapLoading.animate().alpha(0f).setDuration(180)
                    .withEndAction(() -> { if (tapLoading != null) tapLoading.setVisibility(View.GONE); })
                    .start();
        };

        setContentView(frame);
    }

    /** 任意按钮点击后弹出短暂的非阻塞加载胶囊；不改变页面状态，也不阻断继续操作。 */
    private void pulseTapLoading(String label) {
        if (tapLoading == null || tapLoadingText == null) return;
        String clean = label == null ? "" : label.trim();
        if (clean.length() > 7) clean = clean.substring(0, 7);
        if (clean.isEmpty()) clean = "操作";
        tapLoadingText.setText("正在处理：" + clean + "…");
        tapHandler.removeCallbacks(tapHide);
        tapLoading.animate().cancel();
        tapLoading.setAlpha(1f);
        tapLoading.setVisibility(View.VISIBLE);
        tapHandler.postDelayed(tapHide, 900);
    }

    private void bindTap(View v, String label, View.OnClickListener l) {
        v.setOnClickListener(x -> {
            pulseTapLoading(label);
            l.onClick(x);
        });
    }

    private void buildSearchBar() {
        searchBar = new LinearLayout(this);
        searchBar.setOrientation(LinearLayout.HORIZONTAL);
        searchBar.setGravity(Gravity.CENTER_VERTICAL);
        searchBar.setPadding(dp(16), 0, dp(8), 0);
        searchBar.setLayoutParams(new LinearLayout.LayoutParams(MATCH, dp(50)));

        ImageView searchIcon = icon(R.drawable.ic_search, 20, C_PRIMARY);
        searchBar.addView(searchIcon, new LinearLayout.LayoutParams(dp(22), dp(22)));

        searchInput = new EditText(this);
        searchInput.setBackground(null);
        searchInput.setSingleLine(true);
        searchInput.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        searchInput.setInputType(InputType.TYPE_CLASS_TEXT);
        searchInput.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f);
        searchInput.setTextColor(C_ON_SURFACE);
        searchInput.setHintTextColor(hintTint());
        searchInput.setPadding(dp(10), 0, 0, 0);
        searchInput.setIncludeFontPadding(false);
        LinearLayout.LayoutParams inputLp = new LinearLayout.LayoutParams(0, MATCH, 1f);
        inputLp.leftMargin = dp(10);
        searchBar.addView(searchInput, inputLp);

        searchClear = new FrameLayout(this);
        ImageView clearIcon = icon(R.drawable.ic_close, 19, C_ON_SURFACE_VARIANT);
        searchClear.addView(clearIcon, new FrameLayout.LayoutParams(dp(19), dp(19), Gravity.CENTER));
        searchClear.setBackground(circleRipple(rippleTint()));
        searchClear.setContentDescription("清除搜索");
        searchClear.setOnClickListener(v -> {
            searchInput.setText("");
            searchInput.requestFocus();
        });
        searchBar.addView(searchClear, new LinearLayout.LayoutParams(dp(36), dp(36)));

        searchInput.setOnFocusChangeListener((v, hasFocus) -> {
            searchFocused = hasFocus;
            updateSearchStyle();
        });
        searchInput.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
            @Override public void afterTextChanged(Editable s) {
                String q = s == null ? "" : s.toString();
                if (searchQuery.equals(q)) return;
                searchQuery = q;
                updateSearchStyle();
                renderContentOnly();
            }
        });

        searchHost.addView(searchBar);
    }

    private void updateSearchStyle() {
        if (searchBar == null) return;
        searchBar.setBackground(roundRect(C_CARD, 18,
                searchFocused ? C_PRIMARY : C_OUTLINE_VARIANT, searchFocused ? 1.6f : 1f));
        searchBar.setElevation(dp(searchFocused ? 3 : 1));
        if (searchClear != null) searchClear.setVisibility(searchQuery.isEmpty() ? View.GONE : View.VISIBLE);
    }

    // ---------- 渲染：顶栏 / 搜索 / FAB / 导航 ----------

    private String tabTitle() {
        switch (tab) {
            case TAB_DEVICES: return "设备";
            case TAB_PORTAL: return "校园网门户";
            case TAB_SERVICE: return "自助服务";
            case TAB_LOGS: return "运行日志";
            case TAB_ABOUT: return "关于";
            case TAB_REPORTS: return "守护报告";
            case TAB_MORE: return "更多功能";
            default: return "总览";
        }
    }

    private void renderAll() {
        renderTopBar();
        renderSearchBar();
        renderNav();
        renderContentOnly();
    }

    private void renderTopBar() {
        appBarHost.removeAllViews();
        boolean contextual = tab == TAB_DEVICES && !selectedIds.isEmpty();
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        if (contextual) {
            bar.setBackgroundColor(C_PRIMARY);
            bar.setPadding(dp(6), 0, dp(6), 0);
            bar.addView(iconButton(R.drawable.ic_back, 22, C_ON_PRIMARY, "退出选择", v -> {
                selectedIds.clear();
                renderAll();
            }));
            TextView title = tv("已选择 " + selectedIds.size() + " 台设备", 17f, C_ON_PRIMARY, true);
            title.setSingleLine(true);
            title.setEllipsize(TextUtils.TruncateAt.END);
            LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(0, WRAP, 1f);
            tlp.leftMargin = dp(4);
            bar.addView(title, tlp);
            bar.addView(iconButton(R.drawable.ic_shield, 21, C_ON_PRIMARY, "取消无感认证", v -> confirmBatch("cancel_nosense")));
            bar.addView(iconButton(R.drawable.ic_power, 21, C_ON_PRIMARY, "强制下线", v -> confirmBatch("kick")));
        } else {
            bar.setBackgroundColor(C_SURFACE);
            bar.setPadding(dp(16), 0, dp(4), 0);
            if (tab == TAB_OVERVIEW) {
                FrameLayout mark = new FrameLayout(this);
                mark.setBackground(roundRect(C_CARD, 12, C_BORDER, 1f));
                mark.addView(icon(R.drawable.ic_brand, 22, C_PRIMARY),
                        new FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER));
                bar.addView(mark, new LinearLayout.LayoutParams(dp(40), dp(40)));
                LinearLayout brandTxt = new LinearLayout(this);
                brandTxt.setOrientation(LinearLayout.VERTICAL);
                brandTxt.setPadding(dp(10), 0, 0, 0);
                brandTxt.addView(tv("CampusGuard", 17.5f, C_ON_SURFACE, true));
                String user = config().optString("username", "");
                brandTxt.addView(tv(user.isEmpty() ? "校园网守护中" : user + " · 校园网守护中",
                        11.5f, C_ON_SURFACE_VARIANT, false));
                bar.addView(brandTxt, new LinearLayout.LayoutParams(0, WRAP, 1f));
                bar.addView(iconButton(R.drawable.ic_refresh, 21, C_ON_SURFACE_VARIANT, "立即探测", v -> probeNow()));
                bar.addView(iconButton(R.drawable.ic_more, 21, C_ON_SURFACE_VARIANT, "更多", v -> showMoreMenu()));
            } else {
                TextView title = tv(tabTitle(), 21f, C_ON_SURFACE, true);
                title.setSingleLine(true);
                bar.addView(title, new LinearLayout.LayoutParams(0, WRAP, 1f));
                if (tab == TAB_DEVICES || tab == TAB_LOGS) {
                    bar.addView(iconButton(R.drawable.ic_refresh, 21, C_ON_SURFACE_VARIANT, "刷新", v -> onTopRefresh()));
                }
                bar.addView(iconButton(R.drawable.ic_more, 21, C_ON_SURFACE_VARIANT, "更多", v -> showMoreMenu()));
            }
        }
        appBarHost.addView(bar, new LinearLayout.LayoutParams(MATCH, MATCH));
    }

    private void onTopRefresh() {
        if (tab == TAB_DEVICES) loadDevices();
        else refreshLogs();
    }

    private void renderSearchBar() {
        boolean visible = tab == TAB_DEVICES || tab == TAB_LOGS;
        searchHost.setVisibility(visible ? View.VISIBLE : View.GONE);
        if (!visible) {
            searchFocused = false;
            return;
        }
        searchInput.setHint(tab == TAB_DEVICES ? "搜索设备名、IP 或 MAC" : "搜索日志关键词");
        updateSearchStyle();
    }

    private void renderNav() {
        navHost.removeAllViews();
        // 底部导航只保留 4 个高频一级入口；自助服务、守护报告、运行日志与关于收进「更多」，
        // 避免 7 个入口在窄屏上挤压和误触。
        int[] icons = {R.drawable.ic_home, R.drawable.ic_devices, R.drawable.ic_lock,
                R.drawable.ic_more};
        String[] labels = {"总览", "设备", "门户", "更多"};
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            boolean active = idx < 3 ? tab == idx : tab >= TAB_SERVICE;
            LinearLayout item = new LinearLayout(this);
            item.setOrientation(LinearLayout.VERTICAL);
            item.setGravity(Gravity.CENTER_HORIZONTAL);
            item.setContentDescription(labels[i]);
            item.setBackground(ripple(roundRect(Color.TRANSPARENT, 14, 0, 0), rippleTint()));
            item.setOnClickListener(v -> switchTab(idx == 3 ? TAB_MORE : idx));

            FrameLayout pill = new FrameLayout(this);
            pill.setBackground(roundRect(active ? C_SECONDARY_CONTAINER : Color.TRANSPARENT, 14, 0, 0));
            ImageView iv = icon(icons[i], 18, active ? C_ON_SECONDARY_CONTAINER : C_ON_SURFACE_VARIANT);
            pill.addView(iv, new FrameLayout.LayoutParams(dp(18), dp(18), Gravity.CENTER));
            item.addView(pill, new LinearLayout.LayoutParams(dp(40), dp(28)));

            TextView label = tv(labels[i], 11f, active ? C_PRIMARY : C_ON_SURFACE_VARIANT, active);
            LinearLayout.LayoutParams llp = new LinearLayout.LayoutParams(WRAP, WRAP);
            llp.topMargin = dp(3);
            item.addView(label, llp);

            navHost.addView(item, new LinearLayout.LayoutParams(0, WRAP, 1f));
        }
    }

    private void switchTab(int idx) {
        tab = idx;
        selectedIds.clear();
        searchQuery = "";
        if (searchInput != null) searchInput.setText("");
        renderAll();
        contentScroll.post(() -> contentScroll.scrollTo(0, 0));
    }

    private void renderContentOnly() {
        int keep = contentScroll.getScrollY();
        contentHost.removeAllViews();
        switch (tab) {
            case TAB_DEVICES: buildDevices(); break;
            case TAB_PORTAL: buildPortal(); break;
            case TAB_SERVICE: buildService(); break;
            case TAB_LOGS: buildLogs(); break;
            case TAB_ABOUT: buildAbout(); break;
            case TAB_REPORTS: buildReports(); break;
            case TAB_MORE: buildMore(); break;
            default: buildOverview(); break;
        }
        contentScroll.post(() -> contentScroll.scrollTo(0, keep));
    }

    // ---------- 数据辅助 ----------

    private JSONObject state() {
        return snapshot != null ? snapshot.optJSONObject("state") : null;
    }

    private JSONObject config() {
        JSONObject c = snapshot != null ? snapshot.optJSONObject("config") : null;
        return c != null ? c : new JSONObject();
    }

    private long stateLong(String key) {
        JSONObject s = state();
        return s != null ? s.optLong(key, 0L) : 0L;
    }

    private int deviceCount() {
        JSONArray arr = devices != null ? devices.optJSONArray("devices") : null;
        return arr != null ? arr.length() : 0;
    }

    private String statusKey() {
        String s = snapshot != null ? snapshot.optString("status", "") : "";
        if ("online".equals(s) || "portal".equals(s) || "linkdown".equals(s)) return s;
        String label = snapshot != null ? snapshot.optString("status_label", "") : "";
        if ("在线".equals(label)) return "online";
        if ("需要认证".equals(label) || "门户拦截".equals(label)) return "portal";
        if ("断网".equals(label) || "链路断开".equals(label) || "链路中断".equals(label)) return "linkdown";
        return "unknown";
    }

    private String sessionKey() {
        String s = snapshot != null ? snapshot.optString("session_status", "") : "";
        if ("valid".equals(s) || "expired".equals(s) || "unknown".equals(s)) return s;
        switch (statusKey()) {
            case "online": {
                JSONObject st = state();
                return st != null && st.optJSONObject("account") != null ? "valid" : "unknown";
            }
            case "portal": return "expired";
            default: return "unknown";
        }
    }

    private String statusTitle() {
        switch (statusKey()) {
            case "online": return "valid".equals(sessionKey()) ? "已连接校园网" : "网络已连通";
            case "portal": return "需要认证";
            case "linkdown": return "链路断开";
            default: return "待探测";
        }
    }

    private int statusColor() {
        switch (statusKey()) {
            case "online": return C_SUCCESS;
            case "portal": return C_WARN;
            case "linkdown": return C_ERROR;
            default: return C_ON_SURFACE_VARIANT;
        }
    }

    private int statusDotColor() {
        switch (statusKey()) {
            case "online": return C_DOT_ONLINE;
            case "portal": return C_WARN;
            case "linkdown": return C_ERROR;
            default: return C_OUTLINE;
        }
    }

    private String statusEyebrow() {
        switch (statusKey()) {
            case "online": return "valid".equals(sessionKey()) ? "已连接 · 校园网" : "网络已连通 · 会话未确认";
            case "portal": return "待认证 · 被门户拦截";
            case "linkdown": return "离线 · 链路不可达";
            default: return "待探测 · 尚未检测";
        }
    }

    private String formatUptime(long sec) {
        if (sec < 60) return "不足 1 分钟";
        long days = sec / 86400;
        long hours = (sec % 86400) / 3600;
        long mins = (sec % 3600) / 60;
        StringBuilder sb = new StringBuilder();
        if (days > 0) sb.append(days).append(" 天 ");
        if (hours > 0) sb.append(hours).append(" 小时 ");
        if (mins > 0 || sb.length() == 0) sb.append(mins).append(" 分");
        return sb.toString().trim();
    }

    private String bannerSubtitle() {
        String detail = snapshot != null ? snapshot.optString("detail", "") : "";
        String d = detail.isEmpty() ? "尚未探测网络" : detail;
        return d + " · 已稳定守护 " + formatUptime(stateLong("uptime_sec"));
    }

    private String accountValue(String key) {
        JSONObject s = state();
        JSONObject acc = s != null ? s.optJSONObject("account") : null;
        return acc != null ? acc.optString(key, "") : "";
    }

    private boolean isCookieImported(JSONObject cfg) {
        return cfg != null && !cfg.optString("self_service_cookie", "").trim().isEmpty();
    }

    private String sessionValue() {
        String label = snapshot != null ? snapshot.optString("session_label", "") : "";
        if (!label.trim().isEmpty()) return label;
        switch (sessionKey()) {
            case "valid": return "有效";
            case "expired": return "需要重新认证";
            default: return "linkdown".equals(statusKey()) ? "不可达" : "待确认";
        }
    }

    private int sessionColor() {
        switch (sessionKey()) {
            case "valid": return C_SUCCESS;
            case "expired": return C_WARN;
            default: return "linkdown".equals(statusKey()) ? C_ERROR : C_ON_SURFACE_VARIANT;
        }
    }

    private String schoolName(String id) {
        JSONArray schools = snapshot != null ? snapshot.optJSONArray("schools") : null;
        if (schools != null && !TextUtils.isEmpty(id)) {
            for (int i = 0; i < schools.length(); i++) {
                JSONObject s = schools.optJSONObject(i);
                if (s != null && id.equals(s.optString("id"))) return s.optString("name", id);
            }
        }
        return "";
    }

    private String schoolPortal(String id) {
        JSONArray schools = snapshot != null ? snapshot.optJSONArray("schools") : null;
        if (schools != null && !TextUtils.isEmpty(id)) {
            for (int i = 0; i < schools.length(); i++) {
                JSONObject s = schools.optJSONObject(i);
                if (s != null && id.equals(s.optString("id"))) return s.optString("portal_base", "");
            }
        }
        return "";
    }

    // ---------- 总览页 ----------

    private void buildOverview() {
        JSONObject cfg = config();
        JSONObject st = state();

        // Hero 卡
        LinearLayout hero = new LinearLayout(this);
        hero.setOrientation(LinearLayout.VERTICAL);
        hero.setBackground(heroBackground(22));
        hero.setElevation(dp(2));
        hero.setPadding(dp(20), dp(20), dp(20), dp(18));

        LinearLayout eyebrow = new LinearLayout(this);
        eyebrow.setOrientation(LinearLayout.HORIZONTAL);
        eyebrow.setGravity(Gravity.CENTER_VERTICAL);
        View dot = new View(this);
        dot.setBackground(circle(statusDotColor()));
        eyebrow.addView(dot, new LinearLayout.LayoutParams(dp(8), dp(8)));
        TextView eb = tv(statusEyebrow(), 12.5f, C_ON_SURFACE_VARIANT, true);
        LinearLayout.LayoutParams eblp = new LinearLayout.LayoutParams(WRAP, WRAP);
        eblp.leftMargin = dp(8);
        eyebrow.addView(eb, eblp);
        hero.addView(eyebrow);

        TextView h3 = tv(statusTitle(), 28f, C_ON_SURFACE, true);
        LinearLayout.LayoutParams h3lp = new LinearLayout.LayoutParams(WRAP, WRAP);
        h3lp.topMargin = dp(8);
        hero.addView(h3, h3lp);

        TextView sub = tv(bannerSubtitle(), 13.5f, C_ON_SURFACE_VARIANT, false);
        sub.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams subLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        subLp.topMargin = dp(4);
        hero.addView(sub, subLp);

        // 当前校园网身份：高清校徽 + 学校名 + 已连接 SSID
        String schoolIdNow = cfg.optString("school_id", "");
        String campusName = schoolName(schoolIdNow);
        String ssid = snapshot != null ? snapshot.optString("wifi_ssid", "") : "";
        boolean wifiOn = snapshot != null && snapshot.optBoolean("wifi_connected", false);
        LinearLayout campus = new LinearLayout(this);
        campus.setOrientation(LinearLayout.HORIZONTAL);
        campus.setGravity(Gravity.CENTER_VERTICAL);
        campus.setPadding(dp(10), dp(8), dp(12), dp(8));
        campus.setBackground(roundRect(C_CARD, 16, C_BORDER, 1f));

        FrameLayout logoBox = new FrameLayout(this);
        logoBox.setBackground(roundRect(C_SURFACE_LOW, 11, C_BORDER, 0.8f));
        if (schoolLogoBitmap != null && schoolIdNow.equals(schoolLogoForId)) {
            ImageView logo = new ImageView(this);
            logo.setScaleType(ImageView.ScaleType.FIT_CENTER);
            logo.setImageBitmap(schoolLogoBitmap);
            logo.setPadding(dp(3), dp(3), dp(3), dp(3));
            logoBox.addView(logo, new FrameLayout.LayoutParams(MATCH, MATCH));
        } else {
            logoBox.addView(icon(R.drawable.ic_brand, 22, C_PRIMARY),
                    new FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER));
        }
        campus.addView(logoBox, new LinearLayout.LayoutParams(dp(46), dp(46)));

        LinearLayout campusTxt = new LinearLayout(this);
        campusTxt.setOrientation(LinearLayout.VERTICAL);
        campusTxt.addView(tv("当前校园网", 10.5f, C_PRIMARY, true));
        TextView schoolTv = tv(campusName.isEmpty() ? "未选择学校" : campusName, 14.5f, C_ON_SURFACE, true);
        schoolTv.setSingleLine(true);
        schoolTv.setEllipsize(TextUtils.TruncateAt.END);
        campusTxt.addView(schoolTv);
        if (!TextUtils.isEmpty(ssid)) {
            TextView ssidTv = tv(ssid + (wifiOn ? " · 已连接" : " · 未连接"), 11f,
                    wifiOn ? C_ON_SURFACE_VARIANT : C_ACCENT, false);
            ssidTv.setSingleLine(true);
            campusTxt.addView(ssidTv);
        }
        LinearLayout.LayoutParams ctxLp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        ctxLp.leftMargin = dp(10);
        campus.addView(campusTxt, ctxLp);
        if (!wifiOn) {
            TextView badge = tv("未连接", 10.5f, C_ACCENT, true);
            badge.setBackground(roundRect(C_ACCENT_SOFT, 8, 0, 0));
            badge.setPadding(dp(8), dp(3), dp(8), dp(3));
            campus.addView(badge, new LinearLayout.LayoutParams(WRAP, WRAP));
        }
        LinearLayout.LayoutParams campusLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        campusLp.topMargin = dp(14);
        hero.addView(campus, campusLp);

        // 指标行
        LinearLayout metrics = new LinearLayout(this);
        metrics.setOrientation(LinearLayout.HORIZONTAL);
        metrics.setPadding(0, dp(12), 0, dp(14));
        LinearLayout.LayoutParams mlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        mlp.topMargin = dp(16);
        addMetric(metrics, String.valueOf(stateLong("checks")), "探测次数", false);
        addMetric(metrics, devicesSynced ? String.valueOf(deviceCount()) : "—", "在线设备", true);
        addMetric(metrics, String.valueOf(stateLong("heals")), "自愈次数", true);
        hero.addView(metrics, mlp);

        LinearLayout heroActions = new LinearLayout(this);
        heroActions.setOrientation(LinearLayout.HORIZONTAL);
        heroActions.setGravity(Gravity.CENTER_VERTICAL);
        View probeBtn = filledButton("立即重连", R.drawable.ic_bolt, false, v -> reconnectNow());
        TextView portalBtn = outlinedButton("门户登录", v -> switchTab(TAB_PORTAL));
        heroActions.addView(probeBtn, new LinearLayout.LayoutParams(0, dp(48), 1.25f));
        LinearLayout.LayoutParams pblp = new LinearLayout.LayoutParams(0, dp(48), 1f);
        pblp.leftMargin = dp(10);
        heroActions.addView(portalBtn, pblp);
        LinearLayout.LayoutParams halp = new LinearLayout.LayoutParams(MATCH, WRAP);
        halp.topMargin = dp(2);
        hero.addView(heroActions, halp);
        contentHost.addView(hero, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 动态统计 + 倒计时
        contentHost.addView(buildLiveStatsCard(), new LinearLayout.LayoutParams(MATCH, WRAP));

        // 连接医生：与桌面端共用同一套 9 态连接状态机诊断
        contentHost.addView(buildDoctorCard(), new LinearLayout.LayoutParams(MATCH, WRAP));

        // 守护
        contentHost.addView(sectionTitle("守护", "后台守护进程"));
        LinearLayout guardList = new LinearLayout(this);
        guardList.setOrientation(LinearLayout.VERTICAL);
        guardList.addView(switchRow(cfg, "enabled", R.drawable.ic_bolt, "自动探测与自愈", "关闭后停止周期探测与自动登录，仅保留手动探测"));
        guardList.addView(switchRow(cfg, "keepalive", R.drawable.ic_shield, "会话保活", "关闭后不再定期刷新在线会话与账号信息"));
        guardList.addView(switchRow(cfg, "wifi_reconnect", R.drawable.ic_wifi, "Wi‑Fi 链路重连", "关闭后链路断开不再尝试重连校园 Wi‑Fi"));
        guardList.addView(switchRow(cfg, "notify", R.drawable.ic_bell, "系统通知", "关闭后不再推送自愈结果与异常提醒"));
        contentHost.addView(guardList, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 账号
        contentHost.addView(sectionTitle("账号", "自动续期"));
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(roundRect(C_CARD, 22, C_BORDER, 1f));
        card.setElevation(dp(2));
        card.setPadding(dp(8), dp(6), dp(8), dp(6));
        String user = cfg.optString("username", "");
        String school = schoolName(cfg.optString("school_id", ""));
        String accName = accountValue("user_name");
        addKv(card, "学号", user.isEmpty() ? (accName.isEmpty() ? "未配置" : accName) : user, C_ON_SURFACE, true);
        addKv(card, "学校", school.isEmpty() ? "未选择" : school, C_ON_SURFACE, true);
        addKv(card, "会话", sessionValue(), sessionColor(), true);
        String ip = accountValue("user_ip");
        if (!ip.isEmpty()) addKv(card, "IP 地址", ip, C_ON_SURFACE, false);
        String pkg = accountValue("user_package");
        if (!pkg.isEmpty()) addKv(card, "套餐", pkg, C_ON_SURFACE, false);
        if ("来自自助服务会话".equals(accountValue("welcome_tip"))) {
            addKv(card, "信息来源", "自助服务会话", C_ON_SURFACE_VARIANT, false);
        }
        contentHost.addView(card, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 最近动态（真实日志尾部）
        contentHost.addView(sectionTitle("最近动态", st != null ? "最新 " + Math.min(5, logLines().size()) + " 条" : "暂无"));
        List<LogEntry> logs = logEntries(5);
        if (logs.isEmpty()) {
            LinearLayout empty = emptyView("暂无运行日志", "点击顶部刷新或等待自动探测后这里会出现记录");
            contentHost.addView(empty, new LinearLayout.LayoutParams(MATCH, WRAP));
        } else {
            LinearLayout logCard = new LinearLayout(this);
            logCard.setOrientation(LinearLayout.VERTICAL);
            logCard.setBackground(roundRect(C_CARD, 22, C_BORDER, 1f));
            logCard.setElevation(dp(2));
            logCard.setPadding(dp(6), dp(2), dp(6), dp(2));
            for (int i = 0; i < logs.size(); i++) {
                if (i > 0) {
                    View div = new View(this);
                    div.setBackgroundColor(C_BORDER);
                    LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1)));
                    dlp.leftMargin = dp(14);
                    dlp.rightMargin = dp(14);
                    logCard.addView(div, dlp);
                }
                logCard.addView(logRow(logs.get(i)));
            }
            contentHost.addView(logCard, new LinearLayout.LayoutParams(MATCH, WRAP));
        }
    }

    // ---------- 连接医生（跨端统一 diagnosis） ----------

    private String layerLabel(String layer) {
        switch (layer == null ? "" : layer) {
            case "link": return "链路层";
            case "network": return "网络层";
            case "portal": return "门户层";
            case "auth": return "认证层";
            case "arbitration": return "设备仲裁";
            default: return "探测中";
        }
    }

    private LinearLayout buildDoctorCard() {
        JSONObject diag = snapshot != null ? snapshot.optJSONObject("diagnosis") : null;
        String summary = diag != null ? diag.optString("summary", "") : "";
        if (TextUtils.isEmpty(summary)) summary = "正在确认网络状态";
        String layer = layerLabel(diag != null ? diag.optString("layer", "") : "");

        LinearLayout c = card(22, 16);
        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(icon(R.drawable.ic_shield, 18, C_PRIMARY), new LinearLayout.LayoutParams(dp(20), dp(20)));
        TextView title = tv("连接医生", 14.5f, C_ON_SURFACE, true);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        tlp.leftMargin = dp(8);
        head.addView(title, tlp);
        TextView badge = tv(layer, 10.5f, C_PRIMARY, true);
        badge.setBackground(roundRect(C_TINT_SOFT(), 8, 0, 0));
        badge.setPadding(dp(8), dp(3), dp(8), dp(3));
        head.addView(badge, new LinearLayout.LayoutParams(WRAP, WRAP));
        c.addView(head, new LinearLayout.LayoutParams(MATCH, WRAP));

        TextView sum = tv(summary, 13.5f, C_ON_SURFACE, false);
        sum.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.topMargin = dp(8);
        c.addView(sum, slp);

        long pausedUntil = snapshot != null ? snapshot.optLong("paused_until", 0L) : 0L;
        long yieldLeft = snapshot != null ? snapshot.optLong("yield_remaining_sec", 0L) : 0L;
        String guardId = snapshot != null ? snapshot.optString("guard_id", "") : "";
        if (pausedUntil > 0L) {
            TextView p = tv("自动守护已暂停，可点下方按钮恢复；网络可用性探测与保活仍持续监测。", 12f, C_WARN, false);
            LinearLayout.LayoutParams plp = new LinearLayout.LayoutParams(MATCH, WRAP);
            plp.topMargin = dp(6);
            c.addView(p, plp);
        }
        if (yieldLeft > 0L) {
            TextView y = tv("检测到同账号其他设备在线，已主动让出约 " + Math.max(1, yieldLeft / 60) + " 分钟。", 12f, C_ON_SURFACE_VARIANT, false);
            LinearLayout.LayoutParams ylp = new LinearLayout.LayoutParams(MATCH, WRAP);
            ylp.topMargin = dp(6);
            c.addView(y, ylp);
        }

        LinearLayout row1 = new LinearLayout(this);
        row1.setOrientation(LinearLayout.HORIZONTAL);
        View recheck = outlinedButton("重新检测", v -> probeNow());
        View reconnect = filledButton("立即重连", R.drawable.ic_bolt, false, v -> reconnectNow());
        row1.addView(recheck, new LinearLayout.LayoutParams(0, dp(42), 1f));
        LinearLayout.LayoutParams r2lp = new LinearLayout.LayoutParams(0, dp(42), 1f);
        r2lp.leftMargin = dp(8);
        row1.addView(reconnect, r2lp);
        LinearLayout.LayoutParams rowLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        rowLp.topMargin = dp(10);
        c.addView(row1, rowLp);

        LinearLayout row2 = new LinearLayout(this);
        row2.setOrientation(LinearLayout.HORIZONTAL);
        if (pausedUntil > 0L) {
            View resume = filledButton("恢复自动守护", R.drawable.ic_bolt, true, v -> pauseAuto("resume"));
            row2.addView(resume, new LinearLayout.LayoutParams(0, dp(42), 1f));
        } else {
            View hour = outlinedButton("暂停 1 小时", v -> pauseAuto("hour"));
            View tomorrow = outlinedButton("到明天", v -> pauseAuto("tomorrow"));
            row2.addView(hour, new LinearLayout.LayoutParams(0, dp(42), 1f));
            LinearLayout.LayoutParams t2 = new LinearLayout.LayoutParams(0, dp(42), 1f);
            t2.leftMargin = dp(8);
            row2.addView(tomorrow, t2);
        }
        LinearLayout.LayoutParams row2Lp = new LinearLayout.LayoutParams(MATCH, WRAP);
        row2Lp.topMargin = dp(8);
        c.addView(row2, row2Lp);

        if (!TextUtils.isEmpty(guardId)) {
            TextView id = mono("本机 Guard ID：" + guardId, 10.5f, C_ON_SURFACE_VARIANT);
            LinearLayout.LayoutParams ilp = new LinearLayout.LayoutParams(MATCH, WRAP);
            ilp.topMargin = dp(8);
            c.addView(id, ilp);
        }
        return c;
    }

    private void pauseAuto(String mode) {
        JSONObject p = new JSONObject();
        try { p.put("mode", mode); } catch (Exception ignored) {}
        runAsync(x -> Core.call("pause_auto", x), p.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                applySnapshot(resp.optJSONObject("data"));
                toast("resume".equals(mode) ? "已恢复自动守护" : "已暂停自动守护");
                renderAll();
            } else {
                toastError(resp);
            }
        });
    }

    // ---------- 加密配置档案迁移（与桌面 --export-archive / --import-archive 同一格式） ----------

    private void showArchiveDialog() {
        Dialog dialog = styledDialog();
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(20), dp(20), dp(20), dp(16));
        root.addView(tv("加密档案迁移", 17f, C_ON_SURFACE, true));
        TextView desc = hintText("档案包含学校、规则与账号凭据，使用口令派生密钥（PBKDF2）与 ChaCha20-Poly1305 加密；口令错误或内容被篡改时拒绝导入。请勿把口令与档案存放在同一处。");
        desc.setPadding(0, dp(5), 0, dp(12));
        root.addView(desc);

        EditText pass = new EditText(this);
        pass.setHint("档案口令（至少 6 位）");
        pass.setSingleLine(true);
        pass.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        pass.setTextColor(C_ON_SURFACE);
        pass.setHintTextColor(hintTint());
        pass.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f);
        pass.setBackground(roundRect(C_SURFACE_LOW, 12, C_OUTLINE_VARIANT, 1f));
        pass.setPadding(dp(12), dp(10), dp(12), dp(10));
        root.addView(pass, new LinearLayout.LayoutParams(MATCH, dp(48)));

        EditText text = new EditText(this);
        text.setHint("campusguard://archive?d=... 或粘贴二维码文本");
        text.setMinLines(4);
        text.setGravity(Gravity.TOP);
        text.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        text.setTextColor(C_ON_SURFACE);
        text.setHintTextColor(hintTint());
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        text.setBackground(roundRect(C_SURFACE_LOW, 12, C_OUTLINE_VARIANT, 1f));
        text.setPadding(dp(12), dp(10), dp(12), dp(10));
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(MATCH, dp(120));
        tlp.topMargin = dp(10);
        root.addView(text, tlp);
        archivePayloadInput = text;
        archiveDialog = dialog;

        TextView scanBtn = outlinedButton("扫描档案二维码", v -> requestArchiveScan());
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.topMargin = dp(10);
        root.addView(scanBtn, slp);

        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(MATCH, WRAP);
        alp.topMargin = dp(12);
        TextView exportBtn = outlinedButton("生成档案文本", v -> {
            String pw = pass.getText().toString();
            if (pw.length() < 6) { toast("口令至少需要 6 位字符"); return; }
            JSONObject p = new JSONObject();
            try { p.put("passphrase", pw); } catch (Exception ignored) {}
            runAsync(x -> Core.call("export_archive", x), p.toString(), resp -> {
                if (resp.optBoolean("ok")) {
                    JSONObject d = resp.optJSONObject("data");
                    String payload = d != null ? d.optString("qr_payload", "") : "";
                    text.setText(payload);
                    ClipboardManager clip = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
                    if (clip != null) clip.setPrimaryClip(ClipData.newPlainText("CampusGuard 加密档案", payload));
                    toast("已生成并复制档案文本（" + (d != null ? d.optInt("bytes", 0) : 0) + " 字节）");
                } else {
                    toastError(resp);
                }
            });
        });
        View importBtn = dialogPrimaryButton("导入档案", () -> {
            String pw = pass.getText().toString();
            String payload = text.getText().toString().trim();
            if (pw.length() < 6) { toast("口令至少需要 6 位字符"); return; }
            if (payload.isEmpty()) { toast("请先粘贴档案二维码文本"); return; }
            JSONObject p = new JSONObject();
            try { p.put("passphrase", pw); p.put("text", payload); } catch (Exception ignored) {}
            runAsync(x -> Core.call("import_archive", x), p.toString(), resp -> {
                if (resp.optBoolean("ok")) {
                    dialog.dismiss();
                    draftLoaded = false;
                    applySnapshot(resp.optJSONObject("data"));
                    renderAll();
                    toast("加密档案已导入");
                } else {
                    toastError(resp);
                }
            });
        });
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        actions.addView(exportBtn, blp);
        LinearLayout.LayoutParams blp2 = new LinearLayout.LayoutParams(0, WRAP, 1f);
        blp2.leftMargin = dp(8);
        actions.addView(importBtn, blp2);
        root.addView(actions, alp);
        dialog.setOnDismissListener(d -> {
            if (archiveDialog == dialog) {
                archiveDialog = null;
                archivePayloadInput = null;
            }
        });
        dialog.setContentView(root);
        dialog.show();
    }

    // ---------- 总览页动态统计与倒计时 ----------

    private LinearLayout buildLiveStatsCard() {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(roundRect(C_CARD, 22, C_BORDER, 1f));
        card.setElevation(dp(2));
        card.setPadding(dp(6), dp(2), dp(6), dp(10));
        int probeSec = snapshot != null ? snapshot.optInt("probe_interval_sec", PROBE_INTERVAL_SEC) : PROBE_INTERVAL_SEC;
        if (probeSec <= 0) probeSec = PROBE_INTERVAL_SEC;
        card.addView(sectionTitle("动态统计", guardEnabled()
                ? "每 " + probeSec + " 秒刷新" : "自动探测已暂停"));

        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setPadding(dp(14), 0, dp(14), dp(2));
        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        left.addView(tv("会话剩余倒计时", 12f, C_ON_SURFACE_VARIANT, false));
        liveCountdownText = tv("--", 21f, C_PRIMARY, true);
        liveCountdownText.setTypeface(Typeface.MONOSPACE);
        left.addView(liveCountdownText);
        head.addView(left, new LinearLayout.LayoutParams(0, WRAP, 1f));
        liveStatsMeta = tv("", 12f, C_ON_SURFACE_VARIANT, false);
        liveStatsMeta.setGravity(Gravity.END);
        head.addView(liveStatsMeta, new LinearLayout.LayoutParams(WRAP, WRAP));
        card.addView(head, new LinearLayout.LayoutParams(MATCH, WRAP));

        liveCountdownBar = liveProgress(dp(7), C_PRIMARY);
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(MATCH, dp(7));
        bp.leftMargin = dp(14);
        bp.rightMargin = dp(14);
        bp.topMargin = dp(8);
        card.addView(liveCountdownBar, bp);

        liveProbeText = tv("下次探测 -- 秒", 12.5f, C_ON_SURFACE_VARIANT, false);
        LinearLayout.LayoutParams pp = new LinearLayout.LayoutParams(MATCH, WRAP);
        pp.leftMargin = dp(14);
        pp.rightMargin = dp(14);
        pp.topMargin = dp(10);
        card.addView(liveProbeText, pp);

        liveProbeBar = liveProgress(dp(4), C_DOT_ONLINE);
        LinearLayout.LayoutParams pb = new LinearLayout.LayoutParams(MATCH, dp(4));
        pb.leftMargin = dp(14);
        pb.rightMargin = dp(14);
        pb.topMargin = dp(6);
        card.addView(liveProbeBar, pb);

        String hint = devices != null ? devices.optString("hint", "") : "";
        if (!hint.isEmpty()) {
            TextView ht = tv(hint, 11.5f, C_ON_SURFACE_VARIANT, false);
            ht.setLineSpacing(dp(2), 1f);
            LinearLayout.LayoutParams hp = new LinearLayout.LayoutParams(MATCH, WRAP);
            hp.leftMargin = dp(14);
            hp.rightMargin = dp(14);
            hp.topMargin = dp(10);
            card.addView(ht, hp);
        }
        updateLiveStats();
        return card;
    }

    private ProgressBar liveProgress(int heightDp, int tint) {
        ProgressBar bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        bar.setIndeterminate(false);
        bar.setMax(1000);
        bar.setProgress(0);
        bar.setProgressTintList(ColorStateList.valueOf(tint));
        bar.setProgressBackgroundTintList(ColorStateList.valueOf(C_SURFACE_CONTAINER));
        return bar;
    }

    private ValueAnimator animateProgress(ProgressBar bar, ValueAnimator prev, int target) {
        if (bar == null) return prev;
        if (prev != null) prev.cancel();
        ValueAnimator anim = ValueAnimator.ofInt(bar.getProgress(), Math.max(0, Math.min(1000, target)));
        anim.setDuration(900);
        anim.addUpdateListener(a -> bar.setProgress((Integer) a.getAnimatedValue()));
        anim.start();
        return anim;
    }

    private long parseLeavingSecs(String text) {
        if (text == null || text.isEmpty()) return 0;
        long total = 0;
        long num = 0;
        boolean hasNum = false;
        for (int i = 0; i < text.length(); i++) {
            char ch = text.charAt(i);
            if (ch >= '0' && ch <= '9') {
                num = num * 10 + (ch - '0');
                hasNum = true;
            } else if (hasNum) {
                long mult = ch == '天' ? 86400L : ch == '小' ? 3600L : ch == '分' ? 60L : ch == '秒' ? 1L : 0L;
                if (mult > 0) {
                    total += num * mult;
                    num = 0;
                    hasNum = false;
                }
            }
        }
        return total;
    }

    private String formatCountdown(long sec) {
        long d = sec / 86400;
        long h = (sec % 86400) / 3600;
        long m = (sec % 3600) / 60;
        long s = sec % 60;
        return d > 0
                ? String.format(Locale.getDefault(), "%d天 %02d:%02d:%02d", d, h, m, s)
                : String.format(Locale.getDefault(), "%02d:%02d:%02d", h, m, s);
    }

    private void syncCountdownBase(JSONObject data) {
        long total = data != null ? data.optLong("max_leaving_secs", 0) : 0;
        if (total <= 0) total = parseLeavingSecs(accountValue("max_leaving_time"));
        if (total <= 0) return;
        if (countdownTotalSec == total && countdownBaseMs > 0) return;
        countdownTotalSec = total;
        countdownBaseMs = SystemClock.elapsedRealtime();
    }

    private void updateLiveStats() {
        if (liveCountdownText == null || liveProbeText == null) return;
        JSONObject s = snapshot;
        long total = countdownTotalSec > 0 ? countdownTotalSec
                : (s != null ? s.optLong("max_leaving_secs", 0) : 0);
        if (total <= 0) total = parseLeavingSecs(accountValue("max_leaving_time"));
        long elapsed = countdownBaseMs > 0 ? (SystemClock.elapsedRealtime() - countdownBaseMs) / 1000 : 0;
        long left = Math.max(0, total - Math.max(0, elapsed));
        liveCountdownText.setText(total > 0
                ? (left > 0 ? formatCountdown(left) : "会话已到期")
                : "等待账号信息");
        liveCountdownAnim = animateProgress(liveCountdownBar, liveCountdownAnim,
                total > 0 ? (int) Math.round(left * 1000.0 / total) : 0);

        if (!guardEnabled()) {
            liveProbeText.setText("自动探测与自愈已关闭 · 仅手动探测");
            liveProbeAnim = animateProgress(liveProbeBar, liveProbeAnim, 0);
        } else {
            long tickElapsed = overviewTickerStart > 0
                    ? (SystemClock.elapsedRealtime() - overviewTickerStart) / 1000 : 0;
            int interval = s != null ? s.optInt("probe_interval_sec", PROBE_INTERVAL_SEC) : PROBE_INTERVAL_SEC;
            if (interval <= 0) interval = PROBE_INTERVAL_SEC;
            int remain = (int) (interval - (tickElapsed % interval));
            liveProbeText.setText(remain + " 秒后自动探测 · 设备 " + deviceCount() + " 台");
            liveProbeAnim = animateProgress(liveProbeBar, liveProbeAnim,
                    Math.round((interval - remain) * 1000f / interval));
        }

        int portalCount = s != null ? s.optInt("portal_device_count", 0) : 0;
        liveStatsMeta.setText((portalCount > 0 ? "门户直连 " + portalCount + " 台" : "统计已同步")
                + (lastDeviceSync.isEmpty() ? "" : " · " + lastDeviceSync));
    }

    private boolean guardEnabled() {
        return config().optBoolean("enabled", true);
    }

    private void startOverviewTicker() {
        stopOverviewTicker();
        long nowMs = SystemClock.elapsedRealtime();
        overviewTickerStart = nowMs;
        lastAutoProbeMs = nowMs;
        overviewTickCount = 0;
        autoProbesSinceDevice = 0;
        if (tab == TAB_OVERVIEW) updateLiveStats();
        overviewTicker = new Runnable() {
            @Override
            public void run() {
                if (isAutoMode() && isDarkTheme != isTimeDark()) {
                    applyTheme();
                    renderAll();
                }
                if (tab == TAB_OVERVIEW) updateLiveStats();
                // 关闭「自动探测与自愈」后：不再周期探测、不刷新设备、进度条静止
                if (guardEnabled()) {
                    // 自适应间隔：由核心按状态 / 指数退避输出 probe_interval_sec（在线 idle、门户退避上限 300s、链路断开 300s）。
                    JSONObject s = snapshot;
                    int interval = s != null ? s.optInt("probe_interval_sec", PROBE_INTERVAL_SEC) : PROBE_INTERVAL_SEC;
                    if (interval <= 0) interval = PROBE_INTERVAL_SEC;
                    long t = SystemClock.elapsedRealtime();
                    if (lastAutoProbeMs <= 0L) lastAutoProbeMs = t;
                    if (t - lastAutoProbeMs >= interval * 1000L) {
                        lastAutoProbeMs = t;
                        overviewTickerStart = t;
                        overviewTickCount++;
                        autoProbesSinceDevice++;
                        autoProbe();
                        if (autoProbesSinceDevice >= 8) {
                            autoProbesSinceDevice = 0;
                            loadDevices(true);
                        }
                    }
                }
                overviewHandler.postDelayed(this, OVERVIEW_TICK_MS);
            }
        };
        overviewHandler.postDelayed(overviewTicker, OVERVIEW_TICK_MS);
    }

    private void stopOverviewTicker() {
        if (overviewTicker != null) overviewHandler.removeCallbacks(overviewTicker);
        overviewTicker = null;
        if (liveCountdownAnim != null) { liveCountdownAnim.cancel(); liveCountdownAnim = null; }
        if (liveProbeAnim != null) { liveProbeAnim.cancel(); liveProbeAnim = null; }
        liveCountdownText = null;
        liveProbeText = null;
        liveStatsMeta = null;
        liveCountdownBar = null;
        liveProbeBar = null;
    }

    private void addMetric(LinearLayout parent, String value, String label, boolean divider) {
        FrameLayout wrap = new FrameLayout(this);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        if (divider) col.setPadding(dp(14), 0, 0, 0);
        TextView v = tv(value, 20f, C_ON_SURFACE, true);
        v.setSingleLine(true);
        col.addView(v);
        TextView l = tv(label, 12f, C_ON_SURFACE_VARIANT, false);
        l.setSingleLine(true);
        LinearLayout.LayoutParams llp = new LinearLayout.LayoutParams(WRAP, WRAP);
        llp.topMargin = dp(2);
        col.addView(l, llp);
        wrap.addView(col, new FrameLayout.LayoutParams(MATCH, WRAP));
        if (divider) {
            View line = new View(this);
            line.setBackgroundColor(C_BORDER);
            wrap.addView(line, new FrameLayout.LayoutParams(Math.max(1, dp(1)), MATCH, Gravity.START));
        }
        parent.addView(wrap, new LinearLayout.LayoutParams(0, WRAP, 1f));
    }

    private View switchRow(JSONObject cfg, String key, int iconRes, String title, String subtitle) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(dp(64));
        row.setPadding(dp(14), dp(10), dp(14), dp(10));

        FrameLayout lead = new FrameLayout(this);
        lead.setBackground(circle(C_SECONDARY_CONTAINER));
        lead.addView(icon(iconRes, 21, C_ON_SECONDARY_CONTAINER), new FrameLayout.LayoutParams(dp(21), dp(21), Gravity.CENTER));
        row.addView(lead, new LinearLayout.LayoutParams(dp(40), dp(40)));

        LinearLayout txt = new LinearLayout(this);
        txt.setOrientation(LinearLayout.VERTICAL);
        TextView t1 = tv(title, 16f, C_ON_SURFACE, true);
        t1.setSingleLine(true);
        t1.setEllipsize(TextUtils.TruncateAt.END);
        TextView t2 = tv(subtitle, 13f, C_ON_SURFACE_VARIANT, false);
        t2.setSingleLine(true);
        t2.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams t2lp = new LinearLayout.LayoutParams(MATCH, WRAP);
        t2lp.topMargin = dp(2);
        txt.addView(t1);
        txt.addView(t2, t2lp);
        LinearLayout.LayoutParams txtLp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        txtLp.leftMargin = dp(14);
        txtLp.rightMargin = dp(14);
        row.addView(txt, txtLp);

        M3SwitchView sw = new M3SwitchView(this);
        sw.setChecked(cfg.optBoolean(key, false), false);
        sw.setContentDescription(title);
        sw.setOnCheckedChangeListener((view, isChecked) -> saveConfig(key, isChecked));
        row.addView(sw, new LinearLayout.LayoutParams(dp(52), dp(32)));

        LinearLayout.LayoutParams rowLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        rowLp.topMargin = dp(2);
        row.setLayoutParams(rowLp);
        return row;
    }

    private LinearLayout sectionTitle(String title, String trailing) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(4), dp(18), dp(4), dp(9));
        TextView t = tv(title, 16f, C_ON_SURFACE, true);
        t.setSingleLine(true);
        row.addView(t, new LinearLayout.LayoutParams(0, WRAP, 1f));
        if (trailing != null && !trailing.isEmpty()) {
            TextView r = tv(trailing, 11.5f, C_ON_SURFACE_VARIANT, false);
            r.setSingleLine(true);
            r.setBackground(roundRect(C_SURFACE_CONTAINER, 10, 0, 0));
            r.setPadding(dp(10), dp(4), dp(10), dp(4));
            LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(WRAP, WRAP);
            rlp.leftMargin = dp(10);
            row.addView(r, rlp);
        }
        return row;
    }

    /** 白底描边卡片：所有非总览页共用的基础容器，保证圆角与留白一致。 */
    private LinearLayout card(int radiusDp, int padDp) {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setBackground(roundRect(C_CARD, radiusDp, C_BORDER, 1f));
        c.setElevation(dp(2));
        if (padDp > 0) c.setPadding(dp(padDp), dp(padDp), dp(padDp), dp(padDp));
        return c;
    }

    /** 页面头卡：青瓷渐变氛围 + 图标徽标 + 眉标 + 主标题 + 说明。 */
    private LinearLayout pageHero(int iconRes, String eyebrow, String title, String subtitle) {
        LinearLayout hero = new LinearLayout(this);
        hero.setOrientation(LinearLayout.VERTICAL);
        hero.setBackground(heroBackground(22));
        hero.setElevation(dp(2));
        hero.setPadding(dp(20), dp(20), dp(20), dp(20));

        LinearLayout top = new LinearLayout(this);
        top.setOrientation(LinearLayout.HORIZONTAL);
        top.setGravity(Gravity.CENTER_VERTICAL);
        FrameLayout badge = new FrameLayout(this);
        badge.setBackground(circle(C_TINT_SOFT()));
        badge.addView(icon(iconRes, 22, C_PRIMARY),
                new FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER));
        top.addView(badge, new LinearLayout.LayoutParams(dp(42), dp(42)));
        TextView eb = tv(eyebrow, 11.5f, C_ON_SURFACE_VARIANT, true);
        LinearLayout.LayoutParams eblp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        eblp.leftMargin = dp(12);
        top.addView(eb, eblp);
        hero.addView(top);

        TextView h = tv(title, 24f, C_ON_SURFACE, true);
        LinearLayout.LayoutParams hlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        hlp.topMargin = dp(14);
        hero.addView(h, hlp);

        TextView s = tv(subtitle, 13f, C_ON_SURFACE_VARIANT, false);
        s.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.topMargin = dp(5);
        hero.addView(s, slp);
        return hero;
    }

    private TextView statusPill(String label, int bg, int fg) {
        TextView p = tv(label, 11.5f, fg, true);
        p.setGravity(Gravity.CENTER);
        p.setBackground(roundRect(bg, 10, 0, 0));
        p.setPadding(dp(10), dp(4), dp(10), dp(4));
        return p;
    }

    /** 分段选择器：柔色轨道 + 白色滑块，替代生硬的描边按钮组。 */
    private LinearLayout segmented(String[] labels, int selected, java.util.function.IntConsumer onPick) {
        LinearLayout seg = new LinearLayout(this);
        seg.setOrientation(LinearLayout.HORIZONTAL);
        seg.setBackground(roundRect(C_SURFACE_CONTAINER, 16, 0, 0));
        seg.setPadding(dp(3), dp(3), dp(3), dp(3));
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            boolean active = idx == selected;
            TextView t = tv(labels[i], 13f, active ? C_PRIMARY : C_ON_SURFACE_VARIANT, active);
            t.setGravity(Gravity.CENTER);
            t.setSingleLine(true);
            t.setPadding(0, dp(8), 0, dp(8));
            t.setBackground(ripple(roundRect(active ? C_CARD : Color.TRANSPARENT, 13, 0, 0),
                    rippleTint()));
            if (active) t.setElevation(dp(2));
            t.setOnClickListener(v -> {
                pulseTapLoading(labels[idx]);
                onPick.accept(idx);
            });
            seg.addView(t, new LinearLayout.LayoutParams(0, WRAP, 1f));
        }
        return seg;
    }

    private TextView filterChip(String label, boolean active, Runnable onClick) {
        TextView chip = tv(label, 12.5f, active ? C_ON_PRIMARY : C_ON_SURFACE_VARIANT, active);
        chip.setSingleLine(true);
        chip.setGravity(Gravity.CENTER);
        chip.setPadding(dp(14), dp(7), dp(14), dp(7));
        chip.setBackground(ripple(roundRect(active ? C_PRIMARY : C_CARD, 18,
                active ? 0 : C_BORDER, active ? 0f : 1f), rippleTint()));
        chip.setOnClickListener(v -> {
            pulseTapLoading(label);
            onClick.run();
        });
        return chip;
    }

    private TextView hintText(String text) {
        TextView h = tv(text, 12f, C_ON_SURFACE_VARIANT, false);
        h.setLineSpacing(dp(2), 1f);
        return h;
    }

    /** 带图标、标题、副标题与右侧动作的可点击列表行。 */
    private LinearLayout actionRow(int iconRes, int tint, String title, String subtitle,
                                   View trailing, Runnable onClick) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(16), dp(12), dp(14), dp(12));
        row.setClickable(true);
        row.setBackground(ripple(roundRect(Color.TRANSPARENT, 16, 0, 0), rippleTint()));
        FrameLayout lead = new FrameLayout(this);
        lead.setBackground(circle(tint == C_ERROR ? C_ERROR_CONTAINER : C_TINT_SOFT()));
        lead.addView(icon(iconRes, 20, tint), new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));
        row.addView(lead, new LinearLayout.LayoutParams(dp(40), dp(40)));
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        TextView t = tv(title, 15.5f, C_ON_SURFACE, true);
        t.setSingleLine(true);
        body.addView(t);
        if (subtitle != null && !subtitle.isEmpty()) {
            TextView s = hintText(subtitle);
            LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
            slp.topMargin = dp(2);
            body.addView(s, slp);
        }
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        blp.leftMargin = dp(12);
        blp.rightMargin = dp(10);
        row.addView(body, blp);
        if (trailing != null) row.addView(trailing, new LinearLayout.LayoutParams(WRAP, WRAP));
        if (onClick != null) row.setOnClickListener(v -> onClick.run());
        return row;
    }

    private int C_TINT_SOFT() {
        return C_PRIMARY_CONTAINER;
    }

    private TextView addKv(LinearLayout card, String key, String value, int valueColor, boolean medium) {
        if (card.getChildCount() > 0) {
            View line = new View(this);
            line.setBackgroundColor(C_BORDER);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1)));
            lp.leftMargin = dp(16);
            lp.rightMargin = dp(16);
            card.addView(line, lp);
        }
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(16), dp(13), dp(16), dp(13));
        TextView k = tv(key, 14f, C_ON_SURFACE_VARIANT, false);
        row.addView(k, new LinearLayout.LayoutParams(0, WRAP, 1f));
        TextView v = tv(value == null || value.isEmpty() ? "—" : value, 14f, valueColor, medium);
        v.setGravity(Gravity.END);
        LinearLayout.LayoutParams vlp = new LinearLayout.LayoutParams(0, WRAP, 1.4f);
        vlp.gravity = Gravity.END;
        vlp.leftMargin = dp(12);
        row.addView(v, vlp);
        card.addView(row, new LinearLayout.LayoutParams(MATCH, WRAP));
        return v;
    }

    private LinearLayout emptyView(String title, String sub) {
        LinearLayout box = card(22, 22);
        box.setGravity(Gravity.CENTER_HORIZONTAL);
        box.setPadding(dp(20), dp(30), dp(20), dp(30));
        FrameLayout badge = new FrameLayout(this);
        badge.setBackground(circle(C_TINT_SOFT()));
        badge.addView(icon(R.drawable.ic_shield, 24, C_PRIMARY),
                new FrameLayout.LayoutParams(dp(24), dp(24), Gravity.CENTER));
        box.addView(badge, new LinearLayout.LayoutParams(dp(52), dp(52)));
        TextView t = tv(title, 15.5f, C_ON_SURFACE, true);
        t.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        tlp.topMargin = dp(12);
        box.addView(t, tlp);
        TextView s = hintText(sub);
        s.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.topMargin = dp(5);
        box.addView(s, slp);
        return box;
    }

    // ---------- 设备页 ----------

    private void buildDevices() {
        contentHost.addView(pageHero(R.drawable.ic_devices, "DEVICE CENTER · 设备一览",
                "在线与无感设备",
                "「无感」为无感认证设备，「临时」为临时会话设备；轻点卡片批量选择，点右侧箭头管理单台设备。"),
                new LinearLayout.LayoutParams(MATCH, WRAP));

        String localIp = devices != null ? devices.optString("local_ip", "") : "";
        LinearLayout summary = card(18, 0);
        LinearLayout metrics = new LinearLayout(this);
        metrics.setOrientation(LinearLayout.HORIZONTAL);
        metrics.setGravity(Gravity.CENTER_VERTICAL);
        metrics.setPadding(dp(6), dp(14), dp(6), dp(14));
        addSummaryMetric(metrics, devicesSynced ? String.valueOf(deviceCount()) : "—", "已登记设备", false, 17f);
        addSummaryMetric(metrics, localIp.isEmpty() ? "未识别" : localIp, "本机 IP", true,
                localIp.length() > 12 ? 13f : 15f);
        addSummaryMetric(metrics, lastDeviceSync.isEmpty() ? "—" : lastDeviceSync, "上次同步", true, 15f);
        summary.addView(metrics, new LinearLayout.LayoutParams(MATCH, WRAP));

        View divider = new View(this);
        divider.setBackgroundColor(C_BORDER);
        LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1)));
        dlp.leftMargin = dp(14);
        dlp.rightMargin = dp(14);
        summary.addView(divider, dlp);

        int[] kinds = deviceKindCounts();
        LinearLayout kindsRow = new LinearLayout(this);
        kindsRow.setOrientation(LinearLayout.HORIZONTAL);
        kindsRow.setGravity(Gravity.CENTER_VERTICAL);
        kindsRow.setPadding(dp(14), dp(10), dp(14), dp(10));
        kindsRow.addView(kindStatItem(C_ACCENT, "无感认证", kinds[0]),
                new LinearLayout.LayoutParams(0, WRAP, 1f));
        kindsRow.addView(kindStatItem(C_PRIMARY, "临时设备", kinds[1]),
                new LinearLayout.LayoutParams(0, WRAP, 1f));
        summary.addView(kindsRow, new LinearLayout.LayoutParams(MATCH, WRAP));

        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.topMargin = dp(12);
        contentHost.addView(summary, slp);

        contentHost.addView(sectionTitle(searchQuery.isEmpty() ? "设备清单" : "搜索结果", rowsCountLabel()));
        LinearLayout filters = new LinearLayout(this);
        filters.setOrientation(LinearLayout.HORIZONTAL);
        filters.setGravity(Gravity.CENTER_VERTICAL);
        String[] fLabels = {"全部", "本机", "无感认证", "临时设备"};
        for (int i = 0; i < fLabels.length; i++) {
            final int idx = i;
            TextView chip = filterChip(fLabels[i], deviceFilter == idx, () -> {
                deviceFilter = idx;
                renderContentOnly();
            });
            LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(WRAP, WRAP);
            if (i > 0) clp.leftMargin = dp(8);
            filters.addView(chip, clp);
        }
        HorizontalScrollView chipScroll = new HorizontalScrollView(this);
        chipScroll.setHorizontalScrollBarEnabled(false);
        chipScroll.addView(filters, new HorizontalScrollView.LayoutParams(WRAP, WRAP));
        LinearLayout.LayoutParams flp = new LinearLayout.LayoutParams(MATCH, WRAP);
        flp.bottomMargin = dp(10);
        contentHost.addView(chipScroll, flp);

        contentHost.addView(sortSeg());

        List<JSONObject> rows = sortedDevices();
        if (rows.isEmpty()) {
            boolean emptyAll = devicesSynced ? deviceCount() == 0 : true;
            if (emptyAll && searchQuery.isEmpty() && deviceFilter == 0) {
                contentHost.addView(emptyView("还没有设备记录",
                        "连接校园网后会自动同步；若自助服务密码不同，可在「自助」页导入会话或验证码登录"),
                        new LinearLayout.LayoutParams(MATCH, WRAP));
                LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(MATCH, dp(52));
                blp.topMargin = dp(12);
                contentHost.addView(filledButton("前往自助服务", R.drawable.ic_shield, true,
                        v -> switchTab(TAB_SERVICE)), blp);
            } else {
                contentHost.addView(emptyView("没有找到匹配的设备", "试着切换筛选条件或更换关键词"),
                        new LinearLayout.LayoutParams(MATCH, WRAP));
            }
            return;
        }

        for (int i = 0; i < rows.size(); i++) {
            View row = deviceRow(rows.get(i));
            LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(MATCH, WRAP);
            rlp.topMargin = i == 0 ? dp(2) : dp(10);
            contentHost.addView(row, rlp);
        }
    }

    private String rowsCountLabel() {
        return sortedDevices().size() + " 台" + (selectedIds.isEmpty() ? "" : " · 已选 " + selectedIds.size());
    }

    /** 以核心下发的 kind 为准区分无感认证（NoSense）与临时在线会话（Session） */
    private boolean isNoSense(JSONObject d) {
        if (d == null) return false;
        String kind = d.optString("kind", "").trim().toLowerCase(Locale.ROOT);
        if ("nosense".equals(kind)) return true;
        if ("session".equals(kind)) return false;
        String cat = d.optString("category", "").toLowerCase(Locale.ROOT);
        return cat.contains("无感") || cat.contains("mab");
    }

    private int[] deviceKindCounts() {
        int nosense = 0;
        int total = 0;
        JSONArray list = devices != null ? devices.optJSONArray("devices") : null;
        if (list != null) {
            for (int i = 0; i < list.length(); i++) {
                JSONObject d = list.optJSONObject(i);
                if (d == null) continue;
                total++;
                if (isNoSense(d)) nosense++;
            }
        }
        return new int[]{nosense, total - nosense};
    }

    private void addSummaryMetric(LinearLayout parent, String value, String label, boolean divider, float valueSp) {
        if (divider) {
            View line = new View(this);
            line.setBackgroundColor(C_BORDER);
            parent.addView(line, new LinearLayout.LayoutParams(Math.max(1, dp(1)), dp(38)));
        }
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setGravity(Gravity.CENTER_HORIZONTAL);
        col.setPadding(dp(4), 0, dp(4), 0);
        TextView v = tv(value, valueSp, C_ON_SURFACE, true);
        v.setGravity(Gravity.CENTER_HORIZONTAL);
        v.setSingleLine(true);
        v.setEllipsize(TextUtils.TruncateAt.END);
        col.addView(v, new LinearLayout.LayoutParams(MATCH, WRAP));
        TextView l = tv(label, 11.5f, C_ON_SURFACE_VARIANT, false);
        l.setGravity(Gravity.CENTER_HORIZONTAL);
        l.setSingleLine(true);
        LinearLayout.LayoutParams llp = new LinearLayout.LayoutParams(MATCH, WRAP);
        llp.topMargin = dp(5);
        col.addView(l, llp);
        parent.addView(col, new LinearLayout.LayoutParams(0, WRAP, 1f));
    }

    private View kindStatItem(int dotColor, String label, int count) {
        LinearLayout line = new LinearLayout(this);
        line.setOrientation(LinearLayout.HORIZONTAL);
        line.setGravity(Gravity.CENTER_VERTICAL);
        View dot = new View(this);
        dot.setBackground(circle(dotColor));
        line.addView(dot, new LinearLayout.LayoutParams(dp(7), dp(7)));
        TextView t = tv(label + " ", 12f, C_ON_SURFACE_VARIANT, false);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(WRAP, WRAP);
        tlp.leftMargin = dp(6);
        line.addView(t, tlp);
        TextView n = tv(count + " 台", 12.5f, C_ON_SURFACE, true);
        line.addView(n, new LinearLayout.LayoutParams(WRAP, WRAP));
        return line;
    }

    private View sortSeg() {
        String[] fields = {"name", "category", "time"};
        String[] labels = {"名称", "类型", "时间"};
        int sel = 0;
        for (int i = 0; i < fields.length; i++) if (sortField.equals(fields[i])) sel = i;
        String[] shown = new String[labels.length];
        for (int i = 0; i < labels.length; i++) {
            shown[i] = labels[i] + (i == sel ? (sortAsc ? " ↑" : " ↓") : "");
        }
        LinearLayout seg = segmented(shown, sel, idx -> {
            if (sortField.equals(fields[idx])) sortAsc = !sortAsc;
            else { sortField = fields[idx]; sortAsc = true; }
            renderContentOnly();
        });
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.bottomMargin = dp(12);
        seg.setLayoutParams(slp);
        return seg;
    }

    private View deviceRow(JSONObject d) {
        String id = d.optString("identifier", "");
        String name = d.optString("name", "");
        String category = d.optString("category", "终端");
        String time = d.optString("time", "");
        String mac = d.optString("mac", "");
        boolean picked = selectedIds.contains(id);
        boolean mab = isNoSense(d);
        boolean isCurrent = d.optBoolean("is_current", false);

        LinearLayout row = card(18, 0);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(10), dp(12), dp(10), dp(12));
        row.setBackground(ripple(roundRect(picked ? C_TINT_SOFT() : C_CARD, 18,
                picked ? C_PRIMARY : C_BORDER, picked ? 1.5f : 1f), rippleTint()));
        row.setElevation(dp(picked ? 1 : 2));
        row.setClickable(true);
        row.setContentDescription(name + "，" + (picked ? "已选中" : "未选中"));

        // 圆形图标徽标
        FrameLayout avatar = new FrameLayout(this);
        avatar.setBackground(circle(isCurrent ? C_PRIMARY : (mab ? C_ACCENT_SOFT : C_PRIMARY_CONTAINER)));
        avatar.addView(icon(isCurrent ? R.drawable.ic_home : (mab ? R.drawable.ic_shield : R.drawable.ic_devices),
                20, isCurrent ? C_ON_PRIMARY : (mab ? C_ACCENT : C_PRIMARY)),
                new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));
        row.addView(avatar, new LinearLayout.LayoutParams(dp(44), dp(44)));

        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        LinearLayout nameLine = new LinearLayout(this);
        nameLine.setOrientation(LinearLayout.HORIZONTAL);
        nameLine.setGravity(Gravity.CENTER_VERTICAL);
        TextView n = tv(name.isEmpty() ? "未命名设备" : name, 15.5f, C_ON_SURFACE, true);
        n.setSingleLine(true);
        n.setEllipsize(TextUtils.TruncateAt.END);
        nameLine.addView(n, new LinearLayout.LayoutParams(0, WRAP, 1f));
        LinearLayout.LayoutParams klp = new LinearLayout.LayoutParams(WRAP, WRAP);
        klp.leftMargin = dp(6);
        nameLine.addView(statusPill(mab ? "无感" : "临时",
                mab ? C_ACCENT_SOFT : C_PRIMARY_CONTAINER,
                mab ? C_ACCENT : C_PRIMARY), klp);
        if (isCurrent) {
            LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(WRAP, WRAP);
            blp.leftMargin = dp(8);
            nameLine.addView(statusPill("本机", C_PRIMARY, C_ON_PRIMARY), blp);
        }
        body.addView(nameLine, new LinearLayout.LayoutParams(MATCH, WRAP));

        TextView sub = mono(id, 12f, C_ON_SURFACE_VARIANT);
        sub.setSingleLine(true);
        sub.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams subLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        subLp.topMargin = dp(4);
        body.addView(sub, subLp);

        LinearLayout meta = new LinearLayout(this);
        meta.setOrientation(LinearLayout.HORIZONTAL);
        meta.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams mlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        mlp.topMargin = dp(8);
        TextView chip = tv(mab ? "无感认证" : "临时设备", 11f, mab ? C_ACCENT : C_PRIMARY, true);
        chip.setBackground(roundRect(mab ? C_ACCENT_SOFT : C_PRIMARY_CONTAINER, 8, 0, 0));
        chip.setPadding(dp(8), dp(3), dp(8), dp(3));
        meta.addView(chip, new LinearLayout.LayoutParams(WRAP, WRAP));
        String devMeta = mac.isEmpty() ? category : (category.isEmpty() ? mac : category + " · " + mac);
        TextView ml = tv(devMeta, 11f, C_ON_SURFACE_VARIANT, false);
        ml.setSingleLine(true);
        ml.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        dlp.leftMargin = dp(8);
        meta.addView(ml, dlp);
        body.addView(meta, mlp);

        LinearLayout timeLine = new LinearLayout(this);
        timeLine.setOrientation(LinearLayout.HORIZONTAL);
        timeLine.setGravity(Gravity.CENTER_VERTICAL);
        TextView tl = tv(mab ? "无感开始" : "上线时间", 11f, mab ? C_ACCENT : C_ON_SURFACE_VARIANT, mab);
        timeLine.addView(tl, new LinearLayout.LayoutParams(WRAP, WRAP));
        TextView tm = mono(time.isEmpty() ? "—" : time, 11.5f, C_ON_SURFACE_VARIANT);
        tm.setSingleLine(true);
        tm.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        tlp.leftMargin = dp(8);
        timeLine.addView(tm, tlp);
        LinearLayout.LayoutParams tmlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        tmlp.topMargin = dp(6);
        body.addView(timeLine, tmlp);

        LinearLayout.LayoutParams bodyLp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        bodyLp.leftMargin = dp(12);
        bodyLp.rightMargin = dp(8);
        row.addView(body, bodyLp);

        // 右侧状态：选中勾选或更多箭头
        FrameLayout trailing = new FrameLayout(this);
        if (picked) {
            trailing.setBackground(circle(C_PRIMARY));
            trailing.addView(icon(R.drawable.ic_check, 15, C_ON_PRIMARY),
                    new FrameLayout.LayoutParams(dp(15), dp(15), Gravity.CENTER));
        } else {
            trailing.setBackground(circle(C_SURFACE_LOW));
            trailing.addView(icon(R.drawable.ic_more, 16, C_ON_SURFACE_VARIANT),
                    new FrameLayout.LayoutParams(dp(16), dp(16), Gravity.CENTER));
        }
        trailing.setOnClickListener(v -> showDeviceMenu(d));
        row.addView(trailing, new LinearLayout.LayoutParams(dp(36), dp(36)));

        row.setOnClickListener(v -> {
            if (selectedIds.contains(id)) selectedIds.remove(id);
            else selectedIds.add(id);
            renderTopBar();
            renderContentOnly();
        });
        row.setOnLongClickListener(v -> {
            showDeviceMenu(d);
            return true;
        });
        return row;
    }

    private List<JSONObject> sortedDevices() {
        List<JSONObject> out = new ArrayList<>();
        JSONArray list = devices != null ? devices.optJSONArray("devices") : null;
        if (list == null) return out;
        String q = searchQuery.trim().toLowerCase(Locale.ROOT);
        for (int i = 0; i < list.length(); i++) {
            JSONObject d = list.optJSONObject(i);
            if (d == null) continue;
            if (deviceFilter == 1 && !d.optBoolean("is_current", false)) continue;
            if (deviceFilter == 2 && !isNoSense(d)) continue;
            if (deviceFilter == 3 && isNoSense(d)) continue;
            if (!q.isEmpty()) {
                String hay = (d.optString("name") + " " + d.optString("identifier") + " "
                        + d.optString("mac") + " " + d.optString("category") + " "
                        + d.optString("time")).toLowerCase(Locale.ROOT);
                if (!hay.contains(q)) continue;
            }
            out.add(d);
        }
        Collections.sort(out, (a, b) -> {
            String va = a.optString(sortField, "").toLowerCase(Locale.ROOT);
            String vb = b.optString(sortField, "").toLowerCase(Locale.ROOT);
            if (va.equals(vb) && !"name".equals(sortField)) {
                va = a.optString("name", "").toLowerCase(Locale.ROOT);
                vb = b.optString("name", "").toLowerCase(Locale.ROOT);
            }
            int cmp = va.compareTo(vb);
            return sortAsc ? cmp : -cmp;
        });
        return out;
    }

    // ---------- 校园网门户配置 ----------

    private void buildPortal() {
        JSONObject cfg = config();
        if (!draftLoaded) {
            fillDraftFromConfig(cfg);
            draftLoaded = true;
        }

        contentHost.addView(pageHero(R.drawable.ic_lock, "CAMPUS PORTAL · 门户连接",
                "校园网账号",
                "在这里设置校园网登录凭据与认证入口；后台守护会在断线时自动为你重新连接。"),
                new LinearLayout.LayoutParams(MATCH, WRAP));

        contentHost.addView(sectionTitle("登录凭据", "仅保存在本机"));
        LinearLayout form = card(22, 18);
        String schoolLabel = schoolName(dSchoolId);
        form.addView(textField("所属学校", InputType.TYPE_CLASS_TEXT, "选择学校",
                schoolLabel.isEmpty() ? "请选择学校" : schoolLabel, true, s -> {}));
        form.addView(textField("学号 / 账号", InputType.TYPE_CLASS_TEXT, "请输入校园网账号", dUser, false, s -> dUser = s));
        form.addView(textField("校园网密码", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD,
                "请输入门户密码", dPwd, false, s -> dPwd = s));
        form.addView(textField("认证入口", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI,
                "http://172.18.18.61:8080/eportal/", dPortal, false, s -> dPortal = s));
        TextView tip = hintText("选择学校会自动填入对应认证入口；如学校网络有变更可手动调整。");
        tip.setPadding(dp(4), dp(8), dp(4), dp(2));
        form.addView(tip);
        contentHost.addView(form, new LinearLayout.LayoutParams(MATCH, WRAP));

        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(MATCH, dp(52));
        blp.topMargin = dp(14);
        contentHost.addView(filledButton("保存并登录", R.drawable.ic_lock, false, v -> login()), blp);

        boolean batteryOk = isIgnoringBatteryOptimizations();
        contentHost.addView(sectionTitle("后台守护", serviceRunning ? "锁屏守护中" : "已暂停"));
        LinearLayout svc = card(22, 0);
        svc.addView(actionRow(R.drawable.ic_power, C_PRIMARY,
                serviceRunning ? "停止守护服务" : "启动守护服务",
                serviceRunning
                        ? (batteryOk ? "前台服务 + CPU/Wi‑Fi 持锁，锁屏也持续探测与自愈"
                                     : "已启动，但尚未放行电池优化；锁屏后可能被系统限制")
                        : "一次开启长期守护，亮屏与锁屏均定时探测并自动重连",
                statusPill(serviceRunning ? "运行中" : "已暂停",
                        serviceRunning ? C_SECONDARY_CONTAINER : C_SURFACE_CONTAINER,
                        serviceRunning ? C_ON_SECONDARY_CONTAINER : C_ON_SURFACE_VARIANT),
                this::toggleService));
        svc.addView(actionRow(R.drawable.ic_bolt, batteryOk ? C_PRIMARY : C_WARN,
                batteryOk ? "电池优化：已放行" : "允许锁屏后台运行",
                batteryOk ? "系统已允许忽略电池优化，锁屏探测不受限制"
                          : "点击将本应用加入电池优化白名单；部分机型还需允许自启动",
                statusPill(batteryOk ? "已放行" : "待设置",
                        batteryOk ? C_SECONDARY_CONTAINER : C_SURFACE_CONTAINER,
                        batteryOk ? C_ON_SECONDARY_CONTAINER : C_ON_SURFACE_VARIANT),
                this::openBatteryOptimizationRequest));
        contentHost.addView(svc, new LinearLayout.LayoutParams(MATCH, WRAP));

        TextView foot = hintText("账号与会话仅保存在本机，不会上传至任何服务器。锁屏持续守护需保持通知权限，并允许忽略电池优化（部分机型还需允许自启动）。");
        foot.setPadding(dp(8), dp(16), dp(8), dp(4));
        contentHost.addView(foot);
    }

    // ---------- 自助服务配置 ----------

    private void buildService() {
        JSONObject cfg = config();
        boolean hasCookie = isCookieImported(cfg);

        contentHost.addView(pageHero(R.drawable.ic_shield, "SELF SERVICE · 账号服务",
                "自助服务",
                "独立管理自助服务会话与统一身份认证，查看在线设备、改名或强制下线。"),
                new LinearLayout.LayoutParams(MATCH, WRAP));

        JSONObject ss = snapshot != null ? snapshot.optJSONObject("selfservice_session") : null;
        String ssStatus = ss != null ? ss.optString("status", "") : "";
        String ssLabel = ss != null ? ss.optString("label", "") : "";
        String ssDetail = ss != null ? ss.optString("detail", "") : "";
        boolean ssExpired = "expired".equals(ssStatus);
        boolean ssStale = "stale".equals(ssStatus);
        int ssColor = ("active".equals(ssStatus) || "saved".equals(ssStatus)) ? C_SUCCESS
                : ((ssExpired || ssStale) ? C_WARN : C_ON_SURFACE_VARIANT);
        if (ssLabel.isEmpty()) ssLabel = hasCookie ? "已导入" : "未导入";
        long ssAt = ss != null ? ss.optLong("last_sync", 0L) : 0L;
        String syncText = ssAt > 0
                ? new SimpleDateFormat("HH:mm", Locale.getDefault()).format(new Date(ssAt * 1000L))
                : (lastDeviceSync.isEmpty() ? "尚未同步" : lastDeviceSync);

        contentHost.addView(sectionTitle("会话概览",
                ssExpired ? "会话已过期" : (ssStale ? "待验证" : (hasCookie ? "已连接" : "待导入"))));
        LinearLayout status = card(22, 0);
        long cooldown = snapshot != null ? snapshot.optLong("cooldown_remaining_sec", 0L) : 0L;
        addKv(status, "门户会话", sessionValue(), sessionColor(), true);
        addKv(status, "自助服务会话", ssLabel, ssColor, true);
        addKv(status, "上次同步", syncText, C_ON_SURFACE, true);
        addKv(status, "操作冷却", cooldown > 0 ? cooldown + " 秒" : "无", cooldown > 0 ? C_WARN : C_ON_SURFACE, true);
        if ((ssExpired || ssStale) && !ssDetail.isEmpty()) {
            TextView hint = hintText(ssDetail);
            hint.setTextColor(ssExpired ? C_ERROR : C_WARN);
            hint.setPadding(dp(16), dp(10), dp(16), dp(10));
            status.addView(hint, new LinearLayout.LayoutParams(MATCH, WRAP));
        }
        if (!lastImportError.isEmpty()) {
            TextView impErr = hintText("导入失败：" + lastImportError);
            impErr.setTextColor(C_ERROR);
            impErr.setPadding(dp(16), dp(6), dp(16), dp(10));
            status.addView(impErr, new LinearLayout.LayoutParams(MATCH, WRAP));
        }
        View sd = new View(this);
        sd.setBackgroundColor(C_BORDER);
        LinearLayout.LayoutParams sdlp = new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1)));
        sdlp.leftMargin = dp(16);
        sdlp.rightMargin = dp(16);
        status.addView(sd, sdlp);
        status.addView(actionRow(R.drawable.ic_import, C_PRIMARY, "导入浏览器 Cookie",
                "从浏览器开发者工具复制含 JSESSIONID 的 Cookie",
                null, this::showImportDialog), new LinearLayout.LayoutParams(MATCH, WRAP));
        contentHost.addView(status, new LinearLayout.LayoutParams(MATCH, WRAP));

        contentHost.addView(sectionTitle("统一身份认证", "验证码登录"));
        LinearLayout cap = card(22, 18);
        LinearLayout capRow = new LinearLayout(this);
        capRow.setOrientation(LinearLayout.HORIZONTAL);
        capRow.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout capLeft = new LinearLayout(this);
        capLeft.setOrientation(LinearLayout.VERTICAL);
        if (captchaBitmap != null) {
            LinearLayout frame = new LinearLayout(this);
            frame.setOrientation(LinearLayout.HORIZONTAL);
            frame.setGravity(Gravity.CENTER);
            frame.setBackground(roundRect(C_SURFACE_LOW, 14, C_BORDER, 1f));
            frame.setPadding(dp(10), dp(10), dp(10), dp(10));
            ImageView img = new ImageView(this);
            img.setImageBitmap(captchaBitmap);
            img.setAdjustViewBounds(true);
            img.setScaleType(ImageView.ScaleType.FIT_START);
            frame.addView(img, new LinearLayout.LayoutParams(WRAP, dp(76)));
            LinearLayout.LayoutParams imgLp = new LinearLayout.LayoutParams(WRAP, WRAP);
            imgLp.bottomMargin = dp(10);
            capLeft.addView(frame, imgLp);
        }
        capLeft.addView(textField("图形验证码", InputType.TYPE_CLASS_TEXT,
                "输入完整 4 位字符", dCaptcha, false, s -> dCaptcha = s));
        if (!captchaMsg.isEmpty()) {
            TextView msg = hintText(captchaMsg);
            msg.setPadding(dp(4), dp(6), dp(4), dp(2));
            capLeft.addView(msg);
        }
        capRow.addView(capLeft, new LinearLayout.LayoutParams(0, WRAP, 1f));
        TextView getCode = outlinedButton("获取验证码", v -> fetchCaptcha());
        LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(WRAP, dp(48));
        glp.leftMargin = dp(10);
        capRow.addView(getCode, glp);
        cap.addView(capRow, new LinearLayout.LayoutParams(MATCH, WRAP));
        cap.addView(textField("统一身份认证密码", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD,
                dCasPwd.isEmpty() ? "留空沿用校园网密码" : "已保存在本机，可留空沿用", dCasPwd, false, s -> dCasPwd = s));
        LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(MATCH, dp(52));
        clp.topMargin = dp(14);
        cap.addView(filledButton("验证码登录", R.drawable.ic_lock, true, v -> captchaLogin()), clp);
        contentHost.addView(cap, new LinearLayout.LayoutParams(MATCH, WRAP));

        contentHost.addView(sectionTitle("自愈验证", "主动测试恢复效果"));
        LinearLayout verify = card(22, 0);
        verify.addView(actionRow(R.drawable.ic_power, C_WARN, "主动下线本机",
                "通过自助服务强制下线当前设备，观察守护自动重连",
                icon(R.drawable.ic_more, 16, C_ON_SURFACE_VARIANT), this::confirmKickCurrent));
        View div = new View(this);
        div.setBackgroundColor(C_BORDER);
        verify.addView(div, new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1))));
        verify.addView(actionRow(R.drawable.ic_wifi, C_ERROR, "断开并忘记校园 Wi‑Fi",
                "跳转系统设置忽略当前网络，验证链路自愈",
                icon(R.drawable.ic_more, 16, C_ON_SURFACE_VARIANT), this::confirmForgetWifi));
        contentHost.addView(verify, new LinearLayout.LayoutParams(MATCH, WRAP));

        TextView foot = hintText("自助服务凭据与门户账号分开保存，可单独导入或使用验证码登录。");
        foot.setPadding(dp(8), dp(16), dp(8), dp(4));
        contentHost.addView(foot);
    }

    private void fillDraftFromConfig(JSONObject cfg) {
        if (cfg == null) return;
        dPortal = cfg.optString("portal_base", "");
        dUser = cfg.optString("username", "");
        dPwd = cfg.optString("password", "");
        dCookie = cfg.optString("self_service_cookie", "");
        dCasPwd = cfg.optString("self_service_saved_password", "");
        dSchoolId = cfg.optString("school_id", "");
    }

    private interface TextSetter {
        void set(String value);
    }

    /** 表单输入框：12.5sp 品牌色标签 + 54dp 白底圆角输入框，聚焦主色描边，密码显隐与下拉选择器统一。 */
    private View textField(String label, int inputType, String hint, String value, boolean picker, TextSetter setter) {
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);
        wrap.setPadding(0, dp(12), 0, dp(2));

        TextView lab = tv(label, 12.5f, C_PRIMARY, true);
        lab.setPadding(dp(4), 0, dp(4), dp(7));
        wrap.addView(lab);

        boolean password = (inputType & InputType.TYPE_TEXT_VARIATION_PASSWORD) != 0;
        FrameLayout box = new FrameLayout(this);
        box.setBackground(roundRect(C_CARD, 16, C_OUTLINE_VARIANT, 1f));
        box.setElevation(dp(1));

        EditText input = new EditText(this);
        input.setBackground(null);
        input.setSingleLine(true);
        input.setInputType(inputType);
        input.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f);
        input.setTextColor(C_ON_SURFACE);
        input.setHintTextColor(hintTint());
        input.setHint(hint);
        input.setText(value == null ? "" : value);
        input.setPadding(dp(16), 0, dp(password || picker ? 54 : 16), 0);
        input.setIncludeFontPadding(false);
        input.setFocusable(!picker);
        input.setCursorVisible(!picker);
        input.setFocusableInTouchMode(!picker);
        if (picker) input.setKeyListener(null);
        if ((inputType & InputType.TYPE_TEXT_VARIATION_URI) != 0) {
            input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
            input.setImeOptions(EditorInfo.IME_ACTION_NEXT);
        }
        box.addView(input, new FrameLayout.LayoutParams(MATCH, MATCH));

        if (picker) {
            FrameLayout chev = new FrameLayout(this);
            chev.setBackground(circle(C_PRIMARY_CONTAINER));
            ImageView arrow = icon(R.drawable.ic_back, 17, C_PRIMARY);
            arrow.setRotation(270f);
            chev.addView(arrow, new FrameLayout.LayoutParams(dp(17), dp(17), Gravity.CENTER));
            chev.setContentDescription("展开学校列表");
            FrameLayout.LayoutParams clp = new FrameLayout.LayoutParams(dp(32), dp(32),
                    Gravity.CENTER_VERTICAL | Gravity.END);
            clp.rightMargin = dp(11);
            box.addView(chev, clp);
        } else if (password) {
            FrameLayout eye = new FrameLayout(this);
            eye.setBackground(circle(C_SURFACE_LOW));
            ImageView iv = icon(R.drawable.ic_eye, 19, C_ON_SURFACE_VARIANT);
            eye.addView(iv, new FrameLayout.LayoutParams(dp(19), dp(19), Gravity.CENTER));
            eye.setContentDescription("切换密码可见性");
            eye.setOnClickListener(v -> {
                boolean hidden = (input.getInputType() & InputType.TYPE_TEXT_VARIATION_PASSWORD) != 0;
                int selection = input.getSelectionStart();
                input.setInputType(hidden
                        ? InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                        : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
                iv.setImageResource(hidden ? R.drawable.ic_eye_off : R.drawable.ic_eye);
                try { input.setSelection(selection); } catch (Exception ignored) {}
            });
            FrameLayout.LayoutParams elp = new FrameLayout.LayoutParams(dp(40), dp(40), Gravity.CENTER_VERTICAL | Gravity.END);
            elp.rightMargin = dp(7);
            box.addView(eye, elp);
        }

        input.setOnFocusChangeListener((v, hasFocus) -> {
            if (picker) return;
            box.setBackground(roundRect(C_CARD, 16,
                    hasFocus ? C_PRIMARY : C_OUTLINE_VARIANT, hasFocus ? 1.8f : 1f));
            box.setElevation(dp(hasFocus ? 3 : 1));
        });
        if (!picker) {
            input.addTextChangedListener(new TextWatcher() {
                @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
                @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
                @Override public void afterTextChanged(Editable s) {
                    setter.set(s == null ? "" : s.toString());
                }
            });
        } else {
            box.setOnClickListener(v -> pickSchool());
            input.setOnClickListener(v -> pickSchool());
            input.setCursorVisible(false);
        }
        wrap.addView(box, new LinearLayout.LayoutParams(MATCH, dp(54)));
        return wrap;
    }

    /** 统一圆角弹窗容器，宽度自适应屏幕 */
    private Dialog styledDialog() {
        Dialog d = new Dialog(this, R.style.CampusDialog);
        d.setCanceledOnTouchOutside(true);
        if (d.getWindow() != null) {
            WindowManager.LayoutParams lp = d.getWindow().getAttributes();
            lp.width = Math.max(dp(280), getResources().getDisplayMetrics().widthPixels - dp(48));
            lp.gravity = Gravity.CENTER;
            d.getWindow().setAttributes(lp);
        }
        return d;
    }

    private View dialogPrimaryButton(String label, Runnable onClick) {
        TextView b = tv(label, 14.5f, C_ON_ACTION, true);
        b.setGravity(Gravity.CENTER);
        b.setMinimumHeight(dp(46));
        b.setBackground(ripple(roundRect(C_ACTION, 14, 0, 0), Color.argb(36, 255, 255, 255)));
        bindTap(b, label, v -> onClick.run());
        return b;
    }

    /** 统一的输入弹窗：圆角白底 + 圆角输入框 + 取消/确认按钮 */
    private void inputDialog(String title, String desc, String initial, String hint,
                             boolean multiline, String confirmLabel, java.util.function.Consumer<String> onConfirm) {
        Dialog d = styledDialog();
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(20), dp(20), dp(20), dp(16));
        root.addView(tv(title, 17f, C_ON_SURFACE, true));
        TextView s = hintText(desc);
        s.setPadding(dp(0), dp(5), dp(0), dp(14));
        root.addView(s);

        EditText e = new EditText(this);
        e.setBackground(roundRect(C_SURFACE_LOW, 14, C_OUTLINE_VARIANT, 1f));
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14.5f);
        e.setTextColor(C_ON_SURFACE);
        e.setHintTextColor(hintTint());
        e.setHint(hint);
        e.setText(initial == null ? "" : initial);
        e.setSingleLine(!multiline);
        if (multiline) {
            e.setMinLines(4);
            e.setGravity(Gravity.TOP);
            e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                    | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        }
        e.setPadding(dp(14), dp(12), dp(14), dp(12));
        e.setOnFocusChangeListener((v, hasFocus) -> e.setBackground(roundRect(C_SURFACE_LOW, 14,
                hasFocus ? C_PRIMARY : C_OUTLINE_VARIANT, hasFocus ? 1.6f : 1f)));
        root.addView(e, new LinearLayout.LayoutParams(MATCH, multiline ? dp(120) : dp(50)));

        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        actions.setGravity(Gravity.CENTER_VERTICAL);
        actions.addView(outlinedButton("取消", v -> d.dismiss()), new LinearLayout.LayoutParams(0, dp(46), 1f));
        LinearLayout.LayoutParams okLp = new LinearLayout.LayoutParams(0, dp(46), 1.3f);
        okLp.leftMargin = dp(10);
        actions.addView(dialogPrimaryButton(confirmLabel, () -> {
            onConfirm.accept(e.getText().toString());
            d.dismiss();
        }), okLp);
        LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(MATCH, WRAP);
        alp.topMargin = dp(14);
        root.addView(actions, alp);
        d.setContentView(root);
        d.show();
    }

    /** 自定义学校选择器：柔和列表 + 选中高亮，替代系统单选项弹窗 */
    private void pickSchool() {
        JSONArray schools = snapshot != null ? snapshot.optJSONArray("schools") : null;
        if (schools == null || schools.length() == 0) {
            toast("暂无可选学校");
            return;
        }
        final String[] ids = new String[schools.length()];
        final String[] names = new String[schools.length()];
        int checked = -1;
        for (int i = 0; i < schools.length(); i++) {
            JSONObject s = schools.optJSONObject(i);
            ids[i] = s != null ? s.optString("id") : "";
            names[i] = s != null ? s.optString("name") : "学校";
            if (ids[i].equals(dSchoolId)) checked = i;
        }
        Dialog d = styledDialog();
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(20), dp(20), dp(20), dp(16));
        root.addView(tv("选择学校", 17f, C_ON_SURFACE, true));
        TextView sub = hintText("选择后将自动填入对应的认证入口");
        sub.setPadding(dp(0), dp(4), dp(0), dp(12));
        root.addView(sub);

        ScrollView scroller = new ScrollView(this);
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        for (int i = 0; i < schools.length(); i++) {
            final String id = ids[i];
            final boolean active = i == checked;
            LinearLayout item = new LinearLayout(this);
            item.setOrientation(LinearLayout.HORIZONTAL);
            item.setGravity(Gravity.CENTER_VERTICAL);
            item.setPadding(dp(14), dp(12), dp(12), dp(12));
            item.setBackground(ripple(roundRect(active ? C_PRIMARY_CONTAINER : C_SURFACE_LOW, 13,
                    active ? C_PRIMARY : 0, active ? 1f : 0f), rippleTint()));
            TextView label = tv(names[i], 14.5f, active ? C_ON_PRIMARY_CONTAINER : C_ON_SURFACE, active);
            label.setSingleLine(true);
            label.setEllipsize(TextUtils.TruncateAt.END);
            item.addView(label, new LinearLayout.LayoutParams(0, WRAP, 1f));
            if (active) {
                item.addView(icon(R.drawable.ic_check, 18, C_PRIMARY),
                        new LinearLayout.LayoutParams(dp(18), dp(18)));
            }
            LinearLayout.LayoutParams ilp = new LinearLayout.LayoutParams(MATCH, WRAP);
            ilp.topMargin = i == 0 ? 0 : dp(8);
            list.addView(item, ilp);
            item.setOnClickListener(v -> {
                dSchoolId = id;
                String portal = schoolPortal(id);
                if (!TextUtils.isEmpty(portal)) dPortal = portal;
                d.dismiss();
                renderContentOnly();
            });
        }
        scroller.addView(list);
        root.addView(scroller, new LinearLayout.LayoutParams(MATCH, dp(240)));
        LinearLayout.LayoutParams cbp = new LinearLayout.LayoutParams(MATCH, dp(44));
        cbp.topMargin = dp(14);
        root.addView(outlinedButton("取消", v -> d.dismiss()), cbp);
        d.setContentView(root);
        d.show();
    }

    private View filledButton(String label, int iconRes, boolean tonal, View.OnClickListener l) {
        int bgColor = tonal ? C_SECONDARY_CONTAINER : C_ACTION;
        int fgColor = tonal ? C_ON_SECONDARY_CONTAINER : C_ON_ACTION;
        LinearLayout btn = new LinearLayout(this);
        btn.setOrientation(LinearLayout.HORIZONTAL);
        btn.setGravity(Gravity.CENTER);
        btn.setMinimumHeight(dp(52));
        btn.setPadding(dp(20), 0, dp(20), 0);
        int rippleColor = Color.argb(46, Color.red(fgColor), Color.green(fgColor), Color.blue(fgColor));
        btn.setBackground(ripple(roundRect(bgColor, 16, 0, 0), rippleColor));
        btn.setContentDescription(label);
        if (!tonal) btn.setElevation(dp(3));
        btn.addView(icon(iconRes, 18, fgColor), new LinearLayout.LayoutParams(dp(18), dp(18)));
        TextView t = tv(label, 15f, fgColor, true);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(WRAP, WRAP);
        tlp.leftMargin = dp(9);
        btn.addView(t, tlp);
        bindTap(btn, label, l);
        return btn;
    }

    private TextView outlinedButton(String label, View.OnClickListener l) {
        TextView b = tv(label, 13.5f, C_PRIMARY, true);
        b.setSingleLine(true);
        b.setGravity(Gravity.CENTER);
        b.setPadding(dp(16), 0, dp(16), 0);
        b.setMinimumHeight(dp(44));
        b.setBackground(ripple(roundRect(C_CARD, 14, C_PRIMARY, 1f), rippleTint()));
        bindTap(b, label, l);
        return b;
    }

    // ---------- 日志页 ----------

    private static final class LogEntry {
        final String time;
        final String message;
        final String level;
        LogEntry(String time, String message, String level) {
            this.time = time;
            this.message = message;
            this.level = level;
        }
    }

    private List<String> logLines() {
        List<String> out = new ArrayList<>();
        JSONObject s = state();
        JSONArray logs = s != null ? s.optJSONArray("logs") : null;
        if (logs == null) return out;
        for (int i = 0; i < logs.length(); i++) {
            String line = logs.optString(i, "");
            if (!line.isEmpty()) out.add(line);
        }
        return out;
    }

    private List<LogEntry> logEntries(int limit) {
        List<String> raw = logLines();
        String q = searchQuery.trim().toLowerCase(Locale.ROOT);
        List<String> filtered = new ArrayList<>();
        for (String line : raw) {
            if (q.isEmpty() || line.toLowerCase(Locale.ROOT).contains(q)) filtered.add(line);
        }
        int from = Math.max(0, filtered.size() - limit);
        List<String> tail = filtered.subList(from, filtered.size());
        List<LogEntry> out = new ArrayList<>();
        for (String line : tail) {
            String[] parts = splitLog(line);
            out.add(new LogEntry(parts[0], parts[1], logLevel(parts[1])));
        }
        Collections.reverse(out);
        return out;
    }

    private String[] splitLog(String line) {
        if (line != null && line.startsWith("[")) {
            int end = line.indexOf(']');
            if (end > 1) {
                String t = line.substring(1, end).trim();
                String m = line.substring(end + 1).trim();
                return new String[]{t, m.isEmpty() ? line : m};
            }
        }
        return new String[]{"", line == null ? "" : line};
    }

    private String logLevel(String msg) {
        String m = msg == null ? "" : msg.toLowerCase(Locale.ROOT);
        if (m.contains("失败") || m.contains("错误") || m.contains("error") || m.contains("拒绝")) return "err";
        if (m.contains("暂停") || m.contains("尚未") || m.contains("未配置") || m.contains("等待")
                || m.contains("冷却") || m.contains("不可达") || m.contains("断开") || m.contains("拦截")) return "warn";
        if (m.contains("成功") || m.contains("完成") || m.contains("恢复") || m.contains("已刷新")
                || m.contains("已保存") || m.contains("已导入") || m.contains("保活")) return "ok";
        return "normal";
    }

    private View logRow(LogEntry e) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.TOP);
        row.setPadding(dp(16), dp(13), dp(16), dp(13));

        int dotColor = C_PRIMARY;
        int pillBg = C_TINT_SOFT();
        if ("warn".equals(e.level)) { dotColor = C_WARN; pillBg = C_ACCENT_SOFT; }
        else if ("err".equals(e.level)) { dotColor = C_ERROR; pillBg = C_ERROR_CONTAINER; }
        else if ("ok".equals(e.level)) { dotColor = C_SUCCESS; pillBg = C_SECONDARY_CONTAINER; }

        FrameLayout dotHost = new FrameLayout(this);
        dotHost.setBackground(circle(pillBg));
        View dot = new View(this);
        dot.setBackground(circle(dotColor));
        dotHost.addView(dot, new FrameLayout.LayoutParams(dp(8), dp(8), Gravity.CENTER));
        LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(dp(26), dp(26));
        dlp.topMargin = dp(1);
        row.addView(dotHost, dlp);

        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        if (!e.time.isEmpty()) {
            TextView t = mono(e.time, 11f, C_ON_SURFACE_VARIANT);
            body.addView(t);
        }
        TextView m = tv(e.message, 13.5f, "err".equals(e.level) ? C_ERROR : C_ON_SURFACE, false);
        m.setLineSpacing(dp(3), 1f);
        LinearLayout.LayoutParams mlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        if (!e.time.isEmpty()) mlp.topMargin = dp(4);
        body.addView(m, mlp);
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        blp.leftMargin = dp(12);
        row.addView(body, blp);
        return row;
    }

    private void buildLogs() {
        List<LogEntry> all = logEntries(Math.max(100, config().optInt("log_limit", 400)));
        contentHost.addView(pageHero(R.drawable.ic_doc,
                isDebugMode() ? "DEBUG · 调试模式" : "ACTIVITY · 运行轨迹",
                isDebugMode() ? "调试日志" : "守护日志",
                isDebugMode()
                        ? "调试模式已开启：展示完整技术日志、探测细节与诊断信息。"
                        : "每一次探测、自愈与设备同步都会留在这里；按状态筛选或搜索关键词回看历史。"),
                new LinearLayout.LayoutParams(MATCH, WRAP));

        String[] fLabels = {"全部", "正常", "成功", "提醒", "异常"};
        HorizontalScrollView chipScroll = new HorizontalScrollView(this);
        chipScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout filters = new LinearLayout(this);
        filters.setOrientation(LinearLayout.HORIZONTAL);
        filters.setGravity(Gravity.CENTER_VERTICAL);
        for (int i = 0; i < fLabels.length; i++) {
            final int idx = i;
            TextView chip = filterChip(fLabels[i], logFilter == idx, () -> {
                logFilter = idx;
                renderContentOnly();
            });
            LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(WRAP, WRAP);
            if (i > 0) clp.leftMargin = dp(6);
            filters.addView(chip, clp);
        }
        chipScroll.addView(filters, new HorizontalScrollView.LayoutParams(WRAP, WRAP));
        LinearLayout.LayoutParams flp = new LinearLayout.LayoutParams(MATCH, WRAP);
        flp.topMargin = dp(14);
        flp.bottomMargin = dp(4);
        contentHost.addView(chipScroll, flp);

        List<LogEntry> entries = new ArrayList<>();
        for (LogEntry e : all) {
            if (logFilter == 1 && !"normal".equals(e.level)) continue;
            if (logFilter == 2 && !"ok".equals(e.level)) continue;
            if (logFilter == 3 && !"warn".equals(e.level)) continue;
            if (logFilter == 4 && !"err".equals(e.level)) continue;
            entries.add(e);
        }
        contentHost.addView(sectionTitle(searchQuery.isEmpty() ? "时间线" : "搜索结果",
                entries.size() + " 条记录"));
        if (entries.isEmpty()) {
            contentHost.addView(emptyView("这里还没有记录",
                    searchQuery.isEmpty() ? "守护运行后会自动写入动态" : "换个关键词或筛选条件试试"),
                    new LinearLayout.LayoutParams(MATCH, WRAP));
            return;
        }
        LinearLayout timeline = card(22, 0);
        for (int i = 0; i < entries.size(); i++) {
            if (i > 0) {
                View div = new View(this);
                div.setBackgroundColor(C_BORDER);
                LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1)));
                dlp.leftMargin = dp(16);
                dlp.rightMargin = dp(16);
                timeline.addView(div, dlp);
            }
            timeline.addView(logRow(entries.get(i)), new LinearLayout.LayoutParams(MATCH, WRAP));
        }
        contentHost.addView(timeline, new LinearLayout.LayoutParams(MATCH, WRAP));
    }

    // ---------- 业务调用 ----------

    private void runAsync(CoreCall task, String payload, java.util.function.Consumer<JSONObject> onDone) {
        new Thread(() -> {
            JSONObject result;
            try {
                result = task.apply(payload);
            } catch (Exception e) {
                result = new JSONObject();
                try {
                    result.put("ok", false);
                    result.put("error", e.getMessage() == null ? e.toString() : e.getMessage());
                } catch (Exception ignored) {}
            }
            JSONObject finalResult = result;
            runOnUiThread(() -> onDone.accept(finalResult));
        }).start();
    }

    private void applySnapshot(JSONObject data) {
        if (data == null) return;
        snapshot = data;
        JSONObject cfg = data.optJSONObject("config");
        if (cfg != null && !draftLoaded) {
            fillDraftFromConfig(cfg);
            draftLoaded = true;
        }
        syncCountdownBase(data);
        String sid = cfg != null ? cfg.optString("school_id", "") : "";
        if (!TextUtils.isEmpty(sid) && !sid.equals(schoolLogoForId)) {
            loadSchoolLogo(sid);
        }
        updateLiveStats();
    }

    /** 向共享核心请求当前学校的高清 PNG 校徽（支持自定义学校校徽） */
    private void loadSchoolLogo(String sid) {
        schoolLogoForId = sid;
        try {
            JSONObject req = new JSONObject();
            req.put("school_id", sid);
            runAsync(p -> Core.call("school_logo", p), req.toString(), resp -> {
                if (!resp.optBoolean("ok")) return;
                JSONObject data = resp.optJSONObject("data");
                if (data == null || !sid.equals(schoolLogoForId)) return;
                String uri = data.optString("logo", "");
                int comma = uri.indexOf(',');
                if (comma < 0) return;
                try {
                    byte[] png = Base64.decode(uri.substring(comma + 1), Base64.DEFAULT);
                    Bitmap bmp = BitmapFactory.decodeByteArray(png, 0, png.length);
                    if (bmp != null) {
                        schoolLogoBitmap = bmp;
                        if (tab == TAB_OVERVIEW) renderContentOnly();
                    }
                } catch (Exception ignored) {
                }
            });
        } catch (Exception ignored) {
        }
    }

    private void refresh() {
        runAsync(p -> Core.call("snapshot"), "{}", resp -> {
            if (resp.optBoolean("ok")) applySnapshot(resp.optJSONObject("data"));
            ensureGuardAutoStart();
            renderAll();
            autoLoadDevicesIfNeeded();
        });
    }

    private void refreshLogs() {
        runAsync(p -> Core.call("snapshot"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                applySnapshot(resp.optJSONObject("data"));
                toast("已刷新日志");
            } else {
                toastError(resp);
            }
            renderAll();
        });
    }

    private void autoLoadDevicesIfNeeded() {
        if (autoDeviceLoadTried) return;
        JSONObject cfg = config();
        // 门户 getOnlineUserInfo 直接下发已登记设备，无需导入自助服务 Cookie 即可展示
        if (cfg == null || cfg.optString("username", "").trim().isEmpty()) return;
        autoDeviceLoadTried = true;
        loadDevices(true);
    }

    private void markDeviceSync() {
        lastDeviceSync = new SimpleDateFormat("HH:mm", Locale.getDefault()).format(new Date());
        prefs().edit().putString(KEY_LAST_DEVICE_SYNC, lastDeviceSync).apply();
    }

    private void loadDevices() {
        loadDevices(false);
    }

    private void loadDevices(boolean silent) {
        if (!silent) toast("正在同步在线设备…");
        String payload;
        try {
            payload = new JSONObject().put("manual", !silent).toString();
        } catch (Exception e) {
            payload = "{}";
        }
        runAsync(p -> Core.call("devices"), payload, resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject data = resp.optJSONObject("data");
                devices = data != null ? data : new JSONObject();
                devicesSynced = true;
                markDeviceSync();
                if (!silent) toast("设备列表已更新");
            } else if (!silent) {
                toastError(resp);
            }
            renderAll();
        });
    }

    private void probeNow() {
        NetworkState.sync(this);
        toast("正在探测网络…");
        runAsync(p -> Core.call("probe"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject data = resp.optJSONObject("data");
                applySnapshot(data);
                String action = data != null ? data.optString("action", "") : "";
                toast(action.isEmpty() ? "探测完成" : action);
            } else {
                toastError(resp);
            }
            renderAll();
            autoLoadDevicesIfNeeded();
        });
    }

    private void reconnectNow() {
        NetworkState.sync(this);
        toast("正在立即重连…");
        runAsync(p -> Core.call("reconnect"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject data = resp.optJSONObject("data");
                applySnapshot(data);
                String action = data != null ? data.optString("action", "") : "";
                toast(action.isEmpty() ? "重连完成" : action);
            } else {
                toastError(resp);
            }
            renderAll();
            autoLoadDevicesIfNeeded();
        });
    }

    private void autoProbe() {
        NetworkState.sync(this);
        runAsync(p -> Core.call("auto_probe"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                applySnapshot(resp.optJSONObject("data"));
                renderAll();
                autoLoadDevicesIfNeeded();
            }
        });
    }

    private void saveConfig(String key, boolean value) {
        JSONObject cfg = config();
        if (cfg.length() == 0) {
            toast("尚未加载配置，请稍后重试");
            renderContentOnly();
            return;
        }
        try {
            JSONObject next = new JSONObject(cfg.toString());
            next.put(key, value);
            // 乐观更新，开关即时响应
            JSONObject s = snapshot != null ? snapshot.optJSONObject("config") : null;
            if (s != null) s.put(key, value);
            renderContentOnly();
            String label = toggleLabel(key);
            runAsync(p -> Core.call("save_config", p), next.toString(), resp -> {
                if (resp.optBoolean("ok")) {
                    applySnapshot(resp.optJSONObject("data"));
                    if ("notify".equals(key) && value
                            && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                            && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                                != PackageManager.PERMISSION_GRANTED) {
                        requestPermissions(
                                new String[]{Manifest.permission.POST_NOTIFICATIONS}, 1002);
                    }
                    if ("wifi_reconnect".equals(key) && value) {
                        JSONObject c = config();
                        String note = NetworkState.ensureWifi(this, true,
                                c.optString("wifi_ssid", ""),
                                c.optInt("wifi_reconnect_cooldown_sec", 60));
                        toast(label + "已开启" + (note.isEmpty() ? "" : " · " + note));
                    } else {
                        toast(label + "已" + (value ? "开启" : "关闭"));
                    }
                    if ("enabled".equals(key)) {
                        overviewTickerStart = SystemClock.elapsedRealtime();
                        overviewTickCount = 0;
                        if (value) autoProbe();
                        updateLiveStats();
                    }
                } else {
                    toastError(resp);
                }
                renderAll();
            });
        } catch (Exception e) {
            toast("保存失败：" + e.getMessage());
            refresh();
        }
    }

    private String toggleLabel(String key) {
        switch (key) {
            case "enabled": return "自动探测与自愈";
            case "keepalive": return "会话保活";
            case "wifi_reconnect": return "Wi‑Fi 链路重连";
            case "notify": return "系统通知";
            default: return "配置";
        }
    }

    private boolean queryServiceRunning() {
        if (GuardService.isRunning()) return true;
        try {
            android.app.ActivityManager am =
                    (android.app.ActivityManager) getSystemService(android.content.Context.ACTIVITY_SERVICE);
            if (am == null) return false;
            for (android.app.ActivityManager.RunningServiceInfo info : am.getRunningServices(64)) {
                if (info.service != null && GuardService.class.getName().equals(info.service.getClassName())) {
                    return true;
                }
            }
        } catch (Exception ignored) {
        }
        return false;
    }

    private boolean isIgnoringBatteryOptimizations() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return true;
        try {
            PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
            return pm != null && pm.isIgnoringBatteryOptimizations(getPackageName());
        } catch (Exception e) {
            return false;
        }
    }

    private void openBatteryOptimizationRequest() {
        if (isIgnoringBatteryOptimizations()) {
            toast("系统已允许 CampusGuard 忽略电池优化");
            renderAll();
            return;
        }
        try {
            Intent i = new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS);
            i.setData(Uri.parse("package:" + getPackageName()));
            startActivity(i);
        } catch (Exception e) {
            try {
                startActivity(new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));
                toast("请在电池优化列表中找到 CampusGuard 并设为「不优化」");
            } catch (Exception ignored) {
                toast("无法打开电池优化设置，请手动在系统设置中允许后台运行");
            }
        }
    }

    private void maybePromptBatteryExemption() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return;
        if (isIgnoringBatteryOptimizations()) return;
        if (config().optString("username", "").trim().isEmpty()) return;
        if (prefs().getBoolean(KEY_BATTERY_PROMPTED, false)) return;
        prefs().edit().putBoolean(KEY_BATTERY_PROMPTED, true).apply();
        if (isFinishing()) return;
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle("开启锁屏持续守护")
                .setMessage("为了锁屏后仍能持续探测并自动重连校园网，需要允许 CampusGuard 忽略电池优化。\n\n部分小米/华为/OPPO/vivo 等机型还需在系统设置中允许「自启动」和「后台运行」。")
                .setNegativeButton("暂不", null)
                .setPositiveButton("去设置", (d, w) -> openBatteryOptimizationRequest())
                .show();
    }

    /** 打开 App 且守护开关开启时自动拉起前台守护服务；用户手动停止后不再强制拉起。 */
    private void ensureGuardAutoStart() {
        serviceRunning = queryServiceRunning();
        if (!GuardService.isDesired(this)) return;
        if (!guardEnabled()) return;
        if (serviceRunning) return;
        boolean started = GuardService.start(this);
        if (started) {
            serviceRunning = true;
            maybePromptBatteryExemption();
            overviewHandler.postDelayed(() -> {
                boolean nowRunning = queryServiceRunning();
                if (nowRunning != serviceRunning) {
                    serviceRunning = nowRunning;
                    renderAll();
                }
            }, 900L);
        }
    }

    private void toggleService() {
        serviceRunning = queryServiceRunning();
        if (serviceRunning) {
            GuardService.stop(this);
            serviceRunning = false;
            toast("已停止后台守护");
        } else {
            boolean started = GuardService.start(this);
            serviceRunning = started;
            if (started) {
                maybePromptBatteryExemption();
                overviewHandler.postDelayed(() -> {
                    boolean nowRunning = queryServiceRunning();
                    if (nowRunning != serviceRunning) {
                        serviceRunning = nowRunning;
                        renderAll();
                    }
                }, 900L);
                toast("已启动后台守护，锁屏后仍会持续守护");
            } else {
                toast("系统暂不允许启动后台服务，请检查自启动与通知权限");
            }
        }
        renderAll();
    }

    private void toastError(JSONObject resp) {
        String err = resp != null ? resp.optString("error", "") : "";
        Toast.makeText(this, "操作失败：" + (err.isEmpty() ? "未知错误" : err), Toast.LENGTH_LONG).show();
    }

    private void confirmBatch(String action) {
        String label = "kick".equals(action) ? "强制下线" : "取消无感认证";
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle("确认批量操作")
                .setMessage("确定要对已选中的 " + selectedIds.size() + " 台设备执行「" + label + "」吗？")
                .setNegativeButton("取消", null)
                .setPositiveButton("确认", (d, w) -> executeBatch(action))
                .show();
    }

    private void executeBatch(String action) {
        List<String> ids = new ArrayList<>(selectedIds);
        toast("正在批量处理 " + ids.size() + " 台设备…");
        new Thread(() -> {
            int ok = 0;
            for (String id : ids) {
                try {
                    JSONObject payload = new JSONObject();
                    payload.put("action", action);
                    payload.put("identifier", id);
                    payload.put("new_name", "");
                    JSONObject resp = Core.call("device_action", payload.toString());
                    if (resp.optBoolean("ok")) ok++;
                } catch (Exception ignored) {}
            }
            int finalOk = ok;
            runOnUiThread(() -> {
                selectedIds.clear();
                toast("批量完成：成功 " + finalOk + " / " + ids.size());
                renderAll();
                loadDevices(true);
            });
        }).start();
    }

    private void showDeviceMenu(JSONObject d) {
        String id = d.optString("identifier", "");
        String name = d.optString("name", "");
        List<String> actions = new ArrayList<>();
        actions.add("设备改名");
        if (isNoSense(d)) actions.add("取消无感认证");
        actions.add("强制下线");
        String[] items = actions.toArray(new String[0]);
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle(name.isEmpty() ? "设备操作" : name)
                .setItems(items, (dialog, which) -> {
                    String picked = items[which];
                    if ("设备改名".equals(picked)) renameDevice(id, name);
                    else if ("取消无感认证".equals(picked)) deviceAction("cancel_nosense", id, "");
                    else deviceAction("kick", id, "");
                })
                .setNegativeButton("取消", null)
                .show();
    }

    private void deviceAction(String action, String id, String newName) {
        JSONObject payload = new JSONObject();
        try {
            payload.put("action", action);
            payload.put("identifier", id);
            payload.put("new_name", newName);
        } catch (Exception ignored) {}
        runAsync(p -> Core.call("device_action", p), payload.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject data = resp.optJSONObject("data");
                String msg = data != null ? data.optString("message", "") : "";
                toast(msg.isEmpty() ? "操作成功" : msg);
                loadDevices(true);
            } else {
                toastError(resp);
            }
        });
    }

    private void renameDevice(String id, String current) {
        inputDialog("设备改名", "为这台设备取一个容易辨认的名字",
                current, "输入新的设备名称", false, "保存",
                s -> deviceAction("rename", id, s.trim()));
    }

    // ---------- 登录 / Cookie / 验证码 ----------

    private void login() {
        if (dUser.trim().isEmpty() || dPwd.isEmpty()) {
            tab = TAB_PORTAL;
            toast("请输入校园网账号和密码");
            renderAll();
            return;
        }
        JSONObject payload = new JSONObject();
        try {
            payload.put("portal_base", dPortal.trim());
            payload.put("username", dUser.trim());
            payload.put("password", dPwd);
            if (!TextUtils.isEmpty(dSchoolId)) payload.put("school_id", dSchoolId);
        } catch (Exception ignored) {}
        toast("正在保存并登录…");
        runAsync(p -> Core.call("login", p), payload.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject data = resp.optJSONObject("data");
                applySnapshot(data);
                JSONObject cfg = data != null ? data.optJSONObject("config") : null;
                if (cfg != null) fillDraftFromConfig(cfg);
                String action = data != null ? data.optString("action", "") : "";
                boolean authOk = data != null && data.optBoolean("auth_ok", false);
                if (authOk) {
                    toast(action.isEmpty() ? "认证成功" : action);
                } else {
                    new AlertDialog.Builder(this, R.style.CampusDialog)
                            .setTitle("认证失败")
                            .setMessage(action.isEmpty() ? "请检查账号、密码与门户地址" : action)
                            .setPositiveButton("确定", null)
                            .show();
                }
            } else {
                toastError(resp);
            }
            renderAll();
            autoLoadDevicesIfNeeded();
        });
    }

    private void importCookieFrom(String cookie) {
        lastImportError = "";
        toast("正在验证自助服务 Cookie…");
        JSONObject p = new JSONObject();
        try {
            p.put("cookie", cookie == null ? "" : cookie.trim());
        } catch (Exception ignored) {}
        runAsync(x -> Core.call("import_cookie", x), p.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject data = resp.optJSONObject("data");
                int count = data != null ? data.optInt("imported", 0) : 0;
                JSONObject cfg = data != null ? data.optJSONObject("config") : null;
                if (cfg != null) {
                    dCookie = cfg.optString("self_service_cookie", dCookie);
                    JSONObject s = snapshot != null ? snapshot.optJSONObject("config") : null;
                    if (s != null) {
                        try { s.put("self_service_cookie", dCookie); } catch (Exception ignored) {}
                    }
                }
                toast("Cookie 已导入，已同步 " + count + " 台设备");
                renderAll();
                loadDevices(true);
            } else {
                String err = resp.optString("error", "");
                lastImportError = err.isEmpty() ? "Cookie 未通过自助服务校验" : err;
                toastError(resp);
                renderAll();
            }
        });
    }

    private void showImportDialog() {
        String desc = "登录自助服务后，从浏览器开发者工具复制 Cookie（含 JSESSIONID）";
        if (!lastImportError.isEmpty()) desc += "\n\n上次导入失败：" + lastImportError;
        inputDialog("导入浏览器 Cookie", desc,
                dCookie, "粘贴 JSESSIONID=...", true, "导入", this::importCookieFrom);
    }

    private void fetchCaptcha() {
        runAsync(p -> Core.call("captcha_challenge"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject d = resp.optJSONObject("data");
                String b64 = d != null ? d.optString("image_base64", "") : "";
                if (!TextUtils.isEmpty(b64)) {
                    try {
                        byte[] bytes = Base64.decode(b64, Base64.DEFAULT);
                        captchaBitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
                    } catch (Exception ignored) {}
                    captchaMsg = (d != null && d.optBoolean("degraded", false) ? "已直连统一身份认证获取验证码；" : "")
                            + "已合成全部帧，请输入完整 4 位字符；密码留空沿用已保存的统一身份认证密码（未保存时沿用校园网密码）";
                    renderAll();
                } else {
                    toast("未获取到验证码图片，请稍后重试");
                }
            } else {
                String err = resp.optString("error", "未知错误");
                captchaMsg = "获取验证码失败：" + err + "（详情已记入日志）";
                toastError(resp);
                renderContentOnly();
                refresh();
            }
        });
    }

    private void captchaLogin() {
        if (TextUtils.isEmpty(dCaptcha.trim())) {
            toast("请输入图中验证码");
            return;
        }
        JSONObject p = new JSONObject();
        try {
            p.put("code", dCaptcha.trim());
            if (!TextUtils.isEmpty(dCasPwd.trim())) p.put("password", dCasPwd.trim());
        } catch (Exception ignored) {}
        runAsync(x -> Core.call("captcha_login", x), p.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                captchaMsg = "登录成功，统一身份认证密码已保存到本机";
                lastImportError = "";
                dCaptcha = "";
                JSONObject data = resp.optJSONObject("data");
                JSONObject cfg = data != null ? data.optJSONObject("config") : null;
                if (cfg != null) {
                    dCookie = cfg.optString("self_service_cookie", dCookie);
                    // 核心已把本次登录成功的统一身份认证密码保存到 self_service_saved_password，回填草稿免下次重输
                    dCasPwd = cfg.optString("self_service_saved_password", dCasPwd);
                    JSONObject s = snapshot != null ? snapshot.optJSONObject("config") : null;
                    if (s != null) {
                        try {
                            s.put("self_service_cookie", dCookie);
                            s.put("self_service_saved_password", dCasPwd);
                        } catch (Exception ignored) {}
                    }
                }
                toast("自助服务会话已导入");
                renderAll();
                loadDevices(true);
            } else {
                String err = resp.optString("error", "未知错误");
                captchaMsg = "登录失败：" + err + "（详情已记入日志）";
                toastError(resp);
            }
            renderContentOnly();
            refresh();
        });
    }

    // ---------- 关于页 / 检查更新 ----------

    private String appVersionName() {
        try {
            PackageInfo p = getPackageManager().getPackageInfo(getPackageName(), 0);
            return p.versionName == null ? "" : p.versionName;
        } catch (Exception e) {
            return "";
        }
    }

    private int appVersionCode() {
        try {
            PackageInfo p = getPackageManager().getPackageInfo(getPackageName(), 0);
            return p.versionCode;
        } catch (Exception e) {
            return 0;
        }
    }

    private void openUrl(String url) {
        if (url == null || url.trim().isEmpty()) return;
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (Exception e) {
            toast("无法打开浏览器，请手动访问：" + url);
        }
    }

    private static int parseIntSafe(String s) {
        try {
            return Integer.parseInt(s);
        } catch (Exception e) {
            return 0;
        }
    }

    private static int compareVersion(String a, String b) {
        String[] x = a.replaceAll("[^0-9.]", "").split("\\.");
        String[] y = b.replaceAll("[^0-9.]", "").split("\\.");
        int n = Math.max(x.length, y.length);
        for (int i = 0; i < n; i++) {
            int va = i < x.length && !x[i].isEmpty() ? parseIntSafe(x[i]) : 0;
            int vb = i < y.length && !y[i].isEmpty() ? parseIntSafe(y[i]) : 0;
            if (va != vb) return Integer.compare(va, vb);
        }
        return 0;
    }

    // ---------- v1.4.0：守护报告（日报 / 周报卡片与分享） ----------

    private String fmtSeconds(long secs) {
        if (secs <= 0) return "0 分钟";
        long h = secs / 3600;
        long m = (secs % 3600) / 60;
        long s = secs % 60;
        if (h > 0) return h + " 小时 " + m + " 分";
        if (m > 0) return m + " 分 " + s + " 秒";
        return s + " 秒";
    }

    private TextView pillButton(String label, boolean primary, Runnable onClick) {
        TextView b = tv(label, 13f, primary ? C_ON_PRIMARY : C_PRIMARY, true);
        b.setGravity(Gravity.CENTER);
        b.setPadding(dp(14), dp(9), dp(14), dp(9));
        b.setBackground(ripple(roundRect(primary ? C_PRIMARY : C_PRIMARY_CONTAINER, 12,
                primary ? 0 : C_BORDER, primary ? 0f : 1f), rippleTint()));
        b.setOnClickListener(v -> {
            pulseTapLoading(label);
            onClick.run();
        });
        return b;
    }

    private void shareText(String text, String chooserTitle) {
        Intent share = new Intent(Intent.ACTION_SEND);
        share.setType("text/plain");
        share.putExtra(Intent.EXTRA_TEXT, text);
        startActivity(Intent.createChooser(share, chooserTitle));
    }

    private void shareCardImage() {
        if (reportData == null) {
            toast("报告尚未加载完成");
            return;
        }
        String uri = reportData.optString("card", "");
        String prefix = "data:image/png;base64,";
        if (!uri.startsWith(prefix)) {
            toast("卡片图片暂不可用");
            return;
        }
        try {
            byte[] png = Base64.decode(uri.substring(prefix.length()), Base64.DEFAULT);
            File dir = new File(getFilesDir(), "cards");
            if (!dir.exists()) dir.mkdirs();
            String name = "CampusGuard-" + (reportRange == 1 ? "week" : "day") + "-"
                    + reportData.optString("from", "today").replace("-", "") + ".png";
            try (FileOutputStream out = new FileOutputStream(new File(dir, name))) {
                out.write(png);
            }
            Intent share = new Intent(Intent.ACTION_SEND);
            share.setType("image/png");
            share.putExtra(Intent.EXTRA_STREAM,
                    Uri.parse("content://com.campusguard.mobile.cardprovider/" + name));
            share.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivity(Intent.createChooser(share, "分享守护卡片"));
        } catch (Exception e) {
            toast("分享卡片失败：" + e.getMessage());
        }
    }

    private void exportDiagnostics() {
        runAsync(p -> Core.call("diagnostics"), "{}", resp -> {
            JSONObject d = resp.optJSONObject("data");
            if (d == null) {
                toastError(resp);
                return;
            }
            String text = d.optString("text");
            String name = d.optString("filename", "CampusGuard-diagnostics.txt");
            try (FileOutputStream out = new FileOutputStream(new File(getFilesDir(), name))) {
                out.write(text.getBytes(StandardCharsets.UTF_8));
                toast("脱敏诊断包已保存：" + name);
                shareText(text, "分享脱敏诊断包");
            } catch (Exception e) {
                toast("保存诊断包失败：" + e.getMessage());
            }
        });
    }

    private void saveConfigInt(String key, int value) {
        JSONObject cfg = config();
        if (cfg.length() == 0) {
            toast("尚未加载配置，请稍后重试");
            return;
        }
        try {
            JSONObject next = new JSONObject(cfg.toString());
            next.put(key, value);
            JSONObject s = snapshot != null ? snapshot.optJSONObject("config") : null;
            if (s != null) s.put(key, value);
            runAsync(p -> Core.call("save_config", p), next.toString(), resp -> {
                if (resp.optBoolean("ok")) applySnapshot(resp.optJSONObject("data"));
                else toastError(resp);
            });
        } catch (Exception e) {
            toast("保存配置失败：" + e.getMessage());
        }
    }

    private LinearLayout metricCell(String label, String value) {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.addView(tv(label, 11.5f, C_ON_SURFACE_VARIANT, false));
        TextView v = tv(value, 20f, C_ON_SURFACE, true);
        LinearLayout.LayoutParams vp = new LinearLayout.LayoutParams(MATCH, WRAP);
        vp.topMargin = dp(4);
        c.addView(v, vp);
        return c;
    }

    private void renderReportStats(LinearLayout box, JSONObject d) {
        box.removeAllViews();
        LinearLayout hero = new LinearLayout(this);
        hero.setOrientation(LinearLayout.HORIZONTAL);
        hero.setGravity(Gravity.CENTER_VERTICAL);
        TextView score = tv(String.valueOf(d.optInt("score")), 40f, C_PRIMARY, true);
        hero.addView(score);
        TextView total = tv(" / 100", 14f, C_ON_SURFACE_VARIANT, false);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(WRAP, WRAP);
        tlp.leftMargin = dp(4);
        hero.addView(total, tlp);
        TextView grade = statusPill(d.optString("grade", "—"), C_PRIMARY_CONTAINER, C_ON_PRIMARY_CONTAINER);
        LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(WRAP, WRAP);
        glp.leftMargin = dp(14);
        hero.addView(grade, glp);
        box.addView(hero);

        TextView verdict = tv(d.optString("verdict", ""), 13f, C_ON_SURFACE_VARIANT, false);
        LinearLayout.LayoutParams vlp = new LinearLayout.LayoutParams(MATCH, WRAP);
        vlp.topMargin = dp(8);
        box.addView(verdict, vlp);

        String recover = d.optLong("disconnects", 0) > 0
                ? fmtSeconds(d.optLong("avg_recover_sec", 0)) : "--";
        String[][] cells = {
                {"在线率", d.optInt("online_rate", 0) + "%", "自动自愈", d.optLong("heals", 0) + " 次"},
                {"断线次数", d.optLong("disconnects", 0) + " 次", "平均恢复", recover},
                {"探测次数", d.optLong("checks", 0) + " 次", "累计守护", fmtSeconds(d.optLong("uptime_sec", 0))},
        };
        for (String[] row : cells) {
            LinearLayout line = new LinearLayout(this);
            line.setOrientation(LinearLayout.HORIZONTAL);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(MATCH, WRAP);
            lp.topMargin = dp(14);
            line.addView(metricCell(row[0], row[1]), new LinearLayout.LayoutParams(0, WRAP, 1f));
            line.addView(metricCell(row[2], row[3]), new LinearLayout.LayoutParams(0, WRAP, 1f));
            box.addView(line, lp);
        }

        TextView causeTitle = tv("断线原因分布", 14f, C_ON_SURFACE, true);
        LinearLayout.LayoutParams ctp = new LinearLayout.LayoutParams(MATCH, WRAP);
        ctp.topMargin = dp(16);
        box.addView(causeTitle, ctp);
        JSONArray causes = d.optJSONArray("causes");
        if (causes != null) {
            for (int i = 0; i < causes.length(); i++) {
                JSONArray pair = causes.optJSONArray(i);
                if (pair == null) continue;
                LinearLayout row = new LinearLayout(this);
                row.setOrientation(LinearLayout.HORIZONTAL);
                row.setGravity(Gravity.CENTER_VERTICAL);
                LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(MATCH, WRAP);
                rlp.topMargin = dp(6);
                row.addView(tv(pair.optString(0), 12.5f, C_ON_SURFACE_VARIANT, false),
                        new LinearLayout.LayoutParams(0, WRAP, 1f));
                row.addView(tv(pair.optLong(1) + " 次", 12.5f, C_ON_SURFACE, true));
                box.addView(row, rlp);
            }
        }

        TextView preview = tv(d.optString("text", ""), 12f, C_ON_SURFACE_VARIANT, false);
        preview.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams plp = new LinearLayout.LayoutParams(MATCH, WRAP);
        plp.topMargin = dp(14);
        box.addView(preview, plp);
    }

    private LinearLayout buildQuietCard() {
        LinearLayout c = card(20, 0);
        JSONObject cfg = config();
        c.addView(sectionTitle("勿扰时段", cfg.optBoolean("quiet_enabled") ? "已开启" : "未开启"));
        c.addView(switchRow(cfg, "quiet_enabled", R.drawable.ic_bell,
                "夜间静默", "暂停自动探测 / 自愈与系统通知，手动操作仍可用"));
        LinearLayout hours = new LinearLayout(this);
        hours.setOrientation(LinearLayout.HORIZONTAL);
        hours.setGravity(Gravity.CENTER_VERTICAL);
        hours.setPadding(dp(16), dp(4), dp(16), dp(14));
        hours.addView(tv("时段", 14f, C_ON_SURFACE, true));
        TextView spacer = new TextView(this);
        hours.addView(spacer, new LinearLayout.LayoutParams(0, WRAP, 1f));
        int start = cfg.optInt("quiet_start_hour", 23);
        int end = cfg.optInt("quiet_end_hour", 7);
        TextView startBtn = pillButton(String.format(Locale.CHINA, "开始 %02d:00", start), false,
                () -> saveConfigInt("quiet_start_hour", (config().optInt("quiet_start_hour", 23) + 23) % 24));
        hours.addView(startBtn);
        TextView endBtn = pillButton(String.format(Locale.CHINA, "结束 %02d:00", end), false,
                () -> saveConfigInt("quiet_end_hour", (config().optInt("quiet_end_hour", 7) + 23) % 24));
        LinearLayout.LayoutParams elp = new LinearLayout.LayoutParams(WRAP, WRAP);
        elp.leftMargin = dp(8);
        hours.addView(endBtn, elp);
        c.addView(hours);
        c.addView(hintText("点击时段按钮每次递增 1 小时；起止相同表示全天勿扰。"));
        return c;
    }

    private void buildReports() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(16), dp(8), dp(16), dp(28));
        root.addView(pageHero(R.drawable.ic_doc, "V1.4 · OBSERVABILITY", "守护报告",
                "把每一次安静的守护，凝成可分享的日报与周报卡片"));

        LinearLayout seg = segmented(new String[]{"日报", "周报"}, reportRange, idx -> {
            reportRange = idx;
            reportData = null;
            buildReports();
        });
        LinearLayout.LayoutParams segLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        segLp.topMargin = dp(14);
        root.addView(seg, segLp);

        LinearLayout stats = card(20, 18);
        stats.addView(hintText("正在生成守护报告…"));
        root.addView(stats, new LinearLayout.LayoutParams(MATCH, WRAP));

        HorizontalScrollView actionsScroll = new HorizontalScrollView(this);
        actionsScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        actions.setGravity(Gravity.CENTER_VERTICAL);
        actions.addView(pillButton("分享卡片图片", true, this::shareCardImage));
        LinearLayout.LayoutParams ap = new LinearLayout.LayoutParams(WRAP, WRAP);
        ap.leftMargin = dp(8);
        actions.addView(pillButton("分享文案", false, () -> {
            if (reportData == null) toast("报告尚未加载完成");
            else shareText(reportData.optString("text", ""), "分享守护摘要");
        }), ap);
        actions.addView(pillButton("脱敏诊断包", false, this::exportDiagnostics), ap);
        actions.setPadding(0, dp(12), 0, dp(4));
        actionsScroll.addView(actions);
        root.addView(actionsScroll, new LinearLayout.LayoutParams(MATCH, WRAP));

        LinearLayout.LayoutParams qp = new LinearLayout.LayoutParams(MATCH, WRAP);
        qp.topMargin = dp(10);
        root.addView(buildQuietCard(), qp);
        contentHost.addView(root);

        String range = reportRange == 1 ? "week" : "day";
        runAsync(p -> Core.call("report_card", p), "{\"range\":\"" + range + "\"}", resp -> {
            JSONObject data = resp.optJSONObject("data");
            if (data != null) {
                reportData = data;
                renderReportStats(stats, data);
            } else {
                stats.removeAllViews();
                stats.addView(hintText("报告生成失败：" + resp.optString("error", "未知错误")));
            }
        });
    }

    private boolean isDebugMode() {
        return config().optBoolean("debug_mode", false);
    }

    private void setDebugMode(boolean enabled) {
        JSONObject cfg = config();
        if (cfg.length() == 0) {
            toast("尚未加载配置，请稍后再试");
            return;
        }
        try {
            JSONObject next = new JSONObject(cfg.toString());
            next.put("debug_mode", enabled);
            runAsync(p -> Core.call("save_config", p), next.toString(), resp -> {
                if (resp.optBoolean("ok")) {
                    applySnapshot(resp.optJSONObject("data"));
                    toast(enabled ? "调试模式已开启：日志将显示完整技术细节" : "调试模式已关闭");
                    renderAll();
                } else {
                    toastError(resp);
                }
            });
        } catch (Exception e) {
            toast("切换调试模式失败");
        }
    }

    private void buildMore() {
        contentHost.addView(pageHero(R.drawable.ic_more, "MORE · 更多功能",
                "全部工具",
                "把低频入口收进这里，底部导航保持简洁；常用操作仍然一触即达。"),
                new LinearLayout.LayoutParams(MATCH, WRAP));

        contentHost.addView(sectionTitle("服务与管理", "4 个入口"));
        LinearLayout hub = card(22, 0);
        View service = promiseRow(R.drawable.ic_shield, C_PRIMARY, "自助服务",
                "统一身份认证登录、在线设备改名与强制下线");
        service.setBackground(ripple(roundRect(C_CARD, 18, 0, 0), rippleTint()));
        service.setOnClickListener(v -> switchTab(TAB_SERVICE));
        hub.addView(service);
        hub.addView(dividerRow());
        View reports = promiseRow(R.drawable.ic_share, C_PRIMARY, "守护报告",
                "日报与周报、守护评分和历史趋势");
        reports.setBackground(ripple(roundRect(C_CARD, 18, 0, 0), rippleTint()));
        reports.setOnClickListener(v -> switchTab(TAB_REPORTS));
        hub.addView(reports);
        hub.addView(dividerRow());
        View logs = promiseRow(R.drawable.ic_doc, C_PRIMARY, "运行日志",
                "回看最近的探测、自愈与操作记录");
        logs.setBackground(ripple(roundRect(C_CARD, 18, 0, 0), rippleTint()));
        logs.setOnClickListener(v -> switchTab(TAB_LOGS));
        hub.addView(logs);
        hub.addView(dividerRow());
        View archive = promiseRow(R.drawable.ic_shield, C_PRIMARY, "加密档案迁移",
                "口令加密导出 / 导入学校与规则配置");
        archive.setBackground(ripple(roundRect(C_CARD, 18, 0, 0), rippleTint()));
        archive.setOnClickListener(v -> showArchiveDialog());
        hub.addView(archive);
        hub.addView(dividerRow());
        View about = promiseRow(R.drawable.ic_info, C_PRIMARY, "关于与更新",
                "版本信息、检查更新与作者故事");
        about.setBackground(ripple(roundRect(C_CARD, 18, 0, 0), rippleTint()));
        about.setOnClickListener(v -> switchTab(TAB_ABOUT));
        hub.addView(about);
        contentHost.addView(hub, new LinearLayout.LayoutParams(MATCH, WRAP));

        if (isDebugMode()) {
            contentHost.addView(sectionTitle("调试模式", "已开启"));
            LinearLayout dbg = card(22, 18);
            TextView d = tv("当前展示完整技术日志与诊断细节；可在「关于与更新」连续点击版本号 5 次关闭。",
                    13f, C_ON_SURFACE_VARIANT, false);
            d.setLineSpacing(dp(3), 1f);
            dbg.addView(d);
            contentHost.addView(dbg, new LinearLayout.LayoutParams(MATCH, WRAP));
        }
    }

    private void buildAbout() {
        String version = appVersionName();

        // 品牌故事头卡：深青瓷 + 暖金点缀
        LinearLayout hero = new LinearLayout(this);
        hero.setOrientation(LinearLayout.VERTICAL);
        hero.setPadding(dp(24), dp(26), dp(24), dp(24));
        hero.setBackground(consoleBackground(24));
        hero.setElevation(dp(4));

        FrameLayout emblem = new FrameLayout(this);
        emblem.setBackground(circle(Color.argb(38, 255, 255, 255)));
        ImageView brandMark = new ImageView(this);
        brandMark.setImageResource(R.drawable.ic_brand);
        brandMark.setScaleType(ImageView.ScaleType.FIT_CENTER);
        emblem.addView(brandMark, new FrameLayout.LayoutParams(dp(34), dp(34), Gravity.CENTER));
        hero.addView(emblem, new LinearLayout.LayoutParams(dp(56), dp(56)));

        TextView eyebrow = tv("A QUIET GUARDIAN · 安静的守护", 11.5f, C_CONSOLE_SUB, true);
        LinearLayout.LayoutParams ebp = new LinearLayout.LayoutParams(WRAP, WRAP);
        ebp.topMargin = dp(20);
        hero.addView(eyebrow, ebp);

        TextView name = tv("CampusGuard", 26f, C_ON_CONSOLE, true);
        LinearLayout.LayoutParams np = new LinearLayout.LayoutParams(MATCH, WRAP);
        np.topMargin = dp(6);
        hero.addView(name, np);

        TextView tagline = tv("让连接，安静地一直在。", 15f, Color.argb(226, 255, 255, 255), false);
        LinearLayout.LayoutParams tp = new LinearLayout.LayoutParams(MATCH, WRAP);
        tp.topMargin = dp(8);
        hero.addView(tagline, tp);

        View rule = new View(this);
        rule.setBackgroundColor(Color.argb(70, 255, 255, 255));
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(dp(32), Math.max(1, dp(2)));
        rp.topMargin = dp(22);
        hero.addView(rule, rp);

        LinearLayout verRow = new LinearLayout(this);
        verRow.setOrientation(LinearLayout.HORIZONTAL);
        verRow.setGravity(Gravity.CENTER_VERTICAL);
        TextView verLabel = tv("SELF-HEALING CAMPUS NETWORK", 11.5f, Color.argb(185, 185, 244, 250), false);
        verRow.addView(verLabel, new LinearLayout.LayoutParams(0, WRAP, 1f));
        TextView verPill = statusPill("版本 " + (version.isEmpty() ? "—" : "v" + version),
                Color.argb(44, 255, 255, 255), C_ON_CONSOLE);
        verPill.setContentDescription("版本号，连续点击可切换调试模式");
        verPill.setOnClickListener(v -> {
            long now = SystemClock.elapsedRealtime();
            if (now - debugTapAt > 3000L) debugTapCount = 0;
            debugTapAt = now;
            debugTapCount++;
            if (debugTapCount >= 5) {
                debugTapCount = 0;
                setDebugMode(!isDebugMode());
            } else if (debugTapCount >= 3) {
                toast("再连续点击 " + (5 - debugTapCount) + " 次可切换调试模式");
            }
        });
        verRow.addView(verPill);
        LinearLayout.LayoutParams vrp = new LinearLayout.LayoutParams(MATCH, WRAP);
        vrp.topMargin = dp(14);
        hero.addView(verRow, vrp);
        contentHost.addView(hero, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 故事
        contentHost.addView(sectionTitle("我们的故事", "从一次掉线开始"));
        LinearLayout story = card(22, 20);
        TextView lead = tv("每一次掉线，都不该由你来反复点开浏览器、重新输入账号。",
                15.5f, C_ON_SURFACE, true);
        lead.setLineSpacing(dp(4), 1f);
        story.addView(lead);
        String[] paragraphs = {
                "它始于一个很朴素的念头：校园网应该像空气一样自然存在，而不是每天需要照料的一件小事。",
                "于是有了它——安静地守在后台，留意每一次连接，在断开的那一刻替你轻轻接好；登录、保活、重连，都在你不经意间完成。",
                "不打扰，也不喧哗。你只管去上课、去开会、去听一首歌，剩下的交给它。"
        };
        for (String p : paragraphs) {
            TextView para = tv(p, 13.5f, C_ON_SURFACE_VARIANT, false);
            para.setLineSpacing(dp(4), 1f);
            LinearLayout.LayoutParams pp = new LinearLayout.LayoutParams(MATCH, WRAP);
            pp.topMargin = dp(12);
            story.addView(para, pp);
        }
        contentHost.addView(story, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 承诺
        contentHost.addView(sectionTitle("我们坚持的三件事", "为安心而设计"));
        LinearLayout promise = card(22, 0);
        promise.addView(promiseRow(R.drawable.ic_bolt, C_PRIMARY, "无感自愈",
                "断线或被门户拦截时自动恢复，不必再手动折腾"));
        promise.addView(dividerRow());
        promise.addView(promiseRow(R.drawable.ic_shield, C_ACCENT, "本机优先",
                "账号与会话只留在这台设备，不经过任何第三方"));
        promise.addView(dividerRow());
        promise.addView(promiseRow(R.drawable.ic_devices, C_PRIMARY, "尽在掌握",
                "在线设备与守护动态清晰呈现，随时可查可管"));
        contentHost.addView(promise, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 关于作者
        contentHost.addView(sectionTitle("关于作者", "独立作品"));
        LinearLayout author = card(22, 0);
        LinearLayout authorHead = new LinearLayout(this);
        authorHead.setOrientation(LinearLayout.HORIZONTAL);
        authorHead.setGravity(Gravity.CENTER_VERTICAL);
        authorHead.setPadding(dp(18), dp(16), dp(18), dp(8));
        FrameLayout authorAvatar = new FrameLayout(this);
        authorAvatar.setBackground(circle(C_PRIMARY_CONTAINER));
        authorAvatar.addView(icon(R.drawable.ic_shield, 22, C_PRIMARY),
                new FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER));
        authorHead.addView(authorAvatar, new LinearLayout.LayoutParams(dp(46), dp(46)));
        LinearLayout authorInfo = new LinearLayout(this);
        authorInfo.setOrientation(LinearLayout.VERTICAL);
        authorInfo.addView(tv("Alleyf", 16f, C_ON_SURFACE, true));
        TextView role = hintText("独立设计、开发与维护");
        LinearLayout.LayoutParams rolp = new LinearLayout.LayoutParams(MATCH, WRAP);
        rolp.topMargin = dp(3);
        authorInfo.addView(role, rolp);
        LinearLayout.LayoutParams ailp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        ailp.leftMargin = dp(12);
        authorHead.addView(authorInfo, ailp);
        author.addView(authorHead);
        TextView quote = hintText("把复杂的连接留给程序，把简单的日常留给你。");
        quote.setPadding(dp(18), 0, dp(18), dp(14));
        author.addView(quote);
        author.addView(dividerRow());
        author.addView(actionRow(R.drawable.ic_info, C_PRIMARY, "访问作者主页",
                "github.com/Alleyf", icon(R.drawable.ic_more, 16, C_ON_SURFACE_VARIANT),
                () -> openUrl("https://github.com/Alleyf")), new LinearLayout.LayoutParams(MATCH, WRAP));
        contentHost.addView(author, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 外观
        contentHost.addView(sectionTitle("外观", "按时间 · 浅色 · 深色 · 跟随系统"));
        LinearLayout appearanceCard = card(22, 16);
        appearanceCard.addView(tv("主题外观", 15f, C_ON_SURFACE, true));
        TextView appearanceSub = hintText("默认按当前时间自动切换：07:00–19:00 浅色，19:00–次日 07:00 深色；也可固定浅色/深色或跟随系统。");
        LinearLayout.LayoutParams aslp = new LinearLayout.LayoutParams(MATCH, WRAP);
        aslp.topMargin = dp(4);
        appearanceCard.addView(appearanceSub, aslp);
        final String[] appModes = {"auto", "light", "dark", "system"};
        final String[] appLabels = {"自动", "浅色", "深色", "跟随系统"};
        String curMode = appearancePref();
        int appSel = 0;
        for (int i = 0; i < appModes.length; i++) if (appModes[i].equals(curMode)) appSel = i;
        LinearLayout appSeg = segmented(appLabels, appSel, idx -> {
            prefs().edit().putString(KEY_APPEARANCE, appModes[idx]).apply();
            recreate();
        });
        LinearLayout.LayoutParams appSegLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        appSegLp.topMargin = dp(12);
        appearanceCard.addView(appSeg, appSegLp);
        contentHost.addView(appearanceCard, new LinearLayout.LayoutParams(MATCH, WRAP));

        // 版本与更新
        contentHost.addView(sectionTitle("版本与更新", "保持更好的体验"));
        LinearLayout upd = card(22, 18);
        LinearLayout cur = new LinearLayout(this);
        cur.setOrientation(LinearLayout.HORIZONTAL);
        cur.setGravity(Gravity.CENTER_VERTICAL);
        cur.addView(tv("当前版本", 14.5f, C_ON_SURFACE_VARIANT, false),
                new LinearLayout.LayoutParams(0, WRAP, 1f));
        TextView cv = tv(version.isEmpty() ? "—" : "v" + version, 14.5f, C_ON_SURFACE, true);
        cv.setGravity(Gravity.END);
        cur.addView(cv, new LinearLayout.LayoutParams(WRAP, WRAP));
        upd.addView(cur);
        LinearLayout.LayoutParams btnLp = new LinearLayout.LayoutParams(MATCH, dp(50));
        btnLp.topMargin = dp(16);
        upd.addView(filledButton(checkingUpdate ? "正在检查新版本…" : "检查更新",
                R.drawable.ic_refresh, true, v -> checkUpdate()), btnLp);
        contentHost.addView(upd, new LinearLayout.LayoutParams(MATCH, WRAP));

        if (updateInfo.length() > 0) {
            LinearLayout result = card(20, 18);
            LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(MATCH, WRAP);
            rlp.topMargin = dp(10);
            String error = updateInfo.optString("error", "");
            if (!error.isEmpty()) {
                result.addView(tv("暂时没能连上更新服务，请稍后再试。", 14f, C_ON_SURFACE, true));
                TextView again = outlinedButton("重新检查", v -> checkUpdate());
                LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(WRAP, dp(42));
                alp.topMargin = dp(12);
                result.addView(again, alp);
            } else {
                boolean available = updateInfo.optBoolean("available", false);
                String latest = updateInfo.optString("latest", "");
                String url = updateInfo.optString("url", RELEASE_URL);
                result.addView(tv(available ? "有新版本可用 · " + latest : "已是最新版本，安心使用",
                        15f, available ? C_ACCENT : C_SUCCESS, true));
                if (available) {
                    TextView sub = hintText("更新会带来更稳定的连接体验与细节打磨，点击即可前往获取。");
                    LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
                    slp.topMargin = dp(6);
                    result.addView(sub, slp);
                    TextView go = outlinedButton("前往获取", v -> openUrl(url));
                    LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(WRAP, dp(42));
                    glp.topMargin = dp(12);
                    result.addView(go, glp);
                }
            }
            contentHost.addView(result, rlp);
        }

        TextView footer = tv("© 2026 CampusGuard · 为每一次稳定连接而作",
                11.5f, C_ON_SURFACE_VARIANT, false);
        footer.setGravity(Gravity.CENTER_HORIZONTAL);
        LinearLayout.LayoutParams fp = new LinearLayout.LayoutParams(MATCH, WRAP);
        fp.topMargin = dp(24);
        fp.bottomMargin = dp(6);
        contentHost.addView(footer, fp);
    }

    private View promiseRow(int iconRes, int tint, String title, String subtitle) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(18), dp(14), dp(18), dp(14));
        FrameLayout badge = new FrameLayout(this);
        badge.setBackground(circle(tint == C_ACCENT ? C_ACCENT_SOFT : C_TINT_SOFT()));
        badge.addView(icon(iconRes, 19, tint), new FrameLayout.LayoutParams(dp(19), dp(19), Gravity.CENTER));
        row.addView(badge, new LinearLayout.LayoutParams(dp(38), dp(38)));
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.addView(tv(title, 15f, C_ON_SURFACE, true));
        TextView s = hintText(subtitle);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(MATCH, WRAP);
        slp.topMargin = dp(3);
        body.addView(s, slp);
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(0, WRAP, 1f);
        blp.leftMargin = dp(12);
        row.addView(body, blp);
        return row;
    }

    private View dividerRow() {
        View line = new View(this);
        line.setBackgroundColor(C_BORDER);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(MATCH, Math.max(1, dp(1)));
        lp.leftMargin = dp(18);
        lp.rightMargin = dp(18);
        line.setLayoutParams(lp);
        return line;
    }

    private void checkUpdate() {
        if (checkingUpdate) return;
        checkingUpdate = true;
        renderContentOnly();
        new Thread(() -> {
            JSONObject result = new JSONObject();
            try {
                URL url = new URL(LATEST_API);
                HttpURLConnection conn = (HttpURLConnection) url.openConnection();
                conn.setConnectTimeout(8000);
                conn.setReadTimeout(8000);
                conn.setRequestMethod("GET");
                conn.setRequestProperty("Accept", "application/vnd.github+json");
                conn.setRequestProperty("User-Agent", "CampusGuard-Android");
                int code = conn.getResponseCode();
                if (code != 200) throw new IOException("HTTP " + code);
                StringBuilder sb = new StringBuilder();
                try (BufferedReader r = new BufferedReader(
                        new InputStreamReader(conn.getInputStream(), StandardCharsets.UTF_8))) {
                    String line;
                    while ((line = r.readLine()) != null) sb.append(line).append('\n');
                }
                conn.disconnect();
                JSONObject release = new JSONObject(sb.toString());
                String tag = release.optString("tag_name", "");
                String latest = tag.replaceFirst("^v", "");
                result.put("latest", tag.isEmpty() ? "未知" : tag);
                result.put("available", !latest.isEmpty() && compareVersion(latest, appVersionName()) > 0);
                result.put("url", release.optString("html_url", RELEASE_URL));
                result.put("notes", release.optString("body", ""));
                JSONArray assets = release.optJSONArray("assets");
                if (assets != null) {
                    for (int i = 0; i < assets.length(); i++) {
                        JSONObject a = assets.optJSONObject(i);
                        if (a != null && a.optString("name", "").toLowerCase(Locale.ROOT).endsWith(".apk")) {
                            result.put("apk_url", a.optString("browser_download_url", ""));
                            break;
                        }
                    }
                }
            } catch (Exception e) {
                try {
                    result.put("error", e.getMessage() == null ? e.toString() : e.getMessage());
                } catch (Exception ignored) {
                }
            }
            JSONObject finalResult = result;
            runOnUiThread(() -> {
                checkingUpdate = false;
                updateInfo = finalResult;
                renderContentOnly();
                String err = finalResult.optString("error", "");
                if (!err.isEmpty()) toast("暂时没能连上更新服务，请稍后再试");
                else toast(finalResult.optBoolean("available")
                        ? "发现新版本 " + finalResult.optString("latest")
                        : "当前已是最新版本");
            });
        }).start();
    }

    // ---------- 更多菜单 / 分享 / 清空日志 ----------

    private void showMoreMenu() {
        String[] items = {
                serviceRunning ? "停止后台守护" : "启动后台守护",
                "主动下线本机（验证自愈）",
                "断开并忘记校园 Wi‑Fi",
                "分享状态摘要",
                "刷新本地快照",
                "清空运行日志"
        };
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle("更多操作")
                .setItems(items, (d, which) -> {
                    if (which == 0) toggleService();
                    else if (which == 1) confirmKickCurrent();
                    else if (which == 2) confirmForgetWifi();
                    else if (which == 3) shareSummary();
                    else if (which == 4) {
                        refresh();
                        toast("已刷新本地快照");
                    } else confirmClearLogs();
                })
                .show();
    }

    private void confirmKickCurrent() {
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle("主动下线当前设备")
                .setMessage("将通过自助服务把本机强制下线，用于验证后台守护的自动重连与自愈效果。确定继续吗？")
                .setNegativeButton("取消", null)
                .setPositiveButton("下线本机", (d, w) -> runAsync(p -> Core.call("kick_current"), "{}", resp -> {
                    if (resp.optBoolean("ok")) {
                        JSONObject data = resp.optJSONObject("data");
                        toast("已下线：" + (data != null ? data.optString("message", "本机") : "本机"));
                        loadDevices(true);
                    } else {
                        toastError(resp);
                    }
                }))
                .show();
    }

    private void confirmForgetWifi() {
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle("断开并忘记校园 Wi‑Fi")
                .setMessage("将断开当前校园 Wi‑Fi；Android 10+ 禁止 App 直接删除系统已保存的网络，会打开系统 Wi‑Fi 设置供你点「忘记网络」。忘记后请重新选择校园 Wi‑Fi 以验证自愈。")
                .setNegativeButton("取消", null)
                .setPositiveButton("断开并忘记", (d, w) -> {
                    String note = NetworkState.forgetWifi(this);
                    toast(note);
                    new android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(this::refresh, 1200);
                })
                .show();
    }

    private void confirmClearLogs() {
        new AlertDialog.Builder(this, R.style.CampusDialog)
                .setTitle("清空运行日志")
                .setMessage("确定要清空全部运行日志吗？此操作不可撤销。")
                .setNegativeButton("取消", null)
                .setPositiveButton("清空", (d, w) -> runAsync(p -> Core.call("clear_logs"), "{}", r -> {
                    if (r.optBoolean("ok")) toast("日志已清空");
                    else toastError(r);
                    refresh();
                }))
                .show();
    }

    private void shareSummary() {
        JSONObject st = state();
        String detail = snapshot != null ? snapshot.optString("detail", "") : "";
        String uptime = formatUptime(stateLong("uptime_sec"));
        boolean cookie = isCookieImported(config());
        String summary = "CampusGuard 状态摘要\n"
                + "状态：" + statusTitle() + "（" + (detail.isEmpty() ? "暂无" : detail) + "）\n"
                + "统计：探测 " + stateLong("checks") + " 次 · 自愈 " + stateLong("heals") + " 次\n"
                + "在线设备数：" + (devicesSynced ? String.valueOf(deviceCount()) : "未同步") + "\n"
                + "守护：" + (config().optBoolean("enabled", false) ? "已开启" : "已暂停")
                + " · 自助服务会话：" + (cookie ? "已导入" : "未导入")
                + (uptime.isEmpty() ? "" : " · 已稳定守护 " + uptime);
        Intent send = new Intent(Intent.ACTION_SEND);
        send.setType("text/plain");
        send.putExtra(Intent.EXTRA_TEXT, summary);
        startActivity(Intent.createChooser(send, "分享状态摘要"));
    }
}
