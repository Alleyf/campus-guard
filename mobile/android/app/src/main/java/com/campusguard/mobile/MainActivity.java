package com.campusguard.mobile;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.text.TextUtils;
import android.util.Base64;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.ArrayAdapter;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

/** 校园网自愈守护 · Android 端（业务逻辑与桌面/iOS 共用 Rust campus-core） */
public class MainActivity extends Activity {
    private static final int TAB_OVERVIEW = 0;
    private static final int TAB_DEVICES = 1;
    private static final int TAB_SETTINGS = 2;
    private static final int TAB_LOGS = 3;

    private int tab = TAB_OVERVIEW;
    private JSONObject snapshot = new JSONObject();
    private JSONObject devices = new JSONObject();
    private boolean serviceRunning = false;

    private TextView statusView;
    private TextView statsView;
    private LinearLayout tabBar;
    private ScrollView contentScroll;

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

    // ---------- 基础布局 ----------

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
        if (bold) t.setTypeface(null, android.graphics.Typeface.BOLD);
        t.setLineSpacing(dp(3), 1f);
        return t;
    }

    private int dp(int v) {
        return (int) (v * getResources().getDisplayMetrics().density);
    }

    private LinearLayout card() {
        LinearLayout c = vbox();
        c.setBackgroundColor(Color.WHITE);
        c.setPadding(dp(16), dp(14), dp(16), dp(14));
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(10);
        c.setLayoutParams(p);
        return c;
    }

    private Button btn(String label, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        b.setOnClickListener(l);
        return b;
    }

    private EditText input(String hint, String value, boolean password) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setText(value == null ? "" : value);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        e.setSingleLine(true);
        if (password) e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(6);
        e.setLayoutParams(p);
        return e;
    }

    private void buildShell() {
        LinearLayout root = vbox();
        root.setBackgroundColor(Color.parseColor("#F2F5FA"));
        root.setPadding(dp(14), dp(18), dp(14), dp(12));

        LinearLayout header = hbox();
        header.setPadding(dp(4), 0, dp(4), dp(8));
        LinearLayout titles = vbox();
        titles.addView(text("校园网自愈守护", 20, Color.parseColor("#0F172A"), true));
        titles.addView(text("多端共享 · Rust 核心 · 自动探测与认证", 11, Color.parseColor("#64748B"), false));
        header.addView(titles, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        statusView = text("待探测", 13, Color.parseColor("#2563EB"), true);
        header.addView(statusView);
        root.addView(header);

        LinearLayout actions = hbox();
        actions.addView(btn("立即探测 / 自愈", v -> probeNow()));
        actions.addView(btn("后台守护：关", v -> toggleService()));
        root.addView(actions);

        statsView = text("探测 0 次 · 自愈 0 次 · 保活 0 次", 12, Color.parseColor("#475569"), false);
        statsView.setPadding(dp(4), dp(6), dp(4), dp(2));
        root.addView(statsView);

        tabBar = hbox();
        String[] labels = {"总览", "设备管理", "配置登录", "运行日志"};
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            Button b = btn(labels[i], v -> {
                tab = idx;
                render();
            });
            LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(0, dp(40), 1f);
            p.rightMargin = dp(4);
            b.setLayoutParams(p);
            tabBar.addView(b);
        }
        root.addView(tabBar);

        contentScroll = new ScrollView(this);
        contentScroll.setFillViewport(true);
        root.addView(contentScroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        setContentView(root);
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
                String action = snapshot != null ? snapshot.optString("action", "") : "";
                Toast.makeText(this, action, Toast.LENGTH_LONG).show();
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
        } else {
            GuardService.start(this);
            serviceRunning = true;
        }
        render();
    }

    private void toastError(JSONObject resp) {
        Toast.makeText(this, "操作失败：" + resp.optString("error", "未知错误"), Toast.LENGTH_LONG).show();
    }

    // ---------- 渲染 ----------

    private void render() {
        JSONObject state = snapshot != null ? snapshot.optJSONObject("state") : null;
        String label = snapshot != null ? snapshot.optString("status_label", "待探测") : "待探测";
        statusView.setText(label);
        int color = "在线".equals(label) ? Color.parseColor("#16A34A")
                : "需要认证".equals(label) ? Color.parseColor("#EA580C") : Color.parseColor("#DC2626");
        statusView.setTextColor(color);
        if (state != null) {
            statsView.setText(String.format("探测 %d 次 · 自愈 %d 次 · 保活 %d 次 · 上次探测 %s",
                    state.optLong("checks"), state.optLong("heals"),
                    state.optLong("keepalives"), state.optString("last_check", "—")));
        }
        for (int i = 0; i < tabBar.getChildCount(); i++) {
            Button b = (Button) tabBar.getChildAt(i);
            b.setBackgroundColor(i == tab ? Color.parseColor("#2563EB") : Color.WHITE);
            b.setTextColor(i == tab ? Color.WHITE : Color.parseColor("#334155"));
        }
        contentScroll.removeAllViews();
        LinearLayout box = vbox();
        box.setPadding(0, dp(4), 0, dp(16));
        switch (tab) {
            case TAB_OVERVIEW -> renderOverview(box, state);
            case TAB_DEVICES -> renderDevices(box);
            case TAB_SETTINGS -> renderSettings(box);
            case TAB_LOGS -> renderLogs(box, state);
        }
        contentScroll.addView(box);
    }

    private void renderOverview(LinearLayout box, JSONObject state) {
        LinearLayout c = card();
        c.addView(text("当前网络状态", 15, Color.parseColor("#0F172A"), true));
        c.addView(text(snapshot == null ? "尚未读取" : snapshot.optString("detail", ""),
                13, Color.parseColor("#475569"), false));
        if (state != null && !state.isNull("account")) {
            JSONObject acc = state.optJSONObject("account");
            if (acc != null) {
                c.addView(text("在线账号信息", 14, Color.parseColor("#0F172A"), true));
                String info = "账号：" + acc.optString("user_name")
                        + "\nIP：" + acc.optString("user_ip")
                        + "\n套餐：" + acc.optString("user_package")
                        + "\n余额：" + acc.optString("account_fee")
                        + "\n接入：" + acc.optString("ssid") + " / " + acc.optString("login_type");
                c.addView(text(info, 12, Color.parseColor("#334155"), false));
            }
        } else {
            c.addView(text("尚未获取到在线账号信息，点「立即探测 / 自愈」刷新",
                    12, Color.parseColor("#94A3B8"), false));
        }
        box.addView(c);

        LinearLayout logs = card();
        logs.addView(text("最近动态", 14, Color.parseColor("#0F172A"), true));
        JSONArray lines = state != null ? state.optJSONArray("logs") : null;
        StringBuilder sb = new StringBuilder();
        if (lines != null) {
            for (int i = Math.max(0, lines.length() - 6); i < lines.length(); i++) {
                sb.append(lines.optString(i)).append('\n');
            }
        }
        logs.addView(text(sb.length() == 0 ? "暂无记录" : sb.toString().trim(),
                11, Color.parseColor("#475569"), false));
        box.addView(logs);
    }

    private void renderDevices(LinearLayout box) {
        LinearLayout c = card();
        LinearLayout row = hbox();
        row.addView(text("自助服务在线设备", 15, Color.parseColor("#0F172A"), true));
        row.addView(btn("刷新", v -> loadDevices()));
        c.addView(row);
        c.addView(text("支持强制下线、取消无感认证与设备改名（与桌面端同一套自助服务协议）",
                11, Color.parseColor("#64748B"), false));
        JSONArray list = devices.optJSONArray("devices");
        if (list == null || list.length() == 0) {
            c.addView(text("暂无设备数据，点「刷新」获取", 12, Color.parseColor("#94A3B8"), false));
        } else {
            for (int i = 0; i < list.length(); i++) {
                JSONObject d = list.optJSONObject(i);
                if (d == null) continue;
                LinearLayout item = vbox();
                item.setPadding(dp(8), dp(10), dp(8), dp(10));
                item.setBackgroundColor(Color.parseColor("#F8FAFC"));
                LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                p.topMargin = dp(8);
                item.setLayoutParams(p);
                item.addView(text(d.optString("name") + " · " + d.optString("category"),
                        13, Color.parseColor("#0F172A"), true));
                item.addView(text(d.optString("identifier") + " · " + d.optString("time"),
                        11, Color.parseColor("#64748B"), false));
                LinearLayout ops = hbox();
                String id = d.optString("identifier");
                ops.addView(btn("强制下线", v -> deviceAction("kick", id, "")));
                ops.addView(btn("取消无感", v -> deviceAction("cancel_nosense", id, "")));
                ops.addView(btn("改名", v -> renameDevice(id, d.optString("name"))));
                item.addView(ops);
                c.addView(item);
            }
        }
        box.addView(c);
    }

    private void loadDevices() {
        Toast.makeText(this, "正在查询在线设备…", Toast.LENGTH_SHORT).show();
        runAsync(p -> Core.call("devices"), "{}", resp -> {
            if (resp.optBoolean("ok")) {
                devices = resp.optJSONObject("data");
                Toast.makeText(this, "已刷新设备列表", Toast.LENGTH_SHORT).show();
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
        new android.app.AlertDialog.Builder(this)
                .setTitle("设备改名")
                .setView(e)
                .setPositiveButton("确定", (d, w) -> deviceAction("rename", id, e.getText().toString()))
                .setNegativeButton("取消", null)
                .show();
    }

    private void renderSettings(LinearLayout box) {
        JSONObject cfg = snapshot != null ? snapshot.optJSONObject("config") : null;
        if (cfg == null) cfg = new JSONObject();
        JSONArray schools = snapshot != null ? snapshot.optJSONArray("schools") : null;

        LinearLayout c = card();
        c.addView(text("学校与校园网账号", 15, Color.parseColor("#0F172A"), true));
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
        c.addView(btn("保存并登录", v -> login()));
        box.addView(c);

        LinearLayout c2 = card();
        c2.addView(text("自助服务会话（可选）", 15, Color.parseColor("#0F172A"), true));
        c2.addView(text("粘贴浏览器 Cookie（含 JSESSIONID），或获取统一身份认证验证码登录",
                11, Color.parseColor("#64748B"), false));
        cookieEdit = input("JSESSIONID=...", cfg.optString("self_service_cookie"), false);
        c2.addView(cookieEdit);
        LinearLayout cookieOps = hbox();
        cookieOps.addView(btn("导入 Cookie", v -> importCookie()));
        cookieOps.addView(btn("获取验证码", v -> fetchCaptcha()));
        c2.addView(cookieOps);
        captchaImage = new ImageView(this);
        captchaImage.setAdjustViewBounds(true);
        captchaImage.setMaxHeight(dp(90));
        captchaImage.setVisibility(View.GONE);
        c2.addView(captchaImage);
        captchaEdit = input("输入图形验证码", "", false);
        captchaEdit.setVisibility(View.GONE);
        captchaMsg = text("", 11, Color.parseColor("#64748B"), false);
        c2.addView(captchaMsg);
        c2.addView(btn("验证码登录", v -> captchaLogin()));
        box.addView(c2);

        LinearLayout c3 = card();
        c3.addView(text("后台守护", 15, Color.parseColor("#0F172A"), true));
        c3.addView(text("开启后以常驻通知前台服务运行，每 15 秒自动探测并自愈；支持开机自启。",
                12, Color.parseColor("#475569"), false));
        c3.addView(btn(serviceRunning ? "停止后台守护" : "启动后台守护", v -> toggleService()));
        box.addView(c3);
    }

    private void login() {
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
                Toast.makeText(this, "登录配置已保存，正在探测", Toast.LENGTH_LONG).show();
            } else {
                toastError(resp);
            }
            render();
        });
    }

    private void importCookie() {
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

    private void renderLogs(LinearLayout box, JSONObject state) {
        LinearLayout c = card();
        LinearLayout row = hbox();
        row.addView(text("运行日志", 15, Color.parseColor("#0F172A"), true));
        row.addView(btn("清空", v -> runAsync(p -> Core.call("clear_logs"), "{}", r -> refresh())));
        c.addView(row);
        JSONArray logs = state != null ? state.optJSONArray("logs") : null;
        StringBuilder sb = new StringBuilder();
        if (logs != null) {
            for (int i = Math.max(0, logs.length() - 80); i < logs.length(); i++) {
                sb.append(logs.optString(i)).append('\n');
            }
        }
        if (sb.length() == 0) sb.append("暂无日志");
        c.addView(text(sb.toString(), 11, Color.parseColor("#334155"), false));
        box.addView(c);
    }
}
