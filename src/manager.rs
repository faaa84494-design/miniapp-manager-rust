//! 核心业务模块：进程管理、脱离 HBuilderX 的 uni-app 编译、微信开发者工具控制。
//! @author cn

use crate::config::{Config, ProjectConfig};
use chrono::Local;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// 创建后台进程时隐藏控制台窗口
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 编译完成标记
const BUILD_COMPLETE_MARKER: &str = "Build complete. Watching for changes";

/// 规范项目 Id 作为状态与日志文件名。 @author cn
fn state_key(id: &str) -> String {
    let key: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if key.is_empty() {
        "project".to_string()
    } else {
        key
    }
}

/// 应用路径信息（全部以 exe 所在目录为基准）
#[derive(Clone, Debug)]
pub struct AppPaths {
    pub dir: PathBuf,
}

impl AppPaths {
    /// 根据当前 exe 路径构造应用路径。 @author cn
    pub fn from_exe_dir() -> Self {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        Self { dir }
    }

    /// 配置文件路径。 @author cn
    pub fn config_file(&self) -> PathBuf {
        self.dir.join("miniapp-config.json")
    }

    /// 状态目录。 @author cn
    pub fn state_dir(&self) -> PathBuf {
        self.dir.join("miniapp-state")
    }

    /// 编译状态文件路径。 @author cn
    pub fn state_file(&self, project_id: &str) -> PathBuf {
        self.state_dir()
            .join(format!("compile_{}.json", state_key(project_id)))
    }

    /// 编译标准输出日志。 @author cn
    pub fn out_log(&self, project_id: &str) -> PathBuf {
        self.state_dir()
            .join(format!("compile_{}.out.log", state_key(project_id)))
    }

    /// 编译标准错误日志。 @author cn
    pub fn err_log(&self, project_id: &str) -> PathBuf {
        self.state_dir()
            .join(format!("compile_{}.err.log", state_key(project_id)))
    }

    /// 确保状态目录存在。 @author cn
    pub fn ensure_state_dir(&self) {
        let _ = fs::create_dir_all(self.state_dir());
    }
}

/// 编译状态文件
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct CompileState {
    #[serde(rename = "Project")]
    pub project: String,
    #[serde(rename = "Pid")]
    pub pid: u32,
    #[serde(rename = "Mode")]
    pub mode: String,
    #[serde(rename = "StartedAt")]
    pub started_at: String,
}

/// 单个项目的运行状态
#[derive(Clone, Debug)]
pub struct ProjectStatus {
    pub id: String,
    pub name: String,
    pub running: bool,
    pub pid: Option<u32>,
    pub mode: String,
    pub started_at: String,
    pub mem_mb: u64,
    pub out_dir: PathBuf,
}

/// 非本工具启动的遗留 uni-app 编译进程
#[derive(Clone, Debug)]
pub struct LegacyProc {
    pub pid: u32,
    pub mem_mb: u64,
}

/// 状态快照（由后台线程定时推送）
#[derive(Clone, Debug, Default)]
pub struct StatusSnapshot {
    pub projects: Vec<ProjectStatus>,
    pub legacy: Vec<LegacyProc>,
}

/// 日志级别
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
}

/// 一条日志
#[derive(Clone, Debug)]
pub struct LogEntry {
    pub level: Level,
    pub text: String,
}

/// 后台任务发给界面的消息
pub enum AppMsg {
    Log(LogEntry),
    Status(StatusSnapshot),
    /// None 表示全局操作（如清理遗留进程），Some 为项目 Id
    Finished(Option<String>),
}

/// 界面触发的动作
#[derive(Clone, Debug)]
pub enum Action {
    Start { mode: String, open_devtools: bool },
    Stop,
    Restart { mode: String, open_devtools: bool },
    OpenDevTools,
    CloseDevTools,
    ShowLog,
}

/// 日志上报器：向界面发送日志并触发重绘
#[derive(Clone)]
pub struct Reporter {
    tx: Sender<AppMsg>,
    ctx: egui::Context,
}

impl Reporter {
    /// 创建上报器。 @author cn
    pub fn new(tx: Sender<AppMsg>, ctx: egui::Context) -> Self {
        Self { tx, ctx }
    }

    /// 发送一条日志。 @author cn
    pub fn log(&self, level: Level, msg: impl Into<String>) {
        let text = format!("[{}] {}", Local::now().format("%H:%M:%S"), msg.into());
        let _ = self.tx.send(AppMsg::Log(LogEntry { level, text }));
        self.ctx.request_repaint();
    }
}

/// 刷新进程列表（仅获取名称与内存，再按需读取 node 进程命令行，减少开销）。 @author cn
fn refresh_system(sys: &mut System) {
    let base = ProcessRefreshKind::nothing().with_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, base);
    let node_pids: Vec<Pid> = sys
        .processes()
        .iter()
        .filter(|(_, proc)| {
            proc.name()
                .to_string_lossy()
                .eq_ignore_ascii_case("node.exe")
        })
        .map(|(pid, _)| *pid)
        .collect();
    if !node_pids.is_empty() {
        let cmd_kind = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&node_pids), false, cmd_kind);
    }
}

/// 判断进程是否为 uni-app（Vite）编译 node 进程。 @author cn
fn is_uni_process(proc: &sysinfo::Process) -> bool {
    if !proc
        .name()
        .to_string_lossy()
        .eq_ignore_ascii_case("node.exe")
    {
        return false;
    }
    let args = proc.cmd();
    let has_plugin = args
        .iter()
        .any(|arg| arg.to_string_lossy().contains("vite-plugin-uni"));
    if !has_plugin {
        return false;
    }
    args.iter().any(|arg| {
        let text = arg.to_string_lossy();
        text.contains("bin\\uni.js") || text.contains("bin/uni.js")
    })
}

/// 解析状态文件。 @author cn
fn read_state(path: &Path) -> Option<CompileState> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<CompileState>(&text).ok()
}

/// 写入状态文件。 @author cn
fn write_state(paths: &AppPaths, project: &ProjectConfig, pid: u32, mode: &str) {
    paths.ensure_state_dir();
    let state = CompileState {
        project: project.name.clone(),
        pid,
        mode: mode.to_string(),
        started_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&state) {
        let _ = fs::write(paths.state_file(&project.id), text);
    }
}

/// 删除状态文件。 @author cn
fn remove_state(paths: &AppPaths, project_id: &str) {
    let _ = fs::remove_file(paths.state_file(project_id));
}

/// 判断指定 PID 是否存活。 @author cn
fn pid_alive(sys: &mut System, pid: u32) -> bool {
    refresh_system(sys);
    sys.process(Pid::from_u32(pid)).is_some()
}

/// 终止指定 PID。 @author cn
fn kill_pid(sys: &mut System, pid: u32) -> bool {
    refresh_system(sys);
    match sys.process(Pid::from_u32(pid)) {
        Some(p) => p.kill(),
        None => false,
    }
}

/// 收集所有配置项目已登记且存活的受管编译 PID，避免误杀其他项目。 @author cn
fn managed_pids(sys: &System, paths: &AppPaths, cfg: &Config) -> Vec<u32> {
    let mut list = Vec::new();
    for project in &cfg.projects {
        if let Some(st) = read_state(&paths.state_file(&project.id)) {
            if sys.process(Pid::from_u32(st.pid)).is_some() && !list.contains(&st.pid) {
                list.push(st.pid);
            }
        }
    }
    list
}

/// 停止遗留的外部 uni-app 编译进程（排除受管 PID）。 @author cn
fn stop_legacy(sys: &mut System, paths: &AppPaths, cfg: &Config) -> Vec<u32> {
    refresh_system(sys);
    let keep = managed_pids(sys, paths, cfg);
    let mut targets = Vec::new();
    for (pid, proc) in sys.processes() {
        let pid_u = pid.as_u32();
        if keep.contains(&pid_u) {
            continue;
        }
        if is_uni_process(proc) {
            targets.push(pid_u);
        }
    }
    let mut killed = Vec::new();
    for pid in targets {
        if kill_pid(sys, pid) {
            killed.push(pid);
        }
    }
    killed
}

/// 使用已有进程表采集状态快照，避免频繁创建 System 造成内存反复分配。 @author cn
fn collect_status_with_system(
    cfg: &Config,
    paths: &AppPaths,
    sys: &mut System,
) -> StatusSnapshot {
    refresh_system(sys);
    let managed = managed_pids(sys, paths, cfg);
    let mut projects = Vec::new();
    for project in &cfg.projects {
        let mut status = ProjectStatus {
            id: project.id.clone(),
            name: project.name.clone(),
            running: false,
            pid: None,
            mode: String::new(),
            started_at: String::new(),
            mem_mb: 0,
            out_dir: project.output_dir(),
        };
        if let Some(st) = read_state(&paths.state_file(&project.id)) {
            if let Some(p) = sys.process(Pid::from_u32(st.pid)) {
                status.running = true;
                status.pid = Some(st.pid);
                status.mode = st.mode;
                status.started_at = st.started_at;
                status.mem_mb = p.memory() / 1024 / 1024;
            }
        }
        projects.push(status);
    }
    let mut legacy = Vec::new();
    for (pid, proc) in sys.processes() {
        let pid_u = pid.as_u32();
        if managed.contains(&pid_u) {
            continue;
        }
        if is_uni_process(proc) {
            legacy.push(LegacyProc {
                pid: pid_u,
                mem_mb: proc.memory() / 1024 / 1024,
            });
        }
    }
    StatusSnapshot { projects, legacy }
}

/// 采集当前状态快照（供界面定时刷新使用）。 @author cn
pub fn collect_status(cfg: &Config, paths: &AppPaths) -> StatusSnapshot {
    let mut sys = System::new();
    collect_status_with_system(cfg, paths, &mut sys)
}

/// 读取文件尾部若干行。 @author cn
fn tail_lines(path: &Path, max_lines: usize) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(max_lines);
    all[start..].iter().map(|s| s.to_string()).collect()
}

/// 打印项目的编译日志尾部到界面日志区。 @author cn
fn show_log_tail(paths: &AppPaths, project: &ProjectConfig, reporter: &Reporter) {
    let out = tail_lines(&paths.out_log(&project.id), 25);
    let err = tail_lines(&paths.err_log(&project.id), 25);
    let name = &project.name;
    reporter.log(Level::Info, format!("===== {} 标准输出尾部 =====", name));
    if out.is_empty() {
        reporter.log(Level::Info, "(无)");
    } else {
        for line in out {
            reporter.log(Level::Info, line);
        }
    }
    reporter.log(Level::Info, format!("===== {} 错误输出尾部 =====", name));
    if err.is_empty() {
        reporter.log(Level::Info, "(无)");
    } else {
        for line in err {
            reporter.log(Level::Info, line);
        }
    }
}

/// 调用微信开发者工具 CLI。 @author cn
fn invoke_devtools_cli(cli: &Path, action: &str, out_dir: &Path) -> Result<String, String> {
    if !cli.exists() {
        return Err(format!("未找到微信开发者工具 CLI：{}", cli.display()));
    }
    if !out_dir.exists() {
        return Err(format!("编译产物目录不存在：{}", out_dir.display()));
    }
    let mut cmd = Command::new("cmd.exe");
    cmd.arg("/D")
        .arg("/S")
        .arg("/C")
        .raw_arg(format!(
            "\"\"{}\" {} --project \"{}\"\"",
            cli.display(),
            action,
            out_dir.display()
        ));
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = cmd
        .output()
        .map_err(|e| format!("执行微信开发者工具 CLI 失败：{}", e))?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let text = text.trim().to_string();
    if output.status.success() {
        Ok(text)
    } else {
        Err(if text.is_empty() {
            format!("微信开发者工具 CLI 返回失败状态：{}", output.status)
        } else {
            text
        })
    }
}

/// 打开微信开发者工具并载入项目。 @author cn
fn open_devtools(cfg: &Config, project: &ProjectConfig, reporter: &Reporter) -> bool {
    let out_dir = project.output_dir();
    let cli = Path::new(&cfg.devtool_cli);
    reporter.log(
        Level::Info,
        format!("[微信开发者工具] 打开项目：{}", out_dir.display()),
    );
    match invoke_devtools_cli(cli, "open", &out_dir) {
        Ok(msg) => {
            if !msg.is_empty() {
                reporter.log(Level::Info, msg);
            }
            reporter.log(Level::Success, "[微信开发者工具] 打开成功");
            true
        }
        Err(err) => {
            reporter.log(Level::Error, format!("[微信开发者工具] 打开失败：{}", err));
            false
        }
    }
}

/// 关闭微信开发者工具中指定项目的窗口。 @author cn
fn close_devtools(cfg: &Config, project: &ProjectConfig, reporter: &Reporter) -> bool {
    let out_dir = project.output_dir();
    let cli = Path::new(&cfg.devtool_cli);
    reporter.log(
        Level::Info,
        format!("[微信开发者工具] 关闭项目：{}", out_dir.display()),
    );
    match invoke_devtools_cli(cli, "close", &out_dir) {
        Ok(msg) => {
            if !msg.is_empty() {
                reporter.log(Level::Info, msg);
            }
            reporter.log(Level::Success, "[微信开发者工具] 已关闭项目窗口");
            true
        }
        Err(err) => {
            reporter.log(Level::Error, format!("[微信开发者工具] 关闭失败：{}", err));
            false
        }
    }
}

/// 等待编译完成（检测日志标记或进程提前退出）。 @author cn
fn wait_compile_complete(
    paths: &AppPaths,
    project_id: &str,
    pid: u32,
    reporter: &Reporter,
) -> bool {
    let mut sys = System::new();
    let deadline = Instant::now() + Duration::from_secs(180);
    let out_log = paths.out_log(project_id);
    loop {
        thread::sleep(Duration::from_millis(450));
        if let Ok(content) = fs::read(&out_log) {
            if String::from_utf8_lossy(&content).contains(BUILD_COMPLETE_MARKER) {
                return true;
            }
        }
        if !pid_alive(&mut sys, pid) {
            if let Ok(content) = fs::read(&out_log) {
                if String::from_utf8_lossy(&content).contains(BUILD_COMPLETE_MARKER) {
                    return true;
                }
            }
            reporter.log(Level::Error, "[错误] 编译进程已提前退出");
            return false;
        }
        if Instant::now() >= deadline {
            reporter.log(Level::Error, "[错误] 等待编译完成超时（180s）");
            return false;
        }
    }
}

/// 启动指定项目的编译。 @author cn
fn start_project(
    cfg: &Config,
    paths: &AppPaths,
    project: &ProjectConfig,
    mode: &str,
    open_devtools_after: bool,
    force: bool,
    reporter: &Reporter,
) {
    let name = project.name.as_str();
    let root = PathBuf::from(&project.path);
    let out_dir = project.output_dir();
    let node_exe = Path::new(&cfg.hbuilder_root)
        .join("plugins")
        .join("node")
        .join("node.exe");
    let uni_cli = Path::new(&cfg.hbuilder_root)
        .join("plugins")
        .join("uniapp-cli-vite")
        .join("node_modules")
        .join("@dcloudio")
        .join("vite-plugin-uni")
        .join("bin")
        .join("uni.js");

    if !root.exists() {
        reporter.log(
            Level::Error,
            format!("[错误] 项目目录不存在：{}", root.display()),
        );
        return;
    }
    if !node_exe.exists() {
        reporter.log(
            Level::Error,
            format!("[错误] 未找到 HBuilderX 自带 node：{}", node_exe.display()),
        );
        return;
    }
    if !uni_cli.exists() {
        reporter.log(
            Level::Error,
            format!("[错误] 未找到 uni-app 编译器入口：{}", uni_cli.display()),
        );
        return;
    }

    paths.ensure_state_dir();
    let mut sys = System::new();

    // 1. 检查本项目是否已有受管编译进程
    if let Some(state) = read_state(&paths.state_file(&project.id)) {
        if pid_alive(&mut sys, state.pid) {
            if !force {
                reporter.log(
                    Level::Success,
                    format!(
                        "[提示] {} 已在编译运行中（PID={}，Mode={}）",
                        name, state.pid, state.mode
                    ),
                );
                if open_devtools_after {
                    open_devtools(cfg, project, reporter);
                }
                return;
            }
            reporter.log(
                Level::Warn,
                format!("[重启] 先停止已有编译进程 PID={}", state.pid),
            );
            kill_pid(&mut sys, state.pid);
            remove_state(paths, &project.id);
            thread::sleep(Duration::from_millis(800));
        }
    }

    // 2. 清理遗留的外部编译进程，避免重复编译
    let killed = stop_legacy(&mut sys, paths, cfg);
    if !killed.is_empty() {
        let list = killed
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        reporter.log(
            Level::Warn,
            format!("[清理] 已终止遗留的 uni-app 编译进程：{}", list),
        );
        thread::sleep(Duration::from_millis(800));
    }

    // 3. 准备日志文件与环境变量
    let out_log = paths.out_log(&project.id);
    let err_log = paths.err_log(&project.id);
    let out_file = match fs::File::create(&out_log) {
        Ok(f) => f,
        Err(e) => {
            reporter.log(Level::Error, format!("[错误] 创建编译日志失败：{}", e));
            return;
        }
    };
    let err_file = match fs::File::create(&err_log) {
        Ok(f) => f,
        Err(e) => {
            reporter.log(Level::Error, format!("[错误] 创建错误日志失败：{}", e));
            return;
        }
    };

    reporter.log(
        Level::Info,
        format!(
            "[编译] {} | Mode={} | 产物={}",
            name,
            mode,
            out_dir.display()
        ),
    );

    let mut cmd = Command::new(&node_exe);
    cmd.arg("--max-old-space-size=3072")
        .arg("--no-warnings")
        .arg(&uni_cli)
        .arg("-p")
        .arg("mp-weixin")
        .current_dir(&root)
        .env("HX_APP_ROOT", &cfg.hbuilder_root)
        .env("RUN_BY_HBUILDERX", "true")
        .env("VITE_ROOT_DIR", &root)
        .env("UNI_INPUT_DIR", &root)
        .env("UNI_OUTPUT_DIR", &out_dir)
        .env("UNI_SCRIPT", mode)
        .env("NODE_ENV", "development")
        .env_remove("HBuilderProcessId")
        .stdin(Stdio::null())
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file));
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            reporter.log(Level::Error, format!("[错误] 启动编译进程失败：{}", e));
            return;
        }
    };
    let pid = child.id();
    drop(child);

    write_state(paths, project, pid, mode);
    reporter.log(
        Level::Info,
        format!("[编译] 已启动，PID={}，等待编译完成（最长 180s）...", pid),
    );

    if !wait_compile_complete(paths, &project.id, pid, reporter) {
        reporter.log(Level::Error, "[错误] 编译失败，日志尾部如下：");
        let out = tail_lines(&out_log, 20);
        let err = tail_lines(&err_log, 20);
        for line in out.into_iter().chain(err.into_iter()) {
            reporter.log(Level::Error, line);
        }
        if !pid_alive(&mut sys, pid) {
            remove_state(paths, &project.id);
        }
        return;
    }

    reporter.log(Level::Success, format!("[编译] 完成，PID={}", pid));
    if open_devtools_after {
        open_devtools(cfg, project, reporter);
    }
}

/// 停止指定项目的编译进程并关闭对应开发者工具窗口。 @author cn
fn stop_project(cfg: &Config, paths: &AppPaths, project: &ProjectConfig, reporter: &Reporter) {
    let name = project.name.as_str();
    let mut sys = System::new();
    let mut stopped: Vec<u32> = Vec::new();

    if let Some(state) = read_state(&paths.state_file(&project.id)) {
        if pid_alive(&mut sys, state.pid) && kill_pid(&mut sys, state.pid) {
            stopped.push(state.pid);
        }
        remove_state(paths, &project.id);
    }

    // 清理遗留/外部编译进程，保留其他项目的受管进程
    let legacy = stop_legacy(&mut sys, paths, cfg);
    for pid in legacy {
        if !stopped.contains(&pid) {
            stopped.push(pid);
        }
    }

    if stopped.is_empty() {
        reporter.log(Level::Info, format!("[停止] {} 未发现正在运行的编译进程", name));
    } else {
        let list = stopped
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        reporter.log(Level::Warn, format!("[停止] 已终止编译进程：{}", list));
    }

    close_devtools(cfg, project, reporter);
}

/// 清理所有非受管的遗留编译进程。 @author cn
pub fn cleanup_legacy(cfg: &Config, paths: &AppPaths, reporter: &Reporter) {
    let mut sys = System::new();
    let killed = stop_legacy(&mut sys, paths, cfg);
    if killed.is_empty() {
        reporter.log(Level::Info, "[清理] 未发现遗留的 uni-app 编译进程");
    } else {
        let list = killed
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        reporter.log(
            Level::Warn,
            format!("[清理] 已终止遗留编译进程：{}", list),
        );
    }
}

/// 在后台线程执行一次项目动作，完成后向界面发送 Finished 消息。 @author cn
pub fn spawn_action(
    cfg: Config,
    paths: AppPaths,
    project: ProjectConfig,
    action: Action,
    reporter: Reporter,
    tx: Sender<AppMsg>,
) {
    thread::spawn(move || {
        match action {
            Action::Start {
                mode,
                open_devtools,
            } => start_project(
                &cfg,
                &paths,
                &project,
                &mode,
                open_devtools,
                false,
                &reporter,
            ),
            Action::Stop => stop_project(&cfg, &paths, &project, &reporter),
            Action::Restart {
                mode,
                open_devtools,
            } => {
                stop_project(&cfg, &paths, &project, &reporter);
                thread::sleep(Duration::from_millis(800));
                start_project(
                    &cfg,
                    &paths,
                    &project,
                    &mode,
                    open_devtools,
                    true,
                    &reporter,
                );
            }
            Action::OpenDevTools => {
                open_devtools(&cfg, &project, &reporter);
            }
            Action::CloseDevTools => {
                close_devtools(&cfg, &project, &reporter);
            }
            Action::ShowLog => {
                show_log_tail(&paths, &project, &reporter);
            }
        }
        let _ = tx.send(AppMsg::Finished(Some(project.id.clone())));
    });
}

/// 在后台线程清理遗留编译进程。 @author cn
pub fn spawn_cleanup_legacy(
    cfg: Config,
    paths: AppPaths,
    reporter: Reporter,
    tx: Sender<AppMsg>,
) {
    thread::spawn(move || {
        cleanup_legacy(&cfg, &paths, &reporter);
        let _ = tx.send(AppMsg::Finished(None));
    });
}

/// 启动状态轮询线程，定时把状态快照推送给界面。 @author cn
pub fn spawn_status_thread(tx: Sender<AppMsg>, ctx: egui::Context) {
    thread::spawn(move || {
        let paths = AppPaths::from_exe_dir();
        let mut sys = System::new();
        loop {
            // 直接读取 exe 目录配置，保证设置修改后立即生效
            let cfg = Config::load(&paths.config_file());
            let snapshot = collect_status_with_system(&cfg, &paths, &mut sys);
            if tx.send(AppMsg::Status(snapshot)).is_err() {
                break;
            }
            ctx.request_repaint();
            thread::sleep(Duration::from_millis(1500));
        }
    });
}
