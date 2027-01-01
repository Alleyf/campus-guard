#![cfg_attr(windows, windows_subsystem = "windows")]

mod autostart;
mod icons;
mod netwatch;
mod notify;
mod prompt;
mod wifi;
mod worker;

use campus_core::{
    config, diagnostics, history, net,
    report::{self, Range},
    schools, selfservice, state,
};
use cpui::{
    App, AppControl, Appearance, Bitmap, ClipboardImage, Color, CursorIcon, Gradient, IconName,
    Options, Rect, Sizing, Style, Theme, Ui, Window,
};
use cpui_desktop::{Acquired, SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu};
use std::collections::HashMap;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use autostart::{autostart_enabled, set_autostart};
use config::{clamp, Config};
use history::{Cause, DisconnectEvent};
use net::NetStatus;
use schools::SchoolProfile;
use state::UiState;
use worker::{Cmd, ProbeMode, Snapshot, Worker};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Account,
    Devices,
    Reports,
    History,
    Settings,
    Logs,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickerMode {
    List,
    Add,
    Prompt,
    Login,
}

#[derive(Clone, Debug)]
enum LoginState {
    Idle,
    Checking,
    Failed(String),
}

#[derive(Clone)]
struct SchoolForm {
    name: String,
    short: String,
    en: String,
    primary: String,
    accent: String,
    portal_base: String,
    portal_url: String,
    self_service: String,
    check_targets: String,
    online_marker: String,
    logo_path: String,
    logo_source: String,
}

impl SchoolForm {
    fn blank() -> Self {
        Self {
            name: String::new(),
            short: String::new(),
            en: String::new(),
            primary: "0x004B84".into(),
            accent: "0xD20B17".into(),
            portal_base: String::new(),
            portal_url: String::new(),
            self_service: String::new(),
            check_targets: "http://www.msftconnecttest.com/connecttest.txt\nhttp://www.baidu.com".into(),
            online_marker: "Microsoft Connect Test".into(),
            logo_path: String::new(),
            logo_source: String::new(),
        }
    }
}

fn parse_hex_color(s: &str, fallback: u32) -> u32 {
    let t = s.trim().trim_start_matches("0x").trim_start_matches('#');
    u32::from_str_radix(t, 16).unwrap_or(fallback)
}

/// 桌面端 Studio × Fintech 语义色板：与 iOS / Android 保持同一套视觉语言。
#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    bg: Color,
    side: Color,
    card: Color,
    card2: Color,
    line: Color,
    line2: Color,
    fg: Color,
    muted: Color,
    ter: Color,
    accent: Color,
    accent_soft: Color,
    action: Color,
    on_action: Color,
    green: Color,
    green_soft: Color,
    console: Color,
    console_fg: Color,
    console_sub: Color,
    hero_a: Color,
    hero_b: Color,
    shadow: Color,
}

impl Palette {
    fn of(t: &Theme) -> Self {
        let dark = t.is_dark();
        if dark {
            Self {
                dark,
                bg: Color::hex(0x0B0C0F),
                side: Color::hex(0x0F1115),
                card: Color::hex(0x15171B),
                card2: Color::hex(0x1A1D22),
                line: Color::hex(0xFFFFFF).alpha(0.08),
                line2: Color::hex(0xFFFFFF).alpha(0.12),
                fg: Color::hex(0xF3F4F6),
                muted: Color::hex(0xA0A3AD),
                ter: Color::hex(0x6F727C),
                accent: Color::hex(0x5AD8E6),
                accent_soft: Color::hex(0x1A3E46),
                action: Color::hex(0xF2F3F5),
                on_action: Color::hex(0x111113),
                green: Color::hex(0x3DD68C),
                green_soft: Color::hex(0x3DD68C).alpha(0.12),
                console: Color::hex(0x161B22),
                console_fg: Color::hex(0xF3F4F6),
                console_sub: Color::hex(0x9BA6B2),
                hero_a: Color::hex(0x1C2128),
                hero_b: Color::hex(0x12161B),
                shadow: Color::hex(0x000000).alpha(0.35),
            }
        } else {
            Self {
                dark,
                bg: Color::hex(0xF5F5F7),
                side: Color::hex(0xFBFBFC),
                card: Color::hex(0xFFFFFF),
                card2: Color::hex(0xF7F8FA),
                line: Color::hex(0x111113).alpha(0.07),
                line2: Color::hex(0x111113).alpha(0.10),
                fg: Color::hex(0x111113),
                muted: Color::hex(0x60616A),
                ter: Color::hex(0x9496A0),
                accent: Color::hex(0x0B7A86),
                accent_soft: Color::hex(0xDDF5F8),
                action: Color::hex(0x111113),
                on_action: Color::hex(0xFFFFFF),
                green: Color::hex(0x15803D),
                green_soft: Color::hex(0xE4F6EC),
                console: Color::hex(0x111820),
                console_fg: Color::hex(0xF3F4F6),
                console_sub: Color::hex(0xA9E9F0),
                hero_a: Color::hex(0xFFFFFF),
                hero_b: Color::hex(0xEAF3F7),
                shadow: Color::hex(0x111827).alpha(0.07),
            }
        }
    }
}

fn canvas_dot(ui: &mut Ui<'_>, size: f32, color: Color) {
    ui.canvas(size, size).paint(move |p| {
        p.rounded(Rect::new(0.0, 0.0, size, size), size / 2.0, color);
    });
}

fn progress_bar(ui: &mut Ui<'_>, p: &Palette, fraction: f64, soft: bool) {
    let track = p.card2;
    let accent = p.accent;
    let soft_color = p.ter.alpha(0.55);
    let frac = fraction.clamp(0.0, 1.0) as f32;
    ui.canvas(Sizing::FILL, 6).paint(move |pnt| {
        let (w, h) = pnt.size();
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        pnt.rounded(Rect::new(0.0, 0.0, w, h), h / 2.0, track);
        if soft {
            pnt.rounded(Rect::new(0.0, 0.0, w, h), h / 2.0, soft_color);
        } else if frac > 0.0 {
            let fw = (w * frac).max(h);
            pnt.rounded(Rect::new(0.0, 0.0, fw, h), h / 2.0, accent);
        }
    });
}

fn studio_card_style(p: &Palette) -> Style {
    Style::column()
        .w_fill()
        .px(20)
        .py(18)
        .gap(12)
        .bg(p.card)
        .border(1, p.line)
        .rounded(20)
        .shadow(14, 3, p.shadow)
}

fn page_heading(ui: &mut Ui<'_>, p: &Palette, title: &str, subtitle: &str) {
    ui.container(Style::column().w_fill().px(28).pt(22).gap(0)).children(|ui| {
        ui.text(title).text_size(26.0).font_bold().text_color(p.fg);
        ui.text(subtitle).text_size(12.0).text_color(p.muted).mt(5);
    });
}

/// 最近一次桌面按钮点击反馈：任意按钮点击后至少在浮层显示旋转加载动画，
/// 避免网络/更新等非阻塞操作点击后看起来没有响应。
static LAST_UI_CLICK: Mutex<Option<(Instant, String)>> = Mutex::new(None);

fn is_long_ui_action(label: &str) -> bool {
    label.contains("检测")
        || label.contains("重连")
        || label.contains("刷新")
        || label.contains("保存")
        || label.contains("登录")
        || label.contains("验证")
        || label.contains("同步")
        || label.contains("重启")
        || label.contains("升级")
        || label.contains("下线")
        || label.contains("无感")
        || label.contains("更新")
        || label.contains("导入")
        || label.contains("获取")
        || label.contains("改名")
        || label.contains("切换")
        || label.contains("清空")
}

fn note_ui_click(label: &str) {
    let label: String = label
        .trim()
        .trim_end_matches('…')
        .chars()
        .take(16)
        .collect();
    let label = if label.is_empty() { "操作".to_string() } else { label };
    if let Ok(mut g) = LAST_UI_CLICK.lock() {
        *g = Some((Instant::now(), label));
    }
}

fn action_button(
    ui: &mut Ui<'_>,
    p: &Palette,
    label: &str,
    icon: Option<IconName>,
    primary: bool,
) -> bool {
    let (bg, fg, border) = if primary {
        (p.action, p.on_action, p.action)
    } else {
        (p.card, p.fg, p.line2)
    };
    let hover_bg = if primary {
        if p.dark {
            Color::hex(0xE4E6EA)
        } else {
            Color::hex(0x24252A)
        }
    } else {
        p.card2
    };
    let (_, resp) = ui
        .container(
            Style::row()
                .h(36)
                .px(15)
                .gap(7)
                .items_center()
                .rounded(11)
                .bg(bg)
                .border(1, border),
        )
        .hover(move |s| s.bg(hover_bg))
        .children_with_response(|ui| {
            if let Some(ic) = icon {
                ui.icon(ic).size(15.0).text_color(fg);
            }
            ui.text(label).text_size(12.5).font_semibold().text_color(fg);
        });
    if resp.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let clicked = resp.clicked();
    if clicked {
        note_ui_click(label);
    }
    clicked
}

fn status_pill(
    ui: &mut Ui<'_>,
    fg: Color,
    bg: Color,
    dot_color: Color,
    label: &str,
) {
    ui.container(
        Style::row()
            .h(28)
            .px(12)
            .gap(6)
            .items_center()
            .rounded(14)
            .bg(bg),
    )
    .children(|ui| {
        canvas_dot(ui, 6.0, dot_color);
        ui.text(label).text_size(11.5).font_semibold().text_color(fg);
    });
}

fn nav_item(
    ui: &mut Ui<'_>,
    p: &Palette,
    icon: IconName,
    label: &str,
    active: bool,
    badge: Option<usize>,
) -> bool {
    let fg = if active { p.on_action } else { p.muted };
    let bg = if active {
        p.action
    } else {
        Color::hex(0x000000).alpha(0.0)
    };
    let hover_bg = p.card2;
    let badge_bg = if active {
        if p.dark {
            Color::hex(0x111113).alpha(0.10)
        } else {
            Color::hex(0xFFFFFF).alpha(0.16)
        }
    } else {
        p.card2
    };
    let badge_line = if active {
        Color::hex(0x000000).alpha(0.0)
    } else {
        p.line
    };
    let (_, resp) = ui
        .container(
            Style::row()
                .w_fill()
                .h(40)
                .px(12)
                .gap(11)
                .items_center()
                .rounded(11)
                .bg(bg)
                .border(1, bg),
        )
        .hover(move |s| s.bg(hover_bg))
        .children_with_response(|ui| {
            ui.icon(icon).size(17.0).text_color(fg);
            ui.text(label)
                .text_size(13.0)
                .font_semibold()
                .text_color(fg);
            ui.spacer();
            if let Some(n) = badge {
                ui.container(
                    Style::row()
                        .h(19)
                        .px(6)
                        .items_center()
                        .justify_center()
                        .rounded(9.5)
                        .bg(badge_bg)
                        .border(1, badge_line),
                )
                .children(|ui| {
                    ui.text(n.to_string())
                        .text_size(10.5)
                        .font_semibold()
                        .text_color(fg);
                });
            }
        });
    if resp.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    resp.clicked()
}

fn side_link(ui: &mut Ui<'_>, p: &Palette, icon: IconName, label: &str) -> bool {
    let hover_bg = p.card2;
    let (_, resp) = ui
        .container(
            Style::row()
                .w_fill()
                .h(34)
                .px(10)
                .gap(9)
                .items_center()
                .rounded(9),
        )
        .hover(move |s| s.bg(hover_bg))
        .children_with_response(|ui| {
            ui.icon(icon).size(15.0).text_color(p.muted);
            ui.text(label).text_size(12.0).font_medium().text_color(p.muted);
        });
    if resp.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let clicked = resp.clicked();
    if clicked {
        note_ui_click(label);
    }
    clicked
}

fn kpi_card(
    ui: &mut Ui<'_>,
    p: &Palette,
    label: &str,
    value: &str,
    suffix: Option<&str>,
    sub: &str,
    icon: IconName,
    healthy: bool,
) {
    let style = Style::column()
        .w_fill()
        .min_h(104.0)
        .px(16)
        .py(14)
        .justify_between()
        .bg(p.card)
        .border(1, p.line)
        .rounded(17)
        .shadow(12, 2, p.shadow);
    ui.container(style).children(|ui| {
        ui.row().w_fill().items_center().children(|ui| {
            ui.text(label).text_size(11.0).text_color(p.muted);
            ui.spacer();
            ui.container(
                Style::row()
                    .w(23.0)
                    .h(23.0)
                    .items_center()
                    .justify_center()
                    .rounded(7)
                    .bg(p.accent_soft),
            )
            .children(|ui| {
                ui.icon(icon).size(12.5).text_color(p.accent);
            });
        });
        ui.row().items_baseline().gap(2).children(|ui| {
            ui.text(value).text_size(26.0).font_bold().text_color(p.fg);
            if let Some(s) = suffix {
                ui.text(s).text_size(12.0).font_semibold().text_color(p.muted);
            }
        });
        ui.row().items_center().gap(5).children(|ui| {
            if healthy {
                canvas_dot(ui, 5.0, p.green);
            }
            ui.text(sub).text_size(10.5).text_color(p.ter);
        });
    });
}

fn task_row(
    ui: &mut Ui<'_>,
    p: &Palette,
    name: &str,
    time: &str,
    title: &str,
    tag: Option<&str>,
    sub: &str,
    progress: Option<f64>,
    soft: bool,
) {
    ui.container(Style::row().w_fill().gap(20).items_center().py(11)).children(|ui| {
        ui.column().w(148.0).gap(2).children(|ui| {
            ui.text(name).text_size(11.5).text_color(p.muted);
            ui.text(time)
                .text_size(22.0)
                .font_bold()
                .mono()
                .text_color(p.fg);
        });
        ui.column().w_fill().gap(4).children(|ui| {
            ui.row().items_center().gap(6).children(|ui| {
                ui.text(title).text_size(12.0).font_semibold().text_color(p.fg);
                if let Some(t) = tag {
                    ui.container(
                        Style::row()
                            .px(7)
                            .py(2)
                            .rounded(6)
                            .bg(p.accent_soft),
                    )
                    .children(|ui| {
                        ui.text(t).text_size(10.0).font_semibold().text_color(p.accent);
                    });
                }
            });
            ui.text(sub).text_size(11.0).text_color(p.ter);
            progress_bar(ui, p, progress.unwrap_or(0.0), soft);
        });
    });
}

fn record_tile(ui: &mut Ui<'_>, p: &Palette, label: &str, value: usize) {
    ui.container(
        Style::column()
            .w_fill()
            .px(12)
            .py(11)
            .gap(4)
            .rounded(12)
            .bg(p.card2)
            .border(1, p.line),
    )
    .children(|ui| {
        ui.text(label).text_size(10.5).text_color(p.muted);
        ui.row().items_baseline().gap(3).children(|ui| {
            ui.text(value.to_string())
                .text_size(20.0)
                .font_bold()
                .text_color(p.fg);
            ui.text("次").text_size(10.5).text_color(p.muted);
        });
    });
}

fn chip(ui: &mut Ui<'_>, p: &Palette, label: &str) {
    ui.container(
        Style::row()
            .px(10)
            .py(5)
            .rounded(14)
            .bg(p.card2)
            .border(1, p.line),
    )
    .children(|ui| {
        ui.text(label).text_size(10.5).font_medium().text_color(p.muted);
    });
}

/// 统一的 Studio 面板：与总览卡片同圆角、同阴影、同描边与内边距。
fn studio_panel(ui: &mut Ui<'_>, p: &Palette, add: impl FnOnce(&mut Ui<'_>)) {
    ui.container(studio_card_style(p)).children(add);
}

/// 页面内的分组标题：强调色竖条 + 粗标题 + 可选说明。
fn section_heading(ui: &mut Ui<'_>, p: &Palette, title: &str, desc: &str) {
    ui.row().w_fill().items_center().gap(9).children(|ui| {
        ui.container(
            Style::row()
                .w(4.0)
                .h(16.0)
                .rounded(2.0)
                .bg(p.accent),
        );
        ui.column().gap(1).children(|ui| {
            ui.text(title).text_size(14.5).font_bold().text_color(p.fg);
            if !desc.is_empty() {
                ui.text(desc).text_size(11.0).text_color(p.ter);
            }
        });
    });
}

/// 统一的轻量按钮（卡片描边 + 主题前景），替代 CPUI 默认灰/青按钮。
fn soft_button(ui: &mut Ui<'_>, p: &Palette, label: &str, danger: bool) -> bool {
    let (fg, border, hover) = if danger {
        (ui.theme().danger, ui.theme().danger.alpha(0.35), ui.theme().danger.alpha(0.10))
    } else {
        (p.fg, p.line2, p.card2)
    };
    let bg = p.card;
    let (_, resp) = ui
        .container(
            Style::row()
                .h(30)
                .px(11)
                .items_center()
                .justify_center()
                .rounded(9)
                .bg(bg)
                .border(1, border),
        )
        .hover(move |s| s.bg(hover))
        .children_with_response(|ui| {
            ui.text(label).text_size(11.5).font_semibold().text_color(fg);
        });
    if resp.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let clicked = resp.clicked();
    if clicked {
        note_ui_click(label);
    }
    clicked
}

/// 统一的激活态筛选/主操作胶囊按钮。
fn solid_pill(ui: &mut Ui<'_>, p: &Palette, label: &str, active: bool) -> bool {
    let (bg, fg, hover) = if active {
        (p.action, p.on_action, if p.dark { Color::hex(0xE4E6EA) } else { Color::hex(0x24252A) })
    } else {
        (p.card, p.fg, p.card2)
    };
    let border = if active { bg } else { p.line2 };
    let (_, resp) = ui
        .container(
            Style::row()
                .h(30)
                .px(12)
                .items_center()
                .justify_center()
                .rounded(15)
                .bg(bg)
                .border(1, border),
        )
        .hover(move |s| s.bg(hover))
        .children_with_response(|ui| {
            ui.text(label).text_size(11.5).font_semibold().text_color(fg);
        });
    if resp.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let clicked = resp.clicked();
    if clicked {
        note_ui_click(label);
    }
    clicked
}

/// 小指标瓷砖：用于账号/设备/报告等页面的信息格。
fn info_tile(ui: &mut Ui<'_>, p: &Palette, label: &str, value: &str, mono: bool) {
    ui.container(
        Style::column()
            .w_fill()
            .min_h(70.0)
            .px(14)
            .py(12)
            .gap(5)
            .justify_center()
            .rounded(14)
            .bg(p.card2)
            .border(1, p.line),
    )
    .children(|ui| {
        ui.text(label).text_size(10.5).text_color(p.muted);
        if mono {
            ui.text(if value.is_empty() { "-" } else { value })
                .text_size(13.0)
                .font_semibold()
                .mono()
                .text_color(p.fg);
        } else {
            ui.text(if value.is_empty() { "-" } else { value })
                .text_size(15.0)
                .font_bold()
                .text_color(p.fg);
        }
    });
}


struct GuardApp {
    instance: Option<SingleInstance>,
    cfg: Config,
    draft: Config,
    targets_text: String,
    show_pwd: bool,
    tab: Tab,
    appearance: Appearance,
    tray: Option<Tray>,
    tray_init: bool,
    last_tray_label: String,
    worker: Option<Worker>,
    waker: Arc<Mutex<Option<cpui::Waker>>>,
    toast: Option<String>,
    start_minimized: bool,
    logo: Bitmap,
    brand_logo: Bitmap,
    school_logos: HashMap<String, Bitmap>,
    schools: Vec<SchoolProfile>,
    picker_mode: PickerMode,
    /// 在应用内主动打开「切换学校」时为 true，可在选校/登录页随时返回工作台
    school_picker_open: bool,
    /// 打开切换学校前的配置备份；取消切换时还原，避免误改 school_onboarded
    picker_return_cfg: Option<Config>,
    school_form: SchoolForm,
    login_portal: String,
    login_url: String,
    login_user: String,
    login_pwd: String,
    login_show_pwd: bool,
    login_state: LoginState,
    login_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    prompt_copied: bool,
    pending_restart: bool,
    /// macOS 应用内更新：替换 .app 由独立脚本完成，本进程需要先主动退出
    pending_quit: bool,
    history_filter: Option<Cause>,
    clear_armed: bool,
    /// 设备页：正在改名的设备 identifier 与输入草稿
    rename_target: Option<String>,
    rename_draft: String,
    /// 设备页：二次确认的危险操作（键 = 设备 identifier + 动作名）
    confirm_action: Option<(String, selfservice::DeviceAction)>,
    /// 统一身份认证验证码辅助登录
    cas_challenge: Option<selfservice::CasChallenge>,
    captcha_bitmap: Option<cpui::Bitmap>,
    captcha_input: String,
    captcha_msg: String,
    captcha_rx: Option<std::sync::mpsc::Receiver<Result<(selfservice::CasChallenge, cpui::Bitmap), String>>>,
    captcha_login_rx: Option<std::sync::mpsc::Receiver<Result<usize, String>>>,
    ui_state: UiState,
    /// 开机自启状态缓存：避免在界面渲染帧里反复查询计划任务
    autostart: bool,
    /// 报告页：0=日报 1=周报，与当日报告缓存
    report_range: u8,
    report_cache: Option<(u8, String, report::Report)>,
    /// 关于与更新
    update_rx: Option<std::sync::mpsc::Receiver<UpdateEvent>>,
    update_busy: bool,
    update_status: String,
    update_available: Option<ReleaseInfo>,
    update_progress: Option<(u64, u64)>,
    update_downloaded: Option<(String, String)>,
    /// 深层调试入口：连续点击版本号 5 次开启 / 关闭调试模式
    debug_taps: u32,
    debug_tap_at: Option<Instant>,
    /// 按钮点击反馈：记录最近一次点击来源时间与文案，在窗口右下角显示非阻塞加载动画
    seen_click_at: Option<Instant>,
    click_started: Option<Instant>,
    click_label: String,
}

impl GuardApp {
    fn new(instance: Option<SingleInstance>, cfg: Config, start_minimized: bool, tab: Tab) -> Self {
        notify::init_app_id();
        // 不在每次启动时重写开始菜单快捷方式：避免从临时目录/便携副本/测试构建启动时，
        // 把正式安装版的快捷方式改指向当前进程。安装器通过 --register-shortcut 显式注册。
        let appearance = match cfg.appearance {
            1 => Appearance::Light,
            2 => Appearance::Dark,
            _ => Appearance::System,
        };
        let targets_text = cfg.check_targets.join("\n");
        let ui_state = UiState::load();
        let history_filter = ui_state.history_filter;
        let schools = schools::load_all();
        let mut school_logos = HashMap::new();
        for s in &schools {
            school_logos.insert(s.id.clone(), icons::logo_bitmap(s, 96));
        }
        let logo = school_logos
            .get(&cfg.school_id)
            .cloned()
            .unwrap_or_else(|| icons::logo_bitmap(&schools[0], 96));
        // 已配置学校时立刻启动守护并加载持久化状态，避免首帧显示「启动中 / 全 0」的默认值
        let waker = Arc::new(Mutex::new(None));
        let worker = if cfg.school_onboarded {
            Some(Worker::start(cfg.clone(), waker.clone()))
        } else {
            None
        };
        Self {
            instance,
            draft: cfg.clone(),
            cfg: cfg.clone(),
            targets_text,
            show_pwd: false,
            tab,
            appearance,
            tray: None,
            tray_init: false,
            last_tray_label: String::new(),
            worker,
            waker,
            toast: None,
            start_minimized,
            logo,
            brand_logo: icons::brand_bitmap(96),
            school_logos,
            schools,
            picker_mode: PickerMode::List,
            school_picker_open: false,
            picker_return_cfg: None,
            school_form: SchoolForm::blank(),
            login_portal: cfg.portal_base.clone(),
            login_url: cfg.portal_url.clone(),
            login_user: cfg.username.clone(),
            login_pwd: cfg.password.clone(),
            login_show_pwd: false,
            login_state: LoginState::Idle,
            login_rx: None,
            prompt_copied: false,
            pending_restart: false,
            pending_quit: false,
            history_filter,
            clear_armed: false,
            rename_target: None,
            rename_draft: String::new(),
            confirm_action: None,
            cas_challenge: None,
            captcha_bitmap: None,
            captcha_input: String::new(),
            captcha_msg: String::new(),
            captcha_rx: None,
            captcha_login_rx: None,
            ui_state,
            autostart: autostart_enabled(),
            report_range: 0,
            report_cache: None,
            update_rx: None,
            update_busy: false,
            update_status: String::new(),
            update_available: None,
            update_progress: None,
            update_downloaded: None,
            debug_taps: 0,
            debug_tap_at: None,
            seen_click_at: None,
            click_started: None,
            click_label: String::new(),
        }
    }

    fn school(&self) -> &SchoolProfile {
        schools::find(&self.schools, &self.cfg.school_id).unwrap_or(&self.schools[0])
    }

    fn brand_theme(&self, base: Theme) -> Theme {
        let dark = base.is_dark();
        // Studio × Fintech：浅色轻白冷灰 + 白卡，深色墨黑 + 墨灰卡，青蓝作为唯一强调色
        let mut t = base
            .with_accent(Color::hex(if dark { 0x5AD8E6 } else { 0x0B7A86 }))
            .with_radius(16.0)
            .compact();
        t.background = if dark { Color::hex(0x0B0C0F) } else { Color::hex(0xF5F5F7) };
        t.surface = if dark { Color::hex(0x15171B) } else { Color::hex(0xFFFFFF) };
        t.foreground = if dark { Color::hex(0xF3F4F6) } else { Color::hex(0x111113) };
        t.muted = if dark { Color::hex(0x1D2026) } else { Color::hex(0xEFF2F5) };
        t.muted_foreground = if dark { Color::hex(0xA0A3AD) } else { Color::hex(0x60616A) };
        t.border = if dark { Color::hex(0x262A31) } else { Color::hex(0xE6E7EC) };
        t.border_strong = if dark { Color::hex(0x3A3F49) } else { Color::hex(0xC9CCD3) };
        t.accent_hover = if dark { Color::hex(0x7AE3EE) } else { Color::hex(0x096873) };
        t.accent_active = if dark { Color::hex(0x46C2D0) } else { Color::hex(0x075560) };
        t.accent_foreground = if dark { Color::hex(0x0B0C0F) } else { Color::hex(0xFFFFFF) };
        t.ring = if dark {
            Color::hex(0x5AD8E6).alpha(0.35)
        } else {
            Color::hex(0x0B7A86).alpha(0.25)
        };
        t.secondary = if dark { Color::hex(0x252A32) } else { Color::hex(0xECEEF2) };
        t.secondary_foreground = if dark { Color::hex(0xF3F4F6) } else { Color::hex(0x111113) };
        t.success = if dark { Color::hex(0x3DD68C) } else { Color::hex(0x15803D) };
        t.success_foreground = if dark { Color::hex(0x062014) } else { Color::hex(0xFFFFFF) };
        t.warning = if dark { Color::hex(0xFFB340) } else { Color::hex(0xB25E00) };
        t.warning_foreground = if dark { Color::hex(0x2A1800) } else { Color::hex(0xFFFFFF) };
        t.danger = if dark { Color::hex(0xFF6B61) } else { Color::hex(0xD9382E) };
        t.danger_hover = if dark { Color::hex(0xFF857C) } else { Color::hex(0xC12D24) };
        t.danger_active = if dark { Color::hex(0xE95A50) } else { Color::hex(0xA9241C) };
        t.danger_foreground = if dark { Color::hex(0x1A0705) } else { Color::hex(0xFFFFFF) };
        t.shadow = if dark {
            Color::hex(0x000000).alpha(0.38)
        } else {
            Color::hex(0x111827).alpha(0.07)
        };
        t.selection = if dark {
            Color::hex(0x5AD8E6).alpha(0.28)
        } else {
            Color::hex(0x0B7A86).alpha(0.20)
        };
        // 更舒展的圆角与控件高度，贴近 iOS 端卡片语言
        t.radius_sm = 8.0;
        t.radius = 14.0;
        t.radius_lg = 20.0;
        t.control_height_sm = 28.0;
        t.control_height = 36.0;
        t.control_height_lg = 44.0;
        t.row_height = 32.0;
        t.spacing = 10.0;
        if self.cfg.reduce_motion {
            t.motion = 0.0;
        }
        t
    }

    fn options(&self) -> Options {
        Options::new(format!("CampusGuard · {}", self.school().name))
            .size(1320, 900)
            .min_size(1040, 700)
            .centered()
            .appearance(self.appearance)
            .icon(self.logo.clone())
            .themes(self.brand_theme(Theme::light()), self.brand_theme(Theme::dark()))
    }

    fn apply_appearance(&mut self, ui: &mut Ui<'_>) {
        self.appearance = match self.cfg.appearance {
            1 => Appearance::Light,
            2 => Appearance::Dark,
            3 => Appearance::System,
            _ => {
                if is_night_time() {
                    Appearance::Dark
                } else {
                    Appearance::Light
                }
            }
        };
        ui.set_appearance(self.appearance);
    }

    fn save_cfg(&mut self, cfg: Config) {
        if let Err(e) = cfg.save() {
            self.toast = Some(format!("保存失败：{e}"));
            return;
        }
        self.cfg = cfg.clone();
        if let Some(w) = &self.worker {
            w.send(Cmd::UpdateConfig(cfg));
        }
        self.toast = Some("配置已保存并立即生效".into());
    }

    /// 切换学校或手动重启：释放单实例后拉起当前学校专属图标的 exe
    fn restart(&mut self, app: &mut AppControl<'_>) {
        self.tray.take();
        self.instance.take();
        let profile = self.school().clone();
        let exe = icons::ensure_school_exe(&profile)
            .unwrap_or_else(|| std::env::current_exe().unwrap_or_default());
        let tab_key = match self.tab {
            Tab::Overview => "overview",
            Tab::Account => "account",
            Tab::Devices => "devices",
            Tab::Reports => "reports",
            Tab::History => "history",
            Tab::Settings => "settings",
            Tab::Logs => "logs",
            Tab::About => "about",
        };
        let tab_arg = format!("--tab={tab_key}");
        #[cfg(target_os = "macos")]
        if let Some(bundle) = autostart::app_bundle_path(&exe) {
            // macOS 通过 LaunchServices 重新打开 .app，保证 Dock 图标、菜单栏与激活状态正常
            let mut cmd = std::process::Command::new("/usr/bin/open");
            cmd.arg("-n").arg(&bundle).arg("--args").arg(&tab_arg);
            if self.start_minimized {
                cmd.arg("--minimized");
            }
            if let Err(e) = cmd.spawn() {
                eprintln!("重启失败：{e}");
            }
            app.quit();
            return;
        }
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg(tab_arg);
        if self.start_minimized {
            cmd.arg("--minimized");
        }
        if let Err(e) = cmd.spawn() {
            eprintln!("重启失败：{e}");
        }
        app.quit();
    }

    fn refresh_school_brand(&mut self) {
        let s = self.school().clone();
        self.logo = self
            .school_logos
            .get(&s.id)
            .cloned()
            .unwrap_or_else(|| icons::logo_bitmap(&s, 96));
    }
}

/// 按当前本地时间（UTC+8，校园场景）自动切换深浅色：19:00–次日 07:00 深色，其余浅色。
fn is_night_time() -> bool {
    let hour = ((campus_core::history::now_epoch() + 8 * 3600) / 3600 % 24) as u8;
    hour < 7 || hour >= 19
}

fn fmt_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn fmt_countdown(deadline: Option<Instant>) -> String {
    match deadline {
        Some(at) => fmt_duration(at.saturating_duration_since(Instant::now()).as_secs()),
        None => "--:--".into(),
    }
}

fn progress_fraction(deadline: Option<Instant>, total: u64) -> Option<f64> {
    if total == 0 {
        return None;
    }
    let remain = deadline?.saturating_duration_since(Instant::now()).as_secs_f64();
    Some((1.0 - remain / total as f64).clamp(0.0, 1.0))
}

fn probe_mode_label(mode: ProbeMode, failures: u32) -> String {
    match mode {
        ProbeMode::Immediate => "即将首次探测".into(),
        ProbeMode::Idle => "在线周期探测".into(),
        ProbeMode::Offline => "离线快速重试（缩短间隔，等待链路恢复）".into(),
        ProbeMode::Backoff => format!("认证失败指数退避（连续失败 {failures} 次）"),
        ProbeMode::Cooldown => "防封冷却中，暂停认证直到冷却结束".into(),
        ProbeMode::Paused => "已达失败上限，自动重试已暂停（可手动重连）".into(),
        ProbeMode::Disabled => "自动感知与自愈已关闭".into(),
    }
}

fn keepalive_label(cfg: &Config, snap: &Snapshot) -> String {
    if !cfg.enabled {
        "自愈已关闭，暂不保活".into()
    } else if !cfg.keepalive {
        "会话保活已在配置中关闭".into()
    } else if snap.next_keepalive_at.is_none() {
        match snap.status {
            NetStatus::Online => "保活失败，下轮在线探测时重试".into(),
            _ => "离线状态暂不保活，恢复在线后自动开启".into(),
        }
    } else {
        format!("在线每 {} 秒保活一次，并顺带刷新账号信息", cfg.keepalive_interval_sec)
    }
}

fn tray_icon_for(label: &str, profile: &SchoolProfile) -> (Bitmap, String, u8) {
    let (color, state, kind) = match label {
        "在线" => ([22, 163, 74, 255], "在线", 1),
        "自愈中" | "启动中" | "复核中" | "防封冷却" => ([245, 158, 11, 255], "正在自愈", 3),
        "自愈已关闭" | "已暂停重试" => ([100, 116, 139, 255], "已暂停", 3),
        _ => ([220, 38, 38, 255], "需要重连", 2),
    };
    (
        icons::tray_bitmap(profile, color),
        format!("{} · 校园网守护 · {state}", profile.short),
        kind,
    )
}

/// 桌面端把核心合成出的 RGBA（或原始 JPEG/PNG）转换为 CPUI 位图
fn captcha_bitmap(bytes: &[u8]) -> Result<Bitmap, String> {
    match selfservice::captcha_rgba(bytes)? {
        Some((w, h, rgba)) => Bitmap::from_rgba(w, h, rgba)
            .ok_or_else(|| "验证码位图构造失败".to_string()),
        None => {
            if bytes.starts_with(b"\xff\xd8") {
                if let Ok(b) = Bitmap::from_jpeg(bytes) {
                    return Ok(b);
                }
            }
            if bytes.starts_with(b"\x89PNG") {
                if let Ok(b) = Bitmap::from_png(bytes) {
                    return Ok(b);
                }
            }
            Err("不支持的验证码图片格式".into())
        }
    }
}

fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", "", url]);
        cmd.creation_flags(autostart::CREATE_NO_WINDOW);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn open_path(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/open").arg(path).spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// 当前桌面平台名称：用于开机自启、通知等面向用户的说明文案
fn desktop_os_name() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "系统"
    }
}

/// 当前平台发布包的文件名后缀与升级包说明
#[cfg(windows)]
const UPDATE_ASSET_SUFFIX: &str = "Setup.exe";
#[cfg(target_os = "macos")]
const UPDATE_ASSET_SUFFIX: &str = "macOS.zip";
#[cfg(not(any(windows, target_os = "macos")))]
const UPDATE_ASSET_SUFFIX: &str = "Setup.exe";

fn update_asset_name(version: &str) -> String {
    format!("CampusGuard-{version}-{UPDATE_ASSET_SUFFIX}")
}

fn update_asset_label() -> &'static str {
    if cfg!(windows) {
        "Windows 安装包"
    } else if cfg!(target_os = "macos") {
        "macOS 安装包"
    } else {
        "安装包"
    }
}

#[derive(Clone, Debug)]
enum UpdateEvent {
    Status(String),
    Available { version: String, setup_url: String, page_url: String, size: u64, sha256: String },
    UpToDate(String),
    Progress { got: u64, total: u64 },
    Downloaded { path: String, version: String },
    Error(String),
}

#[derive(Clone)]
struct ReleaseInfo {
    version: String,
    setup_url: String,
    page_url: String,
    size: u64,
    sha256: String,
}

fn version_tuple(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u64>().unwrap_or(0))
        .collect()
}

fn version_is_newer(latest: &str, current: &str) -> bool {
    let a = version_tuple(latest);
    let b = version_tuple(current);
    if a.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn run_curl_get(url: &str, max_time: u64) -> Result<Vec<u8>, String> {
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-fsSL",
        "--connect-timeout",
        "15",
        "--max-time",
        &max_time.to_string(),
        "-H",
        "User-Agent: CampusGuard",
        "-H",
        "Accept: application/vnd.github+json",
        url,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(autostart::CREATE_NO_WINDOW);
    match cmd.output() {
        Ok(out) if out.status.success() => Ok(out.stdout),
        Ok(out) => Err(format!(
            "检查更新失败（网络请求返回 {}）",
            out.status.code().unwrap_or(-1)
        )),
        Err(_) => Err("系统缺少 curl，无法检查更新；请手动打开项目发布页下载".into()),
    }
}

/// 通过 GitHub 重定向解析最新 tag（API 不可用时的兜底）。
fn fetch_latest_tag_via_redirect() -> Result<(String, String, String), String> {
    let tmp = std::env::temp_dir().join("cg_update_latest.tmp");
    let tmp_str = tmp.to_string_lossy().to_string();
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-fsSL",
        "--connect-timeout",
        "15",
        "--max-time",
        "20",
        "-o",
        &tmp_str,
        "-w",
        "%{url_effective}",
        "https://github.com/Alleyf/campus-guard/releases/latest",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(autostart::CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|_| "系统缺少 curl，无法检查更新；请手动打开项目发布页下载".to_string())?;
    let _ = std::fs::remove_file(&tmp);
    if !out.status.success() {
        return Err("检查更新失败，请确认网络正常后重试".into());
    }
    let effective = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let tag = effective
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if version.is_empty()
        || !version
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        return Err("未能识别最新版本，请打开项目发布页查看".into());
    }
    let page_url = format!("https://github.com/Alleyf/campus-guard/releases/tag/{tag}");
    Ok((version, tag, page_url))
}

/// 解析最新版本标签与发布页地址（优先 GitHub API，失败时走重定向兜底）。
fn fetch_latest_tag_info() -> Result<(String, String, String), String> {
    let raw = match run_curl_get(
        "https://api.github.com/repos/Alleyf/campus-guard/releases/latest",
        20,
    ) {
        Ok(raw) => raw,
        Err(_) => return fetch_latest_tag_via_redirect(),
    };
    let v: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(_) => return fetch_latest_tag_via_redirect(),
    };
    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if version.is_empty()
        || !version
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        return fetch_latest_tag_via_redirect();
    }
    let page_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .unwrap_or("https://github.com/Alleyf/campus-guard/releases/latest")
        .to_string();
    Ok((version, tag, page_url))
}

/// 拉取并验签 `release.json`，只返回通过 Ed25519 签名校验且存在于清单中的本平台安装包。
fn fetch_signed_release() -> Result<ReleaseInfo, String> {
    let (version, tag, page_url) = fetch_latest_tag_info()?;
    let manifest_url = format!(
        "https://github.com/Alleyf/campus-guard/releases/download/{tag}/{}",
        campus_core::update::MANIFEST_ASSET_NAME
    );
    let raw = run_curl_get(&manifest_url, 20).map_err(|_| {
        "该版本缺少签名更新清单（release.json），已禁用自动升级；请前往发布页手动下载".to_string()
    })?;
    let manifest = campus_core::update::verify_manifest(&raw, Some(&version))
        .map_err(|e| format!("更新清单签名校验失败，已禁用自动升级：{e}"))?;
    let asset_name = update_asset_name(&version);
    let asset = campus_core::update::select_asset(&manifest, &asset_name).map_err(|_| {
        format!(
            "该版本未提供已签名的 {}，请前往发布页手动下载",
            update_asset_label()
        )
    })?;
    if asset.sha256.trim().len() != 64 {
        return Err("更新清单中的安装包 SHA-256 无效，已禁用自动升级".into());
    }
    let setup_url = format!(
        "https://github.com/Alleyf/campus-guard/releases/download/{tag}/{}",
        asset.name
    );
    Ok(ReleaseInfo {
        version,
        setup_url,
        page_url,
        size: asset.size,
        sha256: asset.sha256.clone(),
    })
}

fn fetch_latest_release() -> Result<ReleaseInfo, String> {
    fetch_signed_release()
}

fn spawn_update_download(
    version: String,
    setup_url: String,
    total: u64,
    sha256: String,
) -> std::sync::mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if setup_url.trim().is_empty() {
            let _ = tx.send(UpdateEvent::Error(format!(
                "该版本未提供 {}，已为你保留发布页入口",
                update_asset_label()
            )));
            return;
        }
        let asset = campus_core::update::UpdateAsset {
            name: update_asset_name(&version),
            size: total,
            sha256: sha256.clone(),
        };
        let safe_ver = version.replace(|c: char| !c.is_ascii_digit() && c != '.', "");
        let dest = std::env::temp_dir().join(format!(
            "CampusGuard-{safe_ver}-{UPDATE_ASSET_SUFFIX}"
        ));
        let dest_str = dest.to_string_lossy().to_string();
        if dest.exists() {
            let cached_ok = std::fs::metadata(&dest)
                .map(|m| m.len() >= 100_000)
                .unwrap_or(false)
                && campus_core::update::verify_asset_file(&dest, &asset).is_ok();
            if cached_ok {
                let _ = tx.send(UpdateEvent::Downloaded {
                    path: dest_str,
                    version,
                });
                return;
            }
            // 缓存不通过签名清单校验（大小或哈希不一致）时丢弃，绝不复用。
            let _ = std::fs::remove_file(&dest);
        }
        let _ = tx.send(UpdateEvent::Status("正在下载更新安装包…".into()));
        let mut cmd = std::process::Command::new("curl");
        cmd.args([
            "-fL",
            "--retry",
            "2",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "-o",
            &dest_str,
            &setup_url,
        ]);
        #[cfg(windows)]
        cmd.creation_flags(autostart::CREATE_NO_WINDOW);
        let mut child = match cmd
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => {
                let _ = tx.send(UpdateEvent::Error(
                    "无法启动下载程序，请手动打开项目发布页下载".into(),
                ));
                return;
            }
        };
        let mut last_sent = u64::MAX;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        let len = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                        if len < 100_000 {
                            let _ = std::fs::remove_file(&dest);
                            let _ = tx.send(UpdateEvent::Error(
                                "下载的安装包不完整，请稍后重试".into(),
                            ));
                        } else if let Err(e) =
                            campus_core::update::verify_asset_file(&dest, &asset)
                        {
                            let _ = std::fs::remove_file(&dest);
                            let _ = tx.send(UpdateEvent::Error(format!(
                                "安装包校验失败，已拒绝安装：{e}"
                            )));
                        } else {
                            let _ = tx.send(UpdateEvent::Progress {
                                got: len,
                                total: total.max(len),
                            });
                            let _ = tx.send(UpdateEvent::Downloaded {
                                path: dest_str.clone(),
                                version: version.clone(),
                            });
                        }
                    } else {
                        let _ = tx.send(UpdateEvent::Error(
                            "下载更新失败，请检查网络后重试".into(),
                        ));
                    }
                    break;
                }
                Ok(None) => {
                    let got = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                    if last_sent == u64::MAX || got.saturating_sub(last_sent) > 128 * 1024 {
                        last_sent = got;
                        let _ = tx.send(UpdateEvent::Progress { got, total });
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(e) => {
                    let _ = tx.send(UpdateEvent::Error(format!("下载更新中断：{e}")));
                    break;
                }
            }
        }
    });
    rx
}

#[cfg(windows)]
fn installer_target_launcher(exe: &std::path::Path) -> std::path::PathBuf {
    // 正式版界面通常运行在学校专属副本 `schools/<id>/campus_guard_<id>.exe`；
    // 升级后要重新拉起的是安装根目录的启动器 `campus_guard.exe`，而不是已被安装器重建的专属副本。
    if let Some(dir) = exe.parent() {
        let under_schools = dir
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            == Some("schools");
        if under_schools {
            if let Some(root) = dir.parent().and_then(|p| p.parent()) {
                return root.join("campus_guard.exe");
            }
        }
    }
    exe.to_path_buf()
}

#[cfg(windows)]
fn launch_installer_and_restart(setup_path: &str) -> Result<(), String> {
    let setup = std::path::Path::new(setup_path);
    if !setup.exists() {
        return Err("安装包不存在，请重新下载".into());
    }
    let exe = std::env::current_exe()
        .map(|p| installer_target_launcher(&p))
        .unwrap_or_else(|_| config::data_dir().join("campus_guard.exe"));
    let exe_str = exe.to_string_lossy().replace('\'', "''");
    let setup_str = setup_path.replace('\'', "''");
    let backup_str = format!("{exe_str}.update-backup");
    // 独立 PowerShell 进程负责静默安装并在完成后重新拉起应用；安装前备份旧 exe，
    // 若安装器失败或新 exe 缺失则用备份恢复，避免升级中断导致应用无法启动。
    let script = format!(
        "$ErrorActionPreference = 'SilentlyContinue'; \
         $exe = '{exe_str}'; $backup = '{backup_str}'; $hadExe = Test-Path -LiteralPath $exe; \
         if ($hadExe) {{ Copy-Item -LiteralPath $exe -Destination $backup -Force }}; \
         $p = Start-Process -FilePath '{setup_str}' -ArgumentList '/S' -Wait -PassThru; \
         Start-Sleep -Seconds 1; \
         $code = if ($p) {{ $p.ExitCode }} else {{ 0 }}; \
         $ok = ($code -eq 0) -and (Test-Path -LiteralPath $exe); \
         if (-not $ok) {{ \
           if ($hadExe -and (Test-Path -LiteralPath $backup)) {{ Copy-Item -LiteralPath $backup -Destination $exe -Force }}; \
           if (Test-Path -LiteralPath $exe) {{ Start-Process -FilePath $exe }}; \
           exit 1 \
         }}; \
         Start-Process -FilePath $exe; \
         Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue"
    );
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        &script,
    ]);
    cmd.creation_flags(autostart::CREATE_NO_WINDOW);
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("无法启动安装程序：{e}"))
}

/// macOS 应用内升级：独立 shell 进程等待当前进程退出后，把下载的 macOS.zip 解压并替换
/// 当前 `.app`（无写入权限时安装到 ~/Applications），最后用 `open` 重新拉起并清除隔离属性。
#[cfg(target_os = "macos")]
fn launch_installer_and_restart(setup_path: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let zip = std::path::Path::new(setup_path);
    if !zip.exists() {
        return Err("更新包不存在，请重新下载".into());
    }
    let exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序：{e}"))?;
    let bundle = autostart::app_bundle_path(&exe)
        .ok_or_else(|| "当前不是通过 CampusGuard.app 运行，请手动解压更新包替换应用".to_string())?;
    let script = r#"#!/bin/bash
set -u
APP="$1"
ZIP="$2"
PID="$3"
for i in $(seq 1 150); do
  if ! kill -0 "$PID" 2>/dev/null; then break; fi
  sleep 0.2
done
WORK="$(mktemp -d /tmp/cg_update.XXXXXX)" || exit 1
trap 'rm -rf "$WORK"' EXIT
/usr/bin/ditto -x -k "$ZIP" "$WORK/unpack" || exit 1
NEW="$(/usr/bin/find "$WORK/unpack" -maxdepth 2 -name 'CampusGuard.app' -type d -print -quit)"
if [ -z "$NEW" ]; then
  NEW="$(/usr/bin/find "$WORK/unpack" -maxdepth 2 -name '*.app' -type d -print -quit)"
fi
[ -n "$NEW" ] || exit 1
/usr/bin/xattr -dr com.apple.quarantine "$NEW" 2>/dev/null || true
TARGET="$APP"
if ! { [ -d "$APP" ] && [ -w "$(dirname "$APP")" ] && [ -w "$APP" ]; }; then
  TARGET="$HOME/Applications/CampusGuard.app"
  mkdir -p "$HOME/Applications" || exit 1
fi
# 保留上一版本备份（.bak），安装失败或新版本无法打开时自动回滚。
OLD="$TARGET.bak"
HAD_OLD=0
if [ -e "$TARGET" ]; then
  rm -rf "$OLD" 2>/dev/null || true
  if mv "$TARGET" "$OLD" 2>/dev/null; then
    HAD_OLD=1
  else
    exit 1
  fi
fi
if ! mv "$NEW" "$TARGET" 2>/dev/null; then
  if [ "$HAD_OLD" = "1" ]; then mv "$OLD" "$TARGET" 2>/dev/null || true; fi
  exit 1
fi
if /usr/bin/open "$TARGET"; then
  exit 0
fi
# open 失败：删除新包并恢复旧版本
rm -rf "$TARGET" 2>/dev/null || true
if [ "$HAD_OLD" = "1" ]; then
  mv "$OLD" "$TARGET" 2>/dev/null || true
  /usr/bin/open "$TARGET" 2>/dev/null || true
fi
exit 1
"#;
    let script_path = std::env::temp_dir().join(format!("cg_update_{}.sh", std::process::id()));
    std::fs::write(&script_path, script).map_err(|e| format!("无法写入更新脚本：{e}"))?;
    let _ = std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700));
    let pid = std::process::id().to_string();
    std::process::Command::new("/bin/bash")
        .arg(&script_path)
        .arg(bundle.as_os_str())
        .arg(zip.as_os_str())
        .arg(pid)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法启动更新程序：{e}"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn launch_installer_and_restart(_setup_path: &str) -> Result<(), String> {
    Err("当前平台暂不支持应用内自动更新".into())
}

impl App for GuardApp {
    fn update(&mut self, app: &mut AppControl<'_>) {
        if self.pending_restart {
            self.pending_restart = false;
            self.restart(app);
            return;
        }
        if self.pending_quit {
            self.pending_quit = false;
            app.quit();
            return;
        }
        // 界面标签与断线筛选持久化；状态变化时即刻落盘
        let tab_key = match self.tab {
            Tab::Overview => "overview",
            Tab::Account => "account",
            Tab::Devices => "devices",
            Tab::Reports => "reports",
            Tab::History => "history",
            Tab::Settings => "settings",
            Tab::Logs => "logs",
            Tab::About => "about",
        };
        if self.ui_state.tab != tab_key || self.ui_state.history_filter != self.history_filter {
            self.ui_state.tab = tab_key.into();
            self.ui_state.history_filter = self.history_filter;
            self.ui_state.save();
        }

        if let Some(instance) = &mut self.instance {
            instance.wake_with(app.waker());
            for _ in instance.activations() {
                app.open_window(Window::MAIN, self.options());
            }
        }

        if !self.tray_init {
            self.tray_init = true;
            match Tray::new(
                "com.campusguard.tray",
                &icons::tray_bitmap(self.school(), [100, 116, 139, 255]),
            ) {
                Ok(tray) => {
                    let brand = format!("CampusGuard · {}", self.school().short);
                    tray.wake_with(app.waker());
                    tray.set_tooltip(&brand);
                    tray.set_menu(
                        &TrayMenu::new()
                            .item(TrayItem::new("brand", &brand).disabled(true))
                            .separator()
                            .item(TrayItem::new("open", "打开主界面"))
                            .item(TrayItem::new("reconnect", "立即重连"))
                            .item(TrayItem::new("check", "立即检测"))
                            .separator()
                            .item(TrayItem::new("restart", "一键重启应用"))
                            .item(TrayItem::new("quit", "退出")),
                    );
                    self.tray = Some(tray);
                }
                Err(_) => app.open_window(Window::MAIN, self.options()),
            }
            if !self.start_minimized && self.tray.is_some() {
                app.open_window(Window::MAIN, self.options());
            } else if self.start_minimized && self.cfg.school_onboarded && self.cfg.notify {
                crate::notify::notify_started();
            }
            *self.waker.lock().unwrap() = Some(app.waker());
        }

        // 首次登录验证完成：持久化账号与门户到自愈配置，并重启到当前学校图标的守护进程
        let login_done = self.login_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(result) = login_done {
            self.login_rx = None;
            match result {
                Ok(msg) => {
                    let mut cfg = self.cfg.clone();
                    cfg.portal_base = self.login_portal.clone();
                    cfg.portal_url = self.login_url.clone();
                    cfg.username = self.login_user.clone();
                    cfg.password = self.login_pwd.clone();
                    cfg.school_onboarded = true;
                    self.school_picker_open = false;
                    self.picker_return_cfg = None;
                    self.login_state = LoginState::Idle;
                    self.save_cfg(cfg);
                    self.toast = Some(format!("登录成功：{msg}，配置已持久化"));
                    // 若当前 exe 还不是该校专属图标版本，则重启切换进程图标；否则直接启用守护线程
                    let expect = format!("campus_guard_{}.exe", schools::safe_id(&self.cfg.school_id));
                    self.pending_restart = std::env::current_exe()
                        .ok()
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        != Some(expect);
                    if !self.pending_restart {
                        // 已在专属进程中完成登录：立即拉起守护并刷新状态与账号，不等下一轮定时探测
                        if self.worker.is_none() {
                            self.worker = Some(Worker::start(self.cfg.clone(), self.waker.clone()));
                        }
                        if let Some(w) = &self.worker {
                            w.send(Cmd::Check);
                            w.send(Cmd::RefreshAccount);
                        }
                    }
                    return;
                }
                Err(e) => self.login_state = LoginState::Failed(e),
            }
        }

        // 验证码挑战获取完成
        if let Some(result) = self.captcha_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.captcha_rx = None;
            match result {
                Ok((ch, bmp)) => {
                    let degraded = ch.degraded;
                    self.cas_challenge = Some(ch);
                    self.captcha_bitmap = Some(bmp);
                    self.captcha_input.clear();
                    self.captcha_msg = if degraded {
                        "学校自助服务入口暂不可达，已直连统一身份认证获取验证码；请输入完整 4 位，设备同步需等待服务恢复".into()
                    } else {
                        "请输入图中完整 4 位验证码后点「登录并保存会话」".into()
                    };
                }
                Err(e) => self.captcha_msg = format!("获取验证码失败：{e}"),
            }
        }
        // 验证码登录提交完成
        if let Some(result) = self.captcha_login_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.captcha_login_rx = None;
            match result {
                Ok(count) => {
                    self.cas_challenge = None;
                    self.captcha_bitmap = None;
                    self.captcha_input.clear();
                    self.captcha_msg = format!("登录成功，已保存会话并关闭密码试探（{} 台在线设备）", count);
                    self.toast = Some("统一身份认证成功，设备会话已持久化".into());
                    self.draft = self.cfg.clone();
                    if let Some(w) = &self.worker {
                        w.send(Cmd::UpdateConfig(self.cfg.clone()));
                        w.send(Cmd::RefreshDevices);
                    }
                }
                Err(e) => {
                    self.captcha_msg = format!("登录未通过：{e}（可点「换一张」重试）");
                }
            }
        }

        // 检查更新 / 下载更新事件
        let update_events: Vec<UpdateEvent> = self
            .update_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for ev in update_events {
            match ev {
                UpdateEvent::Status(s) => self.update_status = s,
                UpdateEvent::Available { version, setup_url, page_url, size, sha256 } => {
                    self.update_busy = false;
                    self.update_status = format!("发现新版本 v{version}（签名已校验）");
                    self.update_available = Some(ReleaseInfo {
                        version,
                        setup_url,
                        page_url,
                        size,
                        sha256,
                    });
                }
                UpdateEvent::UpToDate(version) => {
                    self.update_busy = false;
                    self.update_status = format!("当前已是最新版本 v{version}");
                }
                UpdateEvent::Progress { got, total } => {
                    self.update_progress = Some((got, total));
                }
                UpdateEvent::Downloaded { path, version } => {
                    self.update_busy = false;
                    self.update_status = format!("v{version} 安装包已下载并通过签名校验，点击「一键升级」立即安装");
                    self.update_downloaded = Some((path, version));
                }
                UpdateEvent::Error(e) => {
                    self.update_busy = false;
                    self.update_status = e;
                }
            }
        }

        // 只有首次登录成功并完成配置后才启动自愈守护线程
        if self.cfg.school_onboarded && self.worker.is_none() {
            self.worker = Some(Worker::start(self.cfg.clone(), self.waker.clone()));
        }

        let events: Vec<_> = self.tray.iter().flat_map(Tray::events).collect();
        for ev in events {
            match ev {
                TrayEvent::Clicked => app.open_window(Window::MAIN, self.options()),
                TrayEvent::Menu(id) if id == "open" => {
                    app.open_window(Window::MAIN, self.options());
                }
                TrayEvent::Menu(id) if id == "reconnect" => {
                    if let Some(w) = &self.worker {
                        w.send(Cmd::Reconnect);
                    }
                }
                TrayEvent::Menu(id) if id == "check" => {
                    if let Some(w) = &self.worker {
                        w.send(Cmd::Check);
                    }
                }
                TrayEvent::Menu(id) if id == "restart" => {
                    self.restart(app);
                    return;
                }
                TrayEvent::Menu(id) if id == "quit" => {
                    self.tray.take();
                    app.quit();
                    return;
                }
                _ => {}
            }
        }

        if let Some(w) = &self.worker {
            self.cfg = w.current_config();
            let snap = w.snapshot();
            if snap.label != self.last_tray_label {
                self.last_tray_label = snap.label.clone();
                let (bitmap, tip, _) = tray_icon_for(&snap.label, self.school());
                if let Some(tray) = &self.tray {
                    tray.set_icon(&bitmap);
                    tray.set_tooltip(&format!("{tip} · {}", snap.last_check));
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        let snap = self.worker.as_ref().map(|w| w.snapshot()).unwrap_or_default();
        self.apply_appearance(ui);
        let s = self.school().clone();

        if !self.cfg.school_onboarded || self.school_picker_open {
            self.school_picker(ui);
            self.click_feedback_overlay(ui);
            return;
        }

        // 仅在窗口可见时按整秒请求重绘，驱动倒计时；隐藏到托盘后 CPUI 不再绘制，零额外开销
        let sub_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_millis())
            .unwrap_or(0);
        ui.request_repaint_after(Duration::from_millis((1000 - sub_ms).max(20) as u64));

        let p = Palette::of(&ui.theme());
        // 桌面端：左侧固定导航 + 右侧工作区；所有页面共享同一套 Studio × Fintech 外壳
        ui.row().w_fill().h_fill().gap(0).children(|ui| {
            self.sidebar(ui, &snap, &s, &p);
            ui.container(Style::column().w_fill().h_fill().bg(p.bg)).children(|ui| {
                match self.tab {
                    Tab::Overview => self.overview(ui, &snap),
                    Tab::Account => self.account(ui, &snap),
                    Tab::Devices => self.devices(ui, &snap),
                    Tab::Reports => self.reports(ui, &snap),
                    Tab::History => self.history(ui, &snap),
                    Tab::Settings => self.settings(ui),
                    Tab::Logs => self.logs(ui, &snap),
                    Tab::About => self.about(ui, &snap),
                }
            });
            self.click_feedback_overlay(ui);
        });

        if let Some(msg) = self.toast.take() {
            ui.alert(&msg).success();
        }
    }
}

impl GuardApp {
    /// 点击按钮后的非阻塞加载动画：浮在窗口右下角，不遮挡操作、不阻塞点击。
    /// 普通按钮动画持续 0.7 秒；网络/保存/更新等长动作持续 1.4 秒；
    /// 检查或下载更新期间持续显示，直到后台任务结束。
    fn click_feedback_overlay(&mut self, ui: &mut Ui<'_>) {
        if let Ok(g) = LAST_UI_CLICK.lock() {
            if let Some((at, label)) = g.as_ref() {
                if self.seen_click_at != Some(*at) {
                    self.seen_click_at = Some(*at);
                    self.click_started = Some(*at);
                    self.click_label = label.clone();
                }
            }
        }
        let now = Instant::now();
        let click_active = self
            .click_started
            .map(|t| {
                let ms = if is_long_ui_action(&self.click_label) { 1400 } else { 700 };
                now.duration_since(t) < Duration::from_millis(ms)
            })
            .unwrap_or(false);
        let updating = self.update_busy;
        if !click_active && !updating {
            return;
        }
        let label = if updating {
            if self.update_progress.is_some() {
                "正在下载更新…".to_string()
            } else {
                "正在检查更新…".to_string()
            }
        } else {
            format!("正在处理：{}…", self.click_label)
        };
        let p = Palette::of(&ui.theme());
        ui.container(
            Style::row()
                .absolute()
                .right(24.0)
                .bottom(22.0)
                .px(14)
                .py(10)
                .gap(9)
                .items_center()
                .rounded(14)
                .bg(p.card)
                .border(1, p.line2)
                .shadow(18, 6, p.shadow),
        )
        .text_color(p.action)
        .children(|ui| {
            ui.spinner().size(16.0);
            ui.text(label)
                .text_size(12.0)
                .font_semibold()
                .text_color(p.fg);
        });
        // 动画期间保持连续重绘；即使已到结束时间，也再画一帧让浮层自然消失
        ui.request_repaint();
    }

    fn sidebar(&mut self, ui: &mut Ui<'_>, snap: &Snapshot, s: &SchoolProfile, p: &Palette) {
        let probe_cd = fmt_countdown(snap.next_probe_at);
        let uptime = fmt_duration(snap.uptime_sec.saturating_add(snap.started_at.elapsed().as_secs()));
        ui.container(
            Style::column()
                .w(232.0)
                .h_fill()
                .px(14)
                .pt(20)
                .pb(16)
                .gap(0)
                .bg(p.side)
                .border(1, p.line),
        )
        .children(|ui| {
            // 品牌区
            ui.row().w_fill().px(6).gap(11).items_center().children(|ui| {
                ui.container(
                    Style::row()
                        .w(38.0)
                        .h(38.0)
                        .items_center()
                        .justify_center()
                        .rounded(12)
                        .bg(p.action)
                        .shadow(8, 2, p.shadow),
                )
                .children(|ui| {
                    ui.icon(IconName::ShieldCheck)
                        .size(20.0)
                        .text_color(p.on_action);
                });
                ui.column().gap(2).children(|ui| {
                    ui.text("CampusGuard").text_size(16.0).font_bold().text_color(p.fg);
                    ui.text(format_args!("v{} · DESKTOP", env!("CARGO_PKG_VERSION")))
                        .text_size(10.5)
                        .text_color(p.ter);
                });
            });

            // 当前学校卡片
            ui.container(
                Style::row()
                    .w_fill()
                    .mt(16)
                    .px(11)
                    .py(10)
                    .gap(10)
                    .items_center()
                    .rounded(14)
                    .bg(p.card)
                    .border(1, p.line)
                    .shadow(8, 2, p.shadow),
            )
            .children(|ui| {
                ui.container(
                    Style::row()
                        .w(34.0)
                        .h(34.0)
                        .items_center()
                        .justify_center()
                        .rounded(17)
                        .bg(Color::hex(0xFFFFFF))
                        .border(1, p.line),
                )
                .children(|ui| {
                    ui.image(&self.logo).size(27.0, 27.0);
                });
                ui.column().w_fill().gap(2).children(|ui| {
                    ui.text(&s.name)
                        .text_size(12.5)
                        .font_semibold()
                        .text_color(p.fg)
                        .truncate();
                    ui.text(format_args!("{} · 校园网守护", s.short))
                        .text_size(10.0)
                        .text_color(p.ter)
                        .truncate();
                });
            });

            ui.row().w_fill().px(10).mt(22).mb(8).children(|ui| {
                ui.text("工作台").text_size(10.5).font_semibold().text_color(p.ter);
            });

            let history_count = snap.history.len();
            let tabs: [(Tab, IconName, &str, Option<usize>); 8] = [
                (Tab::Overview, IconName::Home, "总览", None),
                (Tab::Account, IconName::User, "账号信息", None),
                (Tab::Devices, IconName::Monitor, "设备管理", None),
                (Tab::Reports, IconName::FileText, "守护报告", None),
                (Tab::History, IconName::History, "断线记录", Some(history_count)),
                (Tab::Settings, IconName::Settings, "自愈配置", None),
                (Tab::Logs, IconName::Terminal, "运行日志", None),
                (Tab::About, IconName::Info, "关于与更新", None),
            ];
            ui.column().w_fill().gap(3).children(|ui| {
                for (tab, icon, label, badge) in tabs {
                    let active = self.tab == tab;
                    if nav_item(ui, p, icon, label, active, badge) {
                        self.tab = tab;
                    }
                }
            });

            ui.spacer();

            // 底部常驻守护状态卡
            ui.container(
                Style::column()
                    .w_fill()
                    .px(14)
                    .py(13)
                    .gap(0)
                    .rounded(16)
                    .bg(p.console)
                    .border(1, p.line),
            )
            .children(|ui| {
                ui.row().items_center().gap(7).children(|ui| {
                    canvas_dot(ui, 7.0, p.green);
                    ui.text(if self.cfg.enabled {
                        "守护中 · 出口正常"
                    } else {
                        "守护已暂停"
                    })
                    .text_size(11.5)
                    .font_medium()
                    .text_color(p.console_sub);
                });
                ui.text(&probe_cd)
                    .text_size(18.0)
                    .font_bold()
                    .mono()
                    .text_color(p.console_fg)
                    .mt(8);
                ui.text(format_args!("下次网络探测 · 已守护 {uptime}"))
                    .text_size(10.0)
                    .text_color(Color::hex(0x8F9AA6))
                    .mt(4);
            });

            ui.column().w_fill().mt(10).gap(4).children(|ui| {
                if side_link(ui, p, IconName::ArrowLeftRight, "切换学校") {
                    self.open_school_picker();
                }
                if side_link(ui, p, IconName::EyeOff, "隐藏到托盘") {
                    ui.hide_window();
                }
            });
        });
    }

    /// 打开应用内选校页（不修改已保存的 school_onboarded，可随时返回）
    fn open_school_picker(&mut self) {
        if self.picker_return_cfg.is_none() && self.cfg.school_onboarded {
            self.picker_return_cfg = Some(self.cfg.clone());
        }
        self.school_picker_open = true;
        self.picker_mode = PickerMode::List;
        self.login_state = LoginState::Idle;
    }

    /// 从应用内选校页返回工作台；若中途改过学校/账号则还原打开前的配置
    fn close_school_picker(&mut self) {
        self.login_rx = None;
        if let Some(prev) = self.picker_return_cfg.take() {
            let mut cfg = prev;
            cfg.school_onboarded = true;
            let _ = cfg.save();
            self.cfg = cfg.clone();
            self.draft = cfg.clone();
            self.targets_text = cfg.check_targets.join("\n");
            self.refresh_school_brand();
            if let Some(w) = &self.worker {
                w.send(Cmd::UpdateConfig(cfg.clone()));
            } else {
                self.worker = Some(Worker::start(cfg, self.waker.clone()));
            }
            self.toast = Some("已取消切换，返回工作台".into());
        }
        self.school_picker_open = false;
        self.picker_mode = PickerMode::List;
        self.login_state = LoginState::Idle;
    }

    /// 启动选校 / 切换学校：支持内置学校、手动添加学校与复制 Agent 自动配置提示词
    fn school_picker(&mut self, ui: &mut Ui<'_>) {
        match self.picker_mode {
            PickerMode::List => self.picker_list(ui),
            PickerMode::Add => self.picker_add(ui),
            PickerMode::Prompt => self.picker_prompt(ui),
            PickerMode::Login => self.picker_login(ui),
        }
    }

    fn picker_list(&mut self, ui: &mut Ui<'_>) {
        let schools: Vec<SchoolProfile> = self.schools.clone();
        let logos: Vec<Bitmap> = schools
            .iter()
            .map(|s| self.school_logos.get(&s.id).cloned().unwrap_or_else(|| icons::logo_bitmap(s, 96)))
            .collect();
        let current_id = self.cfg.school_id.clone();
        let onboarded = self.cfg.school_onboarded;
        let mut selected: Option<String> = None;
        let mut deleted: Option<String> = None;
        let mut return_app = false;

        ui.scroll().w_fill().h_fill().px(28).py(22).children(|ui| {
            ui.row().w_fill().items_start().gap(10).children(|ui| {
                ui.column().gap(4).children(|ui| {
                    ui.text("欢迎使用 · CampusGuard").muted().text_sm();
                    ui.heading("选择你的学校");
                    ui.text("当前学校决定应用窗口、托盘与进程图标；不同高校的认证地址与规则不同，可手动新增学校或交给 Agent 自动适配。")
                        .muted()
                        .text_sm();
                });
                ui.spacer();
                if self.picker_return_cfg.is_some() && ui.button("返回工作台").ghost().clicked() {
                    return_app = true;
                }
            });

            for (s, logo) in schools.iter().zip(logos.iter()) {
                let is_active = s.id == current_id;
                ui.card().w_fill().mt(12).p(18).children(|ui| {
                    ui.row().w_fill().gap(16).items_center().children(|ui| {
                        ui.image(logo).size(76.0, 76.0);
                        ui.column().gap(4).children(|ui| {
                            ui.row().gap(8).items_center().children(|ui| {
                                ui.heading(&s.name);
                                ui.badge(if s.custom { "自定义" } else { "内置适配" })
                                    .when(!s.custom, |b| b.success());
                                if is_active && onboarded {
                                    ui.badge("当前使用").primary();
                                }
                            });
                            if !s.en.is_empty() {
                                ui.text(&s.en).muted().text_sm();
                            }
                            ui.text(format_args!(
                                "认证门户 {} · 标准色 #{:06X} / #{:06X} · 协议 {}",
                                s.portal_base, s.primary, s.accent, s.auth_mode
                            ))
                            .muted()
                            .text_sm();
                            if !s.logo_source.is_empty() {
                                ui.text(format_args!("校徽来源：{}", s.logo_source)).muted().text_sm();
                            }
                        });
                        ui.spacer();
                        if ui.button(if is_active && onboarded { "重新登录" } else { "选择并登录" })
                            .primary()
                            .clicked()
                        {
                            note_ui_click(if is_active && onboarded { "重新登录" } else { "选择并登录" });
                            selected = Some(s.id.clone());
                        }
                        if s.custom && ui.button("删除").ghost().small().danger().clicked() {
                            note_ui_click("删除学校");
                            deleted = Some(s.id.clone());
                        }
                    });
                });
            }

            ui.card().w_fill().mt(12).p(16).children(|ui| {
                ui.row().w_fill().items_center().gap(12).children(|ui| {
                    ui.column().gap(4).children(|ui| {
                        ui.text("新增学校 / Agent 自动适配").font_semibold();
                        ui.text("可手动填写门户参数与 SVG 校徽；也可复制下方提示词发给 AI Agent，自动抓包分析并生成学校档案。")
                            .muted()
                            .text_sm();
                    });
                    ui.spacer();
                    if ui.button("手动添加学校").clicked() {
                        note_ui_click("手动添加学校");
                        self.picker_mode = PickerMode::Add;
                    }
                    if ui.button("复制 Agent 提示词").primary().clicked() {
                        note_ui_click("复制提示词");
                        self.prompt_copied = icons::copy_to_clipboard(prompt::AGENT_SETUP_PROMPT);
                        self.picker_mode = PickerMode::Prompt;
                    }
                });
            });

            ui.spacer();
            ui.text("校徽版权归各高校所有，本应用仅做本地身份识别展示。").muted().text_sm();
        });

        if return_app {
            self.close_school_picker();
            return;
        }
        if let Some(id) = deleted {
            self.schools.retain(|s| s.id != id);
            self.school_logos.remove(&id);
            if let Err(e) = schools::save_custom(&self.schools) {
                self.toast = Some(format!("删除学校失败：{e}"));
            }
            if self.cfg.school_id == id {
                let mut cfg = self.cfg.clone();
                cfg.apply_school("hust", &self.schools);
                cfg.school_onboarded = false;
                let _ = cfg.save();
                self.cfg = cfg;
                self.refresh_school_brand();
            }
            self.toast = Some("已删除自定义学校".into());
        }
        if let Some(id) = selected {
            let switched = id != self.cfg.school_id;
            let mut cfg = self.cfg.clone();
            if switched {
                cfg.apply_school(&id, &self.schools);
                self.draft = cfg.clone();
                self.targets_text = cfg.check_targets.join("\n");
                cfg.school_onboarded = false;
                self.save_cfg(cfg.clone());
                self.refresh_school_brand();
                self.pending_restart = true;
            }
            self.login_portal = cfg.portal_base.clone();
            self.login_url = cfg.portal_url.clone();
            if switched {
                self.login_user = cfg.username.clone();
                self.login_pwd = cfg.password.clone();
            }
            self.login_state = LoginState::Idle;
            self.picker_mode = PickerMode::Login;
        }
    }

    fn picker_add(&mut self, ui: &mut Ui<'_>) {
        let mut save = false;
        let f = &mut self.school_form;
        ui.scroll().w_fill().h_fill().px(28).py(20).children(|ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.heading("手动添加学校");
                ui.spacer();
                if ui.button("返回列表").ghost().clicked() {
                    self.picker_mode = PickerMode::List;
                }
            });
            ui.text("填写学校门户信息；校徽支持 SVG 矢量图（推荐）或 PNG 路径，保存后会同步为应用与进程图标。")
                .muted()
                .text_sm()
                .mt(4);

            ui.card().w_fill().mt(10).p(16).children(|ui| {
                ui.text("基本信息").font_semibold();
                ui.row().w_fill().gap(10).mt(6).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("学校全称 *").muted().text_sm();
                        ui.text_input(&mut f.name).placeholder("例如：XX大学");
                    });
                    ui.column().w(160.0).children(|ui| {
                        ui.text("界面简称").muted().text_sm();
                        ui.text_input(&mut f.short).placeholder("例如：XX大");
                    });
                });
                ui.text("英文名（可选）").muted().text_sm().mt(8);
                ui.text_input(&mut f.en).placeholder("English name");
                ui.row().w_fill().gap(10).mt(8).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("主色 HEX").muted().text_sm();
                        ui.text_input(&mut f.primary).placeholder("0x004B84");
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("强调色 HEX").muted().text_sm();
                        ui.text_input(&mut f.accent).placeholder("0xD20B17");
                    });
                });
            });

            ui.card().w_fill().mt(10).p(16).children(|ui| {
                ui.text("认证与探测").font_semibold();
                ui.text("门户基础地址 *（含末尾 /）").muted().text_sm().mt(6);
                ui.text_input(&mut f.portal_base).placeholder("http://172.18.18.61:8080/eportal/");
                ui.text("完整认证链接（无 302 跳转时兜底）").muted().text_sm().mt(8);
                ui.text_input(&mut f.portal_url).mono();
                ui.text("外网探测目标（每行一个，仅 HTTP）").muted().text_sm().mt(8);
                ui.text_input(&mut f.check_targets).multiline(3).mono().max_rows(3);
                ui.text("在线判据（响应中包含的文本）").muted().text_sm().mt(8);
                ui.text_input(&mut f.online_marker);
                ui.text("自助服务地址（可选）").muted().text_sm().mt(8);
                ui.text_input(&mut f.self_service);
            });

            ui.card().w_fill().mt(10).p(16).children(|ui| {
                ui.text("校徽（SVG 矢量图推荐）").font_semibold();
                ui.text("本地 SVG / PNG 文件路径；留空则使用默认几何校徽").muted().text_sm().mt(6);
                ui.text_input(&mut f.logo_path).placeholder("例如：assets/my_university_logo.svg");
                ui.text("校徽来源 URL（例如 urongda 学校页）").muted().text_sm().mt(8);
                ui.text_input(&mut f.logo_source).placeholder("https://www.urongda.com/logos/...");
            });

            ui.row().w_fill().gap(8).mt(12).children(|ui| {
                if ui.button("保存并启用该学校").primary().clicked() {
                    note_ui_click("保存学校");
                    save = true;
                }
                if ui.button("复制 Agent 提示词").clicked() {
                    note_ui_click("复制提示词");
                    self.prompt_copied = icons::copy_to_clipboard(prompt::AGENT_SETUP_PROMPT);
                    self.toast = Some("Agent 自动配置提示词已复制".into());
                }
                if ui.button("取消").ghost().clicked() {
                    self.picker_mode = PickerMode::List;
                }
            });
        });

        if save {
            let f = &self.school_form;
            let name = f.name.trim();
            let portal_base = f.portal_base.trim();
            if name.is_empty() || portal_base.is_empty() {
                self.toast = Some("请至少填写学校全称与门户基础地址".into());
                return;
            }
            let id = format!("custom_{}", std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() % 100000)
                .unwrap_or(0));
            let mut portal_base = portal_base.to_string();
            if !portal_base.ends_with('/') {
                portal_base.push('/');
            }
            let targets: Vec<String> = f.check_targets
                .lines()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect();
            let profile = SchoolProfile {
                id: id.clone(),
                name: name.to_string(),
                short: if f.short.trim().is_empty() { name.to_string() } else { f.short.trim().to_string() },
                en: f.en.trim().to_string(),
                primary: parse_hex_color(&f.primary, 0x004B84),
                accent: parse_hex_color(&f.accent, 0xD20B17),
                portal_base,
                portal_url: f.portal_url.trim().to_string(),
                self_service: f.self_service.trim().to_string(),
                check_targets: if targets.is_empty() { vec!["http://www.msftconnecttest.com/connecttest.txt".into()] } else { targets },
                online_marker: f.online_marker.trim().to_string(),
                logo_source: f.logo_source.trim().to_string(),
                logo_path: if f.logo_path.trim().is_empty() { None } else { Some(f.logo_path.trim().to_string()) },
                auth_mode: "eportal".into(),
                device_api: None,
                custom: true,
            };
            let bitmap = icons::logo_bitmap(&profile, 96);
            self.schools.push(profile);
            self.school_logos.insert(id.clone(), bitmap);
            if let Err(e) = schools::save_custom(&self.schools) {
                self.toast = Some(format!("学校档案保存失败：{e}"));
                return;
            }
            let mut cfg = self.cfg.clone();
            cfg.apply_school(&id, &self.schools);
            self.draft = cfg.clone();
            self.targets_text = cfg.check_targets.join("\n");
            self.save_cfg(cfg.clone());
            self.refresh_school_brand();
            self.login_portal = cfg.portal_base.clone();
            self.login_url = cfg.portal_url.clone();
            self.login_state = LoginState::Idle;
            self.school_form = SchoolForm::blank();
            self.picker_mode = PickerMode::Login;
        }
    }

    fn picker_prompt(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().h_fill().px(28).py(20).gap(10).children(|ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.heading("Agent 自动配置提示词");
                ui.spacer();
                if ui.button("复制提示词").primary().clicked() {
                    note_ui_click("复制提示词");
                    self.prompt_copied = icons::copy_to_clipboard(prompt::AGENT_SETUP_PROMPT);
                    self.toast = Some(if self.prompt_copied {
                        "已复制到剪贴板，可直接粘贴给 AI Agent".into()
                    } else {
                        "剪贴板不可用，请从 dist/AGENT_SETUP_PROMPT.txt 复制".into()
                    });
                }
                if ui.button("返回列表").ghost().clicked() {
                    self.picker_mode = PickerMode::List;
                }
            });
            ui.text("不同高校的认证地址、加密算法与会话接口不同。把这段提示词发给 AI Agent，并补上你的学校名称与认证入口，Agent 会自动抓包分析、生成学校档案并验证自愈流程。")
                .muted()
                .text_sm();
            ui.scroll().w_fill().h_fill().p(14).bg(Color::hex(0x0F172A)).rounded_md().children(|ui| {
                ui.text(prompt::AGENT_SETUP_PROMPT)
                    .mono()
                    .text_sm()
                    .text_color(Color::hex(0xCBD5E1));
            });
        });
    }

    /// 首次使用（或切换学校/重新登录）：填写门户与账号并真实登录验证，
    /// 成功后一次性持久化到自愈配置，后续启动无需重复登录。
    fn picker_login(&mut self, ui: &mut Ui<'_>) {
        let school = self.school().clone();
        let logo = self
            .school_logos
            .get(&school.id)
            .cloned()
            .unwrap_or_else(|| icons::logo_bitmap(&school, 96));
        let mut portal = self.login_portal.clone();
        let mut url = self.login_url.clone();
        let mut user = self.login_user.clone();
        let mut pwd = self.login_pwd.clone();
        let mut show = self.login_show_pwd;
        let state = self.login_state.clone();
        let checking = matches!(state, LoginState::Checking);
        let mut submit = false;
        let mut offline_enter = false;
        let mut back = false;
        let mut exit_picker = false;

        ui.scroll().w_fill().h_fill().px(28).py(20).children(|ui| {
            ui.row().w_fill().items_center().gap(12).children(|ui| {
                ui.image(&logo).size(52.0, 52.0);
                ui.column().gap(4).children(|ui| {
                    ui.text("首次登录 · 自动持久化").muted().text_sm();
                    ui.heading(format!("登录 {}", school.name));
                });
                ui.spacer();
                if ui.button("返回选校").ghost().clicked() {
                    back = true;
                }
                if self.picker_return_cfg.is_some() && ui.button("返回工作台").ghost().clicked() {
                    exit_picker = true;
                }
            });
            ui.text("填写校园网认证门户与账号密码，点击登录验证；成功后配置自动保存到自愈配置（config.json），以后启动直接进入守护，无需反复登录。")
                .muted()
                .text_sm()
                .mt(8);

            ui.card().w_fill().mt(12).p(16).children(|ui| {
                ui.text("门户地址与账号").font_semibold();
                ui.text("认证门户基础地址 *").muted().text_sm().mt(6);
                ui.text_input(&mut portal).placeholder("http://172.18.18.61:8080/eportal/").mono();
                ui.text("完整认证链接（无自动跳转时填写）").muted().text_sm().mt(8);
                ui.text_input(&mut url).mono();
                ui.row().w_fill().gap(10).mt(8).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("用户名 *").muted().text_sm();
                        ui.text_input(&mut user).placeholder("校园网账号");
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("密码 *").muted().text_sm();
                        let mut field = ui.text_input(&mut pwd).placeholder("校园网密码");
                        if !show {
                            field = field.password();
                        }
                        let _ = field;
                    });
                });
                if ui.button(if show { "隐藏密码" } else { "显示密码" }).ghost().small().clicked() {
                    note_ui_click("切换密码显示");
                    show = !show;
                }
            });

            match &state {
                LoginState::Checking => {
                    ui.card().w_fill().mt(10).p(12).children(|ui| {
                        ui.text("正在连接校园网门户验证账号，请稍候…").font_semibold();
                    });
                }
                LoginState::Failed(err) => {
                    ui.card().w_fill().mt(10).p(12).children(|ui| {
                        ui.text(format!("登录失败：{err}"))
                            .text_color(Color::hex(0xDC2626))
                            .text_sm();
                        let offline = err.contains("无法连接")
                            || err.contains("超时")
                            || err.contains("链路")
                            || err.contains("不可达");
                        if offline {
                            ui.text("当前不在校园网内，仍可先保存配置；连上校园网后会自动登录自愈。")
                                .muted()
                                .text_sm()
                                .mt(4);
                            if ui.button("离线暂存配置并进入").ghost().small().mt(6).clicked() {
                                note_ui_click("离线暂存配置");
                                offline_enter = true;
                            }
                        }
                    });
                }
                LoginState::Idle => {}
            }

            ui.row().w_fill().gap(10).mt(12).children(|ui| {
                if ui.button("登录并进入守护").primary().disabled(checking).clicked() {
                    note_ui_click("登录验证");
                    submit = true;
                }
                if ui.button("复制 Agent 提示词").clicked() {
                    note_ui_click("复制提示词");
                    self.prompt_copied = icons::copy_to_clipboard(prompt::AGENT_SETUP_PROMPT);
                    self.toast = Some("Agent 自动配置提示词已复制".into());
                }
            });
        });

        self.login_portal = portal;
        self.login_url = url;
        self.login_user = user;
        self.login_pwd = pwd;
        self.login_show_pwd = show;
        if back {
            self.login_state = LoginState::Idle;
            self.picker_mode = PickerMode::List;
            return;
        }
        if exit_picker {
            self.close_school_picker();
            return;
        }
        if offline_enter {
            let mut cfg = self.cfg.clone();
            cfg.portal_base = self.login_portal.clone();
            cfg.portal_url = self.login_url.clone();
            cfg.username = self.login_user.clone();
            cfg.password = self.login_pwd.clone();
            cfg.school_onboarded = true;
            self.school_picker_open = false;
            self.picker_return_cfg = None;
            self.save_cfg(cfg);
            let expect = format!("campus_guard_{}.exe", schools::safe_id(&self.cfg.school_id));
            self.pending_restart = std::env::current_exe()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                != Some(expect);
            if !self.pending_restart {
                if self.worker.is_none() {
                    self.worker = Some(Worker::start(self.cfg.clone(), self.waker.clone()));
                }
                if let Some(w) = &self.worker {
                    w.send(Cmd::Check);
                    w.send(Cmd::RefreshAccount);
                }
            }
            return;
        }
        if submit {
            if self.login_portal.trim().is_empty()
                || self.login_user.trim().is_empty()
                || self.login_pwd.is_empty()
            {
                self.login_state = LoginState::Failed("请填写认证门户地址、用户名和密码".into());
                return;
            }
            let mut cfg = self.cfg.clone();
            cfg.portal_base = self.login_portal.trim().to_string();
            if !cfg.portal_base.ends_with('/') {
                cfg.portal_base.push('/');
            }
            cfg.portal_url = self.login_url.trim().to_string();
            cfg.username = self.login_user.trim().to_string();
            cfg.password = self.login_pwd.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let waker = self.waker.clone();
            self.login_rx = Some(rx);
            self.login_state = LoginState::Checking;
            std::thread::spawn(move || {
                let (status, qs, detail) = net::probe(&cfg);
                let result = match status {
                    NetStatus::LinkDown => Err(format!("无法连接校园网门户（{detail}）")),
                    // 网络已经认证在线时，网关不会再下发 queryString 重定向；
                    // 此时无需强行再登录，直接保存配置进入守护即可，后续离线时自愈会重新获取参数认证。
                    NetStatus::Online => Ok("当前网络已认证在线，已保存配置".to_string()),
                    _ => net::login(&cfg, &qs),
                };
                let _ = tx.send(result);
                if let Some(w) = waker.lock().unwrap().as_ref() {
                    w.wake();
                }
            });
        }
    }

    fn overview(&mut self, ui: &mut Ui<'_>, snap: &Snapshot) {
        let t = ui.theme();
        let p = Palette::of(&t);
        let s = self.school().clone();
        let (_, _, kind) = tray_icon_for(&snap.label, &s);
        let online = kind == 1;
        let warn = kind == 3;
        let probe_cd = fmt_countdown(snap.next_probe_at);
        let keepalive_cd = fmt_countdown(snap.next_keepalive_at);
        let probe_mode = probe_mode_label(snap.probe_mode, snap.failures);
        let keepalive_desc = keepalive_label(&self.cfg, snap);
        let uptime = fmt_duration(snap.uptime_sec.saturating_add(snap.started_at.elapsed().as_secs()));
        let (evicted_n, expired_n, link_n) = snap.history.iter().fold((0, 0, 0), |mut acc, e| {
            match e.cause {
                Cause::Evicted => acc.0 += 1,
                Cause::SessionExpired => acc.1 += 1,
                Cause::LinkDown => acc.2 += 1,
            }
            acc
        });
        let wifi_label = snap
            .wifi_connected_ssid
            .as_deref()
            .map(|ssid| {
                if ssid.starts_with('（') {
                    format!("已连接{ssid}")
                } else {
                    format!("已连接 {ssid}")
                }
            })
            .unwrap_or_else(|| {
                if snap.wifi_radio_on { "未连接".into() } else { "无线开关已关闭".into() }
            });
        let ethernet_label = if snap.ethernet_connected {
            format!(
                "已连接 · {}",
                snap.ethernet_name.as_deref().unwrap_or("以太网")
            )
        } else {
            "未连接".to_string()
        };
        let net_label = if snap.ethernet_connected {
            if snap.wifi_connected_ssid.is_some() {
                format!("{ethernet_label} · Wi-Fi {wifi_label}")
            } else {
                format!("{ethernet_label}（主链路）")
            }
        } else {
            format!("Wi-Fi {wifi_label}")
        };
        let target_label = if self.cfg.wifi_ssid.trim().is_empty() {
            "自动识别".to_string()
        } else {
            self.cfg.wifi_ssid.clone()
        };
        let status_short = if online {
            "在线".to_string()
        } else if warn {
            "确认中".to_string()
        } else if snap.label.is_empty() {
            "离线".to_string()
        } else {
            snap.label.clone()
        };
        let (status_fg, status_bg, status_dot) = if online {
            (p.green, p.green_soft, p.green)
        } else if warn {
            (t.warning, t.warning.alpha(0.14), t.warning)
        } else {
            (t.danger, t.danger.alpha(0.12), t.danger)
        };
        let (eyebrow, hero_title) = if online {
            ("网络在线 · 可以放心做事", "出口正常，正在安静守护。")
        } else if warn {
            ("状态确认中 · 守护不中断", "正在确认当前网络状态。")
        } else {
            ("网络离线 · 自动自愈中", "网络暂不可用，正在自愈。")
        };
        let hero_detail = if self.cfg.debug_mode {
            snap.detail.clone()
        } else {
            match snap.status {
                NetStatus::Online => String::new(),
                NetStatus::Portal => "检测到校园网认证页面，正在等待完成认证".into(),
                NetStatus::LinkDown => diagnostics::public_detail(&snap.detail, false),
            }
        };
        let hero_desc = if hero_detail.is_empty() {
            if self.cfg.debug_mode {
                format!("上次探测耗时 {} ms · 自动探测与自愈保持开启", snap.last_probe_ms)
            } else {
                "自动探测与自愈保持开启".into()
            }
        } else if self.cfg.debug_mode {
            format!("{} · 上次探测耗时 {} ms", hero_detail, snap.last_probe_ms)
        } else {
            hero_detail
        };
        let probe_tag = format!("本轮 {}s", snap.probe_total_sec);
        let probe_sub = format!(
            "上次探测耗时 {} ms · 外网探针只读数百字节，命中即断开",
            snap.last_probe_ms
        );
        let keepalive_sub = format!(
            "保活周期 {}s · 累计保活 {} 次",
            self.cfg.keepalive_interval_sec, snap.keepalives
        );
        let auth_sub = format!(
            "近 5 分钟认证 {}/{} 次 · 最小间隔 {}s · 随机抖动{}",
            snap.auth_window_count,
            self.cfg.auth_window_max,
            self.cfg.auth_cooldown_sec,
            if self.cfg.jitter { "开" } else { "关" },
        );
        let auth_title = if snap.auth_blocked_reason.is_empty() {
            "防封策略生效中 · 未触发限流"
        } else {
            &snap.auth_blocked_reason
        };
        let auth_cd = fmt_countdown(snap.auth_cooldown_at);
        let last_check = if snap.last_check.is_empty() { "-" } else { &snap.last_check };
        let last_auth = if snap.last_auth.is_empty() { "-" } else { &snap.last_auth };

        // 顶部页面标题 + 主操作：固定在内容区顶部，下方内容独立滚动
        ui.container(Style::row().w_fill().px(28).pt(22).gap(12).items_center()).children(|ui| {
            ui.column().gap(0).children(|ui| {
                ui.text("总览").text_size(26.0).font_bold().text_color(p.fg);
                ui.row().items_center().gap(6).mt(5).children(|ui| {
                    ui.text(&s.name).text_size(12.0).text_color(p.muted);
                    ui.text("·").text_size(12.0).text_color(p.ter);
                    ui.text(format_args!("上次探测 {last_check}"))
                        .text_size(12.0)
                        .text_color(p.muted);
                    ui.text("·").text_size(12.0).text_color(p.ter);
                    ui.text(format_args!("上次认证 {last_auth}"))
                        .text_size(12.0)
                        .text_color(p.muted);
                });
            });
            ui.spacer();
            status_pill(ui, status_fg, status_bg, status_dot, &status_short);
            if action_button(ui, &p, "立即检测", Some(IconName::Refresh), false) {
                if let Some(w) = &self.worker {
                    w.send(Cmd::Check);
                }
            }
            if action_button(ui, &p, "立即重连", Some(IconName::Zap), true) {
                if let Some(w) = &self.worker {
                    w.send(Cmd::Reconnect);
                }
            }
        });

        ui.scroll().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            // 第一行：Hero 状态卡 + 当前校园网身份卡
            ui.grid_cols(2)
                .w_fill()
                .col_weights(&[1.62, 1.0])
                .gap(16)
                .children(|ui| {
                    let hero_style = Style::column()
                        .w_fill()
                        .h_fill()
                        .min_h(222.0)
                        .px(24)
                        .py(22)
                        .gap(0)
                        .justify_between()
                        .rounded(20)
                        .border(1, p.line)
                        .bg_gradient(Gradient::linear(135.0, p.hero_a, p.hero_b))
                        .overflow_hidden()
                        .shadow(16, 4, p.shadow);
                    ui.container(hero_style).children(|ui| {
                        ui.row().w_fill().items_start().gap(12).children(|ui| {
                            ui.column().w_fill().gap(0).children(|ui| {
                                ui.row().items_center().gap(7).children(|ui| {
                                    canvas_dot(ui, 7.0, status_dot);
                                    ui.text(eyebrow)
                                        .text_size(11.5)
                                        .font_semibold()
                                        .text_color(p.accent);
                                });
                                ui.text(hero_title)
                                    .text_size(25.0)
                                    .font_bold()
                                    .text_color(p.fg)
                                    .mt(10);
                                ui.text(&hero_desc)
                                    .text_size(12.5)
                                    .text_color(p.muted)
                                    .mt(7);
                            });
                            ui.container(
                                Style::row()
                                    .w(64.0)
                                    .h(64.0)
                                    .items_center()
                                    .justify_center()
                                    .rounded(18)
                                    .bg(p.card)
                                    .border(1, p.line)
                                    .shadow(12, 3, p.shadow),
                            )
                            .children(|ui| {
                                ui.icon(IconName::Wifi).size(30.0).text_color(p.accent);
                            });
                        });
                        ui.row().w_fill().items_center().gap(18).mt(16).children(|ui| {
                            ui.column().w_fill().gap(3).children(|ui| {
                                ui.text("当前网络").text_size(10.5).text_color(p.ter);
                                ui.row().w_fill().items_center().gap(6).children(|ui| {
                                    ui.icon(if snap.ethernet_connected {
                                        IconName::Monitor
                                    } else {
                                        IconName::Wifi
                                    })
                                    .size(14.0)
                                    .text_color(p.accent);
                                    ui.text(format_args!("{net_label} · 目标 {target_label}"))
                                        .text_size(12.5)
                                        .font_semibold()
                                        .text_color(p.fg)
                                        .truncate();
                                });
                            });
                            ui.column().gap(3).children(|ui| {
                                ui.text("下次自动探测").text_size(10.5).text_color(p.ter);
                                ui.text(&probe_cd)
                                    .text_size(12.5)
                                    .font_semibold()
                                    .mono()
                                    .text_color(p.fg);
                            });
                            ui.column().gap(3).children(|ui| {
                                ui.text("Wi-Fi 自愈").text_size(10.5).text_color(p.ter);
                                ui.text(if self.cfg.wifi_reconnect { "已启用" } else { "已关闭" })
                                    .text_size(12.5)
                                    .font_semibold()
                                    .text_color(if self.cfg.wifi_reconnect { p.green } else { p.muted });
                            });
                        });
                    });

                    let identity_style = Style::column()
                        .w_fill()
                        .h_fill()
                        .min_h(222.0)
                        .px(20)
                        .py(18)
                        .gap(0)
                        .rounded(20)
                        .bg(p.card)
                        .border(1, p.line)
                        .shadow(14, 3, p.shadow);
                    ui.container(identity_style).children(|ui| {
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            ui.container(
                                Style::row()
                                    .w(48.0)
                                    .h(48.0)
                                    .items_center()
                                    .justify_center()
                                    .rounded(15)
                                    .bg(Color::hex(0xFFFFFF))
                                    .border(1, p.line)
                                    .shadow(10, 2, p.shadow),
                            )
                            .children(|ui| {
                                ui.image(&self.logo).size(38.0, 38.0);
                            });
                            ui.column().w_fill().gap(3).children(|ui| {
                                ui.text("当前校园网").text_size(15.5).font_bold().text_color(p.fg);
                                ui.text(format_args!("在线设备 {} 台", snap.devices.devices.len()))
                                .text_size(11.0)
                                .text_color(p.muted)
                                .truncate();
                            });
                            ui.container(
                                Style::row()
                                    .px(8)
                                    .py(4)
                                    .rounded(7)
                                    .bg(p.accent_soft),
                            )
                            .children(|ui| {
                                ui.text(if self.cfg.enabled { "守护中" } else { "已关闭" })
                                    .text_size(10.5)
                                    .font_semibold()
                                    .text_color(p.accent);
                            });
                        });
                        ui.column().w_fill().mt(10).gap(0).children(|ui| {
                            ui.container(Style::row().w_fill().justify_between().items_center().py(9))
                                .children(|ui| {
                                    ui.text("有线网络（以太网）").text_size(12.0).text_color(p.muted);
                                    ui.text(&ethernet_label)
                                        .text_size(12.0)
                                        .font_semibold()
                                        .text_color(if snap.ethernet_connected { p.fg } else { p.muted });
                                });
                            ui.separator();
                            ui.container(Style::row().w_fill().justify_between().items_center().py(9))
                                .children(|ui| {
                                    ui.text("Wi-Fi 状态").text_size(12.0).text_color(p.muted);
                                    ui.text(&wifi_label)
                                        .text_size(12.0)
                                        .font_semibold()
                                        .text_color(if snap.wifi_connected_ssid.is_some() {
                                            p.fg
                                        } else {
                                            p.muted
                                        });
                                });
                            ui.separator();
                            ui.container(Style::row().w_fill().justify_between().items_center().py(9))
                                .children(|ui| {
                                    ui.text("目标网络").text_size(12.0).text_color(p.muted);
                                    ui.text(&target_label)
                                        .text_size(12.0)
                                        .font_semibold()
                                        .text_color(p.fg);
                                });
                            ui.separator();
                            ui.container(Style::row().w_fill().justify_between().items_center().py(9))
                                .children(|ui| {
                                    ui.text("Wi-Fi 自愈").text_size(12.0).text_color(p.muted);
                                    ui.row().items_center().gap(5).children(|ui| {
                                        if self.cfg.wifi_reconnect {
                                            ui.icon(IconName::Check)
                                                .size(13.0)
                                                .text_color(p.accent);
                                        }
                                        ui.text(if self.cfg.wifi_reconnect { "已启用" } else { "已关闭" })
                                            .text_size(12.0)
                                            .font_semibold()
                                            .text_color(p.fg);
                                    });
                                });
                            ui.separator();
                            ui.container(Style::row().w_fill().justify_between().items_center().py(7))
                                .children(|ui| {
                                    ui.text("账号与设备").text_size(12.0).text_color(p.muted);
                                    ui.row().items_center().gap(6).children(|ui| {
                                        if ui.button("查看账号").link().small().clicked() {
                                            self.tab = Tab::Account;
                                        }
                                        if ui.button("自助服务").link().small().clicked() {
                                            self.tab = Tab::Devices;
                                        }
                                    });
                                });
                        });
                    });
                });

            // 连接医生（Epic B3）：链路 / 认证 / 仲裁三层定位 + 下一步 + 一键修复
            {
                let d = &snap.diagnosis;
                let layer_label = match d.layer {
                    campus_core::connection::Layer::Link => "链路层",
                    campus_core::connection::Layer::Network => "网络层",
                    campus_core::connection::Layer::Portal => "门户层",
                    campus_core::connection::Layer::Auth => "认证层",
                    campus_core::connection::Layer::Arbitration => "多设备仲裁",
                };
                let (doctor_color, doctor_soft) = if d.state.is_online() {
                    (p.green, p.green_soft)
                } else if d.requires_user {
                    (t.danger, t.danger.alpha(0.12))
                } else {
                    (t.warning, t.warning.alpha(0.14))
                };
                let layer_states = [
                    (campus_core::connection::Layer::Link, "链路", matches!(d.layer, campus_core::connection::Layer::Link)),
                    (campus_core::connection::Layer::Auth, "认证", matches!(d.layer, campus_core::connection::Layer::Auth)),
                    (campus_core::connection::Layer::Arbitration, "仲裁", matches!(d.layer, campus_core::connection::Layer::Arbitration)),
                ];
                ui.container(studio_card_style(&p).w_fill().mt(16).gap(0)).children(|ui| {
                    ui.row().w_fill().items_center().gap(10).children(|ui| {
                        ui.container(Style::row().w(34.0).h(34.0).items_center().justify_center().rounded(10).bg(doctor_soft))
                            .children(|ui| {
                                ui.icon(IconName::ShieldCheck).size(17.0).text_color(doctor_color);
                            });
                        ui.column().gap(2).children(|ui| {
                            ui.row().items_center().gap(8).children(|ui| {
                                ui.text("连接医生").text_size(14.0).font_bold().text_color(p.fg);
                                ui.container(Style::row().px(8).py(2).rounded(999).bg(doctor_soft)).children(|ui| {
                                    ui.text(format_args!("{layer_label} · {}", d.state.code()))
                                        .text_size(10.0)
                                        .font_semibold()
                                        .text_color(doctor_color);
                                });
                            });
                            ui.text(&d.summary).text_size(12.0).text_color(p.muted);
                        });
                        ui.spacer();
                        ui.row().items_center().gap(6).children(|ui| {
                            for (layer, name, active) in layer_states {
                                let _ = layer;
                                let label = if active { format!("● {name}") } else { name.to_string() };
                                chip(ui, &p, &label);
                            }
                        });
                        if d.state.is_online() {
                            if action_button(ui, &p, "重新检测", Some(IconName::Refresh), false) {
                                if let Some(w) = &self.worker { w.send(Cmd::Check); }
                            }
                        } else if d.next_action != campus_core::connection::NextAction::FixCredentials
                            && d.next_action != campus_core::connection::NextAction::WaitPeer
                        {
                            if action_button(ui, &p, "一键修复", Some(IconName::Zap), true) {
                                if let Some(w) = &self.worker { w.send(Cmd::DoctorFix); }
                            }
                        } else if d.next_action == campus_core::connection::NextAction::FixCredentials {
                            if action_button(ui, &p, "去检查账号", Some(IconName::User), false) {
                                self.tab = Tab::Settings;
                            }
                        }
                        if snap.paused {
                            if action_button(ui, &p, "恢复自动守护", Some(IconName::Refresh), false) {
                                if let Some(w) = &self.worker { w.send(Cmd::PauseAuto(0)); }
                            }
                        } else {
                            if action_button(ui, &p, "暂停 1 小时", Some(IconName::Clock), false) {
                                if let Some(w) = &self.worker { w.send(Cmd::PauseAuto(3600)); }
                            }
                            if action_button(ui, &p, "到明天", Some(IconName::Clock), false) {
                                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                                let local = now + 8 * 3600;
                                let target = local - local % 86400 + 86400 + 7 * 3600 - 8 * 3600;
                                let secs = target.saturating_sub(now).max(60);
                                if let Some(w) = &self.worker { w.send(Cmd::PauseAuto(secs)); }
                            }
                        }
                    });
                });
            }

            // 第二行：Fintech 六项 KPI
            ui.grid_cols(6).w_fill().gap(12).mt(16).children(|ui| {
                kpi_card(
                    ui,
                    &p,
                    "累计探测",
                    &snap.checks.to_string(),
                    None,
                    "探针稳定运行",
                    IconName::Globe,
                    snap.checks > 0,
                );
                kpi_card(
                    ui,
                    &p,
                    "自愈次数",
                    &snap.heals.to_string(),
                    None,
                    "累计自动恢复",
                    IconName::Zap,
                    false,
                );
                kpi_card(
                    ui,
                    &p,
                    "连续失败",
                    &snap.failures.to_string(),
                    None,
                    if snap.failures == 0 { "当前无异常" } else { "正在自动恢复" },
                    IconName::ShieldCheck,
                    snap.failures == 0,
                );
                kpi_card(
                    ui,
                    &p,
                    "保活次数",
                    &snap.keepalives.to_string(),
                    None,
                    "会话持续有效",
                    IconName::Refresh,
                    false,
                );
                kpi_card(
                    ui,
                    &p,
                    "在线探测",
                    &self.cfg.idle_interval_sec.to_string(),
                    Some("秒"),
                    "在线探测间隔",
                    IconName::Timer,
                    false,
                );
                kpi_card(
                    ui,
                    &p,
                    "离线重试",
                    &self.cfg.offline_interval_sec.to_string(),
                    Some("秒"),
                    "指数退避保护",
                    IconName::Timer,
                    false,
                );
            });

            // 第三行：守护任务倒计时 + 运行记录
            ui.grid_cols(2)
                .w_fill()
                .col_weights(&[1.68, 1.0])
                .gap(16)
                .mt(16)
                .children(|ui| {
                    ui.container(studio_card_style(&p).h_fill().gap(0)).children(|ui| {
                        ui.row().w_fill().items_center().gap(8).children(|ui| {
                            ui.icon(IconName::Clock).size(16.0).text_color(p.accent);
                            ui.text("守护任务 · 实时倒计时")
                                .text_size(14.0)
                                .font_bold()
                                .text_color(p.fg);
                            ui.spacer();
                            ui.text("已守护").text_size(11.0).text_color(p.ter);
                            ui.text(&uptime)
                                .text_size(11.0)
                                .font_semibold()
                                .mono()
                                .text_color(p.fg);
                        });
                        task_row(
                            ui,
                            &p,
                            "下次网络探测",
                            &probe_cd,
                            &probe_mode,
                            Some(probe_tag.as_str()),
                            &probe_sub,
                            progress_fraction(snap.next_probe_at, snap.probe_total_sec),
                            false,
                        );
                        ui.separator();
                        task_row(
                            ui,
                            &p,
                            "下次会话保活",
                            &keepalive_cd,
                            &keepalive_desc,
                            None,
                            &keepalive_sub,
                            progress_fraction(snap.next_keepalive_at, snap.keepalive_total_sec),
                            false,
                        );
                        ui.separator();
                        task_row(
                            ui,
                            &p,
                            "认证冷却",
                            &auth_cd,
                            auth_title,
                            None,
                            &auth_sub,
                            Some(1.0),
                            true,
                        );
                    });

                    ui.container(studio_card_style(&p).h_fill().gap(0)).children(|ui| {
                        ui.row().w_fill().items_center().gap(8).children(|ui| {
                            ui.icon(IconName::History).size(16.0).text_color(p.accent);
                            ui.text("运行记录")
                                .text_size(14.0)
                                .font_bold()
                                .text_color(p.fg);
                            ui.spacer();
                            ui.text("最近事件").text_size(11.0).text_color(p.ter);
                        });
                        ui.grid_cols(2).w_fill().gap(10).mt(12).children(|ui| {
                            record_tile(ui, &p, "累计断线", snap.history.len());
                            record_tile(ui, &p, "被挤掉", evicted_n);
                            record_tile(ui, &p, "自动失活", expired_n);
                            record_tile(ui, &p, "链路中断", link_n);
                        });
                        ui.container(Style::row().w_fill().justify_between().items_center().mt(12))
                            .children(|ui| {
                                ui.row().items_center().gap(6).children(|ui| {
                                    ui.icon(IconName::Clock).size(13.0).text_color(p.accent);
                                    ui.text("上次认证").text_size(11.0).text_color(p.muted);
                                });
                                ui.text(last_auth)
                                    .text_size(11.0)
                                    .font_semibold()
                                    .mono()
                                    .text_color(p.fg);
                            });
                        ui.container(Style::row().w_fill().justify_between().items_center().mt(6))
                            .children(|ui| {
                                ui.row().items_center().gap(6).children(|ui| {
                                    ui.icon(IconName::Clock).size(13.0).text_color(p.accent);
                                    ui.text("上次探测").text_size(11.0).text_color(p.muted);
                                });
                                ui.text(last_check)
                                    .text_size(11.0)
                                    .font_semibold()
                                    .mono()
                                    .text_color(p.fg);
                            });
                    });
                });

            // 底部：低资源策略说明条
            ui.container(
                Style::row()
                    .w_fill()
                    .mt(16)
                    .px(18)
                    .py(13)
                    .gap(12)
                    .items_center()
                    .rounded(16)
                    .bg(p.card)
                    .border(1, p.line)
                    .shadow(10, 2, p.shadow),
            )
            .children(|ui| {
                ui.container(
                    Style::row()
                        .w(30.0)
                        .h(30.0)
                        .items_center()
                        .justify_center()
                        .rounded(9)
                        .bg(p.accent_soft),
                )
                .children(|ui| {
                    ui.icon(IconName::Cpu).size(16.0).text_color(p.accent);
                });
                ui.column().w_fill().gap(2).children(|ui| {
                    ui.text("低资源策略").text_size(12.0).font_bold().text_color(p.fg);
                    ui.text("无 WebView / 无浏览器内核，运行负载更低；隐藏到托盘后零重绘。")
                        .text_size(10.5)
                        .text_color(p.muted)
                        .truncate();
                });
                ui.row().gap(7).items_center().children(|ui| {
                    chip(ui, &p, "无 WebView");
                    chip(ui, &p, "只读探针");
                    chip(ui, &p, "指数退避");
                    chip(ui, &p, "托盘零重绘");
                });
            });
        });
    }

    fn account(&mut self, ui: &mut Ui<'_>, snap: &Snapshot) {
        let p = Palette::of(&ui.theme());
        page_heading(ui, &p, "账号信息", "当前认证账号、套餐与会话标识");
        ui.scroll().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            let mut refresh = false;
            ui.row().w_fill().items_center().gap(8).mb(10).children(|ui| {
                section_heading(ui, &p, "当前认证账号", "门户返回的账号元信息");
                ui.spacer();
                ui.text(format_args!(
                    "更新于 {}",
                    if snap.account_at.is_empty() { "-" } else { &snap.account_at }
                ))
                .text_size(11.5)
                .text_color(p.ter);
                if action_button(ui, &p, "刷新信息", Some(IconName::Refresh), false) {
                    refresh = true;
                }
            });
            if refresh {
                if let Some(w) = &self.worker {
                    w.send(Cmd::RefreshAccount);
                }
            }

            let Some(a) = &snap.account else {
                studio_panel(ui, &p, |ui| {
                    ui.text("暂无账号元信息").text_size(14.0).font_bold().text_color(p.fg);
                    ui.text("在线保活或点击「刷新信息」后，将从门户读取当前账号信息。")
                        .text_size(12.0)
                        .text_color(p.muted);
                });
                return;
            };

            // Hero 身份卡：与总览同款圆角/阴影/语义色
            ui.container(
                Style::column()
                    .w_fill()
                    .px(22)
                    .py(20)
                    .gap(14)
                    .rounded(20)
                    .border(1, p.line)
                    .bg_gradient(Gradient::linear(135.0, p.hero_a, p.hero_b))
                    .shadow(16, 4, p.shadow),
            )
            .children(|ui| {
                ui.row().w_fill().gap(14).items_center().children(|ui| {
                    ui.container(
                        Style::row()
                            .w(54.0)
                            .h(54.0)
                            .items_center()
                            .justify_center()
                            .rounded(16)
                            .bg(Color::hex(0xFFFFFF))
                            .border(1, p.line)
                            .shadow(10, 2, p.shadow),
                    )
                    .children(|ui| {
                        ui.image(&self.logo).size(42.0, 42.0);
                    });
                    ui.column().gap(4).children(|ui| {
                        ui.row().items_center().gap(7).children(|ui| {
                            canvas_dot(ui, 6.0, p.accent);
                            ui.text("校园网认证身份")
                                .text_size(11.0)
                                .font_semibold()
                                .text_color(p.accent);
                        });
                        ui.text(if a.user_name.is_empty() { "未登录" } else { &a.user_name })
                            .text_size(23.0)
                            .font_bold()
                            .text_color(p.fg);
                        ui.text(format_args!("账号 {} · {}", a.user_id, a.user_group))
                            .text_size(12.0)
                            .text_color(p.muted);
                    });
                    ui.spacer();
                    if a.synced {
                        status_pill(ui, p.green, p.green_soft, p.green, "计费信息已同步");
                    } else {
                        status_pill(
                            ui,
                            ui.theme().warning,
                            ui.theme().warning.alpha(0.14),
                            ui.theme().warning,
                            "计费信息同步中",
                        );
                    }
                });
            });

            ui.row().w_fill().items_center().gap(9).mt(16).mb(10).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("套餐与账户").text_size(14.5).font_bold().text_color(p.fg);
            });
            ui.grid_cols(4).w_fill().gap(12).children(|ui| {
                for (k, v) in [
                    ("套餐", if a.user_package.is_empty() { "-" } else { &a.user_package }),
                    ("余额", if a.account_fee.is_empty() { "同步中" } else { &a.account_fee }),
                    ("剩余时长", if a.max_leaving_time.is_empty() { "同步中" } else { &a.max_leaving_time }),
                    ("所属分组", if a.user_group.is_empty() { "-" } else { &a.user_group }),
                ] {
                    ui.container(
                        Style::column()
                            .w_fill()
                            .min_h(92.0)
                            .px(16)
                            .py(14)
                            .gap(6)
                            .justify_between()
                            .rounded(17)
                            .bg(p.card)
                            .border(1, p.line)
                            .shadow(12, 2, p.shadow),
                    )
                    .children(|ui| {
                        ui.text(k).text_size(11.0).text_color(p.muted);
                        ui.text(v).text_size(19.0).font_bold().text_color(p.fg);
                    });
                }
            });

            ui.row().w_fill().items_center().gap(9).mt(16).mb(10).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("会话与网络标识").text_size(14.5).font_bold().text_color(p.fg);
            });
            studio_panel(ui, &p, |ui| {
                ui.grid_cols(2).w_fill().gap(10).children(|ui| {
                    for (k, v) in [
                        ("登录 IP", &a.user_ip),
                        ("终端 MAC", &a.user_mac),
                        ("登录方式", &a.login_type),
                        ("SSID", &a.ssid),
                        ("AP MAC", &a.ap_mac),
                        ("VLAN ID", &a.vlan_id),
                        ("认证门户 IP", &a.portal_ip),
                        ("认证后跳转", &a.user_url),
                    ] {
                        info_tile(ui, &p, k, v, true);
                    }
                });
            });
        });
    }

    fn devices(&mut self, ui: &mut Ui<'_>, snap: &Snapshot) {
        let p = Palette::of(&ui.theme());
        page_heading(ui, &p, "设备管理", "本机当前会话、同账号在线设备与自助服务");
        let s = self.school().clone();
        ui.scroll().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            ui.row().w_fill().items_center().gap(9).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("本机当前会话").text_size(14.5).font_bold().text_color(p.fg);
                ui.spacer();
                if snap.account.as_ref().map(|x| !x.user_ip.is_empty()).unwrap_or(false) {
                    status_pill(ui, p.green, p.green_soft, p.green, "本机会话有效");
                } else {
                    status_pill(ui, p.muted, p.card2, p.ter, "等待会话信息");
                }
            });
            let a = snap.account.as_ref();
            let get = |k: &str| -> &str {
                a.and_then(|x| match k {
                    "ip" => Some(x.user_ip.as_str()),
                    "mac" => Some(x.user_mac.as_str()),
                    "ssid" => Some(x.ssid.as_str()),
                    "ap" => Some(x.ap_mac.as_str()),
                    "vlan" => Some(x.vlan_id.as_str()),
                    "type" => Some(x.login_type.as_str()),
                    "mab" => Some(x.mab_allowed.as_str()),
                    "mabmax" => Some(x.mab_max_count.as_str()),
                    _ => None,
                }).unwrap_or("-")
            };
            studio_panel(ui, &p, |ui| {
                ui.grid_cols(4).w_fill().gap(10).children(|ui| {
                    for (k, v) in [
                        ("登录 IP", get("ip")),
                        ("终端 MAC", get("mac")),
                        ("SSID", get("ssid")),
                        ("接入 AP", get("ap")),
                        ("VLAN", get("vlan")),
                        ("登录方式", get("type")),
                        ("MAB 绑定许可", get("mab")),
                        ("MAB 上限", get("mabmax")),
                    ] {
                        info_tile(ui, &p, k, v, true);
                    }
                });
            });

            ui.row().w_fill().items_center().gap(9).mt(16).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("同账号登录活动").text_size(14.5).font_bold().text_color(p.fg);
                ui.spacer();
                chip(ui, &p, "门户推送的抢占 / 登录提示");
            });
            studio_panel(ui, &p, |ui| {
                let events = a.map(|x| x.events.as_slice()).unwrap_or(&[]);
                if events.is_empty() {
                    ui.text("暂无同账号抢占/登录提示。")
                        .text_size(12.0)
                        .text_color(p.muted);
                } else {
                    let dot_color = ui.theme().warning;
                    for ev in events {
                        ui.container(
                            Style::row()
                                .w_fill()
                                .gap(8)
                                .px(12)
                                .py(9)
                                .rounded(11)
                                .bg(p.card2)
                                .border(1, p.line),
                        )
                        .children(|ui| {
                            canvas_dot(ui, 7.0, dot_color);
                            ui.text(ev).text_size(12.0).text_color(p.fg).w_fill();
                        });
                    }
                }
            });

            let has_self_auth = !self.cfg.self_service_cookie.is_empty()
                || !self.cfg.self_service_password.is_empty();
            let mut go_settings = false;
            let mut arm_action: Option<(String, selfservice::DeviceAction)> = None;
            let mut fire_action: Option<selfservice::DeviceAction> = None;
            let mut begin_rename: Option<(String, String)> = None;
            let confirm_key = self.confirm_action.as_ref().map(|(k, _)| k.clone());
            let rename_target = self.rename_target.clone();

            ui.row().w_fill().items_center().gap(9).mt(16).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("同账号在线设备").text_size(14.5).font_bold().text_color(p.fg);
                ui.spacer();
                chip(ui, &p, "学校自助服务 · 只读同步");
            });
            studio_panel(ui, &p, |ui| {
                let cache = &snap.devices;
                if !cache.session.is_empty() {
                    ui.row().w_fill().items_center().gap(6).children(|ui| {
                        canvas_dot(ui, 6.0, p.accent);
                        ui.text(format_args!("会话来源：{}", cache.session))
                            .text_size(11.5)
                            .text_color(p.muted);
                    });
                }
                if cache.devices.is_empty() {
                    if !has_self_auth {
                        ui.text("尚未启用在线设备与设备管理。")
                            .font_semibold()
                            .text_sm();
                        ui.text("设备清单、改名、强制下线与关闭无感认证均复刻自学校「校园网自助服务系统」。将自动沿用门户账号密码尝试一次；若学校统一身份认证密码与门户密码不同，可在设置中导入浏览器会话 Cookie、填写统一身份认证密码或用验证码登录一次。未配置时不会伪造设备列表。")
                            .muted()
                            .text_sm();
                    } else {
                        ui.text(format_args!(
                            "暂无设备数据 · {}",
                            if cache.fetched_at.is_empty() { "等待首次同步" } else { cache.fetched_at.as_str() }
                        ))
                        .muted()
                        .text_sm();
                    }
                } else {
                    let sessions = cache.devices.iter().filter(|d| d.kind == selfservice::DeviceKind::Session).count();
                    let nosense = cache.devices.len() - sessions;
                    ui.text(format_args!(
                        "在线会话 {} 台 · 无感认证 {} 台 · 同步于 {}",
                        sessions, nosense,
                        if cache.fetched_at.is_empty() { "-" } else { &cache.fetched_at }
                    ))
                    .muted()
                    .text_sm();
                    if cache.devices.iter().all(|d| !d.can_rename() && !d.can_kick() && !d.can_cancel_no_sense()) {
                        ui.text("当前为旧版设备快照，导入浏览器会话并刷新后将启用改名 / 下线 / 关闭无感认证按钮。")
                            .muted()
                            .text_sm()
                            .mt(4);
                    }
                    for dev in &cache.devices {
                        let is_self = a
                            .map(|x| !x.user_ip.is_empty() && x.user_ip == dev.identifier)
                            .unwrap_or(false);
                        let key = format!("{}|{}", dev.identifier, dev.kind.label());
                        let armed = confirm_key.as_deref() == Some(key.as_str());
                        ui.container(
                            Style::row()
                                .w_fill()
                                .items_center()
                                .gap(10)
                                .px(14)
                                .py(11)
                                .rounded(14)
                                .bg(p.card2)
                                .border(1, p.line),
                        )
                        .children(|ui| {
                            ui.container(
                                Style::row()
                                    .w(30.0)
                                    .h(30.0)
                                    .items_center()
                                    .justify_center()
                                    .rounded(9)
                                    .bg(if is_self { p.green_soft } else { p.accent_soft }),
                            )
                            .children(|ui| {
                                ui.text(if dev.kind == selfservice::DeviceKind::Session { "●" } else { "◇" })
                                    .text_color(if is_self { p.green } else { p.accent });
                            });
                            ui.column().w_fill().gap(2).children(|ui| {
                                ui.row().items_center().gap(6).children(|ui| {
                                    ui.text(format_args!("{} · {} · {}", dev.name, dev.category, dev.kind.label()))
                                        .font_semibold()
                                        .text_size(12.5)
                                        .text_color(p.fg);
                                    if is_self {
                                        chip(ui, &p, "本机");
                                    }
                                });
                                ui.text(format_args!("{} · {}", dev.identifier, dev.time))
                                    .mono()
                                    .text_size(11.0)
                                    .text_color(p.muted);
                            });
                            ui.row().gap(6).children(|ui| {
                                if dev.can_rename() && soft_button(ui, &p, "改名", false) {
                                    begin_rename = Some((
                                        dev.identifier.clone(),
                                        if dev.name == "我的设备" { String::new() } else { dev.name.clone() },
                                    ));
                                }
                                if dev.can_kick() && soft_button(ui, &p, if armed { "确认下线" } else { "下线" }, armed) {
                                    if armed {
                                        fire_action = Some(selfservice::DeviceAction::Kick(dev.clone()));
                                    } else {
                                        arm_action = Some((key.clone(), selfservice::DeviceAction::Kick(dev.clone())));
                                    }
                                }
                                if dev.can_cancel_no_sense() && soft_button(ui, &p, if armed { "确认关闭" } else { "关闭无感" }, armed) {
                                    if armed {
                                        fire_action = Some(selfservice::DeviceAction::CancelNoSense(dev.clone()));
                                    } else {
                                        arm_action = Some((key.clone(), selfservice::DeviceAction::CancelNoSense(dev.clone())));
                                    }
                                }
                            });
                        });
                    }
                }
                if !cache.error.is_empty() {
                    ui.text(format_args!("同步提示：{}", cache.error))
                        .muted()
                        .text_sm()
                        .mt(6);
                }
                ui.row().gap(8).mt(6).children(|ui| {
                    if !has_self_auth {
                        if action_button(ui, &p, "去设置导入会话 / 填密码", Some(IconName::Settings), true) {
                            go_settings = true;
                        }
                    } else if action_button(ui, &p, "立即刷新设备", Some(IconName::Refresh), true) {
                        if let Some(w) = &self.worker {
                            w.send(Cmd::RefreshDevices);
                        }
                    }
                    if soft_button(ui, &p, "打开学校自助服务", false) {
                        open_url(&s.self_service);
                    }
                    if soft_button(ui, &p, "刷新本机会话", false) {
                        if let Some(w) = &self.worker {
                            w.send(Cmd::RefreshAccount);
                        }
                    }
                });
            });

            // 改名输入面板（独立于列表，避免借用冲突）
            if let Some(target) = rename_target.as_ref() {
                let matched = snap.devices.devices.iter().find(|d| &d.identifier == target).cloned();
                if let Some(dev) = matched {
                    let mut commit = false;
                    let mut cancel = false;
                    studio_panel(ui, &p, |ui| {
                        ui.text(format_args!("修改设备名称 · {} ({})", dev.name, dev.identifier))
                            .font_semibold()
                            .text_size(13.0)
                            .text_color(p.fg);
                        ui.row().w_fill().gap(8).mt(6).children(|ui| {
                            ui.text_input(&mut self.rename_draft).w_fill();
                            if action_button(ui, &p, "保存", None, true) {
                                commit = true;
                            }
                            if soft_button(ui, &p, "取消", false) {
                                cancel = true;
                            }
                        });
                        ui.text("留空恢复默认名称「我的设备」；最多 64 字节，不能包含 : & =。")
                            .text_size(11.0)
                            .text_color(p.muted);
                    });
                    if commit {
                        if let Some(w) = &self.worker {
                            w.send(Cmd::DeviceAction(selfservice::DeviceAction::Rename {
                                device: dev,
                                new_name: self.rename_draft.clone(),
                            }));
                        }
                        self.rename_target = None;
                        self.confirm_action = None;
                    } else if cancel {
                        self.rename_target = None;
                    }
                } else {
                    self.rename_target = None;
                }
            }

            if let Some((id, draft)) = begin_rename {
                self.rename_target = Some(id);
                self.rename_draft = draft;
                self.confirm_action = None;
            }
            if let Some((key, action)) = arm_action {
                self.confirm_action = Some((key, action));
                self.toast = Some("再次点击确认执行该操作".into());
            }
            if let Some(action) = fire_action {
                self.confirm_action = None;
                if let Some(w) = &self.worker {
                    w.send(Cmd::DeviceAction(action));
                }
                self.toast = Some("已提交自助服务操作，请查看日志确认结果".into());
            }
            if go_settings {
                self.tab = Tab::Settings;
            }
            if s.device_api.is_some() {
                ui.text("该校档案已配置设备查询接口，后续版本可直接对接。")
                    .muted()
                    .text_sm();
            }
        });
    }

    fn history(&mut self, ui: &mut Ui<'_>, snap: &Snapshot) {
        let all = &snap.history;
        let (evicted, expired, link) = all.iter().fold((0, 0, 0), |mut acc, e| {
            match e.cause {
                Cause::Evicted => acc.0 += 1,
                Cause::SessionExpired => acc.1 += 1,
                Cause::LinkDown => acc.2 += 1,
            }
            acc
        });
        let filters: [(Option<Cause>, &str, usize); 4] = [
            (None, "全部", all.len()),
            (Some(Cause::Evicted), "被挤掉", evicted),
            (Some(Cause::SessionExpired), "自动失活", expired),
            (Some(Cause::LinkDown), "链路中断", link),
        ];

        let p = Palette::of(&ui.theme());
        page_heading(ui, &p, "断线记录", "断线原因、门户证据与自愈结果");
        ui.scroll().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            ui.row().w_fill().items_center().gap(9).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("断线事件").text_size(14.5).font_bold().text_color(p.fg);
                ui.spacer();
                ui.text(format_args!(
                    "共 {} 条 · 持久化保存，重启不丢失",
                    all.len()
                ))
                .text_size(11.5)
                .text_color(p.ter);
            });

            ui.row().w_fill().items_center().gap(8).mt(10).children(|ui| {
                for (cause, name, count) in filters {
                    let active = self.history_filter == cause;
                    if solid_pill(ui, &p, &format!("{name} ({count})"), active) {
                        self.history_filter = cause;
                        self.clear_armed = false;
                    }
                }
                ui.spacer();
                let label = if self.clear_armed { "再次点击确认清空" } else { "清空记录" };
                if soft_button(ui, &p, label, true) {
                    if self.clear_armed {
                        self.clear_armed = false;
                        if let Some(w) = &self.worker {
                            w.send(Cmd::ClearHistory);
                        }
                        self.toast = Some("断线记录已清空".into());
                    } else {
                        self.clear_armed = true;
                        self.toast = Some("请再点一次「再次点击确认清空」".into());
                    }
                }
            });

            ui.row().w_fill().gap(12).mt(12).children(|ui| {
                record_tile(ui, &p, "被挤掉", evicted);
                record_tile(ui, &p, "自动失活", expired);
                record_tile(ui, &p, "链路中断", link);
            });

            studio_panel(ui, &p, |ui| {
                ui.text("判定口径").text_size(13.0).font_bold().text_color(p.fg);
                ui.text("「被其他设备挤掉」仅在门户下发同账号抢占/强制下线证据时认定；其余门户拦截归为「会话自动失活」（网关定时下线、计费到期或会话超时）；外网完全不可达归为「链路中断」。本机登录挤下线其他设备只会写入运行日志，不会误记为自身断线。")
                    .text_size(11.5)
                    .text_color(p.muted);
            });

            let shown: Vec<_> = all
                .iter()
                .filter(|e| self.history_filter.map(|c| e.cause == c).unwrap_or(true))
                .collect();
            if shown.is_empty() {
                ui.column().mt(10).w_fill().children(|ui| {
                    studio_panel(ui, &p, |ui| {
                        ui.text("暂无断线记录").text_size(14.0).font_bold().text_color(p.fg);
                        ui.text("守护进程确认在线后，后续发生的每次断线都会记录原因、门户证据、离线时长与自愈结果。")
                            .text_size(12.0)
                            .text_color(p.muted);
                    });
                });
            } else {
                for ev in shown {
                    disconnect_card(ui, ev, &snap.label);
                }
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui<'_>) {
        let p = Palette::of(&ui.theme());
        page_heading(ui, &p, "自愈配置", "网络探测、会话保活、开机自启、防封策略与外观");
        let snap = self.worker.as_ref().map(|w| w.snapshot()).unwrap_or_default();
        let probe_cd = fmt_countdown(snap.next_probe_at);
        let keepalive_cd = fmt_countdown(snap.next_keepalive_at);
        ui.scroll().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            let s = self.school().clone();
            ui.container(studio_card_style(&p)).children(|ui| {
                ui.row().w_fill().items_center().justify_between().children(|ui| {
                    ui.column().gap(4).children(|ui| {
                        ui.text("开机自启").text_size(13.5).font_bold().text_color(p.fg);
                        ui.text(if self.autostart {
                            format!("已开启 · 登录 {} 后自动启动 CampusGuard", desktop_os_name())
                        } else {
                            format!("未开启 · 登录 {} 后不会自动启动 CampusGuard", desktop_os_name())
                        })
                        .muted()
                        .text_sm();
                    });
                    ui.row().items_center().gap(10).children(|ui| {
                        if self.autostart {
                            status_pill(ui, p.green, p.green_soft, p.green, "已启用");
                        } else {
                            status_pill(ui, p.muted, p.card2, p.ter, "未启用");
                        }
                        let enable = !self.autostart;
                        let label = if enable { "开启开机自启" } else { "关闭开机自启" };
                        if action_button(ui, &p, label, Some(IconName::Refresh), enable) {
                            match set_autostart(enable) {
                                Ok(()) => {
                                    self.autostart = enable;
                                    self.toast = Some(if enable {
                                        format!(
                                            "已开启开机自启，登录 {} 后自动启动",
                                            desktop_os_name()
                                        )
                                    } else {
                                        "已关闭开机自启".into()
                                    });
                                }
                                Err(e) => self.toast = Some(format!("设置开机自启失败：{e}")),
                            }
                        }
                    });
                });
            });

            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("当前调度状态").text_size(13.5).font_bold().text_color(p.fg);
                ui.text(format_args!(
                    "{} · 下次探测 {probe_cd}（间隔 {}s）· 下次保活 {keepalive_cd}（周期 {}s）· 认证冷却 {} · 近 5 分钟认证 {}/{} 次 · 已守护 {}",
                    probe_mode_label(snap.probe_mode, snap.failures),
                    snap.probe_total_sec,
                    self.cfg.keepalive_interval_sec,
                    fmt_countdown(snap.auth_cooldown_at),
                    snap.auth_window_count,
                    self.cfg.auth_window_max,
                    fmt_duration(snap.uptime_sec.saturating_add(snap.started_at.elapsed().as_secs())),
                ))
                .muted()
                .text_sm();
            });

            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text(format_args!("品牌与学校档案 · CampusGuard v{}", env!("CARGO_PKG_VERSION")))
                    .text_size(13.5)
                    .font_bold()
                    .text_color(p.fg);
                ui.row().w_fill().gap(12).items_center().mt(6).children(|ui| {
                    ui.image(&self.brand_logo).size(40.0, 40.0);
                    ui.image(&self.logo).size(40.0, 40.0);
                    ui.column().w_fill().gap(2).children(|ui| {
                        ui.text(format_args!("CampusGuard · {}", s.name)).font_semibold();
                        ui.text(&s.en).muted().text_sm();
                        ui.text(format_args!("认证协议 {} · 校徽来源 {}", s.auth_mode, s.logo_source))
                            .muted()
                            .text_sm();
                    });
                });
                ui.row().w_fill().gap(8).mt(2).children(|ui| {
                    if soft_button(ui, &p, "复制 Agent 提示词", false) {
                        self.prompt_copied = icons::copy_to_clipboard(prompt::AGENT_SETUP_PROMPT);
                        self.toast = Some(if self.prompt_copied {
                            "Agent 自动配置提示词已复制".into()
                        } else {
                            "剪贴板不可用，请打开 dist/AGENT_SETUP_PROMPT.txt 复制".into()
                        });
                    }
                    if soft_button(ui, &p, "一键重启", false) {
                        self.pending_restart = true;
                    }
                    if soft_button(ui, &p, "切换学校", false) {
                        self.open_school_picker();
                    }
                });
            });

            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("校园网账号").text_size(13.5).font_bold().text_color(p.fg);
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text_input(&mut self.draft.username).placeholder("学号 / 校园网账号");
                    if soft_button(ui, &p, if self.show_pwd { "隐藏密码" } else { "显示密码" }, false) {
                        self.show_pwd = !self.show_pwd;
                    }
                });
                if self.show_pwd {
                    ui.text_input(&mut self.draft.password).placeholder("校园网密码");
                } else {
                    ui.text("••••••••（点击「显示密码」可查看或修改）").muted().text_sm();
                }
                ui.text("门户地址").mt(8);
                ui.text_input(&mut self.draft.portal_base).placeholder(s.portal_base);
                ui.text("备用认证链接（无跳转时兜底）").mt(8);
                ui.text_input(&mut self.draft.portal_url).mono();
            });

            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("探测与自愈流程").text_size(13.5).font_bold().text_color(p.fg);
                ui.checkbox(&mut self.draft.enabled, "启用自动感知与自愈");
                ui.text("外网探测目标（每行一个，仅 HTTP）").mt(8);
                ui.text_input(&mut self.targets_text).multiline(3).mono().max_rows(3);
                ui.text("在线判据（响应中包含的文本）").mt(8);
                ui.text_input(&mut self.draft.online_marker);

                ui.row().w_fill().gap(12).mt(10).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("在线探测间隔（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.idle_interval_sec, 5..=3600);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("离线重试间隔（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.offline_interval_sec, 2..=300);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("退避上限（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.max_backoff_sec, 3..=900);
                    });
                });
                ui.row().w_fill().gap(12).mt(8).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("探针超时（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.timeout_sec, 1..=20);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("最大连续失败").text_sm().muted();
                        ui.number_input(&mut self.draft.max_failures, 1u32..=50);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("日志保留条数").text_sm().muted();
                        ui.number_input(&mut self.draft.log_limit, 20..=500);
                    });
                });
                ui.text("防封策略").font_semibold().mt(10);
                ui.text("外网探针与认证分离，认证另受最小间隔、频次窗口、指数退避与随机抖动保护。")
                    .muted()
                    .text_sm();
                ui.row().w_fill().gap(12).mt(6).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("最小认证间隔（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.auth_cooldown_sec, 5..=600);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("5 分钟内认证上限").text_sm().muted();
                        ui.number_input(&mut self.draft.auth_window_max, 2u32..=30);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("调度随机抖动").text_sm().muted();
                        ui.checkbox(&mut self.draft.jitter, "开启（0~10% 延迟）");
                    });
                });
            });

            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("会话保活与外观").text_size(13.5).font_bold().text_color(p.fg);
                ui.checkbox(&mut self.draft.keepalive, "在线时定期保活（同时刷新账号元信息）");
                ui.row().w_fill().gap(12).mt(6).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("保活间隔（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.keepalive_interval_sec, 60..=7200)
                            .disabled(!self.draft.keepalive);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("外观").text_sm().muted();
                        ui.select(
                            &mut self.draft.appearance,
                            &[
                                (0, "按时间自动"),
                                (1, "浅色"),
                                (2, "深色"),
                                (3, "跟随系统"),
                            ],
                        );
                    });
                });
                ui.checkbox(&mut self.draft.reduce_motion, "关闭动效（进一步降低 CPU 消耗）");
                ui.checkbox(&mut self.draft.notify, "断线与自愈成功时发送系统通知");
                ui.checkbox(
                    &mut self.draft.quiet_enabled,
                    "勿扰时段：暂停自动探测 / 自愈与系统通知（手动操作仍可用）",
                );
                if self.draft.quiet_enabled {
                    let hours: Vec<(u8, String)> =
                        (0..24u8).map(|h| (h, format!("{h:02}:00"))).collect();
                    ui.row().w_fill().items_center().gap(8).mt(4).children(|ui| {
                        ui.text("开始").text_sm().muted();
                        ui.select(&mut self.draft.quiet_start_hour, &hours);
                        ui.text("结束").text_sm().muted();
                        ui.select(&mut self.draft.quiet_end_hour, &hours);
                    });
                }
            });

            let mut wifi_options: Vec<(String, String)> =
                vec![(String::new(), "自动识别校园 Wi-Fi（HUST / 校园 / campus / eduroam）".into())];
            let wifi_live = if snap.wifi_profiles.is_empty() {
                Some(crate::wifi::status())
            } else {
                None
            };
            let mut profiles = snap.wifi_profiles.clone();
            if profiles.is_empty() {
                profiles = wifi_live.as_ref().map(|s| s.profiles.clone()).unwrap_or_default();
            }
            let wifi_radio_on = if let Some(live) = &wifi_live {
                live.radio_on
            } else {
                snap.wifi_radio_on
            };
            let wifi_available = wifi_live.as_ref().map(|s| s.available).unwrap_or(true);
            if !self.draft.wifi_ssid.trim().is_empty()
                && !profiles.iter().any(|p| p == &self.draft.wifi_ssid)
            {
                profiles.insert(0, self.draft.wifi_ssid.clone());
            }
            for p in &profiles {
                wifi_options.push((p.clone(), p.clone()));
            }
            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("Wi-Fi 链路自愈（桌面端支持有线 + 无线）").text_size(13.5).font_bold().text_color(p.fg);
                ui.text("桌面端同时支持有线以太网与 Wi-Fi（移动端仅支持 Wi-Fi）。当 Wi-Fi 断开、门户不可达时，按独立冷却策略自动重连已保存的校园 Wi-Fi；若已接入有线以太网，自动自愈不会强行切换 Wi-Fi，门户会话失活或被挤掉时也不会误触发无线重连。")
                    .muted()
                    .text_sm();
                ui.checkbox(&mut self.draft.wifi_reconnect, "链路断开时自动重连校园 Wi-Fi").mt(6);
                ui.row().w_fill().gap(12).mt(6).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("目标 Wi-Fi 配置（下拉选择系统已保存配置）").text_sm().muted();
                        if ui.combobox(&mut self.draft.wifi_ssid, &wifi_options).changed() {
                            self.cfg.wifi_ssid = self.draft.wifi_ssid.clone();
                            let _ = self.cfg.save();
                            if let Some(w) = &self.worker {
                                w.send(Cmd::UpdateConfig(self.cfg.clone()));
                            }
                            self.toast = Some("目标 Wi-Fi 已更新并立即生效".into());
                        }
                    });
                    ui.column().w(190.0).children(|ui| {
                        ui.text("重连冷却（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.wifi_reconnect_cooldown_sec, 10u64..=600);
                    });
                });
                ui.row().w_fill().items_center().gap(8).mt(2).children(|ui| {
                    canvas_dot(
                        ui,
                        7.0,
                        if snap.ethernet_connected || snap.wifi_connected_ssid.is_some() {
                            p.green
                        } else {
                            p.ter
                        },
                    );
                    ui.text(format_args!(
                        "当前链路：{} · Wi-Fi：{}",
                        if snap.ethernet_connected {
                            format!(
                                "有线已连接（{}）",
                                snap.ethernet_name.as_deref().unwrap_or("以太网")
                            )
                        } else {
                            "未接入有线".into()
                        },
                        if wifi_available {
                            format!(
                                "{} · 已保存配置 {} 个：{}",
                                snap.wifi_connected_ssid
                                    .as_deref()
                                    .map(|s| format!("已连接 {s}"))
                                    .unwrap_or_else(|| {
                                        if wifi_radio_on { "未连接" } else { "无线开关已关闭" }.into()
                                    }),
                                profiles.len(),
                                if profiles.is_empty() { "无".into() } else { profiles.join("、") }
                            )
                        } else {
                            "尚未读取到无线接口（启动后自动刷新）".into()
                        }
                    ))
                    .text_size(11.5)
                    .text_color(p.muted);
                });
                if !snap.wifi_last_action.is_empty() {
                    ui.text(format_args!("上次重连：{}", snap.wifi_last_action))
                        .text_size(11.5)
                        .text_color(p.ter);
                }
                ui.row().w_fill().items_center().children(|ui| {
                    if action_button(ui, &p, "立即重连 Wi-Fi", Some(IconName::Wifi), false) {
                        if let Some(w) = &self.worker {
                            w.send(Cmd::WifiReconnect);
                        }
                    }
                    ui.spacer();
                    chip(ui, &p, "移动端仅 Wi-Fi · 桌面端有线优先");
                });
            });

            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("自助服务设备管理（网页端完整复刻）").text_size(13.5).font_bold().text_color(p.fg);
                ui.text("已复刻学校自助服务设备页的全部功能：同账号在线会话、无感认证设备、设备改名、强制下线、关闭无感认证。未配置时会先自动沿用门户账号密码尝试一次；若因学校统一身份认证密码与校园网密码不同而失败，请填写统一身份认证密码、导入浏览器已登录 Cookie，或用验证码登录一次（会话持久化后无需重复登录）。手动密码登录失败后冷却 15 分钟防锁定。")
                    .muted()
                    .text_sm();
                ui.row().w_fill().gap(12).mt(6).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("自助服务地址").text_sm().muted();
                        ui.text_input(&mut self.draft.self_service_url);
                    });
                    ui.column().w(180.0).children(|ui| {
                        ui.text("同步间隔（秒）").text_sm().muted();
                        ui.number_input(&mut self.draft.device_refresh_sec, 30u64..=1800);
                    });
                });
                ui.row().w_fill().gap(12).mt(6).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text("自助服务用户名（留空用校园网账号）").text_sm().muted();
                        ui.text_input(&mut self.draft.self_service_username);
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text("统一身份认证密码（仅保存在本机）").text_sm().muted();
                        ui.text_input(&mut self.draft.self_service_password).password();
                    });
                });
                ui.text("浏览器会话 Cookie（可选，优先使用）").text_sm().muted().mt(6);
                ui.text_input(&mut self.draft.self_service_cookie).password();
                ui.text("在 Chrome 打开自助服务设备页 → F12 → Network → 点击设备页请求 → 复制 Request Headers 中的 Cookie（含 JSESSIONID），粘贴后点「导入并验证」，无需再次输入密码。")
                    .muted()
                    .text_sm()
                    .mt(4);
                let mut import_cookie = false;
                ui.text(format_args!(
                    "最近同步：{} · {} 台设备 · 会话：{}{}",
                    if snap.devices.fetched_at.is_empty() { "尚未同步" } else { &snap.devices.fetched_at },
                    snap.devices.devices.len(),
                    if snap.devices.session.is_empty() { "未连接" } else { &snap.devices.session },
                    if snap.devices.error.is_empty() || (!self.cfg.debug_mode && !snap.devices.error.is_empty()) {
                        String::new()
                    } else {
                        format!(" · {}", snap.devices.error)
                    }
                ))
                .muted()
                .text_sm()
                .mt(6);
                ui.row().gap(8).mt(4).children(|ui| {
                    if action_button(ui, &p, "导入并验证 Cookie", Some(IconName::Check), true) {
                        import_cookie = true;
                    }
                    if soft_button(ui, &p, "立即同步设备", false) {
                        if let Some(w) = &self.worker {
                            w.send(Cmd::RefreshDevices);
                        }
                    }
                    if soft_button(ui, &p, "打开自助服务", false) {
                        open_url(&s.self_service);
                    }
                });
                if import_cookie {
                    let raw = self.draft.self_service_cookie.clone();
                    self.cfg.self_service_cookie = raw.clone();
                    if let Some(w) = &self.worker {
                        w.send(Cmd::ImportSelfCookie(raw));
                    }
                    self.toast = Some("正在验证浏览器会话 Cookie…".into());
                }
            });

            // 统一身份认证验证码辅助登录（由用户本人识别，不绕过验证）
            let bmp = self.captcha_bitmap.clone();
            let cap_msg = self.captcha_msg.clone();
            let mut fetch_cap = false;
            let mut submit_cap = false;
            ui.container(studio_card_style(&p).mt(10)).children(|ui| {
                ui.text("统一身份认证 · 验证码辅助登录").text_size(13.5).font_bold().text_color(p.fg);
                ui.text("学校统一身份认证每次登录都需要 4 位图形验证码（动态 GIF，每帧只清晰显示部分字符）。应用已自动合成全部动画帧以显示完整 4 位，由你本人识别并填写一次；登录成功后自动保存自助服务会话并停止密码试探，之后设备管理无需重复输入验证码。不做 OCR 识别、不绕过人机验证。密码使用上方填写的统一身份认证密码，留空则沿用校园网门户密码。")
                    .muted()
                    .text_sm();
                if let Some(b) = &bmp {
                    ui.row().w_fill().gap(12).items_center().mt(8).children(|ui| {
                        ui.image(b);
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text("请输入图中验证码").text_sm().muted();
                            ui.text_input(&mut self.captcha_input);
                        });
                    });
                }
                if !cap_msg.is_empty() {
                    ui.text(&cap_msg).text_sm().mt(6);
                }
                ui.row().gap(8).mt(4).children(|ui| {
                    if action_button(ui, &p, "获取验证码", Some(IconName::Refresh), true) {
                        fetch_cap = true;
                    }
                    if bmp.is_some()
                        && action_button(ui, &p, "登录并保存会话", Some(IconName::Check), true)
                    {
                        submit_cap = true;
                    }
                    if bmp.is_some() && soft_button(ui, &p, "换一张", false) {
                        fetch_cap = true;
                    }
                });
            });
            if fetch_cap {
                let cfg = self.cfg.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                self.captcha_rx = Some(rx);
                self.captcha_msg = "正在获取验证码…".into();
                std::thread::spawn(move || {
                    let res = selfservice::cas_challenge(&cfg).and_then(|ch| {
                        let bitmap = captcha_bitmap(&ch.captcha)?;
                        Ok((ch, bitmap))
                    });
                    let _ = tx.send(res);
                });
            }
            if submit_cap {
                if let Some(ch) = self.cas_challenge.clone() {
                    let mut cfg = self.cfg.clone();
                    cfg.self_service_password = self.draft.self_service_password.clone();
                    cfg.self_service_username = self.draft.self_service_username.clone();
                    let code = self.captcha_input.clone();
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.captcha_login_rx = Some(rx);
                    self.captcha_msg = "正在提交统一身份认证…".into();
                    std::thread::spawn(move || {
                        let _ = tx.send(selfservice::login_cas_with_code(&mut cfg, &ch, &code));
                    });
                }
            }

            ui.container(
                Style::row()
                    .w_fill()
                    .items_center()
                    .gap(8)
                    .mt(14)
                    .px(14)
                    .py(12)
                    .rounded(16)
                    .bg(p.card)
                    .border(1, p.line)
                    .shadow(12, 2, p.shadow),
            )
            .children(|ui| {
                if action_button(ui, &p, "保存配置并生效", Some(IconName::Check), true) {
                    let mut cfg = self.draft.clone();
                    cfg.check_targets = self
                        .targets_text
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    let cfg = clamp(cfg);
                    if cfg.check_targets.is_empty() {
                        self.toast = Some("至少保留一个探测目标".into());
                    } else {
                        self.save_cfg(cfg);
                    }
                }
                if soft_button(ui, &p, "恢复当前值", false) {
                    self.draft = self.cfg.clone();
                    self.targets_text = self.cfg.check_targets.join("\n");
                }
                if soft_button(ui, &p, "重置为默认", false) {
                    self.draft = clamp(Config::default());
                    self.targets_text = self.draft.check_targets.join("\n");
                }
                ui.spacer();
                ui.text("修改后点击保存立即生效，配置自动持久化")
                    .text_size(11.0)
                    .text_color(p.ter);
            });
        });
    }

    /// 关于与更新：版本信息、一键检查更新 / 静默升级，以及隐藏的调试模式入口
    fn about(&mut self, ui: &mut Ui<'_>, snap: &Snapshot) {
        let p = Palette::of(&ui.theme());
        let version = env!("CARGO_PKG_VERSION").to_string();
        let school_name = self.school().name.clone();
        let school_short = self.school().short.clone();
        let avail = self.update_available.clone();
        let downloaded = self.update_downloaded.clone();
        let busy = self.update_busy;
        let status = self.update_status.clone();
        let progress = self.update_progress;
        let debug = self.cfg.debug_mode;
        let data_dir = config::data_dir().display().to_string();

        page_heading(ui, &p, "关于与更新", "版本信息、一键检查更新与升级");
        ui.scroll().w_fill().h_fill().px(28).pt(16).pb(24).children(|ui| {
            ui.column().w_fill().gap(14).children(|ui| {
                // 品牌 Hero
                ui.container(
                    Style::row()
                        .w_fill()
                        .px(24)
                        .py(22)
                        .gap(18)
                        .items_center()
                        .rounded(20)
                        .border(1, p.line)
                        .bg_gradient(Gradient::linear(135.0, p.hero_a, p.hero_b))
                        .shadow(16, 4, p.shadow),
                )
                .children(|ui| {
                    ui.image(&self.brand_logo).size(64.0, 64.0);
                    ui.column().w_fill().gap(4).children(|ui| {
                        ui.row().items_center().gap(9).children(|ui| {
                            ui.text("CampusGuard")
                                .text_size(22.0)
                                .font_bold()
                                .text_color(p.fg);
                            status_pill(ui, p.accent, p.accent_soft, p.accent, &format!("v{version}"));
                        });
                        ui.text("校园网自动认证与连接守护")
                            .text_size(12.5)
                            .text_color(p.muted);
                        ui.text(format_args!("{} · 守护进程运行中", school_name))
                            .text_size(11.0)
                            .text_color(p.ter);
                    });
                    ui.column().items_end().gap(8).children(|ui| {
                        if action_button(
                            ui,
                            &p,
                            if busy { "正在检查…" } else { "检查更新" },
                            Some(IconName::Refresh),
                            true,
                        ) && !busy
                        {
                            let (tx, rx) = std::sync::mpsc::channel::<UpdateEvent>();
                            self.update_rx = Some(rx);
                            self.update_busy = true;
                            self.update_status = "正在检查更新…".into();
                            self.update_available = None;
                            self.update_downloaded = None;
                            self.update_progress = None;
                            std::thread::spawn(move || {
                                let _ = tx.send(UpdateEvent::Status("正在连接更新服务…".into()));
                                match fetch_latest_release() {
                                    Ok(rel) => {
                                        if version_is_newer(&rel.version, env!("CARGO_PKG_VERSION")) {
                                            let _ = tx.send(UpdateEvent::Available {
                                                version: rel.version,
                                                setup_url: rel.setup_url,
                                                page_url: rel.page_url,
                                                size: rel.size,
                                                sha256: rel.sha256,
                                            });
                                        } else {
                                            let _ = tx.send(UpdateEvent::UpToDate(
                                                env!("CARGO_PKG_VERSION").to_string(),
                                            ));
                                        }
                                    }
                                    Err(e) => {
                                        let _ = tx.send(UpdateEvent::Error(e));
                                    }
                                }
                            });
                        }
                        let version_label = format!("版本 v{version}");
                        if soft_button(ui, &p, &version_label, false) {
                            let now = Instant::now();
                            let fresh = self
                                .debug_tap_at
                                .map(|t| now.duration_since(t) <= Duration::from_secs(3))
                                .unwrap_or(false);
                            if !fresh {
                                self.debug_taps = 0;
                            }
                            self.debug_tap_at = Some(now);
                            self.debug_taps += 1;
                            if self.debug_taps >= 5 {
                                self.debug_taps = 0;
                                self.debug_tap_at = None;
                                let mut next = self.cfg.clone();
                                next.debug_mode = !next.debug_mode;
                                self.draft.debug_mode = next.debug_mode;
                                match next.save() {
                                    Ok(()) => {
                                        self.cfg = next.clone();
                                        if let Some(w) = &self.worker {
                                            w.send(Cmd::UpdateConfig(next));
                                        }
                                        self.toast = Some(if self.cfg.debug_mode {
                                            "调试模式已开启：日志与诊断将显示完整技术细节".into()
                                        } else {
                                            "调试模式已关闭：界面已恢复简洁模式".into()
                                        });
                                    }
                                    Err(e) => self.toast = Some(format!("保存失败：{e}")),
                                }
                            } else if self.debug_taps >= 3 {
                                self.toast = Some(format!(
                                    "再连续点击 {} 次可切换调试模式",
                                    5 - self.debug_taps
                                ));
                            }
                        }
                    });
                });

                // 更新状态
                studio_panel(ui, &p, |ui| {
                    section_heading(ui, &p, "软件更新", "从 GitHub Releases 获取最新正式版本");
                    if status.is_empty() {
                        ui.text("点击右上角「检查更新」，有新版本时可一键下载并安装升级。")
                            .text_size(12.0)
                            .text_color(p.muted)
                            .mt(10);
                    } else {
                        let (fg, bg, dot) = if status.contains("失败") || status.contains("无法") || status.contains("不完整") || status.contains("中断") {
                            let danger = ui.theme().danger;
                            (danger, danger.alpha(0.12), danger)
                        } else if status.contains("最新") {
                            (p.green, p.green_soft, p.green)
                        } else {
                            (p.accent, p.accent_soft, p.accent)
                        };
                        ui.row().w_fill().items_center().gap(8).mt(10).children(|ui| {
                            status_pill(ui, fg, bg, dot, &status);
                        });
                    }
                    if let Some((got, total)) = progress {
                        let text = if total > 0 {
                            let pct = ((got as f64 / total as f64) * 100.0).min(100.0) as u32;
                            format!(
                                "已下载 {:.1} MB / {:.1} MB（{}%）",
                                got as f64 / 1_048_576.0,
                                total as f64 / 1_048_576.0,
                                pct
                            )
                        } else {
                            format!("已下载 {:.1} MB", got as f64 / 1_048_576.0)
                        };
                        ui.text(text)
                            .text_size(11.5)
                            .text_color(p.muted)
                            .mt(8);
                    }
                    if let Some(pair) = downloaded.clone() {
                        ui.row().w_fill().items_center().gap(8).mt(12).children(|ui| {
                            if action_button(ui, &p, &format!("一键升级到 v{}", pair.1), Some(IconName::Zap), true) {
                                // 安装前再次核验大小与 SHA-256，防止下载后文件被替换或损坏。
                                let verified = avail
                                    .as_ref()
                                    .filter(|r| r.version == pair.1)
                                    .ok_or_else(|| "缺少该版本的签名清单信息，请重新检查更新".to_string())
                                    .and_then(|rel| {
                                        let asset = campus_core::update::UpdateAsset {
                                            name: update_asset_name(&rel.version),
                                            size: rel.size,
                                            sha256: rel.sha256.clone(),
                                        };
                                        campus_core::update::verify_asset_file(
                                            std::path::Path::new(&pair.0),
                                            &asset,
                                        )
                                        .map_err(|e| format!("安装前校验失败，已取消升级：{e}"))
                                    });
                                match verified.and_then(|_| launch_installer_and_restart(&pair.0)) {
                                    Ok(()) => {
                                        #[cfg(target_os = "macos")]
                                        {
                                            self.toast = Some("更新程序已启动，应用退出后会自动替换、校验并在失败时回滚".into());
                                        }
                                        #[cfg(not(target_os = "macos"))]
                                        {
                                            self.toast = Some("安装程序已启动，升级完成后会自动重新打开 CampusGuard；失败会自动恢复旧版".into());
                                        }
                                        // 统一在后台升级启动后退出当前进程，释放单实例锁与文件占用，
                                        // 避免安装器强杀旧进程后新版本因单实例互斥直接退出。
                                        self.pending_quit = true;
                                    }
                                    Err(e) => self.toast = Some(e),
                                }
                            }
                            ui.text("安装包已通过签名与哈希校验，失败时自动回滚上一版本")
                                .text_size(11.0)
                                .text_color(p.ter);
                        });
                    } else if let Some(rel) = avail.clone() {
                        ui.row().w_fill().items_center().gap(8).mt(12).children(|ui| {
                            let label = if busy {
                                "正在下载更新…".to_string()
                            } else {
                                format!("下载更新 v{}", rel.version)
                            };
                            if action_button(ui, &p, &label, Some(IconName::Zap), true) && !busy {
                                let rx = spawn_update_download(
                                    rel.version.clone(),
                                    rel.setup_url.clone(),
                                    rel.size,
                                    rel.sha256.clone(),
                                );
                                self.update_rx = Some(rx);
                                self.update_busy = true;
                                self.update_status = "正在下载更新安装包…".into();
                                self.update_progress = Some((0, rel.size));
                            }
                            if soft_button(ui, &p, "打开发布页", false) {
                                open_url(&rel.page_url);
                            }
                            ui.text(format!("新版本 v{} 已发布", rel.version))
                                .text_size(11.0)
                                .text_color(p.ter);
                        });
                    }
                });

                // 关于作者
                studio_panel(ui, &p, |ui| {
                    section_heading(ui, &p, "关于作者", "独立设计、开发与维护");
                    ui.row().w_fill().items_center().gap(14).mt(12).children(|ui| {
                        ui.container(
                            Style::column()
                                .w(52.0)
                                .h(52.0)
                                .items_center()
                                .justify_center()
                                .rounded(26)
                                .bg(p.accent_soft)
                                .border(1, p.accent.alpha(0.25)),
                        )
                        .children(|ui| {
                            ui.text("A")
                                .text_size(20.0)
                                .font_bold()
                                .text_color(p.accent);
                        });
                        ui.column().gap(3).children(|ui| {
                            ui.row().items_center().gap(8).children(|ui| {
                                ui.text("Alleyf")
                                    .text_size(15.5)
                                    .font_bold()
                                    .text_color(p.fg);
                                status_pill(
                                    ui,
                                    p.accent,
                                    p.accent_soft,
                                    p.accent,
                                    "独立开发者",
                                );
                            });
                            ui.text("把复杂的连接留给程序，把简单的日常留给你。")
                                .text_size(12.0)
                                .text_color(p.muted);
                            ui.text("github.com/Alleyf")
                                .text_size(10.5)
                                .text_color(p.ter)
                                .mono();
                        });
                        ui.spacer();
                        if action_button(
                            ui,
                            &p,
                            "访问作者主页",
                            Some(IconName::Globe),
                            false,
                        ) {
                            open_url("https://github.com/Alleyf");
                        }
                    });
                });

                // 应用信息
                studio_panel(ui, &p, |ui| {
                    section_heading(ui, &p, "应用信息", "本机安装与守护概况");
                    ui.grid_cols(3).w_fill().gap(10).mt(12).children(|ui| {
                        info_tile(ui, &p, "当前版本", &format!("v{version}"), true);
                        info_tile(ui, &p, "当前学校", &school_short, false);
                        info_tile(ui, &p, "运行状态", &snap.label, false);
                        info_tile(
                            ui,
                            &p,
                            "累计探测",
                            &format!("{} 次", snap.checks),
                            false,
                        );
                        info_tile(
                            ui,
                            &p,
                            "自动重连",
                            &format!("{} 次", snap.heals),
                            false,
                        );
                        info_tile(
                            ui,
                            &p,
                            "连续失败",
                            &format!("{} 次", snap.failures),
                            false,
                        );
                    });
                    ui.row().w_fill().items_center().gap(8).mt(14).children(|ui| {
                        if soft_button(ui, &p, "访问项目主页", false) {
                            open_url("https://github.com/Alleyf/campus-guard");
                        }
                        if soft_button(ui, &p, "查看更新发布页", false) {
                            open_url("https://github.com/Alleyf/campus-guard/releases");
                        }
                        ui.spacer();
                        ui.text("MIT License · 本地守护，不上传账号与日志")
                            .text_size(11.0)
                            .text_color(p.ter);
                    });
                });

                if debug {
                    studio_panel(ui, &p, |ui| {
                        section_heading(
                            ui,
                            &p,
                            "调试模式",
                            "已开启：显示完整技术日志、探测详情与诊断导出",
                        );
                        ui.text(format!("数据目录：{data_dir}"))
                            .text_size(11.5)
                            .text_color(p.muted)
                            .mono()
                            .mt(10);
                        ui.text(format!(
                            "探测详情：{} · 上次探测耗时 {} ms · 日志 {} 条",
                            snap.detail, snap.last_probe_ms, snap.logs.len()
                        ))
                        .text_size(11.5)
                        .text_color(p.muted)
                        .mt(6);
                        ui.row().w_fill().items_center().gap(8).mt(12).children(|ui| {
                            if soft_button(ui, &p, "关闭调试模式", true) {
                                let mut next = self.cfg.clone();
                                next.debug_mode = false;
                                self.draft.debug_mode = false;
                                match next.save() {
                                    Ok(()) => {
                                        self.cfg = next.clone();
                                        if let Some(w) = &self.worker {
                                            w.send(Cmd::UpdateConfig(next));
                                        }
                                        self.toast = Some("调试模式已关闭".into());
                                    }
                                    Err(e) => self.toast = Some(format!("保存失败：{e}")),
                                }
                            }
                            if soft_button(ui, &p, "打开数据目录", false) {
                                open_path(&config::data_dir());
                            }
                        });
                    });
                }
            });
        });
    }

    /// v1.4.0：健康度统计与日报 / 周报卡片，支持复制图片、分享文案与脱敏诊断包
    fn reports(&mut self, ui: &mut Ui<'_>, _snap: &Snapshot) {
        let today = state::today_key();
        let range = if self.report_range == 1 { Range::Week } else { Range::Day };
        let fresh = self
            .report_cache
            .as_ref()
            .map(|(r, key, _)| *r == self.report_range && key == &today)
            .unwrap_or(false);
        if !fresh {
            let rep = report::current_report(range, &self.cfg);
            self.report_cache = Some((self.report_range, today, rep));
        }
        let rep = self
            .report_cache
            .as_ref()
            .map(|(_, _, r)| r.clone())
            .unwrap_or_else(|| report::current_report(range, &self.cfg));
        let share = report::share_text(&rep);

        let p = Palette::of(&ui.theme());
        page_heading(ui, &p, "守护报告", "日报与周报、守护评分与分享卡片");
        ui.column().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            ui.row().w_fill().items_center().gap(9).mb(10).children(|ui| {
                ui.container(Style::row().w(4.0).h(16.0).rounded(2.0).bg(p.accent));
                ui.text("报告摘要").text_size(14.5).font_bold().text_color(p.fg);
                status_pill(ui, p.accent, p.accent_soft, p.accent, &rep.label);
                ui.text(format_args!("{} · {}", rep.from, rep.to))
                    .text_size(11.5)
                    .text_color(p.muted);
                ui.spacer();
                let mut seg_range = self.report_range;
                if solid_pill(ui, &p, "日报", seg_range == 0) {
                    seg_range = 0;
                }
                if solid_pill(ui, &p, "周报", seg_range == 1) {
                    seg_range = 1;
                }
                if seg_range != self.report_range {
                    self.report_range = seg_range;
                }
            });

            ui.row().w_fill().items_center().gap(8).mb(12).children(|ui| {
                if action_button(ui, &p, "复制卡片图片", Some(IconName::FileText), true) {
                    match report::render_card_png(&rep, None).and_then(ClipboardImage::from_png) {
                        Some(img) => {
                            ui.copy_image(img);
                            self.toast = Some("日报 / 周报卡片图片已复制，可直接粘贴分享".into());
                        }
                        None => self.toast = Some("生成卡片图片失败".into()),
                    }
                }
                if soft_button(ui, &p, "复制分享文案", false) {
                    ui.copy_text(&share);
                    self.toast = Some("分享文案已复制到剪贴板".into());
                }
                if soft_button(ui, &p, "保存卡片 PNG", false) {
                    let dir = config::data_dir().join("cards");
                    let _ = std::fs::create_dir_all(&dir);
                    let path = dir.join(format!(
                        "CampusGuard-{}-{}.png",
                        rep.label,
                        rep.from.replace('-', "")
                    ));
                    match report::render_card_png(&rep, None)
                        .map(|png| std::fs::write(&path, png))
                    {
                        Some(Ok(())) => {
                            self.toast = Some(format!("卡片已保存：{}", path.display()));
                        }
                        _ => self.toast = Some("保存卡片失败".into()),
                    }
                }
                if self.cfg.debug_mode && soft_button(ui, &p, "导出脱敏诊断包", false) {
                    let st = state::PersistedState::load();
                    let events = history::History::load().events;
                    let text = diagnostics::build_bundle(
                        &self.cfg,
                        &st,
                        &events,
                        env!("CARGO_PKG_VERSION"),
                        60,
                    );
                    let path = config::data_dir()
                        .join(diagnostics::bundle_filename(history::now_epoch()));
                    if std::fs::write(&path, &text).is_ok() {
                        ui.copy_text(&text);
                        self.toast = Some(format!("诊断包已保存并复制：{}", path.display()));
                    } else {
                        self.toast = Some("诊断包写入失败".into());
                    }
                }
            });

            // 守护评分 Hero 卡
            ui.container(
                Style::row()
                    .w_fill()
                    .px(24)
                    .py(20)
                    .gap(22)
                    .items_center()
                    .rounded(20)
                    .border(1, p.line)
                    .bg_gradient(Gradient::linear(135.0, p.hero_a, p.hero_b))
                    .shadow(16, 4, p.shadow),
            )
            .children(|ui| {
                ui.column().gap(2).children(|ui| {
                    ui.text("守护评分").text_size(11.0).font_semibold().text_color(p.accent);
                    ui.row().items_baseline().gap(4).children(|ui| {
                        ui.text(format_args!("{}", rep.score))
                            .text_size(46.0)
                            .font_bold()
                            .text_color(p.fg);
                        ui.text("/ 100").text_size(13.0).text_color(p.muted);
                    });
                });
                ui.column().w_fill().gap(8).children(|ui| {
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        status_pill(ui, p.green, p.green_soft, p.green, &rep.grade);
                        ui.text(format_args!("在线率 {}%", rep.online_rate))
                            .text_size(11.5)
                            .text_color(p.muted);
                        ui.spacer();
                        if self.cfg.quiet_enabled {
                            chip(ui, &p, &format!("勿扰时段 {}", self.cfg.quiet_label()));
                        }
                    });
                    progress_bar(ui, &p, rep.score as f64 / 100.0, false);
                    ui.text(&rep.verdict).text_size(12.5).text_color(p.fg);
                });
            });

            ui.grid_cols(3).w_fill().gap(12).mt(14).children(|ui| {
                kpi_card(
                    ui, &p, "自动自愈", &rep.heals.to_string(), Some("次"),
                    &format!("探测 {} 次", rep.checks), IconName::Zap, rep.heals > 0,
                );
                kpi_card(
                    ui, &p, "断线次数", &rep.disconnects.to_string(), Some("次"),
                    &format!("平均恢复 {}", if rep.disconnects > 0 { fmt_duration(rep.avg_recover_sec) } else { "--".into() }),
                    IconName::History, rep.disconnects == 0,
                );
                kpi_card(
                    ui, &p, "累计守护", &fmt_duration(rep.uptime_sec), None,
                    &format!("学校 · {}", rep.school_name), IconName::ShieldCheck, true,
                );
            });

            ui.row().w_fill().gap(12).mt(14).items_start().children(|ui| {
                studio_panel(ui, &p, |ui| {
                    section_heading(ui, &p, "断线原因分布", "");
                    let total = rep.causes.iter().map(|(_, n)| *n).sum::<u64>().max(1);
                    for (name, count) in &rep.causes {
                        ui.row().w_fill().items_center().gap(8).mt(4).children(|ui| {
                            ui.text(name).text_size(12.0).text_color(p.fg);
                            ui.spacer();
                            ui.text(format_args!("{count} 次")).text_size(11.5).text_color(p.muted);
                        });
                        progress_bar(ui, &p, *count as f64 / total as f64, false);
                    }
                });
                studio_panel(ui, &p, |ui| {
                    section_heading(ui, &p, "分享文案预览", "");
                    ui.container(
                        Style::column()
                            .w_fill()
                            .px(14)
                            .py(12)
                            .rounded(14)
                            .bg(p.card2)
                            .border(1, p.line),
                    )
                    .children(|ui| {
                        ui.text(&share).text_size(11.5).text_color(p.fg);
                    });
                });
            });
        });
    }

    fn logs(&mut self, ui: &mut Ui<'_>, snap: &Snapshot) {
        let visible_logs = diagnostics::public_logs(&snap.logs, self.cfg.debug_mode);
        let p = Palette::of(&ui.theme());
        page_heading(
            ui,
            &p,
            if self.cfg.debug_mode { "调试日志" } else { "运行日志" },
            if self.cfg.debug_mode {
                "调试模式已开启：展示完整技术日志与诊断细节"
            } else {
                "最近守护动态与关键事件"
            },
        );
        ui.column().w_fill().h_fill().px(28).pt(16).pb(20).children(|ui| {
            ui.row().w_fill().items_center().gap(8).mb(12).children(|ui| {
                status_pill(
                    ui,
                    p.green,
                    p.green_soft,
                    p.green,
                    &format!("实时记录 · {} 条", visible_logs.len()),
                );
                ui.text(format_args!("最多保留 {} 条", self.cfg.log_limit))
                    .text_size(11.5)
                    .text_color(p.ter);
                ui.spacer();
                if action_button(ui, &p, "立即检测", Some(IconName::Refresh), false) {
                    if let Some(w) = &self.worker {
                        w.send(Cmd::Check);
                    }
                }
                if action_button(ui, &p, "立即重连", Some(IconName::Zap), true) {
                    if let Some(w) = &self.worker {
                        w.send(Cmd::Reconnect);
                    }
                }
            });
            let text = visible_logs.join("\n");
            ui.container(
                Style::column()
                    .w_fill()
                    .h_fill()
                    .gap(0)
                    .rounded(20)
                    .bg(p.console)
                    .border(1, p.line2)
                    .shadow(16, 4, p.shadow)
                    .overflow_hidden(),
            )
            .children(|ui| {
                ui.container(
                    Style::row()
                        .w_fill()
                        .h(42.0)
                        .px(16)
                        .gap(8)
                        .items_center()
                        .bg(p.console_sub.alpha(0.06))
                        .border(1, p.line2),
                )
                .children(|ui| {
                    canvas_dot(ui, 8.0, Color::hex(0xFF5F57));
                    canvas_dot(ui, 8.0, Color::hex(0xFEBC2E));
                    canvas_dot(ui, 8.0, Color::hex(0x28C840));
                    ui.text("CampusGuard · LIVE LOG")
                        .text_size(11.0)
                        .font_semibold()
                        .mono()
                        .text_color(p.console_sub)
                        .ml(6);
                    ui.spacer();
                    ui.text(format!("UTF-8 · {} 行", visible_logs.len()))
                        .text_size(10.5)
                        .mono()
                        .text_color(Color::hex(0xFFFFFF).alpha(0.45));
                });
                ui.scroll().w_fill().h_fill().px(18).py(14).children(|ui| {
                    ui.text(if text.is_empty() { "暂无日志" } else { &text })
                        .mono()
                        .text_size(12.0)
                        .text_color(p.console_fg);
                });
            });
        });
    }
}

fn disconnect_card(ui: &mut Ui<'_>, ev: &DisconnectEvent, current_label: &str) {
    let p = Palette::of(&ui.theme());
    ui.container(studio_card_style(&p).mt(10)).children(|ui| {
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            match ev.cause {
                Cause::Evicted => {
                    status_pill(ui, ui.theme().danger, ui.theme().danger.alpha(0.12), ui.theme().danger, &ev.label);
                }
                Cause::SessionExpired => {
                    status_pill(ui, ui.theme().warning, ui.theme().warning.alpha(0.14), ui.theme().warning, &ev.label);
                }
                Cause::LinkDown => {
                    status_pill(ui, p.muted, p.card2, p.ter, &ev.label);
                }
            }
            ui.text(format_args!("#{} · {}", ev.id, ev.started_at))
                .mono()
                .text_size(11.5)
                .text_color(p.muted);
            ui.spacer();
            if let Some(sec) = ev.offline_sec {
                chip(ui, &p, &format!("离线 {}", fmt_duration(sec)));
            } else {
                chip(ui, &p, &format!("进行中 · {current_label}"));
            }
        });
        ui.text(&ev.detail).text_size(12.5).font_semibold().text_color(p.fg);
        if !ev.evidence.is_empty() {
            ui.text(format_args!("门户证据：{}", ev.evidence))
                .text_size(11.5)
                .text_color(p.muted);
        }
        ui.container(
            Style::row()
                .w_fill()
                .px(12)
                .py(9)
                .rounded(12)
                .bg(p.card2)
                .border(1, p.line),
        )
        .children(|ui| {
            ui.text(if let Some(at) = &ev.recovered_at {
                format!("恢复于 {at} · {}", ev.heal)
            } else {
                "尚未恢复，守护进程正在自愈".into()
            })
            .text_size(11.5)
            .text_color(p.muted);
        });
    });
}

fn arg_value(args: &[String], prefix: &str) -> Option<String> {
    args.iter().find_map(|a| a.strip_prefix(prefix).map(str::to_string))
}

fn tab_from_arg(args: &[String], fallback: Tab) -> Tab {
    match arg_value(args, "--tab=").as_deref() {
        Some("overview") => Tab::Overview,
        Some("account") => Tab::Account,
        Some("devices") => Tab::Devices,
        Some("reports") => Tab::Reports,
        Some("history") => Tab::History,
        Some("settings") => Tab::Settings,
        Some("logs") => Tab::Logs,
        Some("about") => Tab::About,
        _ => fallback,
    }
}

fn default_tab(ui: &UiState) -> Tab {
    match ui.tab.as_str() {
        "account" => Tab::Account,
        "devices" => Tab::Devices,
        "reports" => Tab::Reports,
        "history" => Tab::History,
        "settings" => Tab::Settings,
        "logs" => Tab::Logs,
        "about" => Tab::About,
        _ => Tab::Overview,
    }
}

/// GUI 子系统程序仍需让命令行模式（--check/--account/--reconnect）输出可见，
/// 但不为普通双击创建任何控制台窗口。
#[cfg(windows)]
fn attach_console_for_cli() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn AllocConsole() -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sec: *const c_void,
            disp: u32,
            flags: u32,
            tmpl: *mut c_void,
        ) -> *mut c_void;
        fn SetStdHandle(n: u32, h: *mut c_void) -> i32;
    }
    unsafe {
        if AttachConsole(0xFFFFFFFF) == 0 {
            AllocConsole();
        }
        let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let h = CreateFileW(
            name.as_ptr(),
            0xC0000000, // GENERIC_READ | GENERIC_WRITE
            0x00000003, // FILE_SHARE_READ | FILE_SHARE_WRITE
            std::ptr::null(),
            4,          // OPEN_EXISTING
            0x00000080, // FILE_ATTRIBUTE_NORMAL
            std::ptr::null_mut(),
        );
        if !h.is_null() && h != (-1isize) as *mut c_void {
            SetStdHandle(11, h); // STD_OUTPUT_HANDLE
            SetStdHandle(13, h); // STD_ERROR_HANDLE
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = config::ensure_data_dir();
    let mut cfg = clamp(Config::load());
    let args: Vec<String> = std::env::args().collect();
    let all_schools = schools::load_all();
    // 安装版与开始菜单启停入口：必须在学校专属进程转发之前处理，保证自启指向安装目录主程序
    // on/off 静默执行不弹控制台；仅 status 需要输出
    if let Some(mode) = arg_value(&args, "--autostart=") {
        match mode.as_str() {
            "on" | "enable" | "1" => {
                let _ = set_autostart(true);
            }
            "off" | "disable" | "0" => {
                let _ = set_autostart(false);
            }
            "status" => {
                println!(
                    "开机自启：{}",
                    if autostart_enabled() { "已启用" } else { "未启用" }
                );
            }
            _ => {}
        }
        return Ok(());
    }
    #[cfg(windows)]
    if args.iter().any(|a| {
        a == "--check" || a == "--account" || a == "--reconnect" || a == "--notify-test"
            || a == "--wifi" || a == "--wifi-connect" || a == "--devices"
            || a.starts_with("--device-kick=") || a.starts_with("--device-nosense=")
            || a.starts_with("--device-rename=") || a.starts_with("--import-cookie=")
            || a == "--captcha-check" || a == "--autostart=status"
            || a == "--diagnostics" || a.starts_with("--report=")
            || a.starts_with("--select-school=")
            || a.starts_with("--school-validate=") || a == "--school-test"
            || a.starts_with("--school-compile=")
            || a.starts_with("--verify-release=")
            || a == "--platform-json"
            || a.starts_with("--export-archive=") || a.starts_with("--import-archive=")
    }) {
        attach_console_for_cli();
    }
    if args.iter().any(|a| a == "--school-test") {
        match campus_core::adapter::self_test_local() {
            Ok(lines) => {
                for l in lines {
                    println!("✔ {l}");
                }
                return Ok(());
            }
            Err(e) => return Err(format!("学校适配器合同自检失败：{e}").into()),
        }
    }
    if let Some(target) = arg_value(&args, "--school-validate=") {
        let adapter = if target.eq_ignore_ascii_case("hust") {
            campus_core::adapter::SchoolAdapter::hust()
        } else if std::path::Path::new(&target).is_file() {
            let text = std::fs::read_to_string(&target)?;
            campus_core::adapter::SchoolAdapter::parse_and_validate(&text)
                .map_err(|errs| format!("适配器校验失败：\n- {}", errs.join("\n- ")))?
        } else {
            campus_core::adapter::SchoolAdapter::builtin(&target)
                .ok_or_else(|| format!("未找到内置适配器，也不是现有文件：{target}"))?
        };
        let errs = adapter.validate();
        if errs.is_empty() {
            println!("✔ 适配器 {} 校验通过（schema v{}）", adapter.id, adapter.schema_version);
            return Ok(());
        }
        return Err(format!("适配器校验失败：\n- {}", errs.join("\n- ")).into());
    }
    if let Some(desc) = arg_value(&args, "--school-compile=") {
        let (draft, notes) = campus_core::adapter::SchoolAdapter::compile_draft_report(&desc);
        println!("{}", serde_json::to_string_pretty(&draft)?);
        for note in notes {
            eprintln!("提示：{note}");
        }
        let errs = draft.validate();
        if !errs.is_empty() {
            eprintln!("提示：草案仍需人工补全字段：{}", errs.join("；"));
        }
        return Ok(());
    }
    if let Some(path) = arg_value(&args, "--verify-release=") {
        let bytes = std::fs::read(&path)
            .map_err(|e| format!("无法读取更新清单 {path}：{e}"))?;
        let manifest = campus_core::update::verify_manifest(&bytes, None)
            .map_err(|e| format!("更新清单验签失败：{e}"))?;
        println!(
            "✔ 更新清单验签通过：version={} tag={} assets={}",
            manifest.release.version,
            manifest.release.tag,
            manifest.release.assets.len()
        );
        for asset in &manifest.release.assets {
            println!("  - {} ({} 字节) {}", asset.name, asset.size, asset.sha256);
        }
        if let Some(dir) = arg_value(&args, "--asset-dir=") {
            let mut failures = Vec::new();
            for asset in &manifest.release.assets {
                let asset_path = std::path::Path::new(&dir).join(&asset.name);
                if !asset_path.is_file() {
                    failures.push(format!("缺少资产文件：{}", asset_path.display()));
                    continue;
                }
                match campus_core::update::verify_asset_file(&asset_path, asset) {
                    Ok(()) => println!("✔ 资产校验通过：{}（{} 字节，SHA-256 匹配）", asset.name, asset.size),
                    Err(e) => failures.push(format!("{} 校验失败：{e}", asset.name)),
                }
            }
            if !failures.is_empty() {
                return Err(format!("发布资产校验未通过：\n- {}", failures.join("\n- ")).into());
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--platform-json") {
        println!("{}", serde_json::to_string_pretty(&campus_core::platform::current())?);
        return Ok(());
    }
    if let Some(path) = arg_value(&args, "--export-archive=") {
        let pass = std::env::var("CG_ARCHIVE_PASSPHRASE")
            .map_err(|_| "请先通过环境变量 CG_ARCHIVE_PASSPHRASE 提供档案口令（至少 6 位）")?;
        let bytes = campus_core::archive::export_bytes(&cfg, &pass).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        std::fs::write(&path, &bytes)?;
        println!("已导出加密档案：{path}（{} 字节，使用 ChaCha20-Poly1305 + PBKDF2 加密）", bytes.len());
        return Ok(());
    }
    if let Some(path) = arg_value(&args, "--import-archive=") {
        let pass = std::env::var("CG_ARCHIVE_PASSPHRASE")
            .map_err(|_| "请先通过环境变量 CG_ARCHIVE_PASSPHRASE 提供档案口令")?;
        let raw = std::fs::read(&path)?;
        let mut imported = campus_core::archive::import_any(&raw, &pass)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        imported = clamp(imported);
        imported.save()?;
        println!("已导入加密档案并保存配置：学校={} 账号={}", imported.school_id, if imported.username.is_empty() { "未设置" } else { "已设置" });
        return Ok(());
    }

    // 同步导出可复制的 Agent 自动配置提示词
    {
        let dir = config::data_dir();
        let path = dir.join(prompt::AGENT_PROMPT_FILE);
        if std::fs::read_to_string(&path).map(|s| s != prompt::AGENT_SETUP_PROMPT).unwrap_or(true) {
            let _ = std::fs::write(path, prompt::AGENT_SETUP_PROMPT);
        }
    }

    if let Some(id) = arg_value(&args, "--select-school=") {
        let mut c = cfg;
        if !c.apply_school(&id, &all_schools) {
            return Err(format!("暂未适配学校：{id}").into());
        }
        c.save()?;
        println!("已选择学校：{}", schools::find(&all_schools, &id).unwrap().name);
        return Ok(());
    }
    // v1.4.0：命令行生成日报 / 周报卡片与分享文案（同时输出 PNG 文件）
    if let Some(raw) = arg_value(&args, "--report=") {
        let rep = report::current_report(Range::parse(&raw), &cfg);
        println!("{}", report::share_text(&rep));
        let dir = config::data_dir().join("cards");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!(
            "CampusGuard-{}-{}.png",
            rep.label,
            rep.from.replace('-', "")
        ));
        if let Some(png) = report::render_card_png(&rep, None) {
            if std::fs::write(&path, png).is_ok() {
                println!("卡片图片：{}", path.display());
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--diagnostics") {
        let st = state::PersistedState::load();
        let events = history::History::load().events;
        let text =
            diagnostics::build_bundle(&cfg, &st, &events, env!("CARGO_PKG_VERSION"), 60);
        let path = config::data_dir().join(diagnostics::bundle_filename(history::now_epoch()));
        let _ = std::fs::write(&path, &text);
        println!("{text}");
        println!("已保存：{}", path.display());
        return Ok(());
    }
    // 命令行工具需在单实例互斥之前处理，否则守护进程运行时 --check/--reconnect 会被静默转发
    if args.iter().any(|a| a == "--check") {
        let (status, qs, detail) = net::probe(&cfg);
        println!("状态={status:?} | {detail} | queryString={}", if qs.is_empty() { "无" } else { "有" });
        return Ok(());
    }
    if args.iter().any(|a| a == "--reconnect") {
        let (_, qs, _) = net::probe(&cfg);
        match net::login(&cfg, &qs) {
            Ok(msg) => println!("认证成功：{msg}"),
            Err(e) => println!("{}", net::auth_failure_text(&e)),
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--account") {
        match net::get_online_info(&cfg) {
            Ok((_, a)) => println!(
                "姓名={} 账号={} 分组={} IP={} MAC={} 套餐={} 余额={} 到期={} 同步={} 事件={:?}",
                a.user_name, a.user_id, a.user_group, a.user_ip, a.user_mac,
                a.user_package, a.account_fee, a.max_leaving_time, a.synced, a.events
            ),
            Err(e) => println!("获取账号信息失败：{e}"),
        }
        return Ok(());
    }
    // 系统通知自检：不进入守护界面，仅验证 Toast 通道是否可用
    if args.iter().any(|a| a == "--notify-test") {
        notify::init_app_id();
        let brand = schools::find(&all_schools, &cfg.school_id)
            .map(|s| s.short.as_str())
            .unwrap_or("校园网");
        let ok = notify::toast(
            &format!("{brand} · CampusGuard"),
            "通知自检：断线与自动自愈提醒已启用",
        );
        println!("系统通知自检：{}", if ok { "成功" } else { "失败" });
        return Ok(());
    }
    if args.iter().any(|a| a == "--wifi") {
        let st = wifi::status();
        println!("{}", st.summary());
        for p in &st.profiles {
            println!("  配置：{p}");
        }
        println!(
            "自动选择：{}",
            wifi::auto_select_ssid(&st, &cfg.wifi_ssid)
                .unwrap_or_else(|| "无（可在设置中指定目标 SSID）".into())
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--wifi-connect") {
        let st = wifi::status();
        if !st.available || !st.radio_on {
            println!("无法重连：{}", st.summary());
            return Ok(());
        }
        match wifi::auto_select_ssid(&st, &cfg.wifi_ssid) {
            Some(ssid) => match wifi::connect(&ssid) {
                Ok(msg) => println!("{msg}"),
                Err(e) => println!("Wi-Fi 重连失败：{e}"),
            },
            None => println!("没有可自动重连的 Wi-Fi 配置，请在设置中指定目标 SSID"),
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--captcha-check") {
        match selfservice::cas_challenge(&cfg) {
            Ok(ch) => {
                let dec = captcha_bitmap(&ch.captcha);
                println!(
                    "验证码挑战获取成功：{} 字节，头部={:02X?}，多帧合成解码={}，表单令牌={}",
                    ch.captcha.len(),
                    &ch.captcha[..ch.captcha.len().min(4)],
                    match &dec { Ok(_) => "正常".into(), Err(e) => format!("失败({e})") },
                    if ch.lt.is_empty() { "缺失" } else { "正常" }
                );
            }
            Err(e) => println!("验证码挑战获取失败：{e}"),
        }
        return Ok(());
    }
    if let Some(cookie) = arg_value(&args, "--import-cookie=") {
        let mut c = cfg;
        match selfservice::import_cookie(&mut c, &cookie) {
            Ok(n) => println!("浏览器会话导入成功，当前 {} 台在线设备", n),
            Err(e) => println!("浏览器会话导入失败：{e}"),
        }
        return Ok(());
    }
    let device_cli = arg_value(&args, "--device-kick=")
        .map(|v| ("下线", v.to_string(), None))
        .or_else(|| arg_value(&args, "--device-nosense=").map(|v| ("关闭无感认证", v.to_string(), None)))
        .or_else(|| arg_value(&args, "--device-rename=").map(|v| ("改名", v.to_string(), Some(true))));
    if args.iter().any(|a| a == "--devices") || device_cli.is_some() {
        let fetched = selfservice::fetch_devices(&cfg);
        selfservice::sync_session_meta(&mut cfg);
        match fetched {
            Ok(devs) => {
                println!("自助服务在线设备 {} 台（会话：{}）：", devs.len(), selfservice::session_status());
                for d in &devs {
                    let ops = [
                        if d.can_rename() { "改名" } else { "" },
                        if d.can_kick() { "下线" } else { "" },
                        if d.can_cancel_no_sense() { "关闭无感" } else { "" },
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("/");
                    println!(
                        "  [{}] {} | {} | {} | {} | MAC={} | 操作={}",
                        d.kind.label(),
                        d.name,
                        d.identifier,
                        d.time,
                        d.category,
                        if d.mac.is_empty() { "-" } else { &d.mac },
                        ops
                    );
                }
                if let Some((label, arg, is_rename)) = device_cli {
                    let (target, new_name) = if is_rename.is_some() {
                        match arg.split_once('=') {
                            Some((t, n)) => (t, Some(n.to_string())),
                            None => ("", None),
                        }
                    } else {
                        (arg.as_str(), None)
                    };
                    if let Some(dev) = devs.iter().find(|d| d.identifier == target || d.mac.eq_ignore_ascii_case(target)) {
                        let action = if is_rename.is_some() {
                            selfservice::DeviceAction::Rename {
                                device: dev.clone(),
                                new_name: new_name.unwrap_or_default(),
                            }
                        } else if label == "下线" {
                            selfservice::DeviceAction::Kick(dev.clone())
                        } else {
                            selfservice::DeviceAction::CancelNoSense(dev.clone())
                        };
                        match selfservice::device_action(&cfg, &action) {
                            Ok(msg) => println!("{label}成功：{msg}"),
                            Err(e) => println!("{label}失败：{e}"),
                        }
                    } else {
                        println!("{label}失败：找不到设备 {target}");
                    }
                }
            }
            Err(e) => println!("设备同步失败：{e}"),
        }
        return Ok(());
    }
    // 安装器调用：写入带 AUMID 的开始菜单快捷方式，保证 Toast 权限
    if args.iter().any(|a| a == "--register-shortcut") {
        notify::register_shortcut();
        return Ok(());
    }

    // 启动器：按当前学校准备对应校徽的专属 exe，保证进程图标与学校一致
    if let Some(profile) = schools::find(&all_schools, &cfg.school_id) {
        if let Some(school_exe) = icons::ensure_school_exe(profile) {
            let mut cmd = std::process::Command::new(school_exe);
            cmd.args(&args[1..]);
            cmd.spawn()?;
            return Ok(());
        }
    }

    let instance = match SingleInstance::acquire("com.campusguard.singleton") {
        Ok(Acquired::Held(i)) => Some(i),
        Ok(Acquired::Forwarded) => return Ok(()),
        Err(e) => {
            eprintln!("单实例检测异常，继续启动：{e}");
            None
        }
    };
    let minimized = args.iter().any(|a| a == "--minimized");
    let default_tab = default_tab(&UiState::load());
    let app = GuardApp::new(instance, cfg, minimized, tab_from_arg(&args, default_tab));
    cpui::run_in_background(app.options(), app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn installer_target_launcher_resolves_school_copy_to_root_launcher() {
        use std::path::Path;
        let school = Path::new(r"A:\Apps\CampusGuard\schools\hust\campus_guard_hust.exe");
        assert_eq!(
            installer_target_launcher(school),
            Path::new(r"A:\Apps\CampusGuard\campus_guard.exe")
        );
        let launcher = Path::new(r"A:\Apps\CampusGuard\campus_guard.exe");
        assert_eq!(installer_target_launcher(launcher), launcher);
    }

    #[test]
    fn semver_comparison_handles_v_prefix_and_lengths() {
        assert!(version_is_newer("v1.6.6", "1.6.5"));
        assert!(version_is_newer("1.6.10", "1.6.9"));
        assert!(version_is_newer("1.7", "1.6.9"));
        assert!(!version_is_newer("1.6.6", "1.6.6"));
        assert!(!version_is_newer("1.6.5", "1.6.6"));
        assert!(!version_is_newer("", "1.6.6"));
    }

    #[test]
    fn live_update_probe_handles_api_rate_limit() {
        if std::env::var("CG_LIVE_UPDATE_TEST").ok().as_deref() != Some("1") {
            return;
        }
        let rel = fetch_latest_release().expect("update probe should fall back to github redirect");
        assert!(!rel.version.is_empty(), "version empty");
        assert!(rel.setup_url.contains("Setup.exe"), "{}", rel.setup_url);
    }
}
