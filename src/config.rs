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
}
