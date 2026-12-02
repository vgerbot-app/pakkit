//! Remote, explicitly user-confirmed open-source software installations.
//!
//! This module is deliberately independent of GPUI and package-manager
//! backends. A complete index/category document set is accepted only as a
//! whole; no entry from an invalid set is executed or displayed.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::backends::exec;

mod github;
pub mod install;
pub mod package_manager;
pub mod portable;
pub mod resolver;

pub use resolver::{OpenSourceResolutionState, ResolvedOpenSourceInstall};

pub const DEFAULT_CATALOG_URL: &str = "https://raw.githubusercontent.com/vgerbot-app/winget-gui/opensource-catalog/catalog/index.json";
const CATALOG_LIMIT: u64 = 4 * 1024 * 1024;
const DOWNLOAD_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
const OPENSOURCE_CATEGORY_ICONS: &[&str] = &[
    "code", "cpu", "driver", "file", "flask", "gamepad", "media", "network", "office", "package",
    "shield", "wrench",
];

#[derive(Debug, thiserror::Error)]
pub enum OpenSourceError {
    #[error("目录 JSON 无效：{0}")]
    Json(#[from] serde_json::Error),
    #[error("目录校验失败：{0}")]
    Validation(String),
    #[error("目录请求失败：{0}")]
    CatalogRequest(String),
    #[error("最新版请求失败：{0}")]
    ResolveRequest(String),
    #[error("最新版解析失败：{0}")]
    Resolve(String),
    #[error("下载失败：{0}")]
    Download(String),
    #[error("文件操作失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("进程执行失败：{0}")]
    Process(String),
    #[error("无法打开目标：{0}")]
    Open(#[source] std::io::Error),
}

impl OpenSourceError {
    pub fn localized(&self) -> String {
        self.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenSourceCatalog {
    pub schema_version: u32,
    pub catalog_version: String,
    pub homepage: String,
    pub submission_url: String,
    pub categories: Vec<OpenSourceCategory>,
    pub apps: Vec<OpenSourceApp>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenSourceCatalogIndex {
    schema_version: u32,
    catalog_version: String,
    homepage: String,
    submission_url: String,
    categories: Vec<OpenSourceCategory>,
}

#[derive(Debug, Deserialize)]
struct OpenSourceCategoryCatalog {
    apps: Vec<OpenSourceApp>,
}

impl OpenSourceCatalogIndex {
    fn validate_categories(&self) -> Result<(), OpenSourceError> {
        if self.schema_version != 3 {
            return Err(OpenSourceError::Validation(format!(
                "不支持的 schemaVersion {}",
                self.schema_version
            )));
        }
        if self.catalog_version.trim().is_empty() {
            return Err(OpenSourceError::Validation(
                "catalogVersion 不能为空".to_owned(),
            ));
        }
        let mut ids = HashSet::new();
        for category in &self.categories {
            if !valid_id(&category.id) || !ids.insert(&category.id) {
                return Err(OpenSourceError::Validation(format!(
                    "无效或重复分类 ID {}",
                    category.id
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSourceCategory {
    pub id: String,
    pub name: LocalizedText,
    pub description: LocalizedText,
    pub icon: String,
    pub accent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizedText {
    #[serde(rename = "zh-CN")]
    pub zh_cn: String,
    #[serde(rename = "zh-TW")]
    pub zh_tw: String,
    pub en: String,
    pub ja: String,
    pub ko: String,
}

impl LocalizedText {
    pub fn get(&self, language: &str) -> &str {
        match language {
            "zh-TW" => &self.zh_tw,
            "en" => &self.en,
            "ja" => &self.ja,
            "ko" => &self.ko,
            _ => &self.zh_cn,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenSourceApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub category: String,
    pub summary: LocalizedText,
    pub homepage: String,
    pub mark: String,
    pub accent: String,
    pub source_repository: String,
    pub license: String,
    pub license_url: String,
    pub variants: Vec<OpenSourceVariant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenSourceVariant {
    pub id: String,
    pub os: OpenSourceOs,
    pub architectures: Vec<OpenSourceArch>,
    pub requires_admin: bool,
    pub interactive: bool,
    pub note: LocalizedText,
    pub source_url: String,
    pub method: OpenSourceMethod,
    #[serde(default)]
    pub detection: Option<OpenSourceDetection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenSourceOs {
    Linux,
    Windows,
    Macos,
}

impl OpenSourceOs {
    pub const ALL: [Self; 3] = [Self::Linux, Self::Windows, Self::Macos];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Linux => "Linux",
            Self::Windows => "Windows",
            Self::Macos => "macOS",
        }
    }
    pub fn host() -> Option<Self> {
        match std::env::consts::OS {
            "linux" => Some(Self::Linux),
            "windows" => Some(Self::Windows),
            "macos" => Some(Self::Macos),
            _ => None,
        }
    }
}

impl std::fmt::Display for OpenSourceOs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenSourceArch {
    X86_64,
    Aarch64,
}

impl OpenSourceArch {
    pub const ALL: [Self; 2] = [Self::X86_64, Self::Aarch64];
    pub const fn label(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "ARM64",
        }
    }
    pub fn host() -> Option<Self> {
        match std::env::consts::ARCH {
            "x86_64" => Some(Self::X86_64),
            "aarch64" => Some(Self::Aarch64),
            _ => None,
        }
    }
}

impl std::fmt::Display for OpenSourceArch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum OpenSourceMethod {
    Script {
        shell: OpenSourceShell,
        command: String,
    },
    #[serde(rename_all = "camelCase")]
    PackageManager {
        manager: OpenSourcePackageManager,
        package_id: String,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        cask: bool,
    },
    #[serde(rename_all = "camelCase")]
    GithubRelease {
        repository: String,
        packages: Vec<resolver::OpenSourceReleasePackage>,
    },
    #[serde(rename_all = "camelCase")]
    Portable {
        url: String,
        file_name: String,
        sha256: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenSourcePackageManager {
    Winget,
    Brew,
    Flatpak,
    Npm,
}

impl OpenSourcePackageManager {
    pub const fn supports_os(self, os: OpenSourceOs) -> bool {
        match self {
            Self::Winget => matches!(os, OpenSourceOs::Windows),
            Self::Brew => matches!(os, OpenSourceOs::Macos),
            Self::Flatpak => matches!(os, OpenSourceOs::Linux),
            Self::Npm => matches!(os, OpenSourceOs::Windows | OpenSourceOs::Linux),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Winget => "winget",
            Self::Brew => "brew",
            Self::Flatpak => "flatpak",
            Self::Npm => "npm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenSourceShell {
    Sh,
    Powershell,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OpenSourceDetection {
    Command { program: String, args: Vec<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenSourceInstallState {
    Checking,
    Installed,
    NotInstalled,
    Unknown,
}

impl OpenSourceInstallState {
    pub fn label(self) -> String {
        match self {
            Self::Checking => tr!("opensource.state.checking"),
            Self::Installed => tr!("pkg.installed"),
            Self::NotInstalled => tr!("pkg.not_installed"),
            Self::Unknown => tr!("opensource.state.unknown"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenSourceLoadState {
    Loading,
    Ready,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenSourceCatalogState {
    pub status: OpenSourceLoadState,
    pub catalog: Option<OpenSourceCatalog>,
    pub query: String,
    pub category: Option<String>,
    pub os: Option<OpenSourceOs>,
    pub arch: Option<OpenSourceArch>,
    pub page: usize,
    pub installed: std::collections::HashMap<String, OpenSourceInstallState>,
    pub resolutions: std::collections::HashMap<String, OpenSourceResolutionState>,
}

impl Default for OpenSourceCatalogState {
    fn default() -> Self {
        Self {
            status: OpenSourceLoadState::Loading,
            catalog: None,
            query: String::new(),
            category: None,
            os: OpenSourceOs::host(),
            arch: OpenSourceArch::host(),
            page: 0,
            installed: std::collections::HashMap::new(),
            resolutions: std::collections::HashMap::new(),
        }
    }
}

pub fn parse_catalog(
    index_input: &str,
    category_inputs: &[(&str, &str)],
) -> Result<OpenSourceCatalog, OpenSourceError> {
    let index: OpenSourceCatalogIndex = serde_json::from_str(index_input)?;
    index.validate_categories()?;
    if category_inputs.len() != index.categories.len() {
        return Err(OpenSourceError::Validation(
            "分类文件数量与索引不一致".to_owned(),
        ));
    }
    let mut apps = Vec::new();
    for category in &index.categories {
        let mut matches = category_inputs.iter().filter(|(id, _)| *id == category.id);
        let Some((_, input)) = matches.next() else {
            return Err(OpenSourceError::Validation(format!(
                "分类 {} 的文件缺失",
                category.id
            )));
        };
        if matches.next().is_some() {
            return Err(OpenSourceError::Validation(format!(
                "分类 {} 的文件重复",
                category.id
            )));
        }
        let category_catalog: OpenSourceCategoryCatalog = serde_json::from_str(input)?;
        if let Some(app) = category_catalog
            .apps
            .iter()
            .find(|app| app.category != category.id)
        {
            return Err(OpenSourceError::Validation(format!(
                "软件 {} 与分类文件 {} 不匹配",
                app.id, category.id
            )));
        }
        apps.extend(category_catalog.apps);
    }
    let catalog = OpenSourceCatalog {
        schema_version: index.schema_version,
        catalog_version: index.catalog_version,
        homepage: index.homepage,
        submission_url: index.submission_url,
        categories: index.categories,
        apps,
    };
    validate_catalog(&catalog)?;
    Ok(catalog)
}

fn validate_catalog(catalog: &OpenSourceCatalog) -> Result<(), OpenSourceError> {
    let invalid = |message: String| Err(OpenSourceError::Validation(message));
    if catalog.schema_version != 3 {
        return invalid(format!("不支持的 schemaVersion {}", catalog.schema_version));
    }
    if catalog.catalog_version.trim().is_empty() {
        return invalid("catalogVersion 不能为空".to_owned());
    }
    validate_https(&catalog.homepage)?;
    validate_https(&catalog.submission_url)?;
    let categories: HashSet<&str> = catalog.categories.iter().map(|c| c.id.as_str()).collect();
    if categories.len() != catalog.categories.len() {
        return invalid("重复分类 ID".to_owned());
    }
    for category in &catalog.categories {
        if !valid_id(&category.id) {
            return invalid(format!("无效分类 ID {}", category.id));
        }
        if !OPENSOURCE_CATEGORY_ICONS.contains(&category.icon.as_str()) {
            return invalid(format!("分类 {} 使用了未知图标", category.id));
        }
        validate_accent(&category.accent)?;
    }
    let mut app_ids = HashSet::new();
    let mut variant_ids = HashSet::new();
    let mut coverage = HashSet::new();
    for app in &catalog.apps {
        if !valid_id(&app.id) || !app_ids.insert(&app.id) {
            return invalid(format!("无效或重复软件 ID {}", app.id));
        }
        if !categories.contains(app.category.as_str()) {
            return invalid(format!("软件 {} 的分类未定义", app.id));
        }
        if app.name.trim().is_empty() || app.publisher.trim().is_empty() {
            return invalid(format!("软件 {} 名称和开发者不能为空", app.id));
        }
        if app.mark.is_empty() || app.mark.chars().count() > 2 {
            return invalid(format!("软件 {} 的 mark 无效", app.id));
        }
        validate_https(&app.homepage)?;
        if app.source_repository.trim().is_empty() {
            return invalid(format!("软件 {} 的源码仓库不能为空", app.id));
        }
        validate_https(&app.source_repository).map_err(|error| {
            OpenSourceError::Validation(format!("软件 {} 的源码仓库无效：{error}", app.id))
        })?;
        validate_open_source_license(&app.license).map_err(|error| {
            OpenSourceError::Validation(format!(
                "软件 {} 的 SPDX 许可证表达式 {:?} 无效：{error}",
                app.id, app.license
            ))
        })?;
        validate_https(&app.license_url).map_err(|error| {
            OpenSourceError::Validation(format!("软件 {} 的许可证原文链接无效：{error}", app.id))
        })?;
        validate_accent(&app.accent)?;
        if app.variants.is_empty() {
            return invalid(format!("软件 {} 没有变体", app.id));
        }
        for variant in &app.variants {
            if !valid_id(&variant.id) || !variant_ids.insert(&variant.id) {
                return invalid(format!("无效或重复变体 ID {}", variant.id));
            }
            if variant.architectures.is_empty() {
                return invalid(format!("变体 {} 没有架构", variant.id));
            }
            for arch in &variant.architectures {
                if !coverage.insert((&app.id, variant.os, *arch)) {
                    return invalid(format!("软件 {} 的 OS/架构变体重复", app.id));
                }
            }
            validate_https(&variant.source_url)?;
            match &variant.method {
                OpenSourceMethod::Script { shell, command } => {
                    if command.trim().is_empty() {
                        return invalid(format!("变体 {} 的命令为空", variant.id));
                    }
                    let contains_sudo = command
                        .split(|c: char| c.is_whitespace() || "\"'();|&".contains(c))
                        .any(|part| part == "sudo");
                    if contains_sudo && (!variant.interactive || !variant.requires_admin) {
                        return invalid(format!(
                            "变体 {} 的 sudo 命令必须交互并请求权限",
                            variant.id
                        ));
                    }
                    if variant.os == OpenSourceOs::Windows && *shell != OpenSourceShell::Powershell
                        || variant.os != OpenSourceOs::Windows && *shell != OpenSourceShell::Sh
                    {
                        return invalid(format!("变体 {} 的 shell 与操作系统不匹配", variant.id));
                    }
                }
                OpenSourceMethod::PackageManager {
                    manager,
                    package_id,
                    source,
                    cask,
                } => {
                    if !manager.supports_os(variant.os) {
                        return invalid(format!("变体 {} 的包管理器与操作系统不匹配", variant.id));
                    }
                    if package_id.is_empty()
                        || package_id.len() > 256
                        || package_id.trim() != package_id
                        || package_id.chars().any(|character| {
                            character.is_control()
                                || matches!(
                                    character,
                                    ';' | '|' | '&' | '$' | '`' | '<' | '>' | '\n' | '\r'
                                )
                        })
                    {
                        return invalid(format!("变体 {} 的包 ID 无效", variant.id));
                    }
                    let expected_source = match manager {
                        OpenSourcePackageManager::Winget => Some("winget"),
                        OpenSourcePackageManager::Flatpak => Some("flathub"),
                        _ => None,
                    };
                    if source.as_deref() != expected_source
                        || (*cask && *manager != OpenSourcePackageManager::Brew)
                    {
                        return invalid(format!("变体 {} 的包管理器来源配置无效", variant.id));
                    }
                }
                OpenSourceMethod::GithubRelease {
                    repository,
                    packages,
                } => resolver::validate_release(repository, packages, variant)?,
                OpenSourceMethod::Portable {
                    url,
                    file_name,
                    sha256,
                } => {
                    validate_https(url)?;
                    validate_file_name(file_name)?;
                    if variant.os != OpenSourceOs::Windows
                        || !file_name.to_ascii_lowercase().ends_with(".exe")
                    {
                        return invalid(format!("变体 {} 的便携文件与操作系统不匹配", variant.id));
                    }
                    if sha256.len() != 64
                        || !sha256
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                    {
                        return invalid(format!("变体 {} 的 SHA-256 无效", variant.id));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Every license choice must name a current, OSI-approved SPDX license.
pub fn validate_open_source_license(expression: &str) -> Result<(), OpenSourceError> {
    if expression.trim().is_empty() {
        return Err(OpenSourceError::Validation(
            "SPDX 许可证表达式不能为空".to_owned(),
        ));
    }
    let parsed = spdx::Expression::parse(expression)
        .map_err(|error| OpenSourceError::Validation(format!("SPDX 解析失败：{error}")))?;
    for requirement in parsed.requirements() {
        if !requirement
            .req
            .license
            .id()
            .is_some_and(|id| id.is_osi_approved() && !id.is_deprecated())
        {
            return Err(OpenSourceError::Validation(format!(
                "SPDX 许可证必须未弃用且经 OSI 批准：{expression}"
            )));
        }
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn validate_https(value: &str) -> Result<(), OpenSourceError> {
    let parsed = url::Url::parse(value)
        .map_err(|_| OpenSourceError::Validation(format!("无效 URL {value}")))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(OpenSourceError::Validation(format!(
            "仅接受 HTTPS URL {value}"
        )));
    }
    Ok(())
}

fn validate_file_name(name: &str) -> Result<(), OpenSourceError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\'])
        || Path::new(name).file_name().and_then(|s| s.to_str()) != Some(name)
    {
        return Err(OpenSourceError::Validation(format!("非法文件名 {name}")));
    }
    Ok(())
}

fn validate_accent(value: &str) -> Result<(), OpenSourceError> {
    if value.len() != 7
        || !value.starts_with('#')
        || !value[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(OpenSourceError::Validation(format!("无效颜色 {value}")));
    }
    Ok(())
}

pub fn variant_for(
    app: &OpenSourceApp,
    os: OpenSourceOs,
    arch: OpenSourceArch,
) -> Option<&OpenSourceVariant> {
    app.variants
        .iter()
        .find(|v| v.os == os && v.architectures.contains(&arch))
}

pub fn visible_opensource_apps(state: &OpenSourceCatalogState) -> Vec<&OpenSourceApp> {
    visible_opensource_apps_for_language(state, "en")
}

/// Local filtering lives here so it never touches backend search. All
/// localized summaries participate, allowing regional aliases to work even
/// when they are not in the active UI language.
pub fn visible_opensource_apps_for_language<'a>(
    state: &'a OpenSourceCatalogState,
    _language: &str,
) -> Vec<&'a OpenSourceApp> {
    let Some(catalog) = &state.catalog else {
        return Vec::new();
    };
    let (Some(os), Some(arch)) = (state.os, state.arch) else {
        return Vec::new();
    };
    let query = state.query.trim().to_lowercase();
    catalog
        .apps
        .iter()
        .filter(|app| state.category.as_ref().is_none_or(|c| c == &app.category))
        .filter(|app| variant_for(app, os, arch).is_some())
        .filter(|app| {
            query.is_empty()
                || [
                    app.id.as_str(),
                    app.name.as_str(),
                    app.publisher.as_str(),
                    app.summary.zh_cn.as_str(),
                    app.summary.zh_tw.as_str(),
                    app.summary.en.as_str(),
                    app.summary.ja.as_str(),
                    app.summary.ko.as_str(),
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&query))
        })
        .collect()
}

/// Owned detection work for the currently rendered page. Any cached state,
/// including `Checking`, suppresses duplicate process launches.
pub fn pending_opensource_detections(
    apps: &[&OpenSourceApp],
    host_os: OpenSourceOs,
    host_arch: OpenSourceArch,
    installed: &std::collections::HashMap<String, OpenSourceInstallState>,
) -> Vec<(String, OpenSourceDetection)> {
    apps.iter()
        .filter_map(|app| variant_for(app, host_os, host_arch))
        .filter(|variant| !installed.contains_key(&variant.id))
        .filter_map(|variant| {
            variant
                .detection
                .clone()
                .map(|detection| (variant.id.clone(), detection))
        })
        .collect()
}

pub fn catalog_url() -> String {
    std::env::var("PAKKIT_OPENSOURCE_CATALOG_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_CATALOG_URL.to_owned())
}

fn agent(timeout: Duration, proxy: &str, allow_http: bool) -> Result<ureq::Agent, OpenSourceError> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .https_only(!allow_http)
        // Redirects are followed below so every target receives the same
        // HTTPS / explicit-loopback validation as the initial URL.
        .max_redirects(0);
    if !proxy.trim().is_empty() {
        let parsed = ureq::Proxy::new(proxy)
            .map_err(|error| OpenSourceError::CatalogRequest(error.to_string()))?;
        config = config.proxy(Some(parsed));
    }
    Ok(config.build().into())
}

fn get_following(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    allow_http: bool,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut current = url::Url::parse(url).map_err(|error| error.to_string())?;
    for _ in 0..=5 {
        if !valid_catalog_scheme(&current, allow_http) {
            return Err("请求或重定向目标不是 HTTPS（或显式允许的本机开发地址）".to_owned());
        }
        let mut request = agent.get(current.as_str());
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.call().map_err(|error| error.to_string())?;
        if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| "重定向缺少 Location".to_owned())?;
        current = current.join(location).map_err(|error| error.to_string())?;
    }
    Err("重定向超过 5 次".to_owned())
}

fn valid_catalog_scheme(url: &url::Url, development: bool) -> bool {
    if url.scheme() == "https" {
        return true;
    }
    development
        && url.scheme() == "http"
        && url.host_str().is_some_and(|host| {
            host.eq_ignore_ascii_case("localhost")
                || host
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

fn fetch_catalog_body(
    agent: &ureq::Agent,
    url: &url::Url,
    development: bool,
    remaining: &mut u64,
) -> Result<String, OpenSourceError> {
    let mut response = get_following(agent, url.as_str(), &[], development)
        .map_err(OpenSourceError::CatalogRequest)?;
    if !response.status().is_success() {
        return Err(OpenSourceError::CatalogRequest(format!(
            "HTTP {}",
            response.status()
        )));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(*remaining)
        .read_to_string()
        .map_err(|error| OpenSourceError::CatalogRequest(error.to_string()))?;
    *remaining = remaining
        .checked_sub(body.len() as u64)
        .ok_or_else(|| OpenSourceError::CatalogRequest("目录总大小超过 4 MiB".to_owned()))?;
    Ok(body)
}

pub fn fetch_catalog(url: &str, proxy: &str) -> Result<OpenSourceCatalog, OpenSourceError> {
    let parsed =
        url::Url::parse(url).map_err(|error| OpenSourceError::CatalogRequest(error.to_string()))?;
    let development = std::env::var_os("PAKKIT_OPENSOURCE_CATALOG_URL").is_some();
    if !valid_catalog_scheme(&parsed, development) {
        return Err(OpenSourceError::CatalogRequest(
            "目录只接受 HTTPS；开发 HTTP 必须使用显式本机覆盖地址".to_owned(),
        ));
    }
    let agent = agent(Duration::from_secs(15), proxy, development)?;
    let mut remaining = CATALOG_LIMIT;
    let index_body = fetch_catalog_body(&agent, &parsed, development, &mut remaining)?;
    let index: OpenSourceCatalogIndex = serde_json::from_str(&index_body)?;
    index.validate_categories()?;
    let mut category_inputs = Vec::with_capacity(index.categories.len());
    for category in &index.categories {
        let category_url = parsed
            .join(&format!("{}.json", category.id))
            .map_err(|error| OpenSourceError::CatalogRequest(error.to_string()))?;
        let body = fetch_catalog_body(&agent, &category_url, development, &mut remaining)?;
        category_inputs.push((category.id.as_str(), body));
    }
    let category_inputs = category_inputs
        .iter()
        .map(|(id, body)| (*id, body.as_str()))
        .collect::<Vec<_>>();
    parse_catalog(&index_body, &category_inputs)
}

pub fn detect_installation(detection: Option<&OpenSourceDetection>) -> OpenSourceInstallState {
    let Some(OpenSourceDetection::Command { program, args }) = detection else {
        return OpenSourceInstallState::Unknown;
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match exec::run_process(Path::new(program), &[], &args) {
        Ok(output) if output.status == 0 && !output.signal_terminated => {
            OpenSourceInstallState::Installed
        }
        Ok(output) if output.signal_terminated => OpenSourceInstallState::Unknown,
        Ok(_) | Err(_) => OpenSourceInstallState::NotInstalled,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenSourceOutcome {
    ScriptCompleted {
        log: String,
    },
    TerminalOpened,
    InstallerStarted {
        path: PathBuf,
    },
    PackageInstalled {
        path: PathBuf,
        log: String,
    },
    InstallerRebootRequired {
        path: PathBuf,
    },
    PackageManagerInstalled {
        manager: String,
        package_id: String,
        log: String,
    },
    PortableInstalled {
        path: PathBuf,
        launch_path: PathBuf,
    },
}

impl OpenSourceOutcome {
    pub fn downloaded_path(&self) -> Option<&Path> {
        match self {
            Self::InstallerStarted { path }
            | Self::PackageInstalled { path, .. }
            | Self::InstallerRebootRequired { path }
            | Self::PortableInstalled { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn should_detect(&self) -> bool {
        matches!(
            self,
            Self::ScriptCompleted { .. }
                | Self::PackageInstalled { .. }
                | Self::InstallerRebootRequired { .. }
                | Self::PackageManagerInstalled { .. }
                | Self::PortableInstalled { .. }
        )
    }
}

pub fn run_method(
    method: &OpenSourceMethod,
    variant: &OpenSourceVariant,
    interactive: bool,
    proxy: &str,
    allow_http: bool,
) -> Result<OpenSourceOutcome, OpenSourceError> {
    match method {
        OpenSourceMethod::Script { shell, command } => {
            if interactive {
                open_terminal(*shell, command)?;
                return Ok(OpenSourceOutcome::TerminalOpened);
            }
            let (program, args) = match shell {
                OpenSourceShell::Sh => ("sh", vec!["-c", command.as_str()]),
                OpenSourceShell::Powershell => (
                    "powershell",
                    vec![
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        command.as_str(),
                    ],
                ),
            };
            let output = exec::run_process(Path::new(program), &[], &args)
                .map_err(|error| OpenSourceError::Process(error.localized()))?;
            let log = output.combined();
            if output.status != 0 || output.signal_terminated {
                return Err(OpenSourceError::Process(format!(
                    "退出码 {}{}",
                    output.status,
                    if log.is_empty() {
                        String::new()
                    } else {
                        format!("\n{log}")
                    }
                )));
            }
            Ok(OpenSourceOutcome::ScriptCompleted { log })
        }
        OpenSourceMethod::PackageManager {
            manager,
            package_id,
            cask,
            ..
        } => package_manager::run(*manager, package_id, *cask),
        OpenSourceMethod::Portable {
            url,
            file_name,
            sha256,
        } => {
            let path = download_artifact(url, file_name, Some(sha256), None, proxy, allow_http)?;
            portable::install_fixed(variant, &path)
        }
        OpenSourceMethod::GithubRelease { .. } => Err(OpenSourceError::Process(
            "GitHub release 必须先解析并由用户确认".to_owned(),
        )),
    }
}

fn open_terminal(shell: OpenSourceShell, command: &str) -> Result<(), OpenSourceError> {
    #[cfg(target_os = "linux")]
    {
        if shell != OpenSourceShell::Sh {
            return Err(OpenSourceError::Process(
                "Linux 仅支持 sh 交互终端".to_owned(),
            ));
        }
        for (program, prefix) in [
            ("x-terminal-emulator", vec!["-e"]),
            ("gnome-terminal", vec!["--"]),
            ("konsole", vec!["-e"]),
            ("xterm", vec!["-e"]),
        ] {
            let mut args = prefix;
            args.extend(["sh", "-lc", command]);
            match Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .spawn()
            {
                Ok(_) => return Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(OpenSourceError::Open(error)),
            }
        }
        return Err(OpenSourceError::Process("未找到可用图形终端".to_owned()));
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!("tell application \"Terminal\" to do script {:?}", command);
        Command::new("osascript")
            .args(["-e", &script])
            .spawn()
            .map_err(OpenSourceError::Open)?;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args([
                "/c",
                "start",
                "",
                "powershell",
                "-NoExit",
                "-NoProfile",
                "-Command",
                command,
            ])
            .spawn()
            .map_err(OpenSourceError::Open)?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err(OpenSourceError::Process("此平台不支持交互终端".to_owned()))
}

pub fn download_artifact(
    url: &str,
    file_name: &str,
    expected_sha256: Option<&str>,
    expected_size: Option<u64>,
    proxy: &str,
    allow_http: bool,
) -> Result<PathBuf, OpenSourceError> {
    if allow_http {
        let parsed =
            url::Url::parse(url).map_err(|error| OpenSourceError::Download(error.to_string()))?;
        if parsed.scheme() == "http" {
            let loopback = parsed.host_str().is_some_and(|host| {
                host.eq_ignore_ascii_case("localhost")
                    || host
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
            });
            if !loopback {
                return Err(OpenSourceError::Download(
                    "开发 HTTP 下载只允许本机地址".to_owned(),
                ));
            }
        } else {
            validate_https(url)?;
        }
    } else {
        validate_https(url)?;
    }
    validate_file_name(file_name)?;
    let agent = agent(Duration::from_secs(30 * 60), proxy, allow_http)?;
    let mut response =
        get_following(&agent, url, &[], allow_http).map_err(OpenSourceError::Download)?;
    if !response.status().is_success() {
        return Err(OpenSourceError::Download(format!(
            "HTTP {}",
            response.status()
        )));
    }
    let dir = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .ok_or_else(|| OpenSourceError::Download("无法确定下载目录".to_owned()))?
        .join("Pakkit");
    std::fs::create_dir_all(&dir)?;
    let final_path = unique_path(&dir, file_name);
    let temp_path = final_path.with_extension(format!(
        "{}.part",
        final_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
    ));
    persist_download(
        &mut response,
        &temp_path,
        &final_path,
        expected_sha256,
        expected_size,
    )
}

fn persist_download(
    response: &mut ureq::http::Response<ureq::Body>,
    temp_path: &Path,
    final_path: &Path,
    expected_sha256: Option<&str>,
    expected_size: Option<u64>,
) -> Result<PathBuf, OpenSourceError> {
    match write_download(response, temp_path, expected_sha256, expected_size) {
        Ok(()) => {
            std::fs::rename(temp_path, final_path)?;
            Ok(final_path.to_owned())
        }
        Err(error) => {
            let _ = std::fs::remove_file(temp_path);
            Err(error)
        }
    }
}

fn write_download(
    response: &mut ureq::http::Response<ureq::Body>,
    path: &Path,
    expected_sha256: Option<&str>,
    expected_size: Option<u64>,
) -> Result<(), OpenSourceError> {
    let mut reader = response.body_mut().as_reader();
    let mut file = std::fs::File::create(path)?;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > DOWNLOAD_LIMIT {
            return Err(OpenSourceError::Download("文件超过 2 GiB 上限".to_owned()));
        }
        std::io::Write::write_all(&mut file, &buffer[..count])?;
        hasher.update(&buffer[..count]);
    }
    file.sync_all()?;
    if let Some(expected) = expected_size
        && total != expected
    {
        return Err(OpenSourceError::Download(format!(
            "文件大小不匹配：期望 {expected} 字节，实际 {total} 字节"
        )));
    }
    if let Some(expected) = expected_sha256 {
        let actual = hasher.finalize();
        let mut actual_hex = String::with_capacity(64);
        for byte in actual {
            let _ = write!(actual_hex, "{byte:02x}");
        }
        if actual_hex != expected {
            return Err(OpenSourceError::Download(format!(
                "SHA-256 不匹配：期望 {expected}，实际 {actual_hex}"
            )));
        }
    }
    Ok(())
}

fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let original = dir.join(file_name);
    if !original.exists() {
        return original;
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let extension = Path::new(file_name).extension().and_then(|s| s.to_str());
    for index in 1_u64.. {
        let name = match extension {
            Some(extension) => format!("{stem}-{index}.{extension}"),
            None => format!("{stem}-{index}"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

pub fn open_path(path: &Path) -> Result<(), OpenSourceError> {
    #[cfg(target_os = "linux")]
    let result = Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let result = Command::new("cmd")
        .args(["/c", "start", ""])
        .arg(path)
        .spawn();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let result: std::io::Result<std::process::Child> =
        Err(std::io::Error::other("no opener on this platform"));
    result.map(|_| ()).map_err(OpenSourceError::Open)
}

pub fn submission_url(
    base: &str,
    name: &str,
    source_repository: &str,
    license: &str,
    license_url: &str,
    install_url: &str,
    note: &str,
) -> Result<String, OpenSourceError> {
    if name.trim().is_empty() {
        return Err(OpenSourceError::Validation("软件名称不能为空".to_owned()));
    }
    validate_https(source_repository)?;
    validate_open_source_license(license)?;
    validate_https(license_url)?;
    validate_https(install_url)?;
    let mut url =
        url::Url::parse(base).map_err(|error| OpenSourceError::Validation(error.to_string()))?;
    if url.scheme() != "https" {
        return Err(OpenSourceError::Validation("提交地址必须为 HTTPS".to_owned()));
    }
    let body = format!(
        "软件名称：{name}\n源码仓库：{source_repository}\nSPDX 许可证：{license}\n许可证原文：{license_url}\n官方安装链接：{install_url}\n\n补充说明：\n{note}"
    );
    url.query_pairs_mut()
        .append_pair("title", &format!("开源软件提交：{name}"))
        .append_pair("body", &body);
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> LocalizedText {
        LocalizedText {
            zh_cn: "中文".to_owned(),
            zh_tw: "繁體".to_owned(),
            en: "English".to_owned(),
            ja: "日本語".to_owned(),
            ko: "한국어".to_owned(),
        }
    }

    fn fixture() -> String {
        serde_json::json!({
            "schemaVersion": 3,
            "catalogVersion": "test",
            "homepage": "https://example.com/catalog",
            "submissionUrl": "https://example.com/issues/new",
            "categories": [{"id":"dev","name":text(),"description":text(),"icon":"code","accent":"#4f8cff"}],
            "apps": [{
                "id":"test-app", "name":"Test App", "publisher":"Publisher", "category":"dev",
                "summary":text(), "homepage":"https://example.com", "mark":"T", "accent":"#70d6a2",
                "sourceRepository":"https://github.com/example/test-app", "license":"MIT", "licenseUrl":"https://raw.githubusercontent.com/example/test-app/main/LICENSE",
                "variants": [
                    {"id":"test-script","os":"linux","architectures":["x86_64","aarch64"],"requiresAdmin":false,"interactive":false,"note":text(),"sourceUrl":"https://example.com/install","method":{"type":"script","shell":"sh","command":"printf safe"},"detection":{"type":"command","program":"sh","args":["-c","exit 0"]}},
                    {"id":"test-artifact","os":"windows","architectures":["x86_64"],"requiresAdmin":false,"interactive":false,"note":text(),"sourceUrl":"https://example.com/install","method":{"type":"package_manager","manager":"winget","packageId":"Publisher.Test","source":"winget"}},
                    {"id":"test-page","os":"macos","architectures":["aarch64"],"requiresAdmin":false,"interactive":false,"note":text(),"sourceUrl":"https://example.com/install","method":{"type":"package_manager","manager":"brew","packageId":"test-app","cask":true}}
                ]
            }]
        }).to_string()
    }

    fn parse_fixture(input: &str) -> Result<OpenSourceCatalog, OpenSourceError> {
        let mut doc: serde_json::Value = serde_json::from_str(input)?;
        let apps = doc["apps"].take();
        let categories = doc["categories"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|category| category["id"].as_str())
            .map(|id| {
                let category_apps = apps
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|app| app["category"] == id)
                    .cloned()
                    .collect::<Vec<_>>();
                (id, serde_json::json!({ "apps": category_apps }).to_string())
            })
            .collect::<Vec<_>>();
        let index = doc.to_string();
        let category_inputs = categories
            .iter()
            .map(|(id, body)| (*id, body.as_str()))
            .collect::<Vec<_>>();
        parse_catalog(&index, &category_inputs)
    }

    fn github_doc() -> serde_json::Value {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        doc["apps"][0]["variants"][0]["method"] = serde_json::json!({
            "type": "github_release",
            "repository": "owner/repo",
            "packages": [{
                "format": "deb",
                "manager": "apt",
                "assets": {
                    "x86_64": "App-*-amd64.deb",
                    "aarch64": "App-*-arm64.deb"
                },
                "install": {"kind":"package"}
            }]
        });
        doc
    }

    #[test]
    fn webpage_and_download_only_methods_are_rejected() {
        for method in [
            serde_json::json!({"type":"opensource_page","url":"https://example.com"}),
            serde_json::json!({"type":"artifact","url":"https://example.com/test.exe","fileName":"test.exe","action":"run_installer"}),
            serde_json::json!({"type":"vendor_json_feed","url":"https://example.com/releases.json"}),
        ] {
            let mut doc = github_doc();
            doc["apps"][0]["variants"][0]["method"] = method;
            assert!(parse_fixture(&doc.to_string()).is_err());
        }
    }

    #[test]
    fn known_provider_configuration_is_strictly_validated() {
        assert!(parse_fixture(&github_doc().to_string()).is_ok());
        for (pointer, value) in [
            (
                "/apps/0/variants/0/method/repository",
                serde_json::json!("owner/repo/extra"),
            ),
            ("/apps/0/variants/0/method/packages", serde_json::json!([])),
        ] {
            let mut doc = github_doc();
            *doc.pointer_mut(pointer).expect("field") = value;
            assert!(parse_fixture(&doc.to_string()).is_err(), "{pointer}");
        }
        let mut unknown = github_doc();
        unknown["apps"][0]["variants"][0]["method"]["unknown"] = serde_json::json!(true);
        assert!(parse_fixture(&unknown.to_string()).is_err());

        let mut windows = github_doc();
        windows["apps"][0]["variants"][1]["method"] = serde_json::json!({
            "type": "github_release",
            "repository": "owner/repo",
            "packages": [{"format": "exe", "assets": {"x86_64": "App-*.exe"}, "install":"run_installer"}]
        });
        assert!(parse_fixture(&windows.to_string()).is_err());
        windows["apps"][0]["variants"][1]["method"]["packages"][0]["expectedSigner"] =
            serde_json::json!("CN=Publisher");
        assert!(parse_fixture(&windows.to_string()).is_ok());
    }

    #[test]
    fn valid_catalog_supports_all_methods_and_architectures() {
        let catalog = parse_fixture(&fixture()).expect("valid fixture");
        assert_eq!(catalog.apps.len(), 1);
        assert!(variant_for(&catalog.apps[0], OpenSourceOs::Linux, OpenSourceArch::Aarch64).is_some());
        assert_eq!(catalog.apps[0].summary.get("zh-CN"), "中文");
    }
    #[test]
    fn malformed_catalog_and_unmatched_filters_return_no_entries() {
        assert!(parse_fixture("{").is_err());
        let catalog = parse_fixture(&fixture()).expect("valid fixture");
        let mut state = OpenSourceCatalogState {
            status: OpenSourceLoadState::Ready,
            catalog: Some(catalog),
            query: "not-present".to_owned(),
            ..OpenSourceCatalogState::default()
        };
        assert!(visible_opensource_apps(&state).is_empty());
        state.query.clear();
        state.os = Some(OpenSourceOs::Windows);
        state.arch = Some(OpenSourceArch::Aarch64);
        assert!(visible_opensource_apps(&state).is_empty());
        state.catalog = None;
        assert!(visible_opensource_apps(&state).is_empty());
    }

    #[test]
    fn http_catalog_requires_explicit_loopback_development_mode() {
        let local = url::Url::parse("http://127.0.0.1:8765/catalog.json").expect("URL");
        let remote = url::Url::parse("http://example.com/catalog.json").expect("URL");
        let secure = url::Url::parse("https://example.com/catalog.json").expect("URL");
        assert!(!valid_catalog_scheme(&local, false));
        assert!(!valid_catalog_scheme(&remote, true));
        assert!(valid_catalog_scheme(&local, true));
        assert!(valid_catalog_scheme(&secure, false));
    }

    fn response(data: &[u8]) -> ureq::http::Response<ureq::Body> {
        ureq::http::Response::builder()
            .status(200)
            .body(ureq::Body::builder().data(data))
            .expect("test response")
    }

    fn test_path(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "pakkit-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn verified_download_checks_size_and_hash_and_removes_partial_files() {
        let payload = b"verified package";
        let hash = format!("{:x}", Sha256::digest(payload));
        let temp = test_path("download").with_extension("deb.part");
        let final_path = temp.with_extension("deb");
        persist_download(
            &mut response(payload),
            &temp,
            &final_path,
            Some(&hash),
            Some(payload.len() as u64 + 1),
        )
        .expect_err("wrong size must fail");
        assert!(!temp.exists());
        assert!(!final_path.exists());

        persist_download(
            &mut response(payload),
            &temp,
            &final_path,
            Some(&"0".repeat(64)),
            Some(payload.len() as u64),
        )
        .expect_err("wrong hash must fail");
        assert!(!temp.exists());
        assert!(!final_path.exists());

        let saved = persist_download(
            &mut response(payload),
            &temp,
            &final_path,
            Some(&hash),
            Some(payload.len() as u64),
        )
        .expect("valid package");
        assert_eq!(std::fs::read(&saved).expect("saved package"), payload);
        std::fs::remove_file(saved).expect("remove test package");
    }

    #[test]
    fn redirects_cannot_expand_loopback_http_permission() {
        use std::io::{Read as _, Write as _};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("local listener");
        let address = listener.local_addr().expect("local address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("local request");
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request).expect("read request");
            stream
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: http://example.com/package.deb\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .expect("write redirect");
        });
        let agent = agent(Duration::from_secs(2), "", true).expect("agent");
        let result = get_following(&agent, &format!("http://{address}/package.deb"), &[], true);
        server.join().expect("server thread");
        assert!(result.is_err());
    }

    #[test]
    fn only_completed_installations_trigger_detection() {
        assert!(
            OpenSourceOutcome::PackageInstalled {
                path: PathBuf::from("a.deb"),
                log: String::new(),
            }
            .should_detect()
        );
        assert!(
            OpenSourceOutcome::InstallerRebootRequired {
                path: PathBuf::from("a.msi"),
            }
            .should_detect()
        );
        assert!(
            !OpenSourceOutcome::InstallerStarted {
                path: PathBuf::from("a.exe"),
            }
            .should_detect()
        );
        assert!(
            OpenSourceOutcome::PortableInstalled {
                path: PathBuf::from("apps/a"),
                launch_path: PathBuf::from("bin/a"),
            }
            .should_detect()
        );
        assert!(
            OpenSourceOutcome::PackageManagerInstalled {
                manager: "flatpak".to_owned(),
                package_id: "org.example.App".to_owned(),
                log: String::new(),
            }
            .should_detect()
        );
    }

    #[test]
    fn package_manager_architecture_remains_catalog_owned() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        doc["apps"][0]["variants"][1]["architectures"] = serde_json::json!(["aarch64"]);
        doc["apps"][0]["variants"][1]["method"]["packageId"] =
            serde_json::json!("Publisher.TestArm");
        let catalog = parse_fixture(&doc.to_string()).expect("valid catalog");
        let variant = variant_for(&catalog.apps[0], OpenSourceOs::Windows, OpenSourceArch::Aarch64)
            .expect("variant");
        assert!(
            matches!(&variant.method, OpenSourceMethod::PackageManager { package_id, .. } if package_id == "Publisher.TestArm")
        );
    }

    #[test]
    fn invalid_catalog_is_rejected_as_a_whole() {
        for (pointer, value) in [
            ("/schemaVersion", serde_json::json!(1)),
            ("/apps/0/homepage", serde_json::json!("http://example.com")),
            (
                "/apps/0/variants/1/method/packageId",
                serde_json::json!("bad;command"),
            ),
            (
                "/apps/0/variants/1/method/manager",
                serde_json::json!("apt"),
            ),
        ] {
            let mut value_doc: serde_json::Value =
                serde_json::from_str(&fixture()).expect("fixture");
            *value_doc.pointer_mut(pointer).expect("field") = value;
            assert!(parse_fixture(&value_doc.to_string()).is_err(), "{pointer}");
        }
    }

    #[test]
    fn duplicate_coverage_is_rejected() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        let variant = doc["apps"][0]["variants"][0].clone();
        doc["apps"][0]["variants"]
            .as_array_mut()
            .expect("variants")
            .push(variant);
        assert!(parse_fixture(&doc.to_string()).is_err());
    }

    #[test]
    fn missing_detection_is_unknown_and_command_exit_is_definitive() {
        assert_eq!(detect_installation(None), OpenSourceInstallState::Unknown);
        let installed = OpenSourceDetection::Command {
            program: "sh".to_owned(),
            args: vec!["-c".to_owned(), "exit 0".to_owned()],
        };
        let missing = OpenSourceDetection::Command {
            program: "sh".to_owned(),
            args: vec!["-c".to_owned(), "exit 1".to_owned()],
        };
        let spawn = OpenSourceDetection::Command {
            program: "/definitely/not/a/program".to_owned(),
            args: Vec::new(),
        };
        assert_eq!(
            detect_installation(Some(&installed)),
            OpenSourceInstallState::Installed
        );
        assert_eq!(
            detect_installation(Some(&missing)),
            OpenSourceInstallState::NotInstalled
        );
        assert_eq!(
            detect_installation(Some(&spawn)),
            OpenSourceInstallState::NotInstalled
        );
    }

    #[test]
    fn submission_fields_are_url_encoded() {
        let url = submission_url(
            "https://example.com/issues/new",
            "My App",
            "https://github.com/example/app",
            "MIT OR Apache-2.0",
            "https://raw.githubusercontent.com/example/app/main/LICENSE",
            "https://example.com/get?a=1&b=two",
            "a note",
        )
        .expect("submission");
        let parsed = url::Url::parse(&url).expect("URL");
        let pairs: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs["title"], "开源软件提交：My App");
        assert!(pairs["body"].contains("https://example.com/get?a=1&b=two"));
        for value in [
            "MIT OR Apache-2.0",
            "https://raw.githubusercontent.com/example/app/main/LICENSE",
        ] {
            assert!(pairs["body"].contains(value));
        }
    }

    #[test]
    fn submission_requires_open_source_license() {
        assert!(
            submission_url(
                "https://example.com/issues/new",
                "My App",
                "https://github.com/example/app",
                "Vim",
                "https://raw.githubusercontent.com/example/app/main/LICENSE",
                "https://example.com/install",
                "a note",
            )
            .is_err()
        );
    }

    #[test]
    fn open_source_license_metadata_is_mandatory_and_current() {
        let doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        for field in ["sourceRepository", "license", "licenseUrl"] {
            let mut doc = doc.clone();
            doc["apps"][0].as_object_mut().expect("app").remove(field);
            assert!(parse_fixture(&doc.to_string()).is_err(), "missing {field}");
        }
        for license in [
            "",
            "not a license",
            "LicenseRef-foo",
            "Vim",
            "GPL-3.0",
            "MIT AND Vim",
        ] {
            let mut doc = doc.clone();
            doc["apps"][0]["license"] = serde_json::json!(license);
            let error = parse_fixture(&doc.to_string()).expect_err(license);
            let message = error.to_string();
            assert!(message.contains("test-app"), "{message}");
            assert!(message.contains(license), "{message}");
        }
        for license in ["MIT OR Apache-2.0", "GPL-3.0-or-later"] {
            let mut doc = doc.clone();
            doc["apps"][0]["license"] = serde_json::json!(license);
            assert!(parse_fixture(&doc.to_string()).is_ok(), "{license}");
        }
        for field in ["sourceRepository", "licenseUrl"] {
            let mut doc = doc.clone();
            doc["apps"][0][field] = serde_json::json!("http://example.com");
            assert!(parse_fixture(&doc.to_string()).is_err(), "{field}");
        }
        let mut doc = doc.clone();
        doc["apps"][0]["sourceRepository"] = serde_json::json!("   ");
        assert!(parse_fixture(&doc.to_string()).is_err());
    }

    #[test]
    fn legacy_schema_is_rejected_without_fallback() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        doc["schemaVersion"] = serde_json::json!(1);
        assert_eq!(
            parse_fixture(&doc.to_string())
                .expect_err("legacy schema")
                .to_string(),
            "目录校验失败：不支持的 schemaVersion 1"
        );
        let state = OpenSourceCatalogState {
            status: OpenSourceLoadState::Failed("不支持的 schemaVersion 1".to_owned()),
            ..OpenSourceCatalogState::default()
        };
        assert!(visible_opensource_apps(&state).is_empty());
        assert!(state.catalog.is_none());
    }

    #[test]
    fn data_driven_categories_still_validate_ids_and_icons() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        doc["categories"][0]["id"] = serde_json::json!("browser");
        doc["categories"][0]["icon"] = serde_json::json!("network");
        doc["apps"][0]["category"] = serde_json::json!("browser");
        assert!(parse_fixture(&doc.to_string()).is_ok());

        doc["categories"][0]["icon"] = serde_json::json!("not-an-icon");
        assert!(parse_fixture(&doc.to_string()).is_err());
        doc["categories"][0]["icon"] = serde_json::json!("network");
        doc["categories"][0]["id"] = serde_json::json!("Browser");
        assert!(parse_fixture(&doc.to_string()).is_err());
    }

    #[test]
    fn search_matches_ids_and_every_localized_summary() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        doc["apps"][0]["summary"]["zh-CN"] = serde_json::json!("微信");
        let catalog = parse_fixture(&doc.to_string()).expect("valid catalog");
        let mut state = OpenSourceCatalogState {
            status: OpenSourceLoadState::Ready,
            catalog: Some(catalog),
            os: Some(OpenSourceOs::Windows),
            arch: Some(OpenSourceArch::X86_64),
            ..OpenSourceCatalogState::default()
        };
        for query in ["test-app", "微信", "繁體", "日本語", "한국어"] {
            state.query = query.to_owned();
            assert_eq!(
                visible_opensource_apps_for_language(&state, "en").len(),
                1,
                "{query}"
            );
        }
    }

    #[test]
    fn opensource_paging_bounds_large_catalogs_and_clamps_after_filtering() {
        let catalog = parse_fixture(&fixture()).expect("valid fixture");
        let template = catalog.apps[0].clone();
        let apps = (0..389)
            .map(|index| {
                let mut app = template.clone();
                app.id = format!("app-{index}");
                app.name = format!("App {index}");
                for variant in &mut app.variants {
                    variant.id = format!("{}-{}", app.id, variant.id);
                }
                app
            })
            .collect::<Vec<_>>();
        let catalog = OpenSourceCatalog { apps, ..catalog };
        let mut state = OpenSourceCatalogState {
            status: OpenSourceLoadState::Ready,
            catalog: Some(catalog),
            os: Some(OpenSourceOs::Windows),
            arch: Some(OpenSourceArch::X86_64),
            ..OpenSourceCatalogState::default()
        };
        let visible = visible_opensource_apps(&state);
        let (page, effective, pages) = crate::state::page_slice(&visible, 3);
        assert_eq!((page.len(), effective, pages), (89, 3, 4));
        let (_, effective, _) = crate::state::page_slice(&visible, 99);
        assert_eq!(effective, 3);

        state.query = "App 388".to_owned();
        let filtered = visible_opensource_apps(&state);
        let (_, effective, pages) = crate::state::page_slice(&filtered, 3);
        assert_eq!((effective, pages), (0, 1));
    }

    #[test]
    fn pending_detection_is_host_only_and_excludes_cached_variants() {
        let catalog = parse_fixture(&fixture()).expect("valid fixture");
        let app = &catalog.apps[0];
        let installed = std::collections::HashMap::new();
        let pending = pending_opensource_detections(
            &[app],
            OpenSourceOs::Linux,
            OpenSourceArch::X86_64,
            &installed,
        );
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].0, "test-script");
        assert!(
            pending_opensource_detections(
                &[app],
                OpenSourceOs::Windows,
                OpenSourceArch::Aarch64,
                &installed,
            )
            .is_empty()
        );

        for cached in [
            OpenSourceInstallState::Checking,
            OpenSourceInstallState::Installed,
            OpenSourceInstallState::NotInstalled,
            OpenSourceInstallState::Unknown,
        ] {
            let installed = [("test-script".to_owned(), cached)].into_iter().collect();
            assert!(
                pending_opensource_detections(
                    &[app],
                    OpenSourceOs::Linux,
                    OpenSourceArch::X86_64,
                    &installed,
                )
                .is_empty()
            );
        }

        let mut without_detection = app.clone();
        for variant in &mut without_detection.variants {
            variant.detection = None;
        }
        assert!(
            pending_opensource_detections(
                &[&without_detection],
                OpenSourceOs::Linux,
                OpenSourceArch::X86_64,
                &std::collections::HashMap::new(),
            )
            .is_empty()
        );
    }

    #[test]
    fn split_catalog_requires_complete_matching_category_documents() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        let index = serde_json::json!({
            "schemaVersion": doc["schemaVersion"].take(),
            "catalogVersion": doc["catalogVersion"].take(),
            "homepage": doc["homepage"].take(),
            "submissionUrl": doc["submissionUrl"].take(),
            "categories": doc["categories"].take(),
        })
        .to_string();
        let category = serde_json::json!({ "apps": doc["apps"].take() }).to_string();
        assert!(parse_catalog(&index, &[("dev", &category)]).is_ok());
        assert!(parse_catalog(&index, &[]).is_err());
        assert!(parse_catalog(&index, &[("dev", &category), ("dev", &category)]).is_err());
        assert!(parse_catalog(&index, &[("dev", "{")]).is_err());
        assert!(parse_catalog(&index, &[("dev", "{}")]).is_err());
        assert!(
            parse_catalog(
                &index,
                &[("dev", &serde_json::json!({"apps": []}).to_string())]
            )
            .is_ok()
        );
        assert!(parse_catalog(&index, &[("browser", &category)]).is_err());

        let mismatched = category.replace("\"category\":\"dev\"", "\"category\":\"browser\"");
        assert!(parse_catalog(&index, &[("dev", &mismatched)]).is_err());
    }

    #[test]
    fn split_catalog_rejects_duplicate_ids_across_categories() {
        let mut doc: serde_json::Value = serde_json::from_str(&fixture()).expect("fixture");
        doc["categories"]
            .as_array_mut()
            .expect("categories")
            .push(serde_json::json!({
                "id": "browser", "name": text(), "description": text(),
                "icon": "network", "accent": "#3b82f6"
            }));
        let mut other = doc["apps"][0].clone();
        other["category"] = serde_json::json!("browser");
        doc["apps"].as_array_mut().expect("apps").push(other);
        assert!(parse_fixture(&doc.to_string()).is_err());

        doc["apps"][1]["id"] = serde_json::json!("other-app");
        assert!(parse_fixture(&doc.to_string()).is_err());

        for (index, variant) in doc["apps"][1]["variants"]
            .as_array_mut()
            .expect("variants")
            .iter_mut()
            .enumerate()
        {
            variant["id"] = serde_json::json!(format!("other-variant-{index}"));
        }
        assert!(parse_fixture(&doc.to_string()).is_ok());
    }

    #[test]
    #[ignore = "set PAKKIT_OPENSOURCE_CATALOG_PATH to a local opensource-catalog catalog/index.json"]
    fn real_catalog() {
        let path = std::env::var("PAKKIT_OPENSOURCE_CATALOG_PATH")
            .expect("PAKKIT_OPENSOURCE_CATALOG_PATH is required");
        let index_input = std::fs::read_to_string(&path).expect("read catalog index");
        let index: OpenSourceCatalogIndex =
            serde_json::from_str(&index_input).expect("valid catalog index");
        index.validate_categories().expect("valid category IDs");
        let directory = Path::new(&path).parent().expect("catalog directory");
        let mut total_size = index_input.len() as u64;
        let category_inputs = index
            .categories
            .iter()
            .map(|category| {
                let category_path = directory.join(format!("{}.json", category.id));
                let input = std::fs::read_to_string(category_path).expect("read category catalog");
                total_size += input.len() as u64;
                (category.id.as_str(), input)
            })
            .collect::<Vec<_>>();
        assert!(total_size <= CATALOG_LIMIT, "catalog exceeds 4 MiB");
        let category_inputs = category_inputs
            .iter()
            .map(|(id, input)| (*id, input.as_str()))
            .collect::<Vec<_>>();
        let catalog = parse_catalog(&index_input, &category_inputs).expect("valid real catalog");
        let variants = catalog
            .apps
            .iter()
            .map(|app| app.variants.len())
            .sum::<usize>();
        println!(
            "validated {} categories, {} apps, {variants} variants",
            catalog.categories.len(),
            catalog.apps.len()
        );

        for app in &catalog.apps {
            for variant in &app.variants {
                let OpenSourceMethod::GithubRelease { packages, .. } = &variant.method else {
                    continue;
                };
                for arch in &variant.architectures {
                    let managers: &[Option<resolver::LinuxPackageManager>] =
                        if variant.os == OpenSourceOs::Linux {
                            &[
                                Some(resolver::LinuxPackageManager::Apt),
                                Some(resolver::LinuxPackageManager::Dnf),
                                Some(resolver::LinuxPackageManager::Zypper),
                                None,
                            ]
                        } else {
                            &[None]
                        };
                    for manager in managers {
                        let host = resolver::HostContext::new(variant.os, *arch, *manager);
                        assert!(
                            packages.iter().any(|package| {
                                host.supports(package) && package.assets.contains_key(arch)
                            }),
                            "{} {arch} {manager:?} has no release candidate",
                            variant.id
                        );
                    }
                }
            }
        }
        if std::env::var_os("PAKKIT_OPENSOURCE_VERIFY_RELEASES").is_some() {
            let proxy = std::env::var("PAKKIT_PROXY").unwrap_or_default();
            for app in &catalog.apps {
                for variant in &app.variants {
                    let OpenSourceMethod::GithubRelease {
                        repository,
                        packages,
                    } = &variant.method
                    else {
                        continue;
                    };
                    let hosts = variant
                        .architectures
                        .iter()
                        .flat_map(|arch| {
                            let managers: &[Option<resolver::LinuxPackageManager>] =
                                if variant.os == OpenSourceOs::Linux {
                                    &[
                                        Some(resolver::LinuxPackageManager::Apt),
                                        Some(resolver::LinuxPackageManager::Dnf),
                                        Some(resolver::LinuxPackageManager::Zypper),
                                        None,
                                    ]
                                } else {
                                    &[None]
                                };
                            managers
                                .iter()
                                .map(move |manager| {
                                    resolver::HostContext::new(variant.os, *arch, *manager)
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>();
                    let resolved = github::verify_release_hosts(
                        repository,
                        packages,
                        variant,
                        &hosts,
                        resolver::NetworkOptions {
                            proxy: &proxy,
                            allow_http: false,
                        },
                    )
                    .unwrap_or_else(|error| panic!("verify {}: {error}", variant.id));
                    for resolved in resolved {
                        assert_eq!(resolved.variant_id, variant.id);
                        assert_eq!(resolved.sha256.len(), 64);
                        if variant.os == OpenSourceOs::Windows
                            && matches!(
                                resolved.format,
                                resolver::OpenSourcePackageFormat::Exe
                                    | resolver::OpenSourcePackageFormat::Msi
                            )
                        {
                            assert!(resolved.expected_signer.is_some());
                        }
                        println!(
                            "verified {}: {} {}",
                            variant.id, resolved.file_name, resolved.sha256
                        );
                    }
                }
            }
        }
    }
}
