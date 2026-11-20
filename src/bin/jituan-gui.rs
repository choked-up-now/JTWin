#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui;
use jituan_core::core::ipc::protocol::{Command, Event, HashStatus, PROTOCOL_VERSION};
use jituan_core::core::{engine, i18n::I18n, mirror, paths, settings, task, updater};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TASK_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Default)]
struct TaskView {
    progress: f32,
    status: String,
    state: TaskUiState,
    path: Option<String>,
    error: Option<String>,
    hash_result: Option<HashStatus>,
}

#[derive(Clone, Default, PartialEq)]
enum TaskUiState {
    #[default]
    Idle,
    Running,
    Done,
    Failed,
}

#[derive(Default)]
struct SharedState {
    tasks: HashMap<String, TaskView>,
    update_available: Option<(String, String)>,
    is_checking_update: bool,
    restarting: bool,
    fatal: Option<String>,
    action_message: Option<String>,
}

struct JituanApp {
    url: String,
    save_dir: String,
    file_name: String,
    hash_input: String,
    use_mirror: bool,
    is_editing_mirrors: bool,
    ui_mirrors: Vec<mirror::MirrorConfig>,
    is_settings_open: bool,
    allow_alpha: bool,
    i18n: I18n,
    custom_font_path: Option<String>,

    ipc_write: TcpStream,
    shared: Arc<StdMutex<SharedState>>,
    current_task_id: Option<String>,
    has_checked_update: bool,
}

impl JituanApp {
    fn new(ipc_write: TcpStream, shared: Arc<StdMutex<SharedState>>) -> Self {
        let i18n = I18n::new();
        let app_settings = settings::load_settings();
        Self {
            url: "https://github.com/choked-up-now/JiTuan-win/releases/download/v0.4.2/JiTuan_v0.4.2_Setup.exe".to_string(),
            save_dir: paths::get_download_dir().to_string_lossy().to_string(),
            file_name: "JiTuan_v0.4.2_Setup.exe".to_string(),
            hash_input: String::new(),
            use_mirror: true,
            is_editing_mirrors: false,
            ui_mirrors: Vec::new(),
            is_settings_open: false,
            allow_alpha: false,
            i18n,
            custom_font_path: app_settings.custom_font_path,
            ipc_write,
            shared,
            current_task_id: None,
            has_checked_update: false,
        }
    }

    fn send(&mut self, cmd: &Command) -> anyhow::Result<()> {
        let line = serde_json::to_string(cmd)?;
        self.ipc_write.write_all(line.as_bytes())?;
        self.ipc_write.write_all(b"\n")?;
        self.ipc_write.flush()?;
        Ok(())
    }
}

impl eframe::App for JituanApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (snapshot, update_opt, restarting, fatal, action_msg) = {
            let s = self.shared.lock().unwrap();
            let snap = self
                .current_task_id
                .as_ref()
                .and_then(|tid| s.tasks.get(tid).cloned());
            (
                snap,
                s.update_available.clone(),
                s.restarting,
                s.fatal.clone(),
                s.action_message.clone(),
            )
        };

        let repaint_needed = snapshot
            .as_ref()
            .map_or(false, |t| t.state == TaskUiState::Running);

        if !self.has_checked_update && !restarting && fatal.is_none() {
            self.has_checked_update = true;
            let _ = self.send(&Command::CheckUpdate {
                allow_alpha: self.allow_alpha,
            });
        }

        // ================== 设置窗口 ==================
        if self.is_settings_open && !restarting && fatal.is_none() {
            let mut open = true;
            egui::Window::new(format!("⚙️ {}", self.i18n.t("btn.settings")))
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .default_width(360.0)
                .show(ctx, |ui| {
                    ui.add_space(10.0);
                    ui.heading(self.i18n.t("settings.preferences"));
                    ui.separator();
                    ui.checkbox(&mut self.use_mirror, self.i18n.t("settings.mirror"));

                    if ui.button("管理镜像规则").clicked() {
                        if mirror::use_internal_editor() {
                            self.ui_mirrors = mirror::get_mirrors();
                            self.is_editing_mirrors = true;
                        } else {
                            let _ = mirror::get_mirrors_raw();
                            let _ = paths::open_in_system(&mirror::get_config_path().to_string_lossy());
                        }
                    }

                    if ui.button("管理自动化规则").clicked() {
                        let _ = paths::open_in_system(&jituan_core::core::action::ActionManager::get_config_path().to_string_lossy());
                    }

                    ui.add_space(15.0);
                    ui.heading(self.i18n.t("settings.update_channel"));
                    ui.separator();
                    ui.checkbox(&mut self.allow_alpha, self.i18n.t("settings.alpha"));

                    ui.add_space(15.0);
                    ui.heading(self.i18n.t("settings.language"));
                    ui.separator();

                    let mut selected_lang = self.i18n.current_lang.clone();
                    let mut lang_to_set = None;

                    egui::ComboBox::from_id_source("lang_combo")
                        .selected_text(&selected_lang)
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            for lang in &self.i18n.available_langs {
                                if ui
                                    .selectable_value(&mut selected_lang, lang.clone(), lang)
                                    .clicked()
                                {
                                    lang_to_set = Some(lang.clone());
                                }
                            }
                        });

                    if let Some(lang) = lang_to_set {
                        self.i18n.set_language(&lang);
                        ctx.request_repaint();
                    }

                    ui.add_space(15.0);
                    ui.heading("字体设置 (Font)");
                    ui.separator();
                    ui.label(match &self.custom_font_path {
                        Some(p) => format!("当前字体: {}", p),
                        None => "当前使用系统默认字体".to_string(),
                    });
                    if ui.button("📂 选择自定义字体 (TTF/TTC)").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Font", &["ttf", "ttc", "otf"])
                            .pick_file()
                        {
                            self.custom_font_path = Some(path.to_string_lossy().to_string());
                            let app_settings = settings::AppSettings {
                                custom_font_path: self.custom_font_path.clone(),
                            };
                            let _ = settings::save_settings(&app_settings);
                        }
                    }
                    ui.add_space(10.0);
                });
            if !open {
                self.is_settings_open = false;
            }
        }

        // ================== 镜像编辑窗口 ==================
        if self.is_editing_mirrors && !restarting && fatal.is_none() {
            let mut open = true;
            egui::Window::new("智能镜像规则管理")
                .open(&mut open)
                .resizable(true)
                .default_size([600.0, 500.0])
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label("说明：不固定位置请用星号 * 占位。下载时会并发测速并选择最快的源。");
                    ui.separator();

                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        let mut to_remove = None;
                        for (i, m) in self.ui_mirrors.iter_mut().enumerate() {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(format!("序号: {}", i + 1));
                                    ui.label("名称:");
                                    ui.text_edit_singleline(&mut m.name);
                                    if ui.button("删除规则").clicked() {
                                        to_remove = Some(i);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("原链接:");
                                    ui.add_sized(
                                        [450.0, 20.0],
                                        egui::TextEdit::singleline(&mut m.target)
                                            .hint_text("例: https://github.com/*"),
                                    );
                                });
                                ui.label("镜像站分支 (点击右侧 + 添加):");
                                let mut to_remove_mirror = None;
                                let mut to_add_mirror = false;
                                let mirror_count = m.mirrors.len();
                                for j in 0..mirror_count {
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [450.0, 20.0],
                                            egui::TextEdit::singleline(&mut m.mirrors[j])
                                                .hint_text(
                                                    "例: https://ghproxy.net/https://github.com/*",
                                                ),
                                        );
                                        if ui.button("+").clicked() {
                                            to_add_mirror = true;
                                        }
                                        if mirror_count > 1 && ui.button("-").clicked() {
                                            to_remove_mirror = Some(j);
                                        }
                                    });
                                }
                                if to_add_mirror {
                                    m.mirrors.push(String::new());
                                }
                                if let Some(j) = to_remove_mirror {
                                    m.mirrors.remove(j);
                                }
                            });
                            ui.add_space(5.0);
                        }
                        if let Some(i) = to_remove {
                            self.ui_mirrors.remove(i);
                        }
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("添加新规则").clicked() {
                            self.ui_mirrors.push(mirror::MirrorConfig {
                                name: "新规则".to_string(),
                                target: "https://".to_string(),
                                mirrors: vec!["https://".to_string()],
                            });
                        }
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.button("保存并生效").clicked() {
                                    if let Ok(json) =
                                        serde_json::to_string_pretty(&self.ui_mirrors)
                                    {
                                        if mirror::save_mirrors(&json).is_ok() {
                                            self.is_editing_mirrors = false;
                                        }
                                    }
                                }
                            },
                        );
                    });
                });
            if !open {
                self.is_editing_mirrors = false;
            }
        }

        // ================== 主界面 ==================
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.heading(
                    egui::RichText::new(format!("🌊 {}", self.i18n.t("app.title")))
                        .size(24.0)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(format!("⚙️ {}", self.i18n.t("btn.settings")))
                                .min_size(egui::vec2(80.0, 28.0)),
                        )
                        .clicked()
                    {
                        self.is_settings_open = true;
                    }
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("v{}", updater::CURRENT_VERSION)).weak(),
                    );
                    if ui
                        .add(
                            egui::Button::new(self.i18n.t("btn.check_update"))
                                .min_size(egui::vec2(80.0, 28.0)),
                        )
                        .clicked()
                    {
                        let _ = self.send(&Command::CheckUpdate {
                            allow_alpha: self.allow_alpha,
                        });
                    }
                });
            });

            ui.add_space(10.0);

            if restarting {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(50, 50, 20))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            "⏳ 正在安装更新并重启，请稍候...",
                        );
                    });
                ui.add_space(10.0);
            }

            if let Some(err) = &fatal {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(60, 20, 20))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.colored_label(egui::Color32::RED, format!("❌ {}", err));
                    });
                ui.add_space(10.0);
            }

            if let Some((new_ver, download_url)) = update_opt {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(50, 50, 20))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                format!("🎉 发现新版本 v{}", new_ver),
                            );
                            if ui.button("立即更新并重启").clicked() {
                                let _ = self.send(&Command::InstallUpdate {
                                    url: download_url.clone(),
                                });
                            }
                        });
                    });
                ui.add_space(10.0);
            }

            if let Some(msg) = &action_msg {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.label(msg);
                    });
                ui.add_space(10.0);
            }

            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(15.0))
                .show(ui, |ui| {
                    let available_width = ui.available_width();
                    let label_width = 70.0;
                    let input_width = available_width - label_width - 90.0;

                    egui::Grid::new("input_grid")
                        .num_columns(3)
                        .spacing([10.0, 15.0])
                        .show(ui, |ui| {
                            ui.label(self.i18n.t("label.download_url"));
                            let url_res = ui.add_sized(
                                [input_width, 28.0],
                                egui::TextEdit::singleline(&mut self.url)
                                    .hint_text("HTTP / Magnet / FTP"),
                            );
                            ui.end_row();
                            if url_res.changed() {
                                if let Some(filename) =
                                    task::extract_filename_from_url(&self.url)
                                {
                                    self.file_name = filename;
                                }
                            }

                            ui.label(self.i18n.t("label.save_to"));
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [input_width - 80.0, 28.0],
                                    egui::TextEdit::singleline(&mut self.save_dir),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(self.i18n.t("btn.select"))
                                            .min_size(egui::vec2(70.0, 28.0)),
                                    )
                                    .clicked()
                                {
                                    let mut dialog = rfd::FileDialog::new();
                                    if Path::new(&self.save_dir).exists() {
                                        dialog = dialog.set_directory(&self.save_dir);
                                    }
                                    if let Some(folder) = dialog.pick_folder() {
                                        self.save_dir = folder.to_string_lossy().to_string();
                                    }
                                }
                            });
                            ui.end_row();

                            ui.label(self.i18n.t("label.filename"));
                            ui.add_sized(
                                [input_width, 28.0],
                                egui::TextEdit::singleline(&mut self.file_name),
                            );
                            ui.end_row();

                            ui.label("哈希校验");
                            ui.add_sized(
                                [input_width, 28.0],
                                egui::TextEdit::singleline(&mut self.hash_input)
                                    .hint_text("可选：MD5 / SHA-1 / SHA-256"),
                            );
                            ui.end_row();
                        });
                });

            ui.add_space(20.0);

            let is_running = snapshot
                .as_ref()
                .map_or(false, |t| t.state == TaskUiState::Running);

            ui.horizontal(|ui| {
                let total_width = 260.0;
                ui.add_space((ui.available_width() - total_width) / 2.0);

                let btn_text = if is_running {
                    egui::RichText::new("正在下载...").color(egui::Color32::GRAY)
                } else {
                    egui::RichText::new(self.i18n.t("btn.start_download")).strong()
                };

                let start_btn = egui::Button::new(btn_text)
                    .fill(if is_running {
                        egui::Color32::from_rgb(40, 40, 40)
                    } else {
                        egui::Color32::from_rgb(0, 120, 215)
                    })
                    .min_size(egui::vec2(120.0, 36.0));

                if ui
                    .add_enabled(!is_running && !restarting, start_btn)
                    .clicked()
                {
                    let raw_url = self.url.clone();
                    if let Err(e) = engine::validate_download_url(&raw_url) {
                        let mut s = self.shared.lock().unwrap();
                        s.fatal = Some(e.to_string());
                        ctx.request_repaint();
                    } else {
                        let task_id = format!(
                            "gui-{}-{}",
                            SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(0),
                            TASK_COUNTER.fetch_add(1, Ordering::Relaxed)
                        );

                        {
                            let mut s = self.shared.lock().unwrap();
                            s.tasks.insert(
                                task_id.clone(),
                                TaskView {
                                    state: TaskUiState::Running,
                                    status: self.i18n.t("status.connecting"),
                                    ..Default::default()
                                },
                            );
                            s.action_message = None;
                        }

                        let expected_hash = if self.hash_input.trim().is_empty() {
                            None
                        } else {
                            Some(self.hash_input.trim().to_string())
                        };

                        let cmd = if let Some(eng) = task::determine_engine(&raw_url) {
                            Command::StartPlugin {
                                task_id: task_id.clone(),
                                engine: eng.to_string(),
                                url: raw_url,
                                dir: self.save_dir.clone(),
                                expected_hash,
                            }
                        } else {
                            Command::StartDownload {
                                task_id: task_id.clone(),
                                url: raw_url,
                                dir: self.save_dir.clone(),
                                filename: self.file_name.clone(),
                                use_mirror: self.use_mirror,
                                expected_hash,
                            }
                        };

                        if let Err(e) = self.send(&cmd) {
                            let mut s = self.shared.lock().unwrap();
                            if let Some(t) = s.tasks.get_mut(&task_id) {
                                t.state = TaskUiState::Failed;
                                t.error = Some(format!("发送命令失败: {}", e));
                            }
                        }
                        self.current_task_id = Some(task_id);
                    }
                }

                if ui
                    .add(
                        egui::Button::new(self.i18n.t("btn.open_folder"))
                            .min_size(egui::vec2(120.0, 36.0)),
                    )
                    .clicked()
                {
                    let _ = paths::open_in_system(&self.save_dir);
                }
            });

            ui.add_space(20.0);

            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(15.0))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let Some(view) = snapshot else {
                        ui.label(self.i18n.t("status.ready"));
                        return;
                    };
                    match view.state {
                        TaskUiState::Failed => {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    egui::Color32::RED,
                                    self.i18n.t("status.failed"),
                                );
                                if let Some(e) = &view.error {
                                    ui.label(egui::RichText::new(e).weak());
                                }
                                if ui.button("重试").clicked() {
                                    self.current_task_id = None;
                                }
                            });
                        }
                        TaskUiState::Done => {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    egui::Color32::GREEN,
                                    self.i18n.t("status.completed"),
                                );
                                if let Some(path) = &view.path {
                                    let p = PathBuf::from(path);
                                    let ext = p
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .unwrap_or("file")
                                        .to_uppercase();
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .button(format!("⚡ 智能执行 .{}", ext))
                                                .clicked()
                                            {
                                                let _ = self.send(&Command::RunPostAction {
                                                    path: path.clone(),
                                                });
                                            }
                                        },
                                    );
                                }
                            });
                            
                            if let Some(ref hash_res) = view.hash_result {
                                ui.add_space(5.0);
                                match hash_res {
                                    HashStatus::Verified { algorithm, hash } => {
                                        ui.colored_label(egui::Color32::GREEN, format!("✅ {} 校验通过: {}", algorithm, hash));
                                    }
                                    HashStatus::Mismatch { expected, actual } => {
                                        ui.colored_label(egui::Color32::RED, format!("❌ 校验失败!\n预期: {}\n实际: {}", expected, actual));
                                    }
                                    HashStatus::Unsupported { expected, error } => {
                                        ui.colored_label(egui::Color32::YELLOW, format!("⚠️ 无法校验 {}: {}", expected, error));
                                    }
                                }
                            }
                        }
                        _ => {
                            let progress_bar = egui::ProgressBar::new(view.progress)
                                .animate(true)
                                .show_percentage()
                                .desired_height(20.0);
                            ui.add(progress_bar);
                            ui.add_space(5.0);
                            ui.label(&view.status);
                        }
                    }
                });
        });
        if repaint_needed {
            ctx.request_repaint();
        }
    }
}

fn endpoint_path() -> PathBuf {
    paths::get_config_dir().join("core.endpoint")
}

fn try_connect() -> Option<TcpStream> {
    let addr: SocketAddr = std::fs::read_to_string(endpoint_path())
        .ok()?
        .trim()
        .parse()
        .ok()?;
    TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()
}

fn launch_core() -> anyhow::Result<()> {
    let exe = std::env::current_exe()?
        .parent()
        .ok_or_else(|| anyhow::anyhow!("无法获取程序目录"))?
        .join(if cfg!(windows) { "jituan.exe" } else { "jituan" });
    if !exe.exists() {
        anyhow::bail!("找不到主程序 {}", exe.display());
    }
    std::process::Command::new(exe).arg("--no-gui").spawn()?;
    Ok(())
}

fn connect_to_core() -> anyhow::Result<TcpStream> {
    if let Some(s) = try_connect() {
        return Ok(s);
    }
    launch_core()?;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(s) = try_connect() {
            return Ok(s);
        }
    }
    anyhow::bail!("主程序启动超时（10 秒）")
}

fn handshake(stream: &mut TcpStream) -> anyhow::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;

    let hello = serde_json::to_string(&Command::Hello {
        protocol_version: PROTOCOL_VERSION,
    })?;
    stream.write_all(hello.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => anyhow::bail!("主程序未响应握手"),
            Ok(1) => {
                if byte[0] == b'\n' {
                    break;
                }
                buf.push(byte[0]);
            }
            Ok(_) => unreachable!(),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                anyhow::bail!("等待握手响应超时")
            }
            Err(e) => anyhow::bail!("读取握手响应失败: {}", e),
        }
    }

    stream.set_read_timeout(None)?;
    let line = String::from_utf8(buf)?;
    match serde_json::from_str::<Event>(line.trim())? {
        Event::HelloAck {
            protocol_version, ..
        } if protocol_version == PROTOCOL_VERSION => Ok(()),
        Event::Fatal { error } => anyhow::bail!("{}", error),
        _ => anyhow::bail!("协议握手失败"),
    }
}

fn apply_event(state: &mut SharedState, ev: Event) -> bool {
    match ev {
        Event::Progress {
            task_id,
            progress,
            status,
        } => {
            let t = state.tasks.entry(task_id).or_default();
            t.progress = progress;
            t.status = status;
            if t.state == TaskUiState::Idle {
                t.state = TaskUiState::Running;
            }
        }
        Event::Done { task_id, path, hash_status } => {
            let t = state.tasks.entry(task_id).or_default();
            t.progress = 1.0;
            t.state = TaskUiState::Done;
            t.path = Some(path);
            t.hash_result = hash_status;
        }
        Event::Failed { task_id, error } => {
            let t = state.tasks.entry(task_id).or_default();
            t.state = TaskUiState::Failed;
            t.error = Some(error);
        }
        Event::UpdateCheckResult { available } => {
            state.update_available = available;
            state.is_checking_update = false;
        }
        Event::Restarting => {
            state.restarting = true;
            return true;
        }
        Event::ActionDone { ok, message } => {
            state.action_message =
                Some(format!("{} {}", if ok { "✅" } else { "❌" }, message));
        }
        Event::HelloAck { .. } => {}
        Event::Fatal { error } => {
            state.fatal = Some(error);
        }
    }
    false
}

fn show_fatal_error(msg: &str) {
    eprintln!("{}", msg);
    let _ = rfd::MessageDialog::new()
        .set_title("汲湍启动失败")
        .set_description(msg)
        .set_level(rfd::MessageLevel::Error)
        .show();
}

fn main() -> eframe::Result<()> {
    let mut stream = match connect_to_core() {
        Ok(s) => s,
        Err(e) => {
            show_fatal_error(&format!("无法连接到汲湍主程序：{}", e));
            return Ok(());
        }
    };

    if let Err(e) = handshake(&mut stream) {
        show_fatal_error(&format!("与主程序通信失败：{}", e));
        return Ok(());
    }

    let read_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(e) => {
            show_fatal_error(&format!("无法建立读取通道：{}", e));
            return Ok(());
        }
    };

    let shared = Arc::new(StdMutex::new(SharedState::default()));
    let shared_clone = shared.clone();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([600.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "汲湍",
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(30, 30, 30);
            visuals.widgets.inactive.rounding = egui::Rounding::same(6.0);
            visuals.widgets.hovered.rounding = egui::Rounding::same(6.0);
            visuals.widgets.active.rounding = egui::Rounding::same(6.0);
            visuals.window_rounding = egui::Rounding::same(10.0);
            cc.egui_ctx.set_visuals(visuals);

            let mut fonts = egui::FontDefinitions::default();
            let app_settings = settings::load_settings();
            let mut loaded = false;

            if let Some(custom_path) = app_settings.custom_font_path {
                if let Ok(font_data) = std::fs::read(&custom_path) {
                    fonts
                        .font_data
                        .insert("custom".to_owned(), egui::FontData::from_owned(font_data));
                    fonts
                        .families
                        .get_mut(&egui::FontFamily::Proportional)
                        .unwrap()
                        .insert(0, "custom".to_owned());
                    fonts
                        .families
                        .get_mut(&egui::FontFamily::Monospace)
                        .unwrap()
                        .insert(0, "custom".to_owned());
                    loaded = true;
                }
            }

            if !loaded {
                #[cfg(target_os = "windows")]
                let font_path = "C:\\Windows\\Fonts\\msyh.ttc";
                #[cfg(target_os = "macos")]
                let font_path = "/System/Library/Fonts/PingFang.ttc";
                #[cfg(target_os = "linux")]
                let font_path = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc";

                if let Ok(font_data) = std::fs::read(font_path) {
                    fonts.font_data.insert(
                        "sys_font".to_owned(),
                        egui::FontData::from_owned(font_data),
                    );
                    fonts
                        .families
                        .get_mut(&egui::FontFamily::Proportional)
                        .unwrap()
                        .insert(0, "sys_font".to_owned());
                    fonts
                        .families
                        .get_mut(&egui::FontFamily::Monospace)
                        .unwrap()
                        .insert(0, "sys_font".to_owned());
                }
            }

            cc.egui_ctx.set_fonts(fonts);

            let ctx_clone = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(read_stream);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            if let Ok(ev) = serde_json::from_str::<Event>(trimmed) {
                                let should_exit =
                                    apply_event(&mut shared_clone.lock().unwrap(), ev);
                                ctx_clone.request_repaint();
                                if should_exit {
                                    std::thread::sleep(Duration::from_millis(300));
                                    ctx_clone.send_viewport_cmd(egui::ViewportCommand::Close);
                                    return;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                shared_clone.lock().unwrap().fatal =
                    Some("与主程序连接已断开".to_string());
                ctx_clone.request_repaint();
            });

            Ok(Box::new(JituanApp::new(stream, shared)))
        }),
    )
}
