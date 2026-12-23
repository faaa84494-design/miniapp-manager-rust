//! 配置读写模块：管理小程序项目列表、工具路径、环境提示及主题。
//! @author cn

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 测试环境编译脚本
pub const MODE_TEST: &str = "wx-test";
/// 生产环境编译脚本
pub const MODE_PROD: &str = "wx-prod";
/// 默认 HBuilderX 安装目录（留空，首次运行请在设置中配置）
pub const DEFAULT_HBUILDER_ROOT: &str = "";
/// 默认微信开发者工具 CLI 路径（留空，首次运行请在设置中配置）
pub const DEFAULT_DEVTOOL_CLI: &str = "";

static PROJECT_SEQ: AtomicU64 = AtomicU64::new(0);

/// 生成项目唯一标识。 @author cn
pub fn generate_project_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = PROJECT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("p{:x}{:x}", nanos, seq)
}

/// 单个小程序项目配置
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    /// 项目唯一标识，用于状态与日志文件名
    #[serde(rename = "Id")]
    pub id: String,
    /// 项目显示名称
    #[serde(rename = "Name")]
    pub name: String,
    /// 项目源码根目录
    #[serde(rename = "Path")]
    pub path: String,
    /// 当前编译环境：wx-test / wx-prod
    #[serde(rename = "Mode")]
    pub mode: String,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            path: String::new(),
            mode: MODE_TEST.to_string(),
        }
    }
}

impl ProjectConfig {
    /// 创建带默认名称的空项目。 @author cn
    pub fn empty_with_name(name: &str) -> Self {
        Self {
            id: generate_project_id(),
            name: name.to_string(),
            path: String::new(),
            mode: MODE_TEST.to_string(),
        }
    }

    /// 规范化项目字段并补全缺失的 Id 和环境。 @author cn
    pub fn normalize(&mut self) {
        if self.id.trim().is_empty() {
            self.id = generate_project_id();
        }
        self.name = self.name.trim().to_string();
        self.path = self.path.trim().to_string();
        if self.mode != MODE_PROD {
            self.mode = MODE_TEST.to_string();
        }
    }

    /// 获取项目编译产物目录（与 HBuilderX 运行到小程序模拟器一致）。 @author cn
    pub fn output_dir(&self) -> PathBuf {
        PathBuf::from(&self.path)
            .join("unpackage")
            .join("dist")
            .join("dev")
            .join("mp-weixin")
    }
}

/// 应用配置
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 小程序项目列表
    #[serde(rename = "Projects")]
    pub projects: Vec<ProjectConfig>,
    /// HBuilderX 安装根目录
    #[serde(rename = "HBuilderRoot")]
    pub hbuilder_root: String,
    /// 微信开发者工具 cli.bat 路径
    #[serde(rename = "DevToolCli")]
    pub devtool_cli: String,
    /// 测试环境 API 提示（可选，仅用于界面展示）
    #[serde(rename = "TestApi")]
    pub test_api: String,
    /// 生产环境 API 提示（可选，仅用于界面展示）
    #[serde(rename = "ProdApi")]
    pub prod_api: String,
    /// 主题：light / dark
    #[serde(rename = "Theme")]
    pub theme: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            hbuilder_root: DEFAULT_HBUILDER_ROOT.to_string(),
            devtool_cli: DEFAULT_DEVTOOL_CLI.to_string(),
            test_api: String::new(),
            prod_api: String::new(),
            theme: "light".to_string(),
        }
    }
}

impl Config {
    /// 读取配置文件；不存在或解析失败时返回默认配置。 @author cn
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Config>(&text).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    /// 保存配置文件（UTF-8 无 BOM），自动创建父目录。 @author cn
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let text = serde_json::to_string_pretty(self).unwrap_or_default();
        fs::write(path, text)
    }

    /// 规范化所有配置字段。 @author cn
    pub fn normalize(&mut self) {
        self.hbuilder_root = self.hbuilder_root.trim().to_string();
        self.devtool_cli = self.devtool_cli.trim().to_string();
        self.test_api = self.test_api.trim().to_string();
        self.prod_api = self.prod_api.trim().to_string();
        let mut seen_ids = HashSet::new();
        for project in &mut self.projects {
            project.normalize();
            while !seen_ids.insert(project.id.clone()) {
                project.id = generate_project_id();
            }
        }
    }

    /// 当前是否深色主题。 @author cn
    pub fn is_dark(&self) -> bool {
        self.theme.eq_ignore_ascii_case("dark")
    }

    /// 自动探测本机工具路径，仅补全空白字段，不覆盖已有配置。 @author cn
    pub fn fill_missing_tool_paths(&mut self) -> Vec<&'static str> {
        let mut filled = Vec::new();
        if self.hbuilder_root.trim().is_empty() {
            if let Some(path) = detect_hbuilder_root() {
                self.hbuilder_root = path;
                filled.push("HBuilderX");
            }
        }
        if self.devtool_cli.trim().is_empty() {
            if let Some(path) = detect_devtool_cli() {
                self.devtool_cli = path;
                filled.push("微信开发者工具 CLI");
            }
        }
        filled
    }
}

/// 自动探测本机 HBuilderX 安装目录。 @author cn
pub fn detect_hbuilder_root() -> Option<String> {
    detect_hbuilder_root_impl()
}

/// 自动探测本机微信开发者工具 cli.bat 路径。 @author cn
pub fn detect_devtool_cli() -> Option<String> {
    detect_devtool_cli_impl()
}

/// 校验目录是否为可用的 HBuilderX 安装根目录。 @author cn
fn is_valid_hbuilder_root(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    path.join("plugins").join("node").join("node.exe").is_file()
        || path.join("plugins").join("uniapp-cli-vite").is_dir()
}

/// 校验路径是否为可用的微信开发者工具 cli.bat。 @author cn
fn is_valid_devtool_cli(path: &Path) -> bool {
    path.is_file()
}

/// 从命令行或图标路径中提取 exe 路径。 @author cn
fn extract_exe_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    let unquoted = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        trimmed
    };
    let lower = unquoted.to_lowercase();
    if let Some(pos) = lower.find(".exe") {
        let end = pos + 4;
        return Some(PathBuf::from(&unquoted[..end]));
    }
    if !unquoted.is_empty() && !unquoted.contains(' ') {
        return Some(PathBuf::from(unquoted));
    }
    None
}

/// 展开路径中的 %VAR% 环境变量。 @author cn
fn expand_env_vars(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(rel) = chars[i + 1..].iter().position(|&c| c == '%') {
                let name: String = chars[i + 1..i + 1 + rel].iter().collect();
                if !name.is_empty() {
                    if let Ok(value) = std::env::var(&name) {
                        out.push_str(&value);
                        i = i + 1 + rel + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(windows)]
mod win_detect {
    use super::*;
    use std::ptr;

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_MORE_DATA: i32 = 234;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            lpsubkey: *const u16,
            uloptions: u32,
            samdesired: u32,
            phkresult: *mut isize,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
        fn RegQueryValueExW(
            hkey: isize,
            lpvaluename: *const u16,
            lpreserved: *mut u32,
            lptype: *mut u32,
            lpdata: *mut u8,
            lpcbdata: *mut u32,
        ) -> i32;
        fn RegEnumKeyExW(
            hkey: isize,
            dwindex: u32,
            lpname: *mut u16,
            lpcchname: *mut u32,
            lpreserved: *mut u32,
            lpclass: *mut u16,
            lpcchclass: *mut u32,
            lpftlastwritetime: *mut u64,
        ) -> i32;
    }

    struct RegKey(isize);

    impl Drop for RegKey {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    /// 将字符串转换为以 0 结尾的宽字符数组。 @author cn
    fn to_wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 打开注册表子键。 @author cn
    fn open_key(root: isize, subkey: &str) -> Option<RegKey> {
        let wide = to_wide(subkey);
        let mut handle: isize = 0;
        let rc = unsafe {
            RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_READ, &mut handle)
        };
        if rc == ERROR_SUCCESS {
            Some(RegKey(handle))
        } else {
            None
        }
    }

    /// 读取注册表字符串值（name 为 None 时读取默认值）。 @author cn
    fn read_string(key: &RegKey, name: Option<&str>) -> Option<String> {
        let name_wide = name.map(to_wide);
        let name_ptr = name_wide
            .as_ref()
            .map(|v| v.as_ptr())
            .unwrap_or(ptr::null());
        let mut kind: u32 = 0;
        let mut size: u32 = 0;
        let rc = unsafe {
            RegQueryValueExW(
                key.0,
                name_ptr,
                ptr::null_mut(),
                &mut kind,
                ptr::null_mut(),
                &mut size,
            )
        };
        if rc != ERROR_SUCCESS && rc != ERROR_MORE_DATA {
            return None;
        }
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return None;
        }
        if size == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u8; size as usize];
        let rc = unsafe {
            RegQueryValueExW(
                key.0,
                name_ptr,
                ptr::null_mut(),
                &mut kind,
                buf.as_mut_ptr(),
                &mut size,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let units: Vec<u16> = buf
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..end]);
        Some(expand_env_vars(&text))
    }

    /// 枚举注册表子键名称。 @author cn
    fn subkey_names(key: &RegKey) -> Vec<String> {
        let mut names = Vec::new();
        let mut index: u32 = 0;
        loop {
            let mut buf = [0u16; 260];
            let mut len = buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    key.0,
                    index,
                    buf.as_mut_ptr(),
                    &mut len,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if rc != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
            index += 1;
        }
        names
    }

    /// 从命令行中提取目录（如卸载命令）。 @author cn
    fn path_dir_from_command(raw: &str) -> Option<PathBuf> {
        let exe = extract_exe_path(raw)?;
        exe.parent().map(|p| p.to_path_buf())
    }

    /// 从注册表卸载信息中查找匹配名称的安装目录与可执行文件路径。 @author cn
    fn registry_uninstall_paths(
        name_matches: impl Fn(&str) -> bool,
    ) -> Vec<(Option<PathBuf>, Option<PathBuf>)> {
        let mut result = Vec::new();
        let roots = [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER];
        let uninstall_keys = [
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ];
        for root in roots {
            for base in uninstall_keys {
                let Some(key) = open_key(root, base) else {
                    continue;
                };
                for child in subkey_names(&key) {
                    let Some(sub) = open_key(root, &format!("{}\\{}", base, child)) else {
                        continue;
                    };
                    let display_name = read_string(&sub, Some("DisplayName")).unwrap_or_default();
                    if !name_matches(&display_name) {
                        continue;
                    }
                    let dir = read_string(&sub, Some("InstallLocation"))
                        .map(|v| PathBuf::from(v.trim().trim_matches('"')));
                    let icon = read_string(&sub, Some("DisplayIcon"))
                        .and_then(|v| extract_exe_path(&v));
                    let uninstall = read_string(&sub, Some("UninstallString"))
                        .and_then(|v| path_dir_from_command(&v));
                    result.push((dir, icon.or_else(|| uninstall.map(|d| d.join("app.exe")))));
                }
            }
        }
        result
    }

    /// 获取常见安装根目录（各盘符根目录、Program Files、用户目录）。 @author cn
    fn common_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
            if let Ok(value) = std::env::var(key) {
                if !value.trim().is_empty() {
                    let base = PathBuf::from(value);
                    roots.push(base.clone());
                    if key == "LOCALAPPDATA" {
                        roots.push(base.join("Programs"));
                    }
                }
            }
        }
        for letter in b'C'..=b'Z' {
            let drive = PathBuf::from(format!("{}:\\", letter as char));
            if drive.exists() {
                roots.push(drive.join("Program Files"));
                roots.push(drive.join("Program Files (x86)"));
                roots.push(drive);
            }
        }
        roots
    }

    /// 探测 HBuilderX 根目录。 @author cn
    pub fn detect_hbuilder_root() -> Option<String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for (dir, _) in registry_uninstall_paths(|name| name.to_lowercase().contains("hbuilder")) {
            if let Some(dir) = dir {
                candidates.push(dir);
            }
        }
        for root in common_roots() {
            candidates.push(root.join("HBuilderX"));
        }
        candidates
            .into_iter()
            .find(|path| is_valid_hbuilder_root(path))
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// 在 Tencent 目录下查找微信开发者工具 cli.bat。 @author cn
    fn find_cli_under_tencent(tencent_dir: &Path) -> Option<PathBuf> {
        let entries = fs::read_dir(tencent_dir).ok()?;
        let mut dirs: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            }
        }
        for dir in dirs {
            let cli = dir.join("cli.bat");
            if is_valid_devtool_cli(&cli) {
                return Some(cli);
            }
        }
        None
    }

    /// 探测微信开发者工具 cli.bat 路径。 @author cn
    pub fn detect_devtool_cli() -> Option<String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        let names = [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER];
        let vendor_keys = [
            "SOFTWARE\\WOW6432Node\\Tencent\\微信web开发者工具",
            "SOFTWARE\\Tencent\\微信web开发者工具",
            "SOFTWARE\\WOW6432Node\\Tencent\\微信开发者工具",
            "SOFTWARE\\Tencent\\微信开发者工具",
        ];
        for root in names {
            for key_path in vendor_keys {
                if let Some(key) = open_key(root, key_path) {
                    if let Some(exe) = read_string(&key, None).and_then(|v| extract_exe_path(&v)) {
                        if let Some(parent) = exe.parent() {
                            candidates.push(parent.join("cli.bat"));
                        }
                    }
                }
            }
        }
        for (dir, icon) in registry_uninstall_paths(|name| {
            let lower = name.to_lowercase();
            name.contains("微信开发者工具")
                || name.contains("微信web开发者工具")
                || lower.contains("wechat devtools")
                || lower.contains("wechatdevtools")
        }) {
            if let Some(dir) = dir {
                candidates.push(dir.join("cli.bat"));
            }
            if let Some(icon) = icon {
                if let Some(parent) = icon.parent() {
                    candidates.push(parent.join("cli.bat"));
                }
            }
        }
        let folder_names = ["微信web开发者工具", "微信开发者工具"];
        for root in common_roots() {
            candidates.push(root.join("Tencent").join(folder_names[0]).join("cli.bat"));
            candidates.push(root.join("Tencent").join(folder_names[1]).join("cli.bat"));
            if let Some(cli) = find_cli_under_tencent(&root.join("Tencent")) {
                candidates.push(cli);
            }
        }
        candidates
            .into_iter()
            .find(|path| is_valid_devtool_cli(path))
            .map(|path| path.to_string_lossy().into_owned())
    }
}

#[cfg(windows)]
fn detect_hbuilder_root_impl() -> Option<String> {
    win_detect::detect_hbuilder_root()
}

#[cfg(windows)]
fn detect_devtool_cli_impl() -> Option<String> {
    win_detect::detect_devtool_cli()
}

#[cfg(not(windows))]
fn detect_hbuilder_root_impl() -> Option<String> {
    None
}

#[cfg(not(windows))]
fn detect_devtool_cli_impl() -> Option<String> {
    None
}
