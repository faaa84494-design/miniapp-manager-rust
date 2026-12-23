//! 小程序助手（纯 Rust 原生 GUI）
//! @author cn

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, RichText, Rounding, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use miniapp_manager::config::{
    detect_devtool_cli, detect_hbuilder_root, Config, ProjectConfig, MODE_PROD, MODE_TEST,
};
use miniapp_manager::manager::{
    self, Action, AppMsg, AppPaths, Level, LogEntry, ProjectStatus, Reporter, StatusSnapshot,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// 主题调色板
struct Palette {
    bg: Color32,
    card: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    accent_hover: Color32,
    accent_soft: Color32,
    success: Color32,
    success_soft: Color32,
    warn: Color32,
    warn_soft: Color32,
    danger: Color32,
    danger_soft: Color32,
    input_bg: Color32,
    hover_bg: Color32,
    disabled_bg: Color32,
}

/// 生成指定主题的调色板。 @author cn
fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(15, 20, 32),
            card: Color32::from_rgb(24, 31, 47),
            border: Color32::from_rgb(41, 52, 76),
            text: Color32::from_rgb(232, 237, 247),
            muted: Color32::from_rgb(138, 151, 173),
            accent: Color32::from_rgb(91, 140, 255),
            accent_hover: Color32::from_rgb(116, 159, 255),
            accent_soft: Color32::from_rgb(35, 48, 82),
            success: Color32::from_rgb(52, 211, 153),
            success_soft: Color32::from_rgb(22, 56, 47),
            warn: Color32::from_rgb(251, 191, 36),
            warn_soft: Color32::from_rgb(60, 47, 20),
            danger: Color32::from_rgb(248, 113, 113),
            danger_soft: Color32::from_rgb(64, 31, 36),
            input_bg: Color32::from_rgb(17, 23, 36),
            hover_bg: Color32::from_rgb(32, 41, 62),
            disabled_bg: Color32::from_rgb(30, 37, 54),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(243, 245, 250),
            card: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(227, 232, 242),
            text: Color32::from_rgb(27, 35, 51),
            muted: Color32::from_rgb(107, 120, 145),
            accent: Color32::from_rgb(63, 111, 255),
            accent_hover: Color32::from_rgb(47, 95, 240),
            accent_soft: Color32::from_rgb(233, 240, 255),
            success: Color32::from_rgb(16, 185, 129),
            success_soft: Color32::from_rgb(225, 247, 239),
            warn: Color32::from_rgb(180, 120, 10),
            warn_soft: Color32::from_rgb(255, 246, 224),
            danger: Color32::from_rgb(229, 72, 77),
            danger_soft: Color32::from_rgb(253, 235, 236),
            input_bg: Color32::from_rgb(248, 250, 253),
            hover_bg: Color32::from_rgb(240, 244, 251),
            disabled_bg: Color32::from_rgb(238, 241, 247),
        }
    }
}

/// 按钮样式
#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

/// 绘制自定义圆角按钮，带悬停态与禁用态。 @author cn
fn action_button(ui: &mut Ui, label: &str, kind: BtnKind, enabled: bool, p: &Palette) -> egui::Response {
    let galley =
        ui.fonts(|f| f.layout_no_wrap(label.to_owned(), FontId::proportional(13.5), p.text));
    let width = (galley.size().x + 28.0).max(72.0);
    let size = Vec2::new(width, 32.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let (bg, fg, stroke) = match kind {
            BtnKind::Primary => (
                if hovered { p.accent_hover } else { p.accent },
                Color32::WHITE,
                p.accent,
            ),
            BtnKind::Secondary => (
                if hovered { p.accent_soft } else { p.card },
                if hovered { p.accent } else { p.text },
                if hovered { p.accent } else { p.border },
            ),
            BtnKind::Danger => (
                if hovered { p.danger_soft } else { p.card },
                p.danger,
                if hovered { p.danger } else { p.border },
            ),
            BtnKind::Ghost => (
                if hovered { p.hover_bg } else { p.card },
                if hovered { p.accent } else { p.muted },
                if hovered { p.accent_soft } else { p.card },
            ),
        };
        let (bg, fg, stroke) = if enabled {
            (bg, fg, stroke)
        } else {
            (p.disabled_bg, p.muted, p.border)
        };
        ui.painter()
            .rect(rect, Rounding::same(8.0), bg, Stroke::new(1.0_f32, stroke));
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.5), fg);
    }
    response
}

/// 绘制胶囊状态徽章。 @author cn
fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(9.0, 4.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(fg));
        });
}

/// 绘制带标签的路径输入行。 @author cn
fn path_row(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    pick_folder: bool,
    dialog_title: &str,
    filter_exts: Option<&[&str]>,
    p: &Palette,
) {
    ui.label(RichText::new(label).size(13.0).color(p.muted));
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let btn_width = 72.0;
        let edit_width = (ui.available_width() - btn_width - 12.0).max(200.0);
        let edit = TextEdit::singleline(value)
            .desired_width(edit_width)
            .font(FontId::proportional(13.0))
            .margin(Margin::symmetric(8.0, 7.0));
        ui.add(edit);
        if action_button(ui, "浏览", BtnKind::Secondary, true, p).clicked() {
            let picked = if pick_folder {
                rfd::FileDialog::new().set_title(dialog_title).pick_folder()
            } else {
                let mut dialog = rfd::FileDialog::new().set_title(dialog_title);
                if let Some(exts) = filter_exts {
                    dialog = dialog.add_filter("CLI 程序", exts);
                }
                dialog.pick_file()
            };
            if let Some(path) = picked {
                *value = path.to_string_lossy().to_string();
            }
        }
    });
    ui.add_space(8.0);
}

/// 绘制带标签的单行文本输入框。 @author cn
fn text_row(ui: &mut Ui, label: &str, value: &mut String, hint: &str, p: &Palette) {
    ui.label(RichText::new(label).size(13.0).color(p.muted));
    ui.add_space(2.0);
    let width = ui.available_width().max(240.0);
    ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(width)
            .font(FontId::proportional(13.0))
            .margin(Margin::symmetric(8.0, 7.0)),
    );
    ui.add_space(8.0);
}

/// 应用 egui 视觉样式。 @author cn
fn apply_theme(ctx: &egui::Context, dark: bool, p: &Palette) {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_rounding = Rounding::same(14.0);
    visuals.extreme_bg_color = p.input_bg;
    visuals.faint_bg_color = p.card;
    visuals.override_text_color = Some(p.text);
    visuals.widgets.inactive.bg_fill = p.input_bg;
    visuals.widgets.inactive.weak_bg_fill = p.input_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.bg_fill = p.accent_soft;
    visuals.widgets.hovered.weak_bg_fill = p.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.22);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(9.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size = Vec2::new(40.0, 30.0);
    ctx.set_style(style);
}

/// 加载系统中文字体（优先等线，其次黑体）。 @author cn
fn setup_fonts(ctx: &egui::Context) {
    let candidates = [r"C:\Windows\Fonts\Deng.ttf", r"C:\Windows\Fonts\simhei.ttf"];
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("cjk".to_owned(), FontData::from_owned(bytes));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "cjk".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("cjk".to_owned());
        ctx.set_fonts(fonts);
        break;
    }
}

/// 生成程序图标（渐变圆角方块 + 白色播放三角）。 @author cn
fn app_icon() -> Arc<egui::IconData> {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let r = 14.0f32;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let inside = if fx < r && fy < r {
                (fx - r).powi(2) + (fy - r).powi(2) <= r * r
            } else if fx > size as f32 - r && fy < r {
                (fx - (size as f32 - r)).powi(2) + (fy - r).powi(2) <= r * r
            } else if fx < r && fy > size as f32 - r {
                (fx - r).powi(2) + (fy - (size as f32 - r)).powi(2) <= r * r
            } else if fx > size as f32 - r && fy > size as f32 - r {
                (fx - (size as f32 - r)).powi(2) + (fy - (size as f32 - r)).powi(2) <= r * r
            } else {
                true
            };
            if !inside {
                continue;
            }
            let t = (fx + fy) / (2.0 * size as f32);
            let red = (79.0 + (111.0 - 79.0) * t) as u8;
            let green = (124.0 + (93.0 - 124.0) * t) as u8;
            let blue = (255.0 + (246.0 - 255.0) * t) as u8;
            let idx = (y * size + x) * 4;
            let in_triangle = fx >= 24.0
                && fx <= 46.0
                && fy >= 18.0 + (fx - 24.0) * (14.0 / 22.0)
                && fy <= 46.0 - (fx - 24.0) * (14.0 / 22.0);
            if in_triangle {
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = red;
                rgba[idx + 1] = green;
                rgba[idx + 2] = blue;
                rgba[idx + 3] = 255;
            }
        }
    }
    Arc::new(egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    })
}

/// 界面应用状态
struct App {
    ctx: egui::Context,
    paths: AppPaths,
    config: Config,
    tx: Sender<AppMsg>,
    rx: Receiver<AppMsg>,
    status: StatusSnapshot,
    logs: Vec<LogEntry>,
    /// 每个项目正在执行的操作名称（key 为项目 Id）
    busy: HashMap<String, String>,
    busy_cleanup: bool,
    show_settings: bool,
    settings_draft: Config,
    settings_error: Option<String>,
    last_theme: Option<bool>,
}

impl App {
    /// 初始化应用：加载配置、字体、启动状态轮询线程。 @author cn
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let paths = AppPaths::from_exe_dir();
        let config_file = paths.config_file();
        let mut config = Config::load(&config_file);
        let detected = config.fill_missing_tool_paths();
        if !config_file.exists() || !detected.is_empty() {
            let _ = config.save(&config_file);
        }
        paths.ensure_state_dir();
        setup_fonts(&cc.egui_ctx);

        let (tx, rx) = mpsc::channel::<AppMsg>();
        let status = manager::collect_status(&config, &paths);
        manager::spawn_status_thread(tx.clone(), cc.egui_ctx.clone());

        let mut logs = Vec::new();
        logs.push(LogEntry {
            level: Level::Info,
            text: format!(
                "[{}] 已就绪，可在右上角「设置」中添加小程序项目与配置工具路径",
                chrono::Local::now().format("%H:%M:%S")
            ),
        });
        if !detected.is_empty() {
            logs.push(LogEntry {
                level: Level::Info,
                text: format!(
                    "[{}] 已自动探测并填入工具路径：{}",
                    chrono::Local::now().format("%H:%M:%S"),
                    detected.join("、")
                ),
            });
        }

        Self {
            ctx: cc.egui_ctx.clone(),
            paths,
            config,
            tx,
            rx,
            status,
            logs,
            busy: HashMap::new(),
            busy_cleanup: false,
            show_settings: false,
            settings_draft: Config::default(),
            settings_error: None,
            last_theme: None,
        }
    }

    /// 追加一条界面日志，限制最大条数。 @author cn
    fn push_log(&mut self, level: Level, msg: impl Into<String>) {
        self.logs.push(LogEntry {
            level,
            text: format!("[{}] {}", chrono::Local::now().format("%H:%M:%S"), msg.into()),
        });
        if self.logs.len() > 800 {
            let drain = self.logs.len() - 800;
            self.logs.drain(0..drain);
        }
    }

    /// 切换指定项目的编译环境并保存配置。 @author cn
    fn set_project_mode(&mut self, project_id: &str, mode: &str) {
        let mut changed = false;
        let mut name = String::new();
        if let Some(project) = self
            .config
            .projects
            .iter_mut()
            .find(|item| item.id == project_id)
        {
            if project.mode != mode {
                project.mode = mode.to_string();
                name = project.name.clone();
                changed = true;
            }
        }
        if changed {
            match self.config.save(&self.paths.config_file()) {
                Ok(_) => self.push_log(Level::Info, format!("[环境] {} 已切换为 {}", name, mode)),
                Err(e) => self.push_log(Level::Error, format!("[环境] 保存配置失败：{}", e)),
            }
        }
    }

    /// 触发项目动作（后台线程执行）。 @author cn
    fn trigger_action(&mut self, project: &ProjectConfig, action: Action, busy_label: &str) {
        if self.busy.contains_key(&project.id) {
            return;
        }
        self.busy
            .insert(project.id.clone(), busy_label.to_string());
        let reporter = Reporter::new(self.tx.clone(), self.ctx.clone());
        manager::spawn_action(
            self.config.clone(),
            self.paths.clone(),
            project.clone(),
            action,
            reporter,
            self.tx.clone(),
        );
    }

    /// 保存主题并立即应用。 @author cn
    fn toggle_theme(&mut self) {
        let mut cfg = self.config.clone();
        cfg.theme = if cfg.is_dark() {
            "light".to_string()
        } else {
            "dark".to_string()
        };
        let _ = cfg.save(&self.paths.config_file());
        self.config = cfg;
    }

    /// 打开设置窗口并以当前配置初始化草稿。 @author cn
    fn open_settings(&mut self) {
        self.settings_draft = self.config.clone();
        self.settings_error = None;
        self.show_settings = true;
    }

    /// 在设置窗口中自动探测并填充空白工具路径（不覆盖已有配置）。 @author cn
    fn auto_detect_tool_paths(&mut self) {
        let mut any_empty = false;
        let mut filled = 0usize;
        if self.settings_draft.hbuilder_root.trim().is_empty() {
            any_empty = true;
            if let Some(path) = detect_hbuilder_root() {
                self.settings_draft.hbuilder_root = path;
                filled += 1;
            }
        }
        if self.settings_draft.devtool_cli.trim().is_empty() {
            any_empty = true;
            if let Some(path) = detect_devtool_cli() {
                self.settings_draft.devtool_cli = path;
                filled += 1;
            }
        }
        self.settings_error = if !any_empty {
            Some("工具路径已填写，自动探测不会覆盖已有配置".to_string())
        } else if filled == 0 {
            Some("未能自动探测到工具路径，请手动选择".to_string())
        } else if self.settings_draft.hbuilder_root.trim().is_empty()
            || self.settings_draft.devtool_cli.trim().is_empty()
        {
            Some("部分工具路径未能探测到，请手动补充".to_string())
        } else {
            None
        };
    }

    /// 保存设置窗口内容。 @author cn
    fn save_settings(&mut self) {
        let mut cfg = self.settings_draft.clone();
        cfg.normalize();
        if cfg.hbuilder_root.is_empty() || cfg.devtool_cli.is_empty() {
            self.settings_error =
                Some("HBuilderX 安装目录和微信开发者工具 CLI 路径不能为空".to_string());
            return;
        }
        let mut names = HashSet::new();
        for (i, project) in cfg.projects.iter().enumerate() {
            if project.name.is_empty() {
                self.settings_error = Some(format!("第 {} 个项目名称不能为空", i + 1));
                return;
            }
            if project.path.is_empty() {
                self.settings_error = Some(format!("项目「{}」路径不能为空", project.name));
                return;
            }
            if !names.insert(project.name.clone()) {
                self.settings_error = Some(format!("项目名称「{}」重复", project.name));
                return;
            }
        }
        let new_ids: HashSet<String> = cfg.projects.iter().map(|p| p.id.clone()).collect();
        for st in &self.status.projects {
            if st.running && !new_ids.contains(&st.id) {
                let name = if st.name.is_empty() {
                    "未命名项目"
                } else {
                    st.name.as_str()
                };
                self.settings_error =
                    Some(format!("项目「{}」正在运行，请先停止后再删除", name));
                return;
            }
        }
        match cfg.save(&self.paths.config_file()) {
            Ok(_) => {
                self.config = cfg;
                self.show_settings = false;
                self.push_log(Level::Success, "[设置] 配置已保存并生效");
                self.status = manager::collect_status(&self.config, &self.paths);
            }
            Err(e) => {
                self.settings_error = Some(format!("保存配置失败：{}", e));
            }
        }
    }

    /// 处理后台消息。 @author cn
    fn poll_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AppMsg::Log(entry) => {
                    self.logs.push(entry);
                    if self.logs.len() > 800 {
                        let drain = self.logs.len() - 800;
                        self.logs.drain(0..drain);
                    }
                }
                AppMsg::Status(snapshot) => self.status = snapshot,
                AppMsg::Finished(project_id) => match project_id {
                    Some(id) => {
                        self.busy.remove(&id);
                    }
                    None => self.busy_cleanup = false,
                },
            }
        }
    }

    /// 绘制顶部标题栏。 @author cn
    fn header(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, Rounding::same(11.0), p.accent);
            let c = rect.center();
            let pts = vec![
                egui::pos2(c.x - 4.5, c.y - 8.0),
                egui::pos2(c.x + 8.5, c.y),
                egui::pos2(c.x - 4.5, c.y + 8.0),
            ];
            ui.painter().add(egui::Shape::convex_polygon(
                pts,
                Color32::WHITE,
                Stroke::NONE,
            ));
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(
                    RichText::new("小程序助手")
                        .size(20.0)
                        .strong()
                        .color(p.text),
                );
                ui.label(
                    RichText::new("独立编译 uni-app · 控制微信开发者工具")
                        .size(12.0)
                        .color(p.muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action_button(ui, "设置", BtnKind::Secondary, true, p).clicked() {
                    self.open_settings();
                }
                let theme_label = if self.config.is_dark() {
                    "浅色模式"
                } else {
                    "深色模式"
                };
                if action_button(ui, theme_label, BtnKind::Ghost, true, p).clicked() {
                    self.toggle_theme();
                }
            });
        });
    }

    /// 绘制遗留进程告警条。 @author cn
    fn legacy_banner(&mut self, ui: &mut Ui, p: &Palette) {
        if self.status.legacy.is_empty() {
            return;
        }
        let desc = self
            .status
            .legacy
            .iter()
            .map(|l| format!("PID {}（{} MB）", l.pid, l.mem_mb))
            .collect::<Vec<_>>()
            .join("，");
        Frame::none()
            .fill(p.warn_soft)
            .stroke(Stroke::new(1.0_f32, p.warn.gamma_multiply(0.5)))
            .rounding(Rounding::same(12.0))
            .inner_margin(Margin::symmetric(14.0, 10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "发现 {} 个外部编译进程（可能来自 HBuilderX）：{}",
                            self.status.legacy.len(),
                            desc
                        ))
                        .size(12.5)
                        .color(p.warn),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action_button(
                            ui,
                            "清理遗留",
                            BtnKind::Danger,
                            !self.busy_cleanup,
                            p,
                        )
                        .clicked()
                        {
                            self.busy_cleanup = true;
                            let reporter = Reporter::new(self.tx.clone(), self.ctx.clone());
                            manager::spawn_cleanup_legacy(
                                self.config.clone(),
                                self.paths.clone(),
                                reporter,
                                self.tx.clone(),
                            );
                        }
                    });
                });
            });
    }

    /// 绘制无项目时的空状态提示。 @author cn
    fn empty_state(&mut self, ui: &mut Ui, p: &Palette) {
        Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(16.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(22.0);
                    ui.label(
                        RichText::new("还没有配置小程序项目")
                            .size(18.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("点击右上角「设置」添加项目名称与目录")
                            .size(13.0)
                            .color(p.muted),
                    );
                    ui.add_space(12.0);
                    if action_button(ui, "打开设置", BtnKind::Primary, true, p).clicked() {
                        self.open_settings();
                    }
                    ui.add_space(22.0);
                });
            });
    }

    /// 绘制单个项目卡片。 @author cn
    fn project_card(&mut self, ui: &mut Ui, st: &ProjectStatus, p: &Palette) {
        let Some(project_cfg) = self
            .config
            .projects
            .iter()
            .find(|item| item.id == st.id)
            .cloned()
        else {
            return;
        };
        let display_name = if project_cfg.name.trim().is_empty() {
            "未命名项目".to_string()
        } else {
            project_cfg.name.clone()
        };
        let busy_label = self.busy.get(&st.id).cloned();
        let busy = busy_label.is_some();
        let selected_mode = project_cfg.mode.clone();
        let api_hint = if selected_mode == MODE_PROD {
            self.config.prod_api.trim().to_string()
        } else {
            self.config.test_api.trim().to_string()
        };
        let out_dir_text = st.out_dir.display().to_string();

        Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(16.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&display_name)
                            .size(19.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if st.running {
                            badge(ui, "● 运行中", p.success, p.success_soft);
                        } else {
                            badge(ui, "○ 已停止", p.muted, p.hover_bg);
                        }
                    });
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("编译环境").size(13.0).color(p.muted));
                    ui.add_space(2.0);
                    if action_button(
                        ui,
                        "wx-test 测试",
                        if selected_mode == MODE_TEST {
                            BtnKind::Primary
                        } else {
                            BtnKind::Secondary
                        },
                        true,
                        p,
                    )
                    .clicked()
                    {
                        self.set_project_mode(&project_cfg.id, MODE_TEST);
                    }
                    if action_button(
                        ui,
                        "wx-prod 生产",
                        if selected_mode == MODE_PROD {
                            BtnKind::Primary
                        } else {
                            BtnKind::Secondary
                        },
                        true,
                        p,
                    )
                    .clicked()
                    {
                        self.set_project_mode(&project_cfg.id, MODE_PROD);
                    }
                });
                if !api_hint.is_empty() {
                    let color = if selected_mode == MODE_PROD {
                        p.warn
                    } else {
                        p.muted
                    };
                    ui.label(
                        RichText::new(format!("BASE_API = {}", api_hint))
                            .size(12.0)
                            .color(color),
                    );
                }

                ui.add_space(8.0);
                if st.running {
                    let pid = st.pid.unwrap_or(0);
                    ui.label(
                        RichText::new(format!(
                            "PID {}  ·  内存 {} MB  ·  {}",
                            pid, st.mem_mb, st.mode
                        ))
                        .size(13.0)
                        .color(p.text),
                    );
                    if !st.started_at.is_empty() {
                        ui.label(
                            RichText::new(format!("启动时间 {}", st.started_at))
                                .size(12.0)
                                .color(p.muted),
                        );
                    }
                    if !st.mode.is_empty() && st.mode != selected_mode {
                        ui.label(
                            RichText::new("已切换编译环境，点击「重启」后生效")
                                .size(12.0)
                                .color(p.warn),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new("尚未启动编译，点击下方按钮开始")
                            .size(13.0)
                            .color(p.muted),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("产物").size(12.0).color(p.muted));
                    ui.add(
                        egui::Label::new(RichText::new(&out_dir_text).size(11.5).color(p.muted))
                            .truncate(),
                    )
                    .on_hover_text(&out_dir_text);
                });

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if action_button(ui, "启动", BtnKind::Primary, !busy, p).clicked() {
                        self.push_log(
                            Level::Info,
                            format!("──── 启动 {}（{}）────", display_name, selected_mode),
                        );
                        self.trigger_action(
                            &project_cfg,
                            Action::Start {
                                mode: selected_mode.clone(),
                                open_devtools: true,
                            },
                            "编译启动",
                        );
                    }
                    if action_button(ui, "重启", BtnKind::Secondary, !busy, p).clicked() {
                        self.push_log(
                            Level::Info,
                            format!("──── 重启 {}（{}）────", display_name, selected_mode),
                        );
                        self.trigger_action(
                            &project_cfg,
                            Action::Restart {
                                mode: selected_mode.clone(),
                                open_devtools: true,
                            },
                            "重启",
                        );
                    }
                    if action_button(ui, "停止", BtnKind::Danger, !busy, p).clicked() {
                        self.push_log(Level::Info, format!("──── 停止 {} ────", display_name));
                        self.trigger_action(&project_cfg, Action::Stop, "停止");
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if action_button(ui, "仅编译", BtnKind::Ghost, !busy, p).clicked() {
                        self.push_log(
                            Level::Info,
                            format!("──── 仅编译 {}（{}）────", display_name, selected_mode),
                        );
                        self.trigger_action(
                            &project_cfg,
                            Action::Start {
                                mode: selected_mode.clone(),
                                open_devtools: false,
                            },
                            "编译",
                        );
                    }
                    if action_button(ui, "打开工具", BtnKind::Ghost, !busy, p).clicked() {
                        self.trigger_action(&project_cfg, Action::OpenDevTools, "打开工具");
                    }
                    if action_button(ui, "关闭窗口", BtnKind::Ghost, !busy, p).clicked() {
                        self.trigger_action(&project_cfg, Action::CloseDevTools, "关闭窗口");
                    }
                    if action_button(ui, "日志", BtnKind::Ghost, !busy, p).clicked() {
                        self.trigger_action(&project_cfg, Action::ShowLog, "读取日志");
                    }
                });

                if let Some(label) = busy_label {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("{}中，请稍候...", label))
                                .size(12.5)
                                .color(p.accent),
                        );
                    });
                }
            });
    }

    /// 绘制日志面板。 @author cn
    fn log_panel(&mut self, ui: &mut Ui, p: &Palette) {
        Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("运行日志")
                            .size(14.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action_button(ui, "清空", BtnKind::Ghost, true, p).clicked() {
                            self.logs.clear();
                        }
                    });
                });
                ui.add_space(4.0);
                let max_height = (ui.available_height() - 8.0).max(110.0);
                Frame::none()
                    .fill(p.input_bg)
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .max_height(max_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if self.logs.is_empty() {
                                    ui.label(
                                        RichText::new("暂无日志")
                                            .size(12.0)
                                            .color(p.muted),
                                    );
                                }
                                for entry in &self.logs {
                                    let color = match entry.level {
                                        Level::Info => p.muted,
                                        Level::Success => p.success,
                                        Level::Warn => p.warn,
                                        Level::Error => p.danger,
                                    };
                                    ui.label(
                                        RichText::new(&entry.text)
                                            .font(FontId::monospace(11.5))
                                            .color(color),
                                    );
                                }
                            });
                    });
            });
    }

    /// 绘制设置窗口。 @author cn
    fn settings_window(&mut self, ctx: &egui::Context, p: &Palette) {
        if !self.show_settings {
            return;
        }
        let mut open = self.show_settings;
        egui::Window::new(RichText::new("设置").strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::none()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                ui.set_width(620.0);
                ScrollArea::vertical()
                    .id_salt("settings_fields")
                    .max_height(500.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut add_project = false;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("小程序项目")
                                    .size(13.5)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if action_button(ui, "添加项目", BtnKind::Primary, true, p).clicked()
                                {
                                    add_project = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        if self.settings_draft.projects.is_empty() {
                            Frame::none()
                                .fill(p.input_bg)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("暂无项目，点击右上角「添加项目」创建")
                                            .size(12.5)
                                            .color(p.muted),
                                    );
                                });
                            ui.add_space(8.0);
                        }
                        let mut remove_idx: Option<usize> = None;
                        for (i, project) in self.settings_draft.projects.iter_mut().enumerate() {
                            Frame::none()
                                .fill(p.input_bg)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("项目 {}", i + 1))
                                                .size(12.5)
                                                .strong()
                                                .color(p.text),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if action_button(
                                                    ui,
                                                    "删除",
                                                    BtnKind::Danger,
                                                    true,
                                                    p,
                                                )
                                                .clicked()
                                                {
                                                    remove_idx = Some(i);
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                    text_row(ui, "项目名称", &mut project.name, "例如：商城小程序", p);
                                    path_row(
                                        ui,
                                        "项目路径",
                                        &mut project.path,
                                        true,
                                        "选择小程序项目目录",
                                        None,
                                        p,
                                    );
                                });
                            ui.add_space(8.0);
                        }
                        if let Some(i) = remove_idx {
                            if i < self.settings_draft.projects.len() {
                                self.settings_draft.projects.remove(i);
                            }
                        }
                        if add_project {
                            let mut n = self.settings_draft.projects.len() + 1;
                            loop {
                                let candidate = format!("小程序 {}", n);
                                if !self
                                    .settings_draft
                                    .projects
                                    .iter()
                                    .any(|project| project.name == candidate)
                                {
                                    self.settings_draft
                                        .projects
                                        .push(ProjectConfig::empty_with_name(&candidate));
                                    break;
                                }
                                n += 1;
                            }
                        }

                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("环境提示（可选）")
                                .size(13.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        text_row(
                            ui,
                            "测试环境 API 提示",
                            &mut self.settings_draft.test_api,
                            "留空则不显示",
                            p,
                        );
                        text_row(
                            ui,
                            "生产环境 API 提示",
                            &mut self.settings_draft.prod_api,
                            "留空则不显示",
                            p,
                        );
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("工具路径")
                                    .size(13.5)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if action_button(ui, "自动探测", BtnKind::Secondary, true, p)
                                    .clicked()
                                {
                                    self.auto_detect_tool_paths();
                                }
                            });
                        });
                        ui.add_space(6.0);
                        path_row(
                            ui,
                            "HBuilderX 安装目录",
                            &mut self.settings_draft.hbuilder_root,
                            true,
                            "选择 HBuilderX 安装目录",
                            None,
                            p,
                        );
                        path_row(
                            ui,
                            "微信开发者工具 cli.bat 路径",
                            &mut self.settings_draft.devtool_cli,
                            false,
                            "选择微信开发者工具 cli.bat",
                            Some(&["bat", "exe"]),
                            p,
                        );
                    });
                ui.label(
                    RichText::new("修改后保存到同目录 miniapp-config.json，立即生效。")
                        .size(12.0)
                        .color(p.muted),
                );
                if let Some(err) = &self.settings_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.5).color(p.danger));
                }
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, "保存", BtnKind::Primary, true, p).clicked() {
                        self.save_settings();
                    }
                    if action_button(ui, "取消", BtnKind::Secondary, true, p).clicked() {
                        self.show_settings = false;
                    }
                });
            });
        if !open {
            self.show_settings = false;
        }
    }
}

impl eframe::App for App {
    /// 每帧更新界面。 @author cn
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_messages();
        let dark = self.config.is_dark();
        let p = palette(dark);
        if self.last_theme != Some(dark) {
            apply_theme(ctx, dark, &p);
            self.last_theme = Some(dark);
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.bg).inner_margin(Margin::same(18.0)))
            .show(ctx, |ui| {
                self.header(ui, &p);
                if !self.status.legacy.is_empty() {
                    ui.add_space(10.0);
                    self.legacy_banner(ui, &p);
                }
                ui.add_space(12.0);

                let projects = self.status.projects.clone();
                if projects.is_empty() {
                    self.empty_state(ui, &p);
                    ui.add_space(12.0);
                } else {
                    let max_cards_height = (ui.available_height() - 200.0).max(180.0);
                    ScrollArea::vertical()
                        .id_salt("project_list")
                        .max_height(max_cards_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for st in &projects {
                                self.project_card(ui, st, &p);
                                ui.add_space(10.0);
                            }
                        });
                }

                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), ui.available_height()),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        self.log_panel(ui, &p);
                    },
                );
            });

        self.settings_window(ctx, &p);
        ctx.request_repaint_after(Duration::from_millis(1000));
    }
}

/// 程序入口。 @author cn
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 800.0])
            .with_min_inner_size([880.0, 700.0])
            .with_icon(app_icon())
            .with_title("小程序助手"),
        ..Default::default()
    };
    eframe::run_native(
        "小程序助手",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
