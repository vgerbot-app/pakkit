//! Application state: routing, filters, settings, and the package inventory.
//!
//! Everything here is plain data plus pure logic, so the parts that decide
//! *what* the UI shows (filtering, sorting, status text, command lines) are
//! unit-testable without a window. [`crate::shell::AppView`] owns one of these
//! and drives the live winget calls.

use serde::{Deserialize, Serialize};

use crate::backends::types::{InstallOptions, SearchFilters};
use crate::backends::{BackendKind, Capabilities};
use crate::model::{CategoryId, Package, Source};
use crate::theme::ModeChoice;

/// The route table, mirroring the prototype's router. `Categories` carries the
/// selected category, exactly as its `category` route does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Home,
    Categories,
    Category(CategoryId),
    Search,
    OpenSourceInstall,
    Installed,
    Updates,
    Sources,
    Settings,
}

impl Route {
    /// Whether the sidebar's 分类 entry is the active one for this route.
    pub const fn sidebar_key(self) -> &'static str {
        match self {
            Route::Home => "home",
            Route::Categories | Route::Category(_) => "categories",
            Route::Search => "search",
            Route::OpenSourceInstall => "opensource-install",
            Route::Installed => "installed",
            Route::Updates => "updates",
            Route::Sources => "sources",
            Route::Settings => "settings",
        }
    }
}

/// The source a search targets: one of the backend's live sources, or every
/// source at once. `All` maps to "no `--source` flag" (each backend's search
/// builder treats `all` as "every source").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SearchSource {
    Named(String),
    #[default]
    All,
}

impl SearchSource {
    /// The value passed to `--source`.
    pub fn arg(&self) -> &str {
        match self {
            SearchSource::Named(name) => name,
            SearchSource::All => crate::backends::types::SOURCE_ALL,
        }
    }

    /// The label the titlebar pill and the search segments show.
    pub fn label(&self) -> String {
        match self {
            SearchSource::Named(name) => name.clone(),
            SearchSource::All => tr!("source.all"),
        }
    }
}

/// The 全部 / 已安装 / 未安装 filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    All,
    Installed,
    NotInstalled,
}

impl StatusFilter {
    pub const ALL: [StatusFilter; 3] = [
        StatusFilter::All,
        StatusFilter::Installed,
        StatusFilter::NotInstalled,
    ];

    pub fn label(self) -> String {
        match self {
            StatusFilter::All => tr!("filter.all"),
            StatusFilter::Installed => tr!("filter.installed"),
            StatusFilter::NotInstalled => tr!("filter.not_installed"),
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            StatusFilter::All => "all",
            StatusFilter::Installed => "installed",
            StatusFilter::NotInstalled => "notinstalled",
        }
    }
}

/// The search view's sort segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    #[default]
    Relevance,
    Rating,
    Updated,
}

impl SortMode {
    pub const ALL: [SortMode; 3] = [SortMode::Relevance, SortMode::Rating, SortMode::Updated];

    pub fn label(self) -> String {
        match self {
            SortMode::Relevance => tr!("sort.relevance"),
            SortMode::Rating => tr!("sort.rating"),
            SortMode::Updated => tr!("sort.updated"),
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            SortMode::Relevance => "relevance",
            SortMode::Rating => "rating",
            SortMode::Updated => "updated",
        }
    }
}

/// The category-detail sort segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CategorySort {
    #[default]
    Popular,
    Rating,
    Updated,
    Name,
}

impl CategorySort {
    pub const ALL: [CategorySort; 4] = [
        CategorySort::Popular,
        CategorySort::Rating,
        CategorySort::Updated,
        CategorySort::Name,
    ];

    pub fn label(self) -> String {
        match self {
            CategorySort::Popular => tr!("sort.popular"),
            CategorySort::Rating => tr!("sort.rating"),
            CategorySort::Updated => tr!("sort.updated"),
            CategorySort::Name => tr!("sort.name"),
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            CategorySort::Popular => "hot",
            CategorySort::Rating => "rating",
            CategorySort::Updated => "updated",
            CategorySort::Name => "name",
        }
    }
}

/// A UI language the app ships, in the order the settings segments show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    ZhCN,
    ZhTW,
    En,
    Ja,
    Ko,
}

impl Language {
    pub const ALL: [Language; 5] = [
        Language::ZhCN,
        Language::ZhTW,
        Language::En,
        Language::Ja,
        Language::Ko,
    ];

    /// The BCP-47 tag rust-i18n and the locale filenames use.
    pub const fn tag(self) -> &'static str {
        match self {
            Language::ZhCN => "zh-CN",
            Language::ZhTW => "zh-TW",
            Language::En => "en",
            Language::Ja => "ja",
            Language::Ko => "ko",
        }
    }

    /// The native endonym the selector shows — language names are never
    /// translated, so a user can always find their own.
    pub const fn native_name(self) -> &'static str {
        match self {
            Language::ZhCN => "简体中文",
            Language::ZhTW => "繁體中文",
            Language::En => "English",
            Language::Ja => "日本語",
            Language::Ko => "한국어",
        }
    }

    pub fn from_tag(tag: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|l| l.tag() == tag)
            .unwrap_or_default()
    }
}

/// Every option the settings screen writes, and the single source of truth for
/// the command line the queue runs.
///
/// Persisted as JSON (see [`crate::config`]); `#[serde(default)]` keeps a
/// partial or older file loadable by filling new fields from [`Default`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub install_location: String,
    pub accept_agreements: bool,
    pub silent: bool,
    pub auto_check_updates: bool,
    pub concurrency: u8,
    pub theme: ModeChoice,
    pub accent: String,
    pub reduce_motion: bool,
    /// The active backend's `cli_name`; empty means the platform default.
    /// Unknown values fall back to the platform default on load.
    pub backend: String,
    /// The backend CLI's path; empty means auto-detect. Settings files from
    /// before the backend abstraction call this `winget_path`.
    #[serde(alias = "winget_path")]
    pub backend_path: String,
    pub proxy: String,
    pub language: String,
    pub telemetry: bool,
    /// The 高级筛选 flags; none on by default, as the prototype's checkboxes.
    pub filters: SearchFilters,
}

impl Default for Settings {
    /// The prototype's `S.settings`, with `backend_path` left empty so
    /// [`crate::backends::detect`] auto-detects until the app fills it in.
    fn default() -> Self {
        Self {
            install_location: String::new(),
            accept_agreements: true,
            silent: true,
            auto_check_updates: false,
            concurrency: 1,
            theme: ModeChoice::Dark,
            accent: crate::theme::ACCENT_SWATCHES[0].to_owned(),
            reduce_motion: false,
            backend: String::new(),
            backend_path: String::new(),
            proxy: String::new(),
            language: "zh-CN".to_owned(),
            telemetry: false,
            filters: SearchFilters::default(),
        }
    }
}

impl Settings {
    /// The install options the queue derives from these settings. No source
    /// is named: the package's own recorded source supplies it (see
    /// [`AppState::install_options_for`]), and without one the CLI's native
    /// resolution across every source applies.
    pub fn install_options(&self) -> InstallOptions {
        InstallOptions {
            source: None,
            location: Some(self.install_location.trim().to_owned()).filter(|s| !s.is_empty()),
            silent: self.silent,
            accept: self.accept_agreements,
        }
    }

    /// The search filters the advanced-search dialog writes.
    pub fn search_filters(&self) -> SearchFilters {
        self.filters
    }

    /// The backend to launch: the configured one when it names a known CLI,
    /// otherwise the platform default.
    pub fn backend_kind(&self) -> BackendKind {
        BackendKind::from_name(&self.backend).unwrap_or_else(crate::backends::platform_kind)
    }

    /// Concurrency clamped to the segment control's range.
    pub fn effective_concurrency(&self) -> usize {
        self.concurrency.clamp(1, 3) as usize
    }

    /// Replace the advanced-search flags, as the 高级筛选 dialog does.
    pub fn set_search_filters(&mut self, filters: SearchFilters) {
        self.filters = filters;
    }
}

/// A host's favicon, as known to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconState {
    /// Fetched favicon bytes on disk; gpui renders this path directly.
    Ready(std::path::PathBuf),
    /// The fetch failed (negative cache); keep showing the category chip.
    Missing,
}

/// Rows per page in the paged list views (搜索 / 已安装 / 分类详情).
pub const PAGE_SIZE: usize = 100;

/// Slice `items` down to one page, clamping an out-of-range `page` to the
/// last one. Returns the slice, the effective page and the page count
/// (always ≥ 1, so an empty list reports a single empty page).
pub fn page_slice<T>(items: &[T], page: usize) -> (&[T], usize, usize) {
    let pages = items.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.min(pages - 1);
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(items.len());
    (&items[start..end], page, pages)
}

/// Everything the views read.
#[derive(Debug, Clone, PartialEq)]
pub struct AppState {
    pub route: Route,
    pub query: String,
    pub search_source: SearchSource,
    pub search_filter: StatusFilter,
    pub sort: SortMode,
    pub category_sort: CategorySort,
    /// Current page of the paged 搜索 view (see [`page_slice`]).
    pub search_page: usize,
    /// Current page of the paged 已安装 view.
    pub installed_page: usize,
    /// Current page of the paged category-detail view.
    pub category_page: usize,
    pub packages: Vec<Package>,
    /// Cached `winget show` output per package id (lowercased), filled when a
    /// detail dialog opens. The search/list rows carry no description, license
    /// or installer metadata — only `show` provides them.
    pub details: std::collections::HashMap<String, crate::backends::types::PackageDetail>,
    /// Favicon state per host, filled from the disk cache at startup and as
    /// fetches land. See [`crate::cache`].
    pub icons: std::collections::HashMap<String, IconState>,
    pub sources: Vec<Source>,
    pub settings: Settings,
    pub queue: Vec<crate::queue::QueueItem>,
    /// Next queue handle. Monotonic so a removed entry's handle is never
    /// reused by a later one.
    pub queue_uid: u64,
    pub queue_open: bool,
    pub status: String,
    /// The detected backend's version string, e.g. `v1.29.380`.
    pub backend_version: String,
    /// The backend CLI's name, prefixing the status-bar version.
    pub backend_name: String,
    /// Which backend family is active; views use it for backend-specific
    /// hint strings that `capabilities` alone cannot express.
    pub backend_kind: BackendKind,
    /// What the detected backend can do; drives UI feature gating.
    pub capabilities: Capabilities,
    /// A catalogue query is in flight (debounce pending or backend search
    /// running). The search view renders skeleton cards instead of the
    /// "no matching packages" empty state while this is set.
    pub searching: bool,
    /// Why the backend is unavailable, when it is. The app still runs and
    /// every data view shows an empty state.
    pub backend_error: Option<String>,
    pub opensource: crate::opensource::OpenSourceCatalogState,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            route: Route::Home,
            query: String::new(),
            search_source: SearchSource::All,
            search_filter: StatusFilter::All,
            packages: Vec::new(),
            details: std::collections::HashMap::new(),
            icons: std::collections::HashMap::new(),
            sources: Vec::new(),
            sort: SortMode::Relevance,
            category_sort: CategorySort::Popular,
            search_page: 0,
            installed_page: 0,
            category_page: 0,
            queue: Vec::new(),
            queue_uid: 0,
            settings: Settings::default(),
            queue_open: false,
            status: tr!("status.ready"),
            backend_version: String::new(),
            backend_name: crate::backends::platform_kind().cli_name().to_owned(),
            backend_kind: crate::backends::platform_kind(),
            capabilities: Capabilities::default(),
            searching: false,
            backend_error: None,
            opensource: crate::opensource::OpenSourceCatalogState::default(),
        }
    }
}

impl AppState {
    /// The cached favicon path for a package, when its detail is cached, the
    /// detail names a host, and that host's icon has been fetched. `None`
    /// keeps the category chip.
    pub fn icon_path_for(&self, pkg_id: &str) -> Option<std::path::PathBuf> {
        let detail = self.details.get(&pkg_id.to_lowercase())?;
        let host = crate::cache::host_of(detail)?;
        match self.icons.get(&host) {
            Some(IconState::Ready(path)) => Some(path.clone()),
            _ => None,
        }
    }

    /// All packages assigned to `category`.
    pub fn category_packages(&self, category: CategoryId) -> Vec<&Package> {
        let mut list: Vec<&Package> = self
            .packages
            .iter()
            .filter(|p| p.category == category)
            .collect();
        sort_by(&mut list, self.category_sort);
        list
    }

    /// How many packages the category tile's footer shows.
    pub fn category_count(&self, category: CategoryId) -> usize {
        self.packages
            .iter()
            .filter(|p| p.category == category)
            .count()
    }

    /// The search view's result list: status filter, then the text query, then
    /// the sort.
    pub fn filtered(&self) -> Vec<&Package> {
        let query = self.query.trim().to_lowercase();
        let mut list: Vec<&Package> = self
            .packages
            .iter()
            .filter(|p| match self.search_filter {
                StatusFilter::All => true,
                StatusFilter::Installed => p.installed,
                StatusFilter::NotInstalled => !p.installed,
            })
            .filter(|p| query.is_empty() || p.matches(&query))
            .collect();
        sort_by(
            &mut list,
            match self.sort {
                SortMode::Relevance => CategorySort::Popular,
                SortMode::Rating => CategorySort::Rating,
                SortMode::Updated => CategorySort::Updated,
            },
        );
        list
    }

    /// The installed view's rows, name-ordered for a stable list.
    pub fn installed(&self) -> Vec<&Package> {
        let mut list: Vec<&Package> = self.packages.iter().filter(|p| p.installed).collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    /// Packages with a newer version available.
    pub fn updates(&self) -> Vec<&Package> {
        let mut list: Vec<&Package> = self
            .packages
            .iter()
            .filter(|p| p.installed && p.available.is_some())
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    /// The packages the home view's 高分精选 grid shows.
    pub fn featured(&self) -> Vec<&Package> {
        let mut list: Vec<&Package> = self
            .packages
            .iter()
            .filter(|p| p.rating.unwrap_or(0.0) >= 4.7)
            .collect();
        sort_by(&mut list, CategorySort::Rating);
        list.truncate(6);
        list
    }

    /// The home view's 最近更新 rows.
    pub fn recently_updated(&self) -> Vec<&Package> {
        let mut list: Vec<&Package> = self.packages.iter().collect();
        sort_by(&mut list, CategorySort::Updated);
        list.truncate(5);
        list
    }

    /// The packages the home view's stat tiles count.
    pub fn installed_count(&self) -> usize {
        self.packages.iter().filter(|p| p.installed).count()
    }

    /// The install options for one package: the recorded source is named when
    /// it matches a live source — package ids are only unique within a source,
    /// so installing a `winget` hit with `--source msstore` fails the lookup.
    /// Anything else means no `--source` flag: source-less rows carry the
    /// CLI's name as a display label (choco's feeds never report one), and
    /// flatpak rows can hold a comma-joined remote list — neither is a valid
    /// install source.
    pub fn install_options_for(&self, package_source: &str) -> InstallOptions {
        let mut options = self.settings.install_options();
        if self
            .sources
            .iter()
            .any(|source| source.name == package_source)
        {
            options.source = Some(package_source.to_owned());
        }
        options
    }

    /// The source options the search filter card offers, live sources first.
    pub fn search_sources(&self) -> Vec<SearchSource> {
        let mut sources: Vec<SearchSource> = self
            .sources
            .iter()
            .map(|source| SearchSource::Named(source.name.clone()))
            .collect();
        sources.push(SearchSource::All);
        sources
    }

    /// The titlebar pill's cycle: every live source, then 全部源, then back to
    /// the first. A stale selection (a source that disappeared) restarts the
    /// cycle.
    pub fn next_search_source(&self) -> SearchSource {
        let options = self.search_sources();
        let next = options
            .iter()
            .position(|source| *source == self.search_source)
            .map_or(0, |ix| (ix + 1) % options.len());
        options[next].clone()
    }

    /// The `winget export` document for the installed packages, pretty-printed
    /// so the dialog can show (and copy) real JSON.
    pub fn export_skeleton(&self) -> String {
        let packages: Vec<serde_json::Value> = self
            .installed()
            .iter()
            .map(|pkg| {
                serde_json::json!({
                    "PackageIdentifier": pkg.id,
                    "Version": pkg.version,
                })
            })
            .collect();
        let document = serde_json::json!({
            "$schema": "https://aka.ms/winget-packages.schema.2.0.json",
            "CreationDate": "",
            "Sources": [
                {
                    "Packages": packages,
                    "SourceDetails": {
                        "Argument": "https://cdn.winget.microsoft.com/cache",
                        "Identifier": "Microsoft.Winget.Source_8wekyb3d8bbwe",
                        "Name": "winget",
                        "Type": "Microsoft.PreIndexed.Package"
                    }
                }
            ],
            "WinGetVersion": self.backend_version,
        });
        serde_json::to_string_pretty(&document).unwrap_or_default()
    }

    /// Take the next queue handle. Monotonic by construction.
    pub fn next_queue_uid(&mut self) -> u64 {
        self.queue_uid += 1;
        self.queue_uid
    }

    /// Point the router at `route` and refresh the status bar text.
    pub fn set_route(&mut self, route: Route) {
        self.route = route;
        self.status = self.status_for(route);
    }

    /// The status-bar text for `route`, matching the prototype's `render()`.
    pub fn status_for(&self, route: Route) -> String {
        match route {
            Route::Home => tr!("status.ready"),
            Route::Categories => tr!("status.categories_count", count = CategoryId::ALL.len()),
            Route::Category(id) => tr!("status.category_item", name = id.label()),
            Route::Search => {
                if self.query.trim().is_empty() {
                    tr!("status.all_packages")
                } else {
                    tr!("status.searching", query = self.query.trim())
                }
            }
            Route::Installed => tr!("status.installed_mgmt"),
            Route::OpenSourceInstall => {
                let count = crate::opensource::visible_opensource_apps_for_language(
                    &self.opensource,
                    &self.settings.language,
                )
                .len();
                let version = self
                    .opensource
                    .catalog
                    .as_ref()
                    .map_or("—", |catalog| catalog.catalog_version.as_str());
                let os = self.opensource.os.map_or("—", |os| os.label());
                let arch = self.opensource.arch.map_or("—", |arch| arch.label());
                tr!(
                    "status.opensource_ready",
                    version = version,
                    count = count,
                    os = os,
                    arch = arch
                )
            }
            Route::Updates => tr!("status.check_updates"),
            Route::Sources => tr!("status.sources_count", count = self.sources.len()),
            Route::Settings => tr!("status.settings"),
        }
    }

    /// The catalog row count the hero's 可用包 tile shows.
    pub fn catalog_label(&self) -> String {
        match self.packages.len() {
            0 => "—".to_owned(),
            n if n >= 1000 => format!("{:.1}k", n as f64 / 1000.),
            n => n.to_string(),
        }
    }

    /// Apply every pending upgrade, the way a successful batch run
    /// (`upgrade -y`) does. Optimistic: packages apt held back reappear on
    /// the next updates refresh.
    pub fn mark_all_updates_applied(&mut self) {
        for pkg in &mut self.packages {
            if let Some(available) = pkg.available.take() {
                pkg.version = available;
            }
        }
    }

    /// Apply a `winget list`-derived upgrade to a package. Used after an
    /// upgrade succeeds so the row drops out of the updates view immediately.
    pub fn mark_update_applied(&mut self, id: &str) {
        if let Some(pkg) = self
            .packages
            .iter_mut()
            .find(|p| p.key() == id.to_lowercase())
            && let Some(available) = pkg.available.take()
        {
            pkg.version = available;
        }
    }

    /// Mark a package installed, the way `pump` does on success.
    pub fn mark_installed(&mut self, id: &str) {
        if let Some(pkg) = self
            .packages
            .iter_mut()
            .find(|p| p.key() == id.to_lowercase())
        {
            pkg.installed = true;
        }
    }

    /// Mark a package uninstalled.
    pub fn mark_uninstalled(&mut self, id: &str) {
        if let Some(pkg) = self
            .packages
            .iter_mut()
            .find(|p| p.key() == id.to_lowercase())
        {
            pkg.installed = false;
            pkg.available = None;
        }
    }
}

/// Sort `list` in place, always tie-breaking on name so the order is stable
/// across refreshes.
fn sort_by(list: &mut [&Package], mode: CategorySort) {
    list.sort_by(|a, b| {
        let primary = match mode {
            CategorySort::Popular => b
                .installed
                .cmp(&a.installed)
                .then_with(|| rating(b).total_cmp(&rating(a))),
            CategorySort::Rating => rating(b).total_cmp(&rating(a)),
            CategorySort::Updated => b.updated.cmp(&a.updated),
            CategorySort::Name => std::cmp::Ordering::Equal,
        };
        primary.then_with(|| a.name.cmp(&b.name))
    });
}

fn rating(pkg: &Package) -> f32 {
    pkg.rating.unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::types::SOURCE_ALL;

    fn pkg(id: &str, name: &str, category: CategoryId) -> Package {
        Package {
            id: id.to_owned(),
            name: name.to_owned(),
            category,
            ..Package::default()
        }
    }

    #[test]
    fn search_source_cycles_through_the_live_sources_then_all() {
        let mut state = AppState::default();
        // No sources yet: the cycle is 全部源 alone.
        assert_eq!(state.search_sources(), vec![SearchSource::All]);
        assert_eq!(state.next_search_source(), SearchSource::All);

        state.sources = vec![
            Source {
                name: "winget".into(),
                ..Source::default()
            },
            Source {
                name: "msstore".into(),
                ..Source::default()
            },
        ];
        assert_eq!(
            state.next_search_source(),
            SearchSource::Named("winget".into())
        );
        state.search_source = SearchSource::Named("winget".into());
        assert_eq!(
            state.next_search_source(),
            SearchSource::Named("msstore".into())
        );
        state.search_source = SearchSource::Named("msstore".into());
        assert_eq!(state.next_search_source(), SearchSource::All);
        state.search_source = SearchSource::All;
        assert_eq!(
            state.next_search_source(),
            SearchSource::Named("winget".into())
        );
        assert_eq!(SearchSource::All.arg(), SOURCE_ALL);
    }

    #[test]
    fn a_stale_search_source_restarts_the_cycle() {
        let state = AppState {
            search_source: SearchSource::Named("gone".into()),
            ..AppState::default()
        };
        assert_eq!(state.next_search_source(), SearchSource::All);
    }

    #[test]
    fn status_text_uses_meaningful_punctuation() {
        crate::ensure_zh_locale();
        let mut state = AppState::default();
        assert_eq!(state.status_for(Route::Home), "就绪");
        assert_eq!(state.status_for(Route::Categories), "分类 8");
        assert_eq!(
            state.status_for(Route::Category(CategoryId::Dev)),
            "分类：编程开发"
        );
        assert_eq!(state.status_for(Route::Search), "全部软件包");
        state.query = "vscode".into();
        assert_eq!(state.status_for(Route::Search), "搜索：vscode");
        assert_eq!(state.status_for(Route::Installed), "已安装管理");
        assert_eq!(state.status_for(Route::Updates), "检查更新");
        assert_eq!(state.status_for(Route::Settings), "设置");
        assert_eq!(state.status_for(Route::Sources), "源 0");
    }

    #[test]
    fn set_route_also_refreshes_the_status_text() {
        crate::ensure_zh_locale();
        let mut state = AppState::default();
        state.set_route(Route::Updates);
        assert_eq!(state.route, Route::Updates);
        assert_eq!(state.status, "检查更新");
    }

    #[test]
    fn sidebar_highlight_treats_a_category_route_as_categories() {
        assert_eq!(Route::Category(CategoryId::Dev).sidebar_key(), "categories");
        assert_eq!(Route::Categories.sidebar_key(), "categories");
        assert_eq!(Route::Home.sidebar_key(), "home");
    }

    #[test]
    fn status_filter_partitions_on_installed_state() {
        let mut state = AppState {
            packages: vec![
                pkg("A", "Alpha", CategoryId::Dev),
                pkg("B", "Beta", CategoryId::Dev),
            ],
            ..AppState::default()
        };
        state.packages[0].installed = true;

        state.search_filter = StatusFilter::Installed;
        assert_eq!(state.filtered().len(), 1);
        assert_eq!(state.filtered()[0].id, "A");

        state.search_filter = StatusFilter::NotInstalled;
        assert_eq!(state.filtered().len(), 1);
        assert_eq!(state.filtered()[0].id, "B");

        state.search_filter = StatusFilter::All;
        assert_eq!(state.filtered().len(), 2);
    }

    /// One query per field, since `matches` is a case-insensitive substring
    /// test over name, id, publisher, description and tags.
    #[test]
    fn query_matches_name_id_publisher_description_and_tags() {
        let mut state = AppState::default();
        let mut vscode = pkg(
            "Microsoft.VisualStudioCode",
            "Visual Studio Code",
            CategoryId::Dev,
        );
        vscode.publisher = "Microsoft Corporation".into();
        vscode.description = Some("Code editor".into());
        vscode.tags = vec!["editor".into()];
        state.packages = vec![vscode, pkg("Mozilla.Firefox", "Firefox", CategoryId::Net)];

        for query in [
            "visualstudiocode", // id
            "visual studio",    // name
            "corporation",      // publisher
            "code editor",      // description
            "editor",           // tags
        ] {
            state.query = query.to_owned();
            let hits = state.filtered();
            assert_eq!(hits.len(), 1, "{query} must match exactly one package");
            assert_eq!(hits[0].id, "Microsoft.VisualStudioCode");
        }

        state.query = "fire".into();
        assert_eq!(state.filtered()[0].id, "Mozilla.Firefox");
    }

    #[test]
    fn an_empty_query_lists_every_package() {
        let mut state = AppState {
            packages: vec![
                pkg("A", "Alpha", CategoryId::Dev),
                pkg("B", "Beta", CategoryId::Dev),
            ],
            ..AppState::default()
        };
        state.query = "   ".into();
        assert_eq!(state.filtered().len(), 2);
    }

    #[test]
    fn relevance_sort_promotes_installed_packages_then_rating() {
        let mut state = AppState::default();
        let mut a = pkg("A", "Alpha", CategoryId::Dev);
        a.rating = Some(4.0);
        let mut b = pkg("B", "Beta", CategoryId::Dev);
        b.rating = Some(4.9);
        let mut c = pkg("C", "Gamma", CategoryId::Dev);
        c.rating = Some(3.0);
        c.installed = true;
        state.packages = vec![a, b, c];

        state.sort = SortMode::Relevance;
        let ids: Vec<&str> = state.filtered().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["C", "B", "A"],
            "installed first, then rating desc"
        );
    }

    #[test]
    fn sorting_is_stable_on_name_for_equal_keys() {
        let mut state = AppState::default();
        let mut a = pkg("A", "Zeta", CategoryId::Dev);
        a.rating = Some(5.0);
        let mut b = pkg("B", "Alpha", CategoryId::Dev);
        b.rating = Some(5.0);
        state.packages = vec![a, b];

        state.sort = SortMode::Rating;
        let names: Vec<&str> = state.filtered().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Alpha", "Zeta"]);
    }

    #[test]
    fn category_packages_are_a_partition() {
        let state = AppState {
            packages: vec![
                pkg("A", "Alpha", CategoryId::Dev),
                pkg("B", "Beta", CategoryId::Office),
                pkg("C", "Gamma", CategoryId::Dev),
            ],
            ..AppState::default()
        };
        assert_eq!(state.category_packages(CategoryId::Dev).len(), 2);
        assert_eq!(state.category_packages(CategoryId::Office).len(), 1);
        assert_eq!(state.category_packages(CategoryId::Game).len(), 0);
        assert_eq!(state.category_count(CategoryId::Dev), 2);

        let total: usize = CategoryId::ALL
            .into_iter()
            .map(|c| state.category_count(c))
            .sum();
        assert_eq!(
            total,
            state.packages.len(),
            "every package has one category"
        );
    }

    #[test]
    fn category_sort_name_is_alphabetical() {
        let mut state = AppState {
            packages: vec![
                pkg("A", "Zeta", CategoryId::Dev),
                pkg("B", "Alpha", CategoryId::Dev),
            ],
            ..AppState::default()
        };
        state.category_sort = CategorySort::Name;
        let names: Vec<&str> = state
            .category_packages(CategoryId::Dev)
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, vec!["Alpha", "Zeta"]);
    }

    #[test]
    fn installed_and_updates_views_agree_with_the_flags() {
        let state = AppState {
            packages: {
                let mut a = pkg("A", "Alpha", CategoryId::Dev);
                a.installed = true;
                let mut b = pkg("B", "Beta", CategoryId::Dev);
                b.installed = true;
                b.available = Some("2.0".into());
                let c = pkg("C", "Gamma", CategoryId::Dev);
                vec![a, b, c]
            },
            ..AppState::default()
        };

        assert_eq!(state.installed().len(), 2);
        assert_eq!(state.installed_count(), 2);
        let updates = state.updates();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].id, "B");
    }

    #[test]
    fn featured_keeps_only_high_ratings_and_caps_at_six() {
        let mut state = AppState {
            packages: (0..8)
                .map(|i| {
                    let mut p = pkg(&format!("P{i}"), &format!("Pkg {i}"), CategoryId::Dev);
                    p.rating = Some(5.0);
                    p
                })
                .collect(),
            ..AppState::default()
        };
        state.packages.push({
            let mut low = pkg("Low", "Low", CategoryId::Dev);
            low.rating = Some(3.0);
            low
        });
        let featured = state.featured();
        assert_eq!(featured.len(), 6);
        assert!(featured.iter().all(|p| p.rating.unwrap_or(0.0) >= 4.7));
    }

    #[test]
    fn install_options_follow_the_settings() {
        let settings = Settings {
            silent: false,
            install_location: "  D:\\Software  ".into(),
            ..Settings::default()
        };

        let options = settings.install_options();
        assert_eq!(options.source, None, "no source without a package's own");
        assert!(!options.silent);
        assert_eq!(options.location.as_deref(), Some("D:\\Software"));
    }

    #[test]
    fn install_options_for_names_only_a_live_source() {
        let state = AppState {
            sources: vec![
                Source {
                    name: "winget".into(),
                    ..Source::default()
                },
                Source {
                    name: "msstore".into(),
                    ..Source::default()
                },
            ],
            ..AppState::default()
        };

        assert_eq!(
            state.install_options_for("winget").source.as_deref(),
            Some("winget"),
            "a recorded source that names a live source is used"
        );
        assert_eq!(
            state.install_options_for("").source,
            None,
            "no recorded source means no --source flag"
        );
        // choco's search rows report no source, so their packages carry the
        // CLI's name as a label; it is not a feed and must not reach --source.
        assert_eq!(
            state.install_options_for("choco").source,
            None,
            "a label that names no live source means no --source flag"
        );
        // flatpak rows can list every remote that carries the app, comma-joined.
        assert_eq!(
            state.install_options_for("winget,msstore").source,
            None,
            "a comma-joined list is not a valid install source"
        );
    }

    #[test]
    fn a_blank_location_is_not_passed_to_winget() {
        let settings = Settings {
            install_location: "   ".into(),
            ..Settings::default()
        };
        assert_eq!(settings.install_options().location, None);
    }

    #[test]
    fn settings_loads_a_legacy_winget_path_field() {
        // Settings files from before the backend abstraction call the CLI
        // path `winget_path`; the alias keeps them loadable.
        let settings: Settings = serde_json::from_str(r#"{"winget_path": "C:\\winget.exe"}"#)
            .expect("the legacy key loads");
        assert_eq!(settings.backend_path, "C:\\winget.exe");
    }

    #[test]
    fn backend_kind_falls_back_to_the_platform_default() {
        assert_eq!(
            Settings::default().backend_kind(),
            crate::backends::platform_kind(),
            "an empty setting selects the platform default"
        );
        let garbage = Settings {
            backend: "not-a-backend".to_owned(),
            ..Settings::default()
        };
        assert_eq!(garbage.backend_kind(), crate::backends::platform_kind());
    }

    #[test]
    fn backend_kind_reads_a_configured_cli_name() {
        for kind in BackendKind::available() {
            let settings = Settings {
                backend: kind.cli_name().to_owned(),
                ..Settings::default()
            };
            assert_eq!(settings.backend_kind(), *kind);
        }
    }

    #[test]
    fn concurrency_is_clamped_to_the_segment_range() {
        let mut settings = Settings {
            concurrency: 0,
            ..Settings::default()
        };
        assert_eq!(settings.effective_concurrency(), 1);
        settings.concurrency = 9;
        assert_eq!(settings.effective_concurrency(), 3);
        settings.concurrency = 2;
        assert_eq!(settings.effective_concurrency(), 2);
    }

    #[test]
    fn marking_updates_and_installs_moves_rows_between_views() {
        let mut state = AppState {
            packages: {
                let mut b = pkg("B", "Beta", CategoryId::Dev);
                b.installed = true;
                b.available = Some("2.0".into());
                b.version = "1.0".into();
                vec![b]
            },
            ..AppState::default()
        };

        assert_eq!(state.updates().len(), 1);
        state.mark_all_updates_applied();
        assert_eq!(state.updates().len(), 0, "the batch applies every update");
        assert_eq!(state.packages[0].version, "2.0");

        state.packages[0].available = Some("3.0".into());
        assert_eq!(state.updates().len(), 1);
        state.mark_update_applied("b");
        assert_eq!(state.updates().len(), 0, "id matching is case-insensitive");
        assert_eq!(state.packages[0].version, "3.0");

        state.mark_uninstalled("B");
        assert!(!state.packages[0].installed);
        assert_eq!(state.packages[0].available, None);

        state.mark_installed("b");
        assert!(state.packages[0].installed);
    }

    #[test]
    fn catalog_label_abbreviates_large_catalogs() {
        let mut state = AppState::default();
        assert_eq!(state.catalog_label(), "—");
        state.packages = vec![pkg("A", "A", CategoryId::Dev)];
        assert_eq!(state.catalog_label(), "1");
        state.packages = (0..11_800)
            .map(|i| pkg(&format!("P{i}"), "p", CategoryId::Dev))
            .collect();
        assert_eq!(state.catalog_label(), "11.8k");
    }

    #[test]
    fn searching_defaults_to_false() {
        assert!(!AppState::default().searching);
    }

    #[test]
    fn page_slice_covers_the_whole_list() {
        let items: Vec<usize> = (0..250).collect();

        let (slice, page, pages) = page_slice(&items, 0);
        assert_eq!((slice.len(), page, pages), (100, 0, 3));
        assert_eq!(slice[0], 0);

        let (slice, page, pages) = page_slice(&items, 2);
        assert_eq!((slice.len(), page, pages), (50, 2, 3));
        assert_eq!(slice[0], 200);

        let (slice, page, pages) = page_slice(&items, 1);
        assert_eq!((slice.len(), page, pages), (100, 1, 3));
        assert_eq!(slice[0], 100);
    }

    #[test]
    fn page_slice_clamps_an_out_of_range_page() {
        let items: Vec<usize> = (0..120).collect();
        let (slice, page, pages) = page_slice(&items, 9);
        assert_eq!((slice.len(), page, pages), (20, 1, 2));
        assert_eq!(slice[0], 100);
    }

    #[test]
    fn page_slice_handles_empty_and_single_page_lists() {
        let empty: Vec<usize> = Vec::new();
        let (slice, page, pages) = page_slice(&empty, 3);
        assert_eq!((slice.len(), page, pages), (0, 0, 1));

        let items: Vec<usize> = (0..100).collect();
        let (slice, page, pages) = page_slice(&items, 1);
        assert_eq!((slice.len(), page, pages), (100, 0, 1));
    }
}
