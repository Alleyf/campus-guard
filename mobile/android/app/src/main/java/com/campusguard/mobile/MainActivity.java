package com.campusguard.mobile;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.Base64;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * 校园网自愈守护 · Android 端
 * 设计规范融合：
 * - Apple HIG：底部胶囊搜索栏（实时过滤 + 一键清除）
 * - Google Material 3：右下角 16dp 大圆角悬浮操作按钮（FAB）+ Tonal 导航指示
 * - Microsoft Fluent 2：顶部工具栏（同步 / 导入 / 共享 / 更多）
 * - IBM Carbon：可排序复选框数据表格 + 上下文批量操作栏
 */
public class MainActivity extends Activity {
    private static final int TAB_OVERVIEW = 0;
    private static final int TAB_DEVICES = 1;
    private static final int TAB_SETTINGS = 2;
    private static final int TAB_LOGS = 3;

    // Color Tokens
    private static final int C_CANVAS = Color.parseColor("#F4F6FA");
    private static final int C_SURFACE = Color.WHITE;
    private static final int C_ELEVATED = Color.parseColor("#EEF2F8");
    private static final int C_BORDER = Color.parseColor("#DCE3EE");
    private static final int C_BRAND = Color.parseColor("#0F62FE");
    private static final int C_BRAND_SOFT = Color.parseColor("#E6F0FF");
    private static final int C_M3_CONTAINER = Color.parseColor("#D3E3FD");
    private static final int C_M3_ON_CONTAINER = Color.parseColor("#041E49");
    private static final int C_TEXT = Color.parseColor("#0F172A");
    private static final int C_TEXT_MUTED = Color.parseColor("#64748B");
    private static final int C_ONLINE = Color.parseColor("#16A34A");
    private static final int C_WARN = Color.parseColor("#EA580C");
    private static final int C_DANGER = Color.parseColor("#DA1E28");

    private int tab = TAB_OVERVIEW;
    private JSONObject snapshot = new JSONObject();
    private JSONObject devices = new JSONObject();
    private boolean serviceRunning = false;

    // 搜索与表格状态
    private String searchQuery = "";
    private String sortField = "name";
    private boolean sortAsc = true;
    private final Set<String> selectedIds = new HashSet<>();

    // UI 引用
    private TextView statusBadge;
    private TextView fabView;
    private ScrollView contentScroll;
    private LinearLayout contentHost;
    private LinearLayout tabBar;
    private EditText searchInput;
    private TextView clearSearchBtn;

    private EditText portalEdit, userEdit, pwdEdit, cookieEdit, captchaEdit;
    private Spinner schoolSpin;
    private ImageView captchaImage;
    private TextView captchaMsg;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Core.init(this);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 1001);
        }
        buildShell();
        refresh();
    }

    @Override
    protected void onResume() {
        super.onResume();
        refresh();
    }

    // ---------- 样式与基础组件 ----------

    private int dp(int v) {
        return (int) (v * getResources().getDisplayMetrics().density);
    }

    private GradientDrawable roundRect(int fillColor, int radiusDp, int strokeColor, int strokePx) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fillColor);
        d.setCornerRadius(dp(radiusDp));
        if (strokePx > 0) d.setStroke(strokePx, strokeColor);
        return d;
    }

    private LinearLayout vbox() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    private LinearLayout hbox() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.HORIZONTAL);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }

    private TextView text(String s, float sp, int color, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        if (bold) t.setTypeface(Typeface.DEFAULT_BOLD);
        return t;
    }

    private TextView monoText(String s, float sp, int color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        t.setTypeface(Typeface.MONOSPACE);
        return t;
    }

    private LinearLayout card() {
        LinearLayout c = vbox();
        c.setBackground(roundRect(C_SURFACE, 12, C_BORDER, dp(1)));
        c.setPadding(dp(14), dp(14), dp(14), dp(14));
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(10);
        c.setLayoutParams(p);
        return c;
    }

    private TextView toolbarBtn(String label, boolean primary, View.OnClickListener l) {
        TextView b = text(label, 12.5f, primary ? Color.WHITE : C_TEXT, primary);
        b.setGravity(Gravity.CENTER);
        b.setPadding(dp(12), 0, dp(12), 0);
        b.setBackground(roundRect(primary ? C_BRAND : C_SURFACE, 6, primary ? C_BRAND : C_BORDER, dp(1)));
        b.setOnClickListener(l);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(34));
        p.rightMargin = dp(6);
        b.setLayoutParams(p);
        return b;
    }

    private TextView actionBtn(String label, boolean primary, View.OnClickListener l) {
        TextView b = text(label, 13f, primary ? Color.WHITE : C_TEXT, true);
        b.setGravity(Gravity.CENTER);
        b.setPadding(dp(14), dp(10), dp(14), dp(10));
        b.setBackground(roundRect(primary ? C_BRAND : C_ELEVATED, 10, primary ? C_BRAND : C_BORDER, dp(1)));
        b.setOnClickListener(l);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(8);
        b.setLayoutParams(p);
        return b;
    }

    private EditText input(String hint, String value, boolean password) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setText(value == null ? "" : value);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        e.setTextColor(C_TEXT);
        e.setHintTextColor(C_TEXT_MUTED);
        e.setSingleLine(true);
        e.setPadding(dp(12), dp(10), dp(12), dp(10));
        e.setBackground(roundRect(C_ELEVATED, 8, C_BORDER, dp(1)));
        if (password) e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(8);
        e.setLayoutParams(p);
        return e;
    }

    // ---------- 主框架 ----------

    private void buildShell() {
        FrameLayout frame = new FrameLayout(this);
        frame.setBackgroundColor(C_CANVAS);

        LinearLayout root = vbox();

        // 顶部标题栏
        LinearLayout topBar = hbox();
        topBar.setPadding(dp(16), dp(14), dp(16), dp(8));
        topBar.addView(text("校园网自愈守护", 19f, C_TEXT, true),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        statusBadge = text("待探测", 11.5f, C_BRAND, true);
        statusBadge.setPadding(dp(10), dp(4), dp(10), dp(4));
        statusBadge.setBackground(roundRect(C_BRAND_SOFT, 12, C_BRAND_SOFT, 0));
        topBar.addView(statusBadge);
        root.addView(topBar);

        // Microsoft Fluent 2 工具栏（同步 / 导入 / 共享 / 更多）
        LinearLayout toolbar = hbox();
        toolbar.setPadding(dp(16), 0, dp(16), dp(10));
        toolbar.addView(toolbarBtn("↻ 同步", true, v -> {
            if (tab == TAB_DEVICES) loadDevices();
            else probeNow();
        }));
        View divider = new View(this);
        divider.setBackgroundColor(C_BORDER);
        LinearLayout.LayoutParams dpv = new LinearLayout.LayoutParams(dp(1), dp(18));
        dpv.rightMargin = dp(6);
        toolbar.addView(divider, dpv);
        toolbar.addView(toolbarBtn("导入", false, v -> showImportDialog()));
        toolbar.addView(toolbarBtn("共享", false, v -> shareSummary()));
        View spacer = new View(this);
        toolbar.addView(spacer, new LinearLayout.LayoutParams(0, 1, 1f));
        toolbar.addView(toolbarBtn("•••", false, v -> showMoreMenu()));
        root.addView(toolbar);

        // 内容滚动区
        contentScroll = new ScrollView(this);
        contentScroll.setFillViewport(true);
        contentHost = vbox();
        contentHost.setPadding(dp(16), dp(2), dp(16), dp(140));
        contentScroll.addView(contentHost);
        root.addView(contentScroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        // 底部容器：Apple HIG 搜索栏 + Tab 导航
        LinearLayout bottomDock = vbox();
        bottomDock.setBackgroundColor(Color.parseColor("#F5FFFFFF"));
        bottomDock.setPadding(dp(14), dp(8), dp(14), dp(6));

        // Apple HIG 底部胶囊搜索框
        LinearLayout searchPill = hbox();
        searchPill.setBackground(roundRect(C_ELEVATED, 22, C_BORDER, dp(1)));
        searchPill.setPadding(dp(14), 0, dp(10), 0);
        searchPill.addView(text("⌕", 15f, C_TEXT_MUTED, false));
        searchInput = new EditText(this);
        searchInput.setHint("搜索设备、IP、MAC 或日志");
        searchInput.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f);
        searchInput.setTextColor(C_TEXT);
        searchInput.setHintTextColor(C_TEXT_MUTED);
        searchInput.setBackground(null);
        searchInput.setSingleLine(true);
        searchInput.setPadding(dp(8), 0, dp(4), 0);
        searchInput.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
            @Override public void afterTextChanged(Editable s) {
                searchQuery = s == null ? "" : s.toString().trim();
                clearSearchBtn.setVisibility(searchQuery.isEmpty() ? View.GONE : View.VISIBLE);
                // 配置页包含未保存的输入框，搜索时不重绘表单，避免输入丢失
                if (tab != TAB_SETTINGS) renderContentOnly();
            }
        });
        searchPill.addView(searchInput, new LinearLayout.LayoutParams(0, dp(42), 1f));
        clearSearchBtn = text("✕", 13f, C_TEXT_MUTED, true);
        clearSearchBtn.setPadding(dp(8), dp(6), dp(8), dp(6));
        clearSearchBtn.setVisibility(View.GONE);
        clearSearchBtn.setOnClickListener(v -> searchInput.setText(""));
        searchPill.addView(clearSearchBtn);
        bottomDock.addView(searchPill);

        // 底部导航 Tab
        tabBar = hbox();
        tabBar.setPadding(0, dp(6), 0, dp(2));
        bottomDock.addView(tabBar);

        root.addView(bottomDock);
        frame.addView(root, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Google Material 3 右下角大圆角悬浮操作按钮 (FAB)
        fabView = text("＋ 探测", 13.5f, C_M3_ON_CONTAINER, true);
        fabView.setGravity(Gravity.CENTER);
        fabView.setPadding(dp(18), 0, dp(18), 0);
        fabView.setBackground(roundRect(C_M3_CONTAINER, 16, Color.parseColor("#B6CEF8"), dp(1)));
        fabView.setElevation(dp(6));
        fabView.setOnClickListener(v -> onFabClick());
        FrameLayout.LayoutParams fabLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(52), Gravity.BOTTOM | Gravity.END);
        fabLp.rightMargin = dp(16);
        fabLp.bottomMargin = dp(116);
        frame.addView(fabView, fabLp);

        setContentView(frame);
    }

    private void onFabClick() {
        switch (tab) {
            case TAB_OVERVIEW -> probeNow();
            case TAB_DEVICES -> showImportDialog();
            case TAB_SETTINGS -> login();
            case TAB_LOGS -> refresh();
        }
    }

    // ---------- 数据调用 ----------

    @FunctionalInterface
    private interface CoreCall {
        JSONObject apply(String payload) throws Exception;
    }

    private void runAsync(CoreCall task, String payload,
                          java.util.function.Consumer<JSONObject> onDone) {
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

    private void refresh() {
        runAsync(p -> Core.call("snapshot"), "{}", resp -> {
            if (resp.optBoolean("ok")) snapshot = resp.optJSONObject("data");
            render();
        });
    }

    private void probeNow() {
        Toast.makeText(this, "正在探测网络…", Toast.LENGTH_SHORT).show();
        runAsync(p -> Core.call("probe"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                snapshot = resp.optJSONObject("data");
                String action = snapshot != null ? snapshot.optString("action", "探测完成") : "探测完成";
                Toast.makeText(this, action, Toast.LENGTH_SHORT).show();
            } else {
                toastError(resp);
            }
            render();
        });
    }

    private void toggleService() {
        if (serviceRunning) {
            GuardService.stop(this);
            serviceRunning = false;
            Toast.makeText(this, "已停止后台守护", Toast.LENGTH_SHORT).show();
        } else {
            GuardService.start(this);
            serviceRunning = true;
            Toast.makeText(this, "已启动后台守护", Toast.LENGTH_SHORT).show();
        }
        render();
    }

    private void toastError(JSONObject resp) {
        Toast.makeText(this, "操作失败：" + resp.optString("error", "未知错误"), Toast.LENGTH_LONG).show();
    }

    // ---------- 渲染 ----------

    private void render() {
        String label = snapshot != null ? snapshot.optString("status_label", "待探测") : "待探测";
        int color = "在线".equals(label) ? C_ONLINE : "需要认证".equals(label) ? C_WARN : C_DANGER;
        statusBadge.setText(label);
        statusBadge.setTextColor(color);
        statusBadge.setBackground(roundRect(Color.argb(28, Color.red(color), Color.green(color), Color.blue(color)), 12, 0, 0));

        // 更新 FAB 文案
        switch (tab) {
            case TAB_OVERVIEW -> fabView.setText("⚡ 立即探测");
            case TAB_DEVICES -> fabView.setText("＋ 导入会话");
            case TAB_SETTINGS -> fabView.setText("✓ 保存登录");
            case TAB_LOGS -> fabView.setText("↻ 刷新日志");
        }

        // 更新底部 Tab
        tabBar.removeAllViews();
        String[] labels = {"总览", "设备", "配置", "日志"};
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            boolean active = (i == tab);
            LinearLayout item = vbox();
            item.setGravity(Gravity.CENTER);
            item.setOnClickListener(v -> {
                tab = idx;
                render();
            });
            TextView pill = text(labels[i], 12.5f, active ? C_M3_ON_CONTAINER : C_TEXT_MUTED, active);
            pill.setGravity(Gravity.CENTER);
            pill.setPadding(dp(14), dp(6), dp(14), dp(6));
            if (active) pill.setBackground(roundRect(C_M3_CONTAINER, 14, 0, 0));
            item.addView(pill);
            tabBar.addView(item, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        }

        renderContentOnly();
    }

    private void renderContentOnly() {
        contentHost.removeAllViews();
        JSONObject state = snapshot != null ? snapshot.optJSONObject("state") : null;

        // 顶部紧凑状态卡
        LinearLayout statusCard = card();
        String detail = snapshot == null ? "等待首次探测" : snapshot.optString("detail", "等待首次探测");
        statusCard.addView(text(detail, 13.5f, C_TEXT, true));
        if (state != null) {
            String stats = String.format(Locale.CHINA,
                    "探测 %d · 自愈 %d · 保活 %d · 守护：%s",
                    state.optLong("checks"), state.optLong("heals"), state.optLong("keepalives"),
                    serviceRunning ? "运行中" : "已暂停");
            TextView st = monoText(stats, 11f, C_TEXT_MUTED);
            st.setPadding(0, dp(4), 0, 0);
            statusCard.addView(st);
        }
        contentHost.addView(statusCard);

        switch (tab) {
            case TAB_OVERVIEW -> renderOverview(state);
            case TAB_DEVICES -> renderDevicesTable();
            case TAB_SETTINGS -> renderSettings();
            case TAB_LOGS -> renderLogs(state);
        }
    }

    private void renderOverview(JSONObject state) {
        LinearLayout c = card();
        c.addView(text("在线账号信息", 14.5f, C_TEXT, true));
        if (state != null && !state.isNull("account")) {
            JSONObject acc = state.optJSONObject("account");
            if (acc != null) {
                addKvRow(c, "账号", acc.optString("user_name"));
                addKvRow(c, "IP 地址", acc.optString("user_ip"));
                addKvRow(c, "套餐", acc.optString("user_package"));
                addKvRow(c, "账户余额", acc.optString("account_fee"));
                addKvRow(c, "接入方式", acc.optString("ssid") + " / " + acc.optString("login_type"));
            }
        } else {
            TextView hint = text("尚未获取在线账号信息，点击右下角「立即探测」刷新。", 12f, C_TEXT_MUTED, false);
            hint.setPadding(0, dp(8), 0, 0);
            c.addView(hint);
        }
        contentHost.addView(c);

        LinearLayout logs = card();
        logs.addView(text("最近动态", 14.5f, C_TEXT, true));
        JSONArray lines = state != null ? state.optJSONArray("logs") : null;
        StringBuilder sb = new StringBuilder();
        String q = searchQuery.toLowerCase(Locale.ROOT);
        if (lines != null) {
            for (int i = Math.max(0, lines.length() - 8); i < lines.length(); i++) {
                String line = lines.optString(i);
                if (q.isEmpty() || line.toLowerCase(Locale.ROOT).contains(q)) {
                    sb.append(line).append('\n');
                }
            }
        }
        TextView logTv = monoText(sb.length() == 0 ? "暂无匹配动态" : sb.toString().trim(), 11f, C_TEXT_MUTED);
        logTv.setPadding(0, dp(6), 0, 0);
        logs.addView(logTv);
        contentHost.addView(logs);
    }

    private void addKvRow(LinearLayout parent, String k, String v) {
        LinearLayout row = hbox();
        row.setPadding(0, dp(7), 0, dp(2));
        row.addView(text(k, 12f, C_TEXT_MUTED, false),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(monoText(TextUtils.isEmpty(v) ? "—" : v, 12f, C_TEXT));
        parent.addView(row);
    }

    // ---------- IBM Carbon 风格可排序多选数据表 ----------

    private void renderDevicesTable() {
        LinearLayout c = vbox();
        c.setBackground(roundRect(C_SURFACE, 12, C_BORDER, dp(1)));
        LinearLayout.LayoutParams cp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cp.topMargin = dp(10);
        c.setLayoutParams(cp);

        List<JSONObject> rows = getSortedFilteredDevices();

        LinearLayout head = hbox();
        head.setPadding(dp(14), dp(12), dp(14), dp(10));
        LinearLayout titles = vbox();
        titles.addView(text("在线与无感认证设备", 14.5f, C_TEXT, true));
        titles.addView(text("共 " + rows.size() + " 台 · 点击表头排序 · 勾选批量操作", 11f, C_TEXT_MUTED, false));
        head.addView(titles, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        head.addView(toolbarBtn("刷新", false, v -> loadDevices()));
        c.addView(head);

        // Carbon 上下文批量操作栏
        if (!selectedIds.isEmpty()) {
            LinearLayout batch = hbox();
            batch.setBackgroundColor(C_BRAND);
            batch.setPadding(dp(12), dp(8), dp(10), dp(8));
            batch.addView(text("已选中 " + selectedIds.size() + " 项", 12.5f, Color.WHITE, true),
                    new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            TextView cancelNs = text("取消无感", 11.5f, Color.WHITE, true);
            cancelNs.setPadding(dp(8), dp(4), dp(8), dp(4));
            cancelNs.setOnClickListener(v -> confirmBatch("cancel_nosense"));
            batch.addView(cancelNs);
            TextView kick = text("批量下线", 11.5f, Color.WHITE, true);
            kick.setPadding(dp(10), dp(4), dp(10), dp(4));
            kick.setBackground(roundRect(C_DANGER, 4, 0, 0));
            kick.setOnClickListener(v -> confirmBatch("kick"));
            batch.addView(kick);
            TextView clear = text("取消", 11.5f, Color.WHITE, false);
            clear.setPadding(dp(10), dp(4), dp(4), dp(4));
            clear.setOnClickListener(v -> {
                selectedIds.clear();
                renderContentOnly();
            });
            batch.addView(clear);
            c.addView(batch);
        }

        // Carbon 表头（全选 + 可排序列）
        LinearLayout th = hbox();
        th.setBackgroundColor(C_ELEVATED);
        th.setPadding(dp(8), dp(6), dp(12), dp(6));
        CheckBox selectAll = new CheckBox(this);
        boolean allChecked = !rows.isEmpty();
        for (JSONObject r : rows) {
            if (!selectedIds.contains(r.optString("identifier"))) {
                allChecked = false;
                break;
            }
        }
        selectAll.setChecked(allChecked);
        selectAll.setOnClickListener(v -> {
            if (selectAll.isChecked()) {
                for (JSONObject r : rows) selectedIds.add(r.optString("identifier"));
            } else {
                for (JSONObject r : rows) selectedIds.remove(r.optString("identifier"));
            }
            renderContentOnly();
        });
        th.addView(selectAll);
        th.addView(sortHeaderView("设备名", "name", 1f));
        th.addView(sortHeaderView("类型", "category", 0.45f));
        th.addView(sortHeaderView("时间", "time", 0.45f));
        c.addView(th);

        if (rows.isEmpty()) {
            TextView empty = text(searchQuery.isEmpty() ? "暂无在线设备数据，请先导入 Cookie 或刷新。"
                    : "没有匹配「" + searchQuery + "」的设备。", 12f, C_TEXT_MUTED, false);
            empty.setGravity(Gravity.CENTER);
            empty.setPadding(dp(16), dp(22), dp(16), dp(22));
            c.addView(empty);
        } else {
            for (int i = 0; i < rows.size(); i++) {
                JSONObject d = rows.get(i);
                String id = d.optString("identifier");
                boolean checked = selectedIds.contains(id);

                LinearLayout tr = hbox();
                tr.setBackgroundColor(checked ? C_BRAND_SOFT : C_SURFACE);
                tr.setPadding(dp(8), dp(8), dp(12), dp(8));

                CheckBox cb = new CheckBox(this);
                cb.setChecked(checked);
                cb.setOnClickListener(v -> {
                    if (cb.isChecked()) selectedIds.add(id);
                    else selectedIds.remove(id);
                    renderContentOnly();
                });
                tr.addView(cb);

                LinearLayout nameCol = vbox();
                nameCol.addView(text(d.optString("name", "未命名设备"), 12.5f, C_TEXT, true));
                nameCol.addView(monoText(id, 10.5f, C_TEXT_MUTED));
                tr.addView(nameCol, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                TextView cat = text(d.optString("category", "终端"), 10.5f, C_BRAND, true);
                cat.setPadding(dp(6), dp(2), dp(6), dp(2));
                cat.setBackground(roundRect(C_BRAND_SOFT, 4, 0, 0));
                tr.addView(cat);

                TextView tm = monoText(shortTime(d.optString("time")), 10.5f, C_TEXT_MUTED);
                tm.setPadding(dp(8), 0, 0, 0);
                tr.addView(tm);

                tr.setOnClickListener(v -> {
                    if (selectedIds.contains(id)) selectedIds.remove(id);
                    else selectedIds.add(id);
                    renderContentOnly();
                });
                tr.setOnLongClickListener(v -> {
                    showDeviceMenu(d);
                    return true;
                });
                c.addView(tr);

                if (i < rows.size() - 1) {
                    View line = new View(this);
                    line.setBackgroundColor(C_BORDER);
                    c.addView(line, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 1));
                }
            }
        }
        contentHost.addView(c);
    }

    private TextView sortHeaderView(String title, String field, float weight) {
        boolean active = sortField.equals(field);
        String arrow = active ? (sortAsc ? " ▲" : " ▼") : " ⇅";
        TextView tv = text(title + arrow, 11f, active ? C_BRAND : C_TEXT_MUTED, true);
        tv.setPadding(dp(4), dp(4), dp(4), dp(4));
        tv.setOnClickListener(v -> {
            if (sortField.equals(field)) sortAsc = !sortAsc;
            else {
                sortField = field;
                sortAsc = true;
            }
            renderContentOnly();
        });
        tv.setLayoutParams(new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, weight));
        return tv;
    }

    private List<JSONObject> getSortedFilteredDevices() {
        List<JSONObject> out = new ArrayList<>();
        JSONArray list = devices != null ? devices.optJSONArray("devices") : null;
        if (list == null) return out;
        String q = searchQuery.toLowerCase(Locale.ROOT);
        for (int i = 0; i < list.length(); i++) {
            JSONObject d = list.optJSONObject(i);
            if (d == null) continue;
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
            int cmp = va.compareTo(vb);
            return sortAsc ? cmp : -cmp;
        });
        return out;
    }

    private String shortTime(String raw) {
        if (raw == null || raw.isEmpty()) return "—";
        return raw.length() >= 8 ? raw.substring(raw.length() - 8) : raw;
    }

    private void confirmBatch(String action) {
        String label = "kick".equals(action) ? "强制下线" : "取消无感认证";
        new AlertDialog.Builder(this)
                .setTitle("确认批量操作")
                .setMessage("确定要对已选中的 " + selectedIds.size() + " 台设备执行「" + label + "」吗？")
                .setPositiveButton("确认", (d, w) -> executeBatch(action))
                .setNegativeButton("取消", null)
                .show();
    }

    private void executeBatch(String action) {
        List<String> ids = new ArrayList<>(selectedIds);
        Toast.makeText(this, "正在批量处理 " + ids.size() + " 台设备…", Toast.LENGTH_SHORT).show();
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
                Toast.makeText(this, "批量完成：成功 " + finalOk + " / " + ids.size(), Toast.LENGTH_LONG).show();
                loadDevices();
            });
        }).start();
    }

    private void showDeviceMenu(JSONObject d) {
        String id = d.optString("identifier");
        String[] items = {"设备改名", "取消无感认证", "强制下线"};
        new AlertDialog.Builder(this)
                .setTitle(d.optString("name", id))
                .setItems(items, (dialog, which) -> {
                    if (which == 0) renameDevice(id, d.optString("name"));
                    else if (which == 1) deviceAction("cancel_nosense", id, "");
                    else deviceAction("kick", id, "");
                })
                .show();
    }

    private void loadDevices() {
        Toast.makeText(this, "正在同步在线设备…", Toast.LENGTH_SHORT).show();
        runAsync(p -> Core.call("devices"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                devices = resp.optJSONObject("data");
                Toast.makeText(this, "设备列表已更新", Toast.LENGTH_SHORT).show();
            } else {
                toastError(resp);
            }
            render();
        });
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
                Toast.makeText(this, "操作成功", Toast.LENGTH_SHORT).show();
                loadDevices();
            } else {
                toastError(resp);
            }
        });
    }

    private void renameDevice(String id, String current) {
        EditText e = new EditText(this);
        e.setText(current);
        e.setSingleLine(true);
        new AlertDialog.Builder(this)
                .setTitle("设备改名")
                .setView(e)
                .setPositiveButton("保存", (d, w) -> deviceAction("rename", id, e.getText().toString()))
                .setNegativeButton("取消", null)
                .show();
    }

    // ---------- 配置与登录 ----------

    private void renderSettings() {
        JSONObject cfg = snapshot != null ? snapshot.optJSONObject("config") : null;
        if (cfg == null) cfg = new JSONObject();
        JSONArray schools = snapshot != null ? snapshot.optJSONArray("schools") : null;

        LinearLayout c = card();
        c.addView(text("学校与校园网账号", 14.5f, C_TEXT, true));
        if (schools != null && schools.length() > 0) {
            String[] names = new String[schools.length()];
            int selected = 0;
            for (int i = 0; i < schools.length(); i++) {
                JSONObject s = schools.optJSONObject(i);
                names[i] = s != null ? s.optString("name") : "学校";
                if (s != null && s.optString("id").equals(cfg.optString("school_id"))) selected = i;
            }
            schoolSpin = new Spinner(this);
            schoolSpin.setAdapter(new ArrayAdapter<>(this, android.R.layout.simple_spinner_dropdown_item, names));
            schoolSpin.setSelection(selected);
            c.addView(schoolSpin);
        }
        portalEdit = input("门户地址，如 http://eportal.hust.edu.cn/", cfg.optString("portal_base"), false);
        userEdit = input("校园网账号", cfg.optString("username"), false);
        pwdEdit = input("校园网密码", cfg.optString("password"), true);
        c.addView(portalEdit);
        c.addView(userEdit);
        c.addView(pwdEdit);
        c.addView(actionBtn("保存并登录", true, v -> login()));
        contentHost.addView(c);

        LinearLayout c2 = card();
        c2.addView(text("自助服务会话（可选）", 14.5f, C_TEXT, true));
        c2.addView(text("粘贴浏览器 Cookie（含 JSESSIONID），或通过统一身份认证验证码登录", 11.5f, C_TEXT_MUTED, false));
        cookieEdit = input("JSESSIONID=...", cfg.optString("self_service_cookie"), false);
        c2.addView(cookieEdit);
        LinearLayout ops = hbox();
        ops.setPadding(0, dp(8), 0, 0);
        ops.addView(toolbarBtn("导入 Cookie", false, v -> importCookie()));
        ops.addView(toolbarBtn("获取验证码", false, v -> fetchCaptcha()));
        c2.addView(ops);
        captchaImage = new ImageView(this);
        captchaImage.setAdjustViewBounds(true);
        captchaImage.setMaxHeight(dp(90));
        captchaImage.setVisibility(View.GONE);
        c2.addView(captchaImage);
        captchaEdit = input("输入图形验证码", "", false);
        captchaEdit.setVisibility(View.GONE);
        c2.addView(captchaEdit);
        captchaMsg = text("", 11f, C_TEXT_MUTED, false);
        c2.addView(captchaMsg);
        c2.addView(actionBtn("验证码登录", false, v -> captchaLogin()));
        contentHost.addView(c2);

        LinearLayout c3 = card();
        c3.addView(text("后台守护服务", 14.5f, C_TEXT, true));
        c3.addView(text("开启后以常驻前台服务运行，每 15 秒自动探测并自愈；支持开机自启。", 12f, C_TEXT_MUTED, false));
        c3.addView(actionBtn(serviceRunning ? "停止后台守护" : "启动后台守护", !serviceRunning, v -> toggleService()));
        contentHost.addView(c3);
    }

    private void login() {
        if (portalEdit == null || userEdit == null || pwdEdit == null) {
            tab = TAB_SETTINGS;
            render();
            return;
        }
        JSONObject payload = new JSONObject();
        try {
            payload.put("portal_base", portalEdit.getText().toString().trim());
            payload.put("username", userEdit.getText().toString().trim());
            payload.put("password", pwdEdit.getText().toString());
            if (schoolSpin != null && schoolSpin.getSelectedItem() != null
                    && snapshot != null && snapshot.optJSONArray("schools") != null) {
                JSONObject s = snapshot.optJSONArray("schools").optJSONObject(schoolSpin.getSelectedItemPosition());
                if (s != null) payload.put("school_id", s.optString("id"));
            }
        } catch (Exception ignored) {}
        runAsync(p -> Core.call("login", p), payload.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                snapshot = resp.optJSONObject("data");
                Toast.makeText(this, "登录配置已保存，正在探测", Toast.LENGTH_SHORT).show();
            } else {
                toastError(resp);
            }
            render();
        });
    }

    private void importCookie() {
        if (cookieEdit == null) return;
        JSONObject p = new JSONObject();
        try {
            p.put("cookie", cookieEdit.getText().toString().trim());
        } catch (Exception ignored) {}
        runAsync(x -> Core.call("import_cookie", x), p.toString(), resp -> {
            if (resp.optBoolean("ok")) Toast.makeText(this, "Cookie 已导入", Toast.LENGTH_SHORT).show();
            else toastError(resp);
        });
    }

    private void fetchCaptcha() {
        runAsync(p -> Core.call("captcha_challenge"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                JSONObject d = resp.optJSONObject("data");
                String b64 = d != null ? d.optString("image_base64", "") : "";
                if (!TextUtils.isEmpty(b64)) {
                    byte[] bytes = Base64.decode(b64, Base64.DEFAULT);
                    captchaImage.setImageBitmap(BitmapFactory.decodeByteArray(bytes, 0, bytes.length));
                    captchaImage.setVisibility(View.VISIBLE);
                    captchaEdit.setVisibility(View.VISIBLE);
                    captchaMsg.setText(d.optBoolean("degraded") ? "已直连统一身份认证获取验证码" : "请输入图中 4 位字符");
                }
            } else {
                toastError(resp);
            }
        });
    }

    private void captchaLogin() {
        if (captchaEdit == null) return;
        JSONObject p = new JSONObject();
        try {
            p.put("code", captchaEdit.getText().toString().trim());
        } catch (Exception ignored) {}
        runAsync(x -> Core.call("captcha_login", x), p.toString(), resp -> {
            if (resp.optBoolean("ok")) {
                captchaMsg.setText("登录成功");
                captchaEdit.setText("");
                Toast.makeText(this, "自助服务会话已导入", Toast.LENGTH_SHORT).show();
                refresh();
            } else {
                toastError(resp);
            }
        });
    }

    // ---------- 日志 ----------

    private void renderLogs(JSONObject state) {
        LinearLayout c = card();
        LinearLayout row = hbox();
        row.addView(text("运行日志", 14.5f, C_TEXT, true),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(toolbarBtn("清空", false, v -> runAsync(p -> Core.call("clear_logs"), "{}", r -> refresh())));
        c.addView(row);
        JSONArray logs = state != null ? state.optJSONArray("logs") : null;
        StringBuilder sb = new StringBuilder();
        String q = searchQuery.toLowerCase(Locale.ROOT);
        if (logs != null) {
            for (int i = logs.length() - 1; i >= Math.max(0, logs.length() - 100); i--) {
                String line = logs.optString(i);
                if (q.isEmpty() || line.toLowerCase(Locale.ROOT).contains(q)) {
                    sb.append(line).append('\n');
                }
            }
        }
        TextView tv = monoText(sb.length() == 0 ? "暂无匹配日志" : sb.toString().trim(), 11f, C_TEXT_MUTED);
        tv.setPadding(0, dp(8), 0, 0);
        c.addView(tv);
        contentHost.addView(c);
    }

    // ---------- 工具栏弹窗与分享 ----------

    private void showImportDialog() {
        EditText e = new EditText(this);
        e.setHint("粘贴 JSESSIONID=...");
        e.setSingleLine(false);
        e.setMinLines(3);
        new AlertDialog.Builder(this)
                .setTitle("导入自助服务 Cookie")
                .setView(e)
                .setPositiveButton("导入", (d, w) -> {
                    JSONObject p = new JSONObject();
                    try {
                        p.put("cookie", e.getText().toString().trim());
                    } catch (Exception ignored) {}
                    runAsync(x -> Core.call("import_cookie", x), p.toString(), resp -> {
                        if (resp.optBoolean("ok")) Toast.makeText(this, "Cookie 已导入", Toast.LENGTH_SHORT).show();
                        else toastError(resp);
                    });
                })
                .setNegativeButton("取消", null)
                .show();
    }

    private void showMoreMenu() {
        String[] items = {
                serviceRunning ? "停止后台守护" : "启动后台守护",
                "刷新本地快照",
                "清空运行日志"
        };
        new AlertDialog.Builder(this)
                .setTitle("更多操作")
                .setItems(items, (d, which) -> {
                    if (which == 0) toggleService();
                    else if (which == 1) refresh();
                    else runAsync(p -> Core.call("clear_logs"), "{}", r -> refresh());
                })
                .show();
    }

    private void shareSummary() {
        JSONObject state = snapshot != null ? snapshot.optJSONObject("state") : null;
        String status = snapshot != null ? snapshot.optString("status_label", "待探测") : "待探测";
        String detail = snapshot != null ? snapshot.optString("detail", "暂无") : "暂无";
        long checks = state != null ? state.optLong("checks") : 0;
        long heals = state != null ? state.optLong("heals") : 0;
        String text = "校园网自愈守护 状态摘要\n状态：" + status + "（" + detail + "）\n探测 " + checks + " 次 · 自愈 " + heals + " 次";
        Intent send = new Intent(Intent.ACTION_SEND);
        send.setType("text/plain");
        send.putExtra(Intent.EXTRA_TEXT, text);
        startActivity(Intent.createChooser(send, "共享状态摘要"));
    }
}