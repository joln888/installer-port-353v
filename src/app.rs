//! Installer application state, grouping/matching resolution, filter tabs, and controller actions.

use crate::host::{
    DownloadJob, HelloInfo, HostCmd, HostError, HostReply, HostSnapshot, HostWorker, InstalledApp, LaunchOutcome,
    ScanSnapshot, StartupState, VolumeStatus,
};
use crate::input::{Button, Controls};
use crate::pan::{PanCmd, PanReply, PanWorker};
use crate::rules::{Catalog, GameEntry};
use crate::text::Lang;
use crate::ui::{Rect, TapAction};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const TABS: usize = 4;

/// Which top-level screen the user is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Main,
    Pan,
    Manual,
}

/// Manual path-matching picker state (loose-rule candidates for one game).
pub struct ManualPick {
    pub game_id: String,
    pub game_name: String,
    pub candidates: Vec<crate::host::ScanMatch>,
    pub selected: usize,
    pub scroll: f32,
    pub target_scroll: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterTab {
    All = 0,
    Installable = 1,
    Installed = 2,
    NotFound = 3,
}

impl FilterTab {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Installable,
            2 => Self::Installed,
            3 => Self::NotFound,
            _ => Self::All,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::All => lang.pick("全部", "All"),
            Self::Installable => lang.pick("可安装", "Installable"),
            Self::Installed => lang.pick("已安装", "Installed"),
            Self::NotFound => lang.pick("未找到", "Not Found"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Playability {
    Ready,
    Missing,
    Offline,
    Other(String),
}

impl Playability {
    pub fn from_opt(raw: Option<&str>) -> Self {
        match raw {
            None | Some("ready") => Self::Ready,
            Some("missing") => Self::Missing,
            Some("offline") => Self::Offline,
            Some(other) => Self::Other(other.to_string()),
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchSummary {
    pub volume_label: String,
    pub display_path: String,
    pub zip_entry: Option<String>,
    pub extra_slots: Vec<String>,
    /// True when this location came from a user-confirmed manual match.
    pub manual: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    Installable { loc: MatchSummary },
    Installing { percent: Option<u8>, stage: Option<String>, loc: Option<MatchSummary> },
    Installed { playability: Playability, loc: Option<MatchSummary> },
    NotFound { missing_slots: Vec<String>, found_preview: Option<String>, pan_hit: Option<crate::pan::PanEntry> },
}

impl RowState {
    fn sort_rank(&self) -> u8 {
        match self {
            RowState::Installable { .. } => 0,
            RowState::Installing { .. } => 1,
            RowState::Installed { .. } => 2,
            RowState::NotFound { .. } => 3,
        }
    }

    pub fn matches_tab(&self, tab: FilterTab) -> bool {
        match tab {
            FilterTab::All => true,
            FilterTab::Installable => matches!(self, RowState::Installable { .. } | RowState::Installing { .. }),
            FilterTab::Installed => matches!(self, RowState::Installed { .. }),
            FilterTab::NotFound => matches!(self, RowState::NotFound { .. }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct GameRow {
    pub game: GameEntry,
    pub state: RowState,
    pub original_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyKind {
    Loading,
    RefreshingIndex,
    Installing,
}

/// Banner text for a busy state. Single source for `active_banner`, which shows
/// `Installing` ahead of the standing warnings.
pub fn busy_banner_text(busy: BusyKind, lang: Lang) -> &'static str {
    match busy {
        BusyKind::Loading => lang.pick("正在扫描本地存储卷 L1 索引…", "Scanning local L1 storage indexes…"),
        BusyKind::RefreshingIndex => {
            lang.pick("正在刷新存储卷 L1 文件索引，请稍候…", "Refreshing volume L1 file index…")
        }
        // The confirmation bar draws three directions: they must be entered
        // before A, and pressing A straight away locks the app until restart.
        BusyKind::Installing => lang.pick(
            "请在确认条上先按画出的 3 个方向键，再按 A（直接按 A 会被锁定）",
            "On the confirmation bar, press the 3 directions shown first, then A",
        ),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BannerKind {
    Error,
    Warn,
    Busy,
}

#[derive(Clone, Debug)]
pub struct Banner {
    pub kind: BannerKind,
    pub text: String,
}

/// One in-flight Quark netdisk download shown in the pan screen.
#[derive(Clone, Debug)]
pub struct PanDl {
    pub fid: String,
    pub name: String,
    pub done: u64,
    pub total: u64,
    pub finished: bool,
    pub ok: bool,
}

/// On-screen keyboard state for pan search (row/col cursor, closed = None).
pub type KbCursor = Option<(usize, usize)>;

pub struct App {
    pub catalog: Catalog,
    pub rules_error: Option<String>,
    pub lang: Lang,
    pub light_theme: bool,
    pub is_demo: bool,
    pub hide_demo_badge: bool,
    pub hello: HelloInfo,
    pub offline_reason: Option<String>,
    pub missing_permissions: BTreeSet<String>,
    pub host_error: Option<HostError>,

    pub volumes: Vec<VolumeStatus>,
    pub installed: HashMap<String, InstalledApp>,
    pub downloads: Vec<DownloadJob>,
    pub scan: ScanSnapshot,
    pub pending_installs: HashSet<String>,
    /// The repo whose `store.install` could not be confirmed on this device (no
    /// hardware overlay); pressing A again opens its Store page in the Launcher.
    pub store_fallback: Option<String>,

    pub rows: Vec<GameRow>,
    pub tab: FilterTab,
    pub selected: [usize; TABS],
    pub scroll: [f32; TABS],
    pub target_scroll: [f32; TABS],

    pub screen: Screen,
    pub font_scale: f32,
    pub pan: PanWorker,
    pub pan_logged_in: bool,
    pub pan_cfg_root: String,
    pub pan_cfg_dir: String,
    /// Probe results for missing catalog games: game.id -> Some(file) found on
    /// the Quark drive, None = searched but nothing usable. Absent = not probed yet.
    pub pan_hits: HashMap<String, Option<crate::pan::PanEntry>>,
    /// In-flight probe searches: query -> game.id.
    pub pan_probe_qs: HashMap<String, String>,
    /// Game ids with a probe search currently queued/running.
    pub pan_probing: HashSet<String>,
    /// User-confirmed manual matches: game id -> local match used when the
    /// strict rules found nothing. Persisted via the pan config file.
    pub manual_bindings: HashMap<String, crate::pan::ManualBinding>,
    /// Open manual-match picker (loose-rule candidates for one game).
    pub manual_pick: Option<ManualPick>,
    pub manual_busy: bool,
    pub pan_path: Vec<crate::pan::PathSeg>,
    pub pan_items: Vec<crate::pan::PanEntry>,
    pub pan_selected: usize,
    pub pan_scroll: f32,
    pub pan_target_scroll: f32,
    pub pan_busy: Option<String>,
    pub pan_qr: Option<String>,
    pub pan_login_state: String,
    pub pan_searching: bool,
    pub pan_in_search: bool,
    pub pan_query: String,
    pub pan_kb: KbCursor,
    pub pan_downloads: Vec<PanDl>,
    pub tap_zones: Vec<(Rect, TapAction)>,
    touch_pts: Vec<(f32, f32)>,
    pan_last_login_poll: f64,
    pan_last_event: f64,

    pub busy: Option<BusyKind>,
    pub toast: Option<Toast>,
    pub now: f64,
    pub tab_since: f64,
    pub last_poll: f64,
    pub last_event_drain: f64,
    pub quit: bool,

    worker: HostWorker,
}

impl App {
    pub fn new(catalog: Catalog, rules_error: Option<String>, startup: StartupState, now: f64, pan: PanWorker, font_scale: f32) -> Self {
        let lang = if let Ok(env_lang) = std::env::var("GIZLET_LANG") {
            Lang::from_code(&env_lang)
        } else if let Some(ref prof_lang) = startup.hello.language {
            Lang::from_code(prof_lang)
        } else {
            Lang::detect()
        };
        let light_theme = startup.hello.theme.eq_ignore_ascii_case("light");
        let missing_permissions: BTreeSet<String> = if startup.is_demo || startup.offline_reason.is_some() {
            BTreeSet::new()
        } else {
            startup.hello.missing_core_permissions().into_iter().collect()
        };
        let busy = if startup.initial_snapshot.is_none() && startup.offline_reason.is_none() {
            Some(BusyKind::Loading)
        } else {
            None
        };

        let mut app = Self {
            catalog,
            rules_error,
            lang,
            light_theme,
            is_demo: startup.is_demo,
            hide_demo_badge: false,
            hello: startup.hello,
            offline_reason: startup.offline_reason,
            missing_permissions,
            host_error: None,
            volumes: Vec::new(),
            installed: HashMap::new(),
            downloads: Vec::new(),
            scan: ScanSnapshot::default(),
            pending_installs: HashSet::new(),
            store_fallback: None,
            rows: Vec::new(),
            tab: FilterTab::All,
            selected: [0; TABS],
            scroll: [0.0; TABS],
            target_scroll: [0.0; TABS],
            screen: Screen::Main,
            font_scale,
            pan,
            pan_logged_in: false,
            pan_cfg_root: String::new(),
            pan_cfg_dir: String::new(),
            pan_hits: HashMap::new(),
            pan_probe_qs: HashMap::new(),
            pan_probing: HashSet::new(),
            manual_bindings: HashMap::new(),
            manual_pick: None,
            manual_busy: false,
            pan_path: Vec::new(),
            pan_items: Vec::new(),
            pan_selected: 0,
            pan_scroll: 0.0,
            pan_target_scroll: 0.0,
            pan_busy: None,
            pan_qr: None,
            pan_login_state: String::new(),
            pan_searching: false,
            pan_in_search: false,
            pan_query: String::new(),
            pan_kb: None,
            pan_downloads: Vec::new(),
            tap_zones: Vec::new(),
            touch_pts: Vec::new(),
            pan_last_login_poll: now,
            pan_last_event: now,
            busy,
            toast: None,
            now,
            tab_since: now,
            last_poll: now,
            last_event_drain: now,
            quit: false,
            worker: startup.worker,
        };

        if let Some(snap) = startup.initial_snapshot {
            app.apply_snapshot(snap);
        } else {
            app.recompute_rows();
        }
        app
    }

    /// Queue raw screen-space touch points (converted to logical units by main.rs).
    pub fn queue_touch(&mut self, pts: Vec<(f32, f32)>) {
        if !pts.is_empty() {
            self.touch_pts.extend(pts);
        }
    }

    /// Consume queued touch points against zones registered by the previous draw.
    fn handle_taps(&mut self) {
        let pts = std::mem::take(&mut self.touch_pts);
        if pts.is_empty() || self.tap_zones.is_empty() {
            return;
        }
        let zones = self.tap_zones.clone();
        for (px, py) in pts {
            for (r, action) in &zones {
                if px >= r.x && px <= r.x + r.w && py >= r.y && py <= r.y + r.h {
                    self.run_tap(*action);
                    break;
                }
            }
        }
    }

    fn run_tap(&mut self, action: TapAction) {
        match action {
            TapAction::OpenPan => self.open_pan(),
            TapAction::ClosePan => {
                if self.pan_kb.is_some() {
                    self.pan_kb = None;
                } else {
                    self.screen = Screen::Main;
                }
            }
            TapAction::Tab(i) => self.set_tab(i.min(TABS - 1)),
            TapAction::RefreshIndex => self.trigger_refresh_index(),
            TapAction::BatchInstall => self.trigger_batch_install(),
            TapAction::Row(i) => {
                let t = self.tab.index();
                if self.selected[t] == i {
                    self.trigger_primary_action();
                } else {
                    self.selected[t] = i;
                }
            }
            TapAction::PanRow(i) => {
                if self.pan_selected == i {
                    self.pan_primary();
                } else {
                    self.pan_selected = i;
                }
            }
            TapAction::PanUpDir => self.pan_go_up(),
            TapAction::PanRefresh => self.pan_refresh(),
            TapAction::PanSearch => {
                self.pan_kb = Some((0, 0));
            }
            TapAction::PanLoginStart => self.pan_login_begin(false),
            TapAction::PanLoginRegen => self.pan_login_begin(true),
            TapAction::PanKbKey(i) => self.pan_kb_press(i),
            TapAction::ManualRow(i) => {
                if self.manual_busy {
                    return;
                }
                let selected = self.manual_pick.as_ref().map(|p| p.selected);
                if selected == Some(i) {
                    // Same-row second tap = confirm (mirrors the pan/row pattern).
                    self.confirm_manual_pick();
                } else if let Some(pick) = &mut self.manual_pick {
                    pick.selected = i;
                }
            }
        }
    }

    pub fn open_pan(&mut self) {
        if self.screen == Screen::Pan {
            return;
        }
        self.screen = Screen::Pan;
        self.pan_selected = 0;
        self.pan_scroll = 0.0;
        self.pan_target_scroll = 0.0;
        if self.pan_logged_in && self.pan_items.is_empty() && self.pan_busy.is_none() {
            self.pan_busy = Some(self.lang.pick("正在连接夸克网盘…", "Connecting to Quark Drive…").to_string());
            self.pan.send(PanCmd::ListDir { path: Vec::new() });
        }
        if !self.pan_logged_in {
            self.pan_login_begin(false);
        }
    }

    fn pan_login_begin(&mut self, regen: bool) {
        if self.pan_busy.is_some() {
            return;
        }
        self.pan_busy = Some(self.lang.pick("正在生成登录二维码…", "Generating login QR…").to_string());
        self.pan.send(if regen { PanCmd::LoginRegen } else { PanCmd::LoginStart });
    }

    fn pan_refresh(&mut self) {
        if self.pan_busy.is_some() {
            return;
        }
        if self.pan_in_search {
            self.pan_busy = Some(self.lang.pick("正在搜索…", "Searching…").to_string());
            self.pan.send(PanCmd::Search { q: self.pan_query.clone() });
        } else {
            self.pan_busy = Some(self.lang.pick("正在刷新目录…", "Refreshing…").to_string());
            self.pan.send(PanCmd::ListDir { path: self.pan_path.clone() });
        }
    }

    fn pan_go_up(&mut self) {
        if self.pan_busy.is_some() {
            return;
        }
        if self.pan_in_search {
            self.pan_in_search = false;
            self.pan_refresh();
            return;
        }
        if self.pan_path.len() > 1 {
            self.pan_path.pop();
            self.pan_busy = Some(self.lang.pick("正在打开上级目录…", "Opening parent…").to_string());
            self.pan.send(PanCmd::ListDir { path: self.pan_path.clone() });
        }
    }

    fn pan_primary(&mut self) {
        if self.pan_busy.is_some() {
            return;
        }
        let Some(entry) = self.pan_items.get(self.pan_selected).cloned() else {
            return;
        };
        if entry.is_dir {
            self.pan_busy = Some(format!("{}「{}」…", self.lang.pick("正在打开", "Opening"), entry.name));
            let mut path = self.pan_path.clone();
            path.push(crate::pan::PathSeg { fid: entry.fid, name: entry.name });
            self.pan.send(PanCmd::ListDir { path });
            return;
        }
        if !self.pan_logged_in {
            self.toast(self.lang.pick("尚未登录夸克网盘", "Not logged in to Quark Drive").into(), ToastKind::Warn);
            return;
        }
        let existing = self.pan_downloads.iter().any(|d| d.fid == entry.fid && !d.finished);
        if existing {
            self.toast(self.lang.pick("该文件已在下载队列中", "Already in the download queue").into(), ToastKind::Info);
            return;
        }
        let name = entry.name.clone();
        self.pan_downloads.push(PanDl { fid: entry.fid.clone(), name: name.clone(), done: 0, total: entry.size, finished: false, ok: false });
        self.pan.send(PanCmd::Download { fid: entry.fid, name, size: entry.size });
        self.toast(
            format!("{}：{} → {}", self.lang.pick("开始下载", "Downloading"), entry.name, self.pan_cfg_dir),
            ToastKind::Info,
        );
    }

    fn pan_kb_press(&mut self, i: usize) {
        match i {
            crate::ui::KB_BACKSPACE => {
                self.pan_query.pop();
            }
            crate::ui::KB_CLEAR => {
                self.pan_query.clear();
            }
            crate::ui::KB_SEARCH => {
                let q = self.pan_query.trim().to_string();
                self.pan_kb = None;
                if !q.is_empty() {
                    self.pan_busy = Some(self.lang.pick("正在搜索…", "Searching…").to_string());
                    self.pan.send(PanCmd::Search { q });
                }
            }
            crate::ui::KB_CANCEL => {
                self.pan_kb = None;
            }
            _ => {
                if let Some(ch) = crate::ui::kb_char(i) {
                    self.pan_query.push(ch);
                }
            }
        }
    }

    fn update_keyboard(&mut self, c: &Controls) {
        let (mut row, mut col) = self.pan_kb.unwrap_or((0, 0));
        let rows = crate::ui::KB_ROWS.len() + 1; // + function key row
        let cols = |r: usize| if r < crate::ui::KB_ROWS.len() { crate::ui::KB_ROWS[r].len() } else { 4 };
        if c.nav(Button::Down) {
            row = (row + 1) % rows;
            col = col.min(cols(row) - 1);
        }
        if c.nav(Button::Up) {
            row = (row + rows - 1) % rows;
            col = col.min(cols(row) - 1);
        }
        if c.nav(Button::Right) {
            col = (col + 1) % cols(row);
        }
        if c.nav(Button::Left) {
            col = (col + cols(row) - 1) % cols(row);
        }
        if c.pressed(Button::Y) {
            self.pan_query.pop();
        }
        if c.pressed(Button::X) {
            let q = self.pan_query.trim().to_string();
            self.pan_kb = None;
            if !q.is_empty() {
                self.pan_busy = Some(self.lang.pick("正在搜索…", "Searching…").to_string());
                self.pan.send(PanCmd::Search { q });
            }
        }
        if c.pressed(Button::B) {
            self.pan_kb = None;
            return;
        }
        if c.pressed(Button::A) {
            let idx = if row < crate::ui::KB_ROWS.len() {
                // Index into the flat char grid used by ui::kb_char.
                let mut flat = 0;
                for r in 0..row {
                    flat += crate::ui::KB_ROWS[r].len();
                }
                flat + col
            } else {
                match col {
                    0 => usize::MAX,     // backspace
                    1 => usize::MAX - 1, // clear
                    2 => usize::MAX - 2, // search
                    _ => usize::MAX - 3, // cancel
                }
            };
            self.pan_kb_press(idx);
        }
        self.pan_kb = Some((row, col));
    }

    fn drain_pan(&mut self, now: f64) {
        for reply in self.pan.poll() {
            self.handle_pan_reply(reply);
        }
        // Poll QR login status while a QR is on screen.
        if self.pan_qr.is_some() && now - self.pan_last_login_poll >= 1.5 {
            self.pan_last_login_poll = now;
            self.pan.send(PanCmd::LoginPoll);
        }
    }

    fn handle_pan_reply(&mut self, reply: PanReply) {
        match reply {
            PanReply::Config { logged_in, root_dir, download_dir, manual_bindings, error } => {
                self.pan_logged_in = logged_in;
                self.pan_cfg_root = root_dir;
                self.pan_cfg_dir = download_dir;
                let map: HashMap<String, crate::pan::ManualBinding> =
                    manual_bindings.into_iter().collect();
                if self.manual_bindings != map {
                    self.manual_bindings = map;
                    self.recompute_rows();
                }
                if let Some(e) = error {
                    self.toast(e, ToastKind::Error);
                }
            }
            PanReply::Qr { content } => {
                self.pan_busy = None;
                self.pan_qr = Some(content);
                self.pan_login_state = self.lang.pick("等待扫码…", "Waiting for scan…").into();
            }
            PanReply::LoginStatus { msg, .. } => {
                self.pan_login_state = msg;
            }
            PanReply::LoginDone { ok, msg } => {
                self.pan_qr = None;
                self.pan_busy = None;
                self.toast(msg.clone(), if ok { ToastKind::Success } else { ToastKind::Error });
                if ok {
                    self.pan_logged_in = true;
                    self.pan_refresh();
                    // Now that the drive session exists, re-probe missing games.
                    self.pan_hits.clear();
                    self.pan_probe_qs.clear();
                    self.pan_probing.clear();
                    self.probe_missing_games();
                }
            }
            PanReply::Entries { path, items, total: _, error } => {
                self.pan_busy = None;
                match error {
                    Some(e) => {
                        self.toast(e, ToastKind::Error);
                    }
                    None => {
                        if !path.is_empty() {
                            self.pan_path = path;
                        }
                        self.pan_in_search = false;
                        self.pan_items = items;
                        self.pan_selected = 0;
                        self.pan_scroll = 0.0;
                        self.pan_target_scroll = 0.0;
                    }
                }
            }
            PanReply::SearchDone { q, items, total: _, error } => {
                self.pan_busy = None;
                // Probe search for a missing catalog game (auto-triggered):
                // record the hit silently and keep the pan screen untouched.
                if let Some(game_id) = self.pan_probe_qs.remove(&q) {
                    self.pan_probing.remove(&game_id);
                    let hit = if error.is_some() { None } else { items.into_iter().find(|e| !e.is_dir) };
                    self.pan_hits.insert(game_id, hit);
                    self.recompute_rows();
                    return;
                }
                match error {
                    Some(e) => self.toast(e, ToastKind::Error),
                    None => {
                        self.pan_query = q;
                        self.pan_items = items;
                        self.pan_in_search = true;
                        self.pan_selected = 0;
                        self.pan_scroll = 0.0;
                        self.pan_target_scroll = 0.0;
                    }
                }
            }
            PanReply::Progress { fid, done, total } => {
                if let Some(d) = self.pan_downloads.iter_mut().find(|d| d.fid == fid) {
                    d.done = done;
                    d.total = total;
                }
            }
            PanReply::DownloadDone { fid, name: _, dest, ok, msg } => {
                if let Some(d) = self.pan_downloads.iter_mut().find(|d| d.fid == fid) {
                    d.finished = true;
                    d.ok = ok;
                }
                self.toast(
                    if ok {
                        format!("{} ✓ {} — {}", self.lang.pick("已下载", "Downloaded"), dest, self.lang.pick("回主界面按 Y 刷新索引", "back on Main press Y to rescan"))
                    } else {
                        format!("{}：{}", self.lang.pick("下载失败", "Download failed"), msg)
                    },
                    if ok { ToastKind::Success } else { ToastKind::Error },
                );
            }
            PanReply::Info { msg } => {
                self.toast(msg, ToastKind::Info);
            }
        }
    }

    pub fn toast(&mut self, text: String, kind: ToastKind) {
        // Long messages are instructions the player has to read and act on
        // ("restart, then press the 3 directions first"), so give them time.
        let chars = text.chars().count() as f64;
        let secs = (4.0 + chars / 12.0).clamp(4.0, 11.0);
        self.toast = Some(Toast { text, kind, until: self.now + secs });
    }

    pub fn toast_seconds(text: &str) -> f64 {
        (4.0 + text.chars().count() as f64 / 12.0).clamp(4.0, 11.0)
    }

    pub fn apply_snapshot(&mut self, snap: HostSnapshot) {
        self.installed = snap.installed;
        self.downloads = snap.downloads;
        self.volumes = snap.volumes;
        self.scan = snap.scan;
        for p in snap.missing_permissions {
            self.missing_permissions.insert(p);
        }
        if snap.error.as_ref().is_some_and(|e| e.code != "offline") {
            self.host_error = snap.error;
        }
        self.prune_pending_installs();
        self.recompute_rows();
        self.probe_missing_games();
    }

    fn prune_pending_installs(&mut self) {
        let installed = &self.installed;
        let games = &self.catalog.games;
        self.pending_installs.retain(|repo| {
            let Some(g) = games.iter().find(|g| g.repo == *repo) else {
                return false;
            };
            !installed.contains_key(&g.id)
        });
    }

    /// For every catalog game still NotFound locally, search the (logged-in)
    /// Quark drive once for a matching file so the row can offer a download.
    fn probe_missing_games(&mut self) {
        if !self.pan_logged_in {
            return;
        }
        let lang = self.lang;
        for row in &self.rows {
            let RowState::NotFound { pan_hit: None, .. } = row.state else {
                continue;
            };
            let id = row.game.id.clone();
            if self.pan_hits.contains_key(&id) || self.pan_probing.contains(&id) {
                continue;
            }
            let q = row.game.display_name(lang).trim().to_string();
            if q.is_empty() {
                continue;
            }
            self.pan_probing.insert(id.clone());
            self.pan_probe_qs.insert(q.clone(), id);
            self.pan.send(PanCmd::Search { q });
        }
    }

    pub fn recompute_rows(&mut self) {
        let mut rows = compute_game_rows(
            &self.catalog.games,
            &self.installed,
            &self.downloads,
            &self.pending_installs,
            &self.scan,
            &self.pan_hits,
            &self.manual_bindings,
        );
        rows.sort_by_key(|r| (r.state.sort_rank(), r.original_index));
        self.rows = rows;
        self.clamp_selections();
    }

    fn clamp_selections(&mut self) {        for i in 0..TABS {
            let count = self.count_for_tab(FilterTab::from_index(i));
            if count == 0 {
                self.selected[i] = 0;
                self.scroll[i] = 0.0;
                self.target_scroll[i] = 0.0;
            } else if self.selected[i] >= count {
                self.selected[i] = count - 1;
            }
        }
    }

    pub fn visible_rows(&self) -> Vec<&GameRow> {
        self.rows.iter().filter(|r| r.state.matches_tab(self.tab)).collect()
    }

    pub fn count_for_tab(&self, tab: FilterTab) -> usize {
        self.rows.iter().filter(|r| r.state.matches_tab(tab)).count()
    }

    pub fn installable_repos(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|r| match &r.state {
                RowState::Installable { .. } if !r.game.repo.is_empty() => Some(r.game.repo.clone()),
                _ => None,
            })
            .collect()
    }

    /// Repos to hand off to the Store one at a time after the host reported no
    /// hardware overlay. A single install is the selected row's repo; a batch is
    /// every still-installable repo, in list order.
    fn installable_repos_for_fallback(&self, batch: bool) -> Vec<String> {
        if batch {
            return self.installable_repos();
        }
        let visible = self.visible_rows();
        let idx = self.selected[self.tab.index()];
        visible
            .get(idx)
            .filter(|r| matches!(r.state, RowState::Installable { .. }) && !r.game.repo.is_empty())
            .map(|r| vec![r.game.repo.clone()])
            .unwrap_or_default()
    }

    /// True when the selected row on the current tab is a not-found row (X opens manual match).
    pub fn selected_row_is_not_found(&self) -> bool {
        let visible = self.visible_rows();
        let idx = self.selected[self.tab.index()];
        visible.get(idx).is_some_and(|r| matches!(r.state, RowState::NotFound { .. }))
    }

    pub fn active_banner(&self) -> Option<Banner> {
        let lang = self.lang;
        if let Some(err) = &self.rules_error {
            return Some(Banner {
                kind: BannerKind::Error,
                text: match lang {
                    Lang::Zh => format!("规则文件加载失败：{err}"),
                    Lang::En => format!("Failed to load rules: {err}"),
                },
            });
        }
        if let Some(reason) = &self.offline_reason {
            return Some(Banner {
                kind: BannerKind::Warn,
                text: match lang {
                    Lang::Zh => format!("未连接到质子 OS 主机服务（{reason}）；桌面预览请使用 --demo"),
                    Lang::En => {
                        format!("Gizlet OS host service unavailable ({reason}); pass --demo for desktop preview")
                    }
                },
            });
        }
        if self.hello.kids_mode {
            return Some(Banner {
                kind: BannerKind::Warn,
                text: lang
                    .pick(
                        "当前处于儿童模式：存储扫描与商店安装已受限",
                        "Kids Mode is active: local scanning and Store installs are restricted",
                    )
                    .to_string(),
            });
        }
        // The "press the 3 directions first" hint must be on screen while the bar
        // is up: a standing warning (missing permission) would otherwise hide it
        // for the whole confirmation, which is exactly when it is needed.
        // The "press the 3 directions first" hint must be on screen while the bar
        // is up: a standing warning (missing permission) would otherwise hide it
        // for the whole confirmation, which is exactly when it is needed.
        if matches!(self.busy, Some(BusyKind::Installing)) {
            return Some(Banner { kind: BannerKind::Busy, text: busy_banner_text(BusyKind::Installing, lang).to_string() });
        }
        if !self.missing_permissions.is_empty() {
            let list: Vec<&str> = self.missing_permissions.iter().map(String::as_str).collect();
            let joined = list.join(", ");
            return Some(Banner {
                kind: BannerKind::Warn,
                text: match lang {
                    Lang::Zh => format!("缺少权限：{joined} — 请在系统「应用详情 → 权限」中开启"),
                    Lang::En => format!("Missing permissions: {joined} — enable in App Details -> Permissions"),
                },
            });
        }
        if let Some(busy) = &self.busy {
            return Some(Banner { kind: BannerKind::Busy, text: busy_banner_text(*busy, lang).to_string() });
        }
        if let Some(err) = &self.host_error {
            return Some(Banner {
                kind: BannerKind::Error,
                text: match lang {
                    Lang::Zh => format!("主机服务返回错误：{} ({})", err.message, err.code),
                    Lang::En => format!("Host error: {} ({})", err.message, err.code),
                },
            });
        }
        None
    }

    pub fn set_tab(&mut self, idx: usize) {
        self.tab = FilterTab::from_index(idx.min(TABS - 1));
        self.tab_since = self.now;
    }

    pub fn update(&mut self, c: &Controls, now: f64, dt: f32) {
        self.now = now;
        if self.toast.as_ref().is_some_and(|t| t.until < now) {
            self.toast = None;
        }

        // Process asynchronous replies from the host worker thread.
        for reply in self.worker.poll() {
            self.handle_reply(reply);
        }

        self.drain_pan(now);
        self.handle_taps();

        match self.screen {
            Screen::Main => self.update_main(c, now, dt),
            Screen::Pan => self.update_pan(c, now, dt),
            Screen::Manual => self.update_manual(c),
        }
    }

    /// Opens the loose-rule manual-match picker for the selected NotFound row.
    fn open_manual_pick(&mut self) {
        if self.busy.is_some() || self.manual_busy {
            return;
        }
        if self.offline_reason.is_some() {
            self.toast(self.lang.pick("主机服务离线，无法扫描", "Host service is offline").into(), ToastKind::Warn);
            return;
        }
        if !self.is_demo && !self.hello.can("assets.scan") {
            self.missing_permissions.insert("assets.scan".into());
            self.toast(
                self.lang.pick("缺少 assets.scan 权限，请在应用详情中开启", "Enable assets.scan in App Details").into(),
                ToastKind::Warn,
            );
            return;
        }
        let visible = self.visible_rows();
        let idx = self.selected[self.tab.index()];
        let Some(row) = visible.get(idx) else {
            return;
        };
        let game_id = row.game.id.clone();
        let game_name = row.game.display_name(self.lang).to_string();
        self.manual_busy = true;
        self.manual_pick = Some(ManualPick {
            game_id,
            game_name: game_name.clone(),
            candidates: Vec::new(),
            selected: 0,
            scroll: 0.0,
            target_scroll: 0.0,
        });
        self.screen = Screen::Manual;
        self.toast(
            format!("{}「{}」…", self.lang.pick("正在宽松扫描", "Loose-scanning for"), game_name),
            ToastKind::Info,
        );
        self.worker.send(HostCmd::ManualScan);
    }

    fn update_manual(&mut self, c: &Controls) {
        // Smooth scroll interpolation for the candidate list.
        if let Some(pick) = &mut self.manual_pick {
            let diff = pick.target_scroll - pick.scroll;
            if diff.abs() < 0.5 {
                pick.scroll = pick.target_scroll;
            } else {
                pick.scroll += diff * 0.4;
            }
        }
        if self.manual_busy {
            if c.pressed(Button::B) {
                self.manual_pick = None;
                self.manual_busy = false;
                self.screen = Screen::Main;
            }
            return;
        }
        let Some(pick) = &mut self.manual_pick else {
            self.screen = Screen::Main;
            return;
        };
        let count = pick.candidates.len();
        if count > 0 {
            if c.nav(Button::Down) {
                pick.selected = (pick.selected + 1).min(count - 1);
            }
            if c.nav(Button::Up) {
                pick.selected = pick.selected.saturating_sub(1);
            }
            if c.pressed(Button::R2) {
                pick.selected = (pick.selected + 5).min(count - 1);
            }
            if c.pressed(Button::L2) {
                pick.selected = pick.selected.saturating_sub(5);
            }
        }
        if c.pressed(Button::B) {
            self.manual_pick = None;
            self.screen = Screen::Main;
            return;
        }
        if c.pressed(Button::A) {
            self.confirm_manual_pick();
        }
    }

    /// Binds the currently selected loose-match candidate to its game and persists it.
    fn confirm_manual_pick(&mut self) {
        let Some(pick) = self.manual_pick.as_ref() else {
            return;
        };
        let Some(m) = pick.candidates.get(pick.selected).cloned() else {
            return;
        };
        let game_id = pick.game_id.clone();
        let name = pick.game_name.clone();
        let binding = crate::pan::ManualBinding { volume: m.volume, label: m.label, display_path: m.display_path };
        self.manual_bindings.insert(game_id.clone(), binding);
        let mut map = std::collections::BTreeMap::new();
        for (gid, b) in &self.manual_bindings {
            map.insert(gid.clone(), b.clone());
        }
        self.pan.send(PanCmd::SetManualBindings { bindings: map });
        self.manual_pick = None;
        self.screen = Screen::Main;
        self.recompute_rows();
        let msg = match self.lang {
            Lang::Zh => format!("已手动匹配「{name}」，按 A 安装"),
            Lang::En => format!("Manual match set for {name}; press A to install"),
        };
        self.toast(msg, ToastKind::Success);
    }

    fn update_main(&mut self, c: &Controls, now: f64, dt: f32) {
        // Periodically drain host events & poll live download progress.
        if now - self.last_event_drain >= 0.4 {
            self.last_event_drain = now;
            self.worker.send(HostCmd::DrainEvents);
        }
        let has_active_installs = !self.downloads.is_empty() || !self.pending_installs.is_empty();
        if has_active_installs && self.busy.is_none() && now - self.last_poll >= 1.5 {
            self.last_poll = now;
            self.worker.send(HostCmd::PollProgress);
        }

        // Smooth scroll interpolation.
        let t = self.tab.index();
        let diff = self.target_scroll[t] - self.scroll[t];
        if diff.abs() < 0.5 {
            self.scroll[t] = self.target_scroll[t];
        } else {
            self.scroll[t] += diff * (dt * 14.0).clamp(0.0, 1.0);
        }

        if c.pressed(Button::B) {
            self.quit = true;
            return;
        }
        if c.pressed(Button::Select) {
            self.lang = self.lang.toggle();
        }
        if c.pressed(Button::Start) {
            self.open_pan();
            return;
        }
        if c.pressed(Button::L1) {
            let next = (self.tab.index() + TABS - 1) % TABS;
            self.set_tab(next);
        }
        if c.pressed(Button::R1) {
            let next = (self.tab.index() + 1) % TABS;
            self.set_tab(next);
        }

        let count = self.count_for_tab(self.tab);
        let tab_idx = self.tab.index();
        if count > 0 {
            if c.nav(Button::Down) {
                self.selected[tab_idx] = (self.selected[tab_idx] + 1).min(count - 1);
            }
            if c.nav(Button::Up) {
                self.selected[tab_idx] = self.selected[tab_idx].saturating_sub(1);
            }
            if c.pressed(Button::R2) {
                self.selected[tab_idx] = (self.selected[tab_idx] + 5).min(count - 1);
            }
            if c.pressed(Button::L2) {
                self.selected[tab_idx] = self.selected[tab_idx].saturating_sub(5);
            }
        }

        if c.pressed(Button::Y) {
            self.trigger_refresh_index();
        }
        if c.pressed(Button::X) {
            // On a not-found row, X opens the manual path-matching picker
            // instead of the (meaningless) batch install.
            if self.selected_row_is_not_found() {
                self.open_manual_pick();
            } else {
                self.trigger_batch_install();
            }
        }
        if c.pressed(Button::A) {
            self.trigger_primary_action();
        }
    }

    fn update_pan(&mut self, c: &Controls, now: f64, dt: f32) {
        // Smooth scroll interpolation for the pan list.
        let diff = self.pan_target_scroll - self.pan_scroll;
        if diff.abs() < 0.5 {
            self.pan_scroll = self.pan_target_scroll;
        } else {
            self.pan_scroll += diff * (dt * 14.0).clamp(0.0, 1.0);
        }

        // On-screen keyboard overlay takes over navigation while open.
        if self.pan_kb.is_some() {
            self.update_keyboard(c);
            return;
        }

        let count = self.pan_items.len();
        if count > 0 {
            if c.nav(Button::Down) {
                self.pan_selected = (self.pan_selected + 1).min(count - 1);
            }
            if c.nav(Button::Up) {
                self.pan_selected = self.pan_selected.saturating_sub(1);
            }
            if c.pressed(Button::R2) {
                self.pan_selected = (self.pan_selected + 5).min(count - 1);
            }
            if c.pressed(Button::L2) {
                self.pan_selected = self.pan_selected.saturating_sub(5);
            }
        }

        if c.pressed(Button::B) {
            if self.pan_qr.is_some() {
                self.pan_qr = None;
                self.pan_busy = None;
            } else if self.pan_in_search || self.pan_path.len() > 1 {
                self.pan_go_up();
            } else {
                self.screen = Screen::Main;
            }
            return;
        }
        if c.pressed(Button::Y) {
            self.pan_refresh();
        }
        if c.pressed(Button::X) {
            self.pan_kb = Some((0, 0));
        }
        if c.pressed(Button::Start) {
            self.screen = Screen::Main;
            return;
        }
        if c.pressed(Button::Select) {
            self.lang = self.lang.toggle();
        }
        if c.pressed(Button::A) {
            if self.pan_qr.is_some() {
                self.pan_qr = None;
                self.pan_busy = None;
            } else {
                self.pan_primary();
            }
        }
        let _ = now;
    }

    fn handle_reply(&mut self, reply: HostReply) {
        let lang = self.lang;
        match reply {
            HostReply::Snapshot(snap) => {
                self.busy = None;
                self.apply_snapshot(*snap);
            }
            HostReply::Progress { installed, downloads } => {
                if let Some(map) = installed {
                    self.installed = map;
                }
                if let Some(jobs) = downloads {
                    self.downloads = jobs;
                }
                self.prune_pending_installs();
                self.recompute_rows();
            }
            HostReply::IndexRefreshed { volumes_refreshed, indexed_files, snapshot } => {
                self.busy = None;
                self.host_error = None;
                let no_indexed_volumes = snapshot.volumes.iter().all(|v| !v.indexed);
                self.apply_snapshot(*snapshot);
                let mut msg = match lang {
                    Lang::Zh => format!("已刷新 {volumes_refreshed} 个存储卷（{indexed_files} 个文件）"),
                    Lang::En => format!("Refreshed {volumes_refreshed} volume(s) ({indexed_files} files)"),
                };
                if no_indexed_volumes {
                    let warn = match lang {
                        Lang::Zh => " ⚠ 未检测到已索引的存储卷（游戏卡未插入？）",
                        Lang::En => " ⚠ No indexed volumes detected (is the game card inserted?)",
                    };
                    msg.push_str(warn);
                }
                self.toast(msg, if no_indexed_volumes { ToastKind::Warn } else { ToastKind::Success });
            }
            HostReply::InstallResult { batch, result } => {
                self.busy = None;
                match result {
                    Ok(out) => {
                        for r in &out.queued {
                            self.pending_installs.insert(r.clone());
                        }
                        self.recompute_rows();
                        self.worker.send(HostCmd::PollProgress);
                        let msg = if !out.queued.is_empty() {
                            let n = out.queued.len();
                            match lang {
                                Lang::Zh => {
                                    if batch {
                                        format!("已加入安装队列：{n} 款游戏")
                                    } else {
                                        "已加入后台安装队列".into()
                                    }
                                }
                                Lang::En => {
                                    if batch {
                                        format!("Queued {n} game(s) for install")
                                    } else {
                                        "Queued for install".into()
                                    }
                                }
                            }
                        } else if !out.already_installed.is_empty() {
                            lang.pick("选中的游戏已经安装", "Selected game(s) already installed").into()
                        } else {
                            lang.pick("商店未能接受该安装请求", "Store could not queue the requested package").into()
                        };
                        let kind = if !out.queued.is_empty() { ToastKind::Success } else { ToastKind::Warn };
                        self.toast(msg, kind);
                    }
                    Err(err) if err.is_overlay_unavailable() => {
                        // This device has no /dev/gizlet-osd, so the host cannot ask the
                        // player and nothing was queued. The Launcher's own Store page
                        // confirms without the overlay: hand off there instead. Only one
                        // page can be open at a time, so a batch asks for one at a time.
                        let repos: Vec<String> = self.installable_repos_for_fallback(batch);
                        if let Some(repo) = repos.first().cloned() {
                            let name = self
                                .rows
                                .iter()
                                .find(|r| r.game.repo == repo)
                                .map(|r| r.game.display_name(lang).to_string())
                                .unwrap_or_else(|| repo.clone());
                            let extra = if repos.len() > 1 {
                                match lang {
                                    Lang::Zh => format!("（共 {} 款需逐个安装）", repos.len()),
                                    Lang::En => format!(" ({} to install one by one)", repos.len()),
                                }
                            } else {
                                String::new()
                            };
                            let msg = match lang {
                                Lang::Zh => format!(
                                    "本机无系统确认层，无法直接安装。转到商店页面安装《{name}》，装完后回到本应用继续{extra}"
                                ),
                                Lang::En => format!(
                                    "No system confirmation layer on this device. Opening the Store page for {name}; come back here after it installs{extra}"
                                ),
                            };
                            self.toast(msg, ToastKind::Warn);
                            self.open_store_for(repo);
                        } else {
                            self.handle_host_error(err);
                        }
                    }
                    Err(err) => self.handle_host_error(err),
                }
            }
            HostReply::StoreOpened { repo, result } => match result {
                Ok(()) => {
                    self.quit = true;
                }
                Err(err) => {
                    if self.store_fallback.as_deref() == Some(repo.as_str()) {
                        self.store_fallback = None;
                    }
                    self.handle_host_error(err);
                }
            },
            HostReply::LaunchResult { display_name, result } => match result {
                Ok(LaunchOutcome::ExitToRun) => {
                    self.quit = true;
                }
                Ok(LaunchOutcome::DemoLaunched(_)) => {
                    let msg = match lang {
                        Lang::Zh => format!("演示模式：即将启动《{display_name}》"),
                        Lang::En => format!("Demo mode: would launch {display_name}"),
                    };
                    self.toast(msg, ToastKind::Success);
                }
                Err(err) => self.handle_host_error(err),
            },
            HostReply::ManualScan { result } => {
                self.manual_busy = false;
                let Some(pick) = &mut self.manual_pick else {
                    return;
                };
                match result {
                    Ok(snap) => {
                        let mut candidates: Vec<crate::host::ScanMatch> = Vec::new();
                        for r in &snap.results {
                            if r.id == pick.game_id {
                                candidates.extend(r.matches.iter().cloned());
                            }
                        }
                        candidates.dedup();
                        let n = candidates.len();
                        pick.candidates = candidates;
                        pick.selected = 0;
                        let game = pick.game_name.clone();
                        let msg = if n == 0 {
                            match lang {
                                Lang::Zh => format!(
                                    "宽松扫描未找到「{game}」的候选：请确认游戏数据已拷入存储卡（按 B 返回后按 Y 刷新索引）"
                                ),
                                Lang::En => format!(
                                    "No loose candidates for {game}: copy the game data onto the card (B back, then Y to refresh)"
                                ),
                            }
                        } else {
                            match lang {
                                Lang::Zh => format!("宽松扫描找到 {n} 个候选，按 A 选择确认"),
                                Lang::En => format!("{n} candidate(s) found; press A to confirm"),
                            }
                        };
                        self.toast(msg, if n == 0 { ToastKind::Warn } else { ToastKind::Success });
                    }
                    Err(err) => {
                        self.manual_pick = None;
                        self.screen = Screen::Main;
                        self.handle_host_error(err);
                    }
                }
            }
            HostReply::Event(event) => match event.as_str() {
                "downloads.changed" => {
                    self.worker.send(HostCmd::PollProgress);
                }
                "session.handoff" => {
                    self.quit = true;
                }
                _ => {}
            },
        }
    }

    fn handle_host_error(&mut self, err: HostError) {
        let lang = self.lang;
        if err.is_cancelled() {
            // The broker answers user_cancelled both when the player pressed B on the
            // confirmation bar and when it could not ask at all. Only the first is a
            // real cancel; otherwise show why, or the player sees a mystery "cancelled".
            let declined = err.message.contains("declined") || err.message.contains("cancelled on the hardware overlay");
            let msg = if declined {
                lang.pick("已取消安装", "Install cancelled").into()
            } else {
                match lang {
                    Lang::Zh => format!("安装未进行：{}", err.message),
                    Lang::En => format!("Nothing was installed: {}", err.message),
                }
            };
            self.toast(msg, ToastKind::Warn);
            return;
        }
        if err.is_kids_blocked() {
            self.toast(
                lang.pick("儿童模式下无法执行此操作", "This action is blocked in Kids Mode").into(),
                ToastKind::Warn,
            );
            return;
        }
        // Checked before the generic permission_denied branch: a lockout carries
        // no permission name, and the fix is a restart, not a settings toggle.
        if err.is_lockout() {
            self.toast(
                lang
                    .pick(
                        "本次确认未通过，重启掌机前无法再确认。请重启后重试：先按确认条上画出的 3 个方向键，最后再按 A",
                        "The confirmation was not accepted; none is possible before a restart. Restart the handheld, then press the 3 directions shown on the bar first and A last",
                    )
                    .into(),
                ToastKind::Error,
            );
            return;
        }
        if err.is_permission_denied() {
            if let Some(p) = err.permission.clone() {
                self.missing_permissions.insert(p.clone());
                let msg = match lang {
                    Lang::Zh => format!("缺少权限 {p}：请在应用详情中开启"),
                    Lang::En => format!("Missing permission {p}: enable in App Details"),
                };
                self.toast(msg, ToastKind::Warn);
                return;
            }
        }
        let msg = match err.code.as_str() {
            "assets_missing" => lang.pick("缺少必需的本地游戏文件", "Required local game data is missing").into(),
            "assets_offline" => {
                lang.pick("游戏数据所在的存储卷当前未挂载", "Storage volume for game data is offline").into()
            }
            "space_exhausted" => lang.pick("存储空间不足，无法安装", "Not enough storage space").into(),
            _ => match lang {
                Lang::Zh => format!("操作失败：{}", err.message),
                Lang::En => format!("Action failed: {}", err.message),
            },
        };
        self.toast(msg, ToastKind::Error);
    }

    fn trigger_refresh_index(&mut self) {
        if self.busy.is_some() {
            return;
        }
        if self.offline_reason.is_some() {
            self.toast(self.lang.pick("主机服务离线，无法刷新索引", "Host service is offline").into(), ToastKind::Warn);
            return;
        }
        if !self.is_demo && !self.hello.can("assets.scan") {
            self.missing_permissions.insert("assets.scan".into());
            self.toast(
                self.lang.pick("缺少 assets.scan 权限，请在应用详情中开启", "Enable assets.scan in App Details").into(),
                ToastKind::Warn,
            );
            return;
        }
        self.busy = Some(BusyKind::RefreshingIndex);
        self.worker.send(HostCmd::RefreshIndex);
    }

    /// Hands off to the Launcher's Store page for `repo`. Needs `system.open`;
    /// without it the player is told to grant it, since no other path installs on
    /// a device that has no confirmation overlay.
    fn open_store_for(&mut self, repo: String) {
        if self.busy.is_some() {
            return;
        }
        if !self.is_demo && !self.hello.can("system.open") {
            self.missing_permissions.insert("system.open".into());
            self.toast(
                self.lang
                    .pick("缺少 system.open 权限，无法转到商店页面；请在应用详情中开启", "Enable system.open in App Details to open the Store page")
                    .into(),
                ToastKind::Warn,
            );
            return;
        }
        self.busy = Some(BusyKind::Installing);
        self.store_fallback = Some(repo.clone());
        self.worker.send(HostCmd::OpenStoreDetail { repo });
    }

    fn trigger_batch_install(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let repos = self.installable_repos();
        if repos.is_empty() {
            self.toast(
                self.lang.pick("当前没有待安装的可安装游戏", "No matched games waiting to install").into(),
                ToastKind::Info,
            );
            return;
        }
        if !self.is_demo && !self.hello.can("store.install") {
            self.missing_permissions.insert("store.install".into());
            self.toast(
                self.lang
                    .pick("缺少 store.install 权限，请在应用详情中开启", "Enable store.install in App Details")
                    .into(),
                ToastKind::Warn,
            );
            return;
        }
        self.busy = Some(BusyKind::Installing);
        self.worker.send(HostCmd::Install { repos, batch: true });
    }

    fn trigger_primary_action(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let visible = self.visible_rows();
        let idx = self.selected[self.tab.index()];
        let Some(row) = visible.get(idx).cloned().cloned() else {
            return;
        };
        let display_name = row.game.display_name(self.lang).to_string();
        match row.state {
            RowState::Installable { .. } => {
                if row.game.repo.is_empty() {
                    self.toast(
                        self.lang.pick("此条目未配置商店仓库地址", "No Store repository key for this item").into(),
                        ToastKind::Warn,
                    );
                    return;
                }
                if !self.is_demo && !self.hello.can("store.install") {
                    self.missing_permissions.insert("store.install".into());
                    self.toast(
                        self.lang
                            .pick("缺少 store.install 权限，请在应用详情中开启", "Enable store.install in App Details")
                            .into(),
                        ToastKind::Warn,
                    );
                    return;
                }
                // A previous attempt on this device found no hardware overlay; go straight
                // to the Store page instead of asking the host again (it will refuse the same way).
                if self.store_fallback.as_deref() == Some(row.game.repo.as_str()) {
                    self.open_store_for(row.game.repo.clone());
                    return;
                }
                self.busy = Some(BusyKind::Installing);
                self.worker.send(HostCmd::Install { repos: vec![row.game.repo], batch: false });
            }
            RowState::Installed { playability, .. } => {
                if !playability.is_ready() {
                    let msg = match playability {
                        Playability::Offline => self.lang.pick(
                            "存储卷未挂载：请插入对应 TF2 卡或 U 盘",
                            "Volume offline: insert TF2 card or USB drive",
                        ),
                        _ => self
                            .lang
                            .pick("本地游戏数据缺失，请检查文件或刷新索引", "Required local game data is missing"),
                    };
                    self.toast(msg.into(), ToastKind::Warn);
                    return;
                }
                if !self.is_demo && !self.hello.can("apps.launch") {
                    self.missing_permissions.insert("apps.launch".into());
                    self.toast(
                        self.lang
                            .pick("缺少 apps.launch 权限，请在应用详情中开启", "Enable apps.launch in App Details")
                            .into(),
                        ToastKind::Warn,
                    );
                    return;
                }
                self.worker.send(HostCmd::Launch { id: row.game.id, display_name });
            }
            RowState::Installing { .. } => {
                self.toast(
                    self.lang.pick("正在后台下载安装中，请稍候…", "Install is already in progress…").into(),
                    ToastKind::Info,
                );
            }
            RowState::NotFound { pan_hit: Some(entry), .. } => {
                if !self.pan_logged_in {
                    self.toast(self.lang.pick("尚未登录夸克网盘", "Not logged in to Quark Drive").into(), ToastKind::Warn);
                    return;
                }
                if self.pan_downloads.iter().any(|d| d.fid == entry.fid && !d.finished) {
                    self.toast(self.lang.pick("该文件已在下载队列中", "Already in the download queue").into(), ToastKind::Info);
                    return;
                }
                let name = entry.name.clone();
                self.pan_downloads.push(PanDl {
                    fid: entry.fid.clone(),
                    name: name.clone(),
                    done: 0,
                    total: entry.size,
                    finished: false,
                    ok: false,
                });
                self.pan.send(PanCmd::Download { fid: entry.fid, name, size: entry.size });
                self.toast(
                    format!(
                        "{}：{} → {}",
                        self.lang.pick("从网盘下载", "Downloading from drive"),
                        entry.name,
                        if self.pan_cfg_dir.is_empty() { "pan-downloads".into() } else { self.pan_cfg_dir.clone() }
                    ),
                    ToastKind::Info,
                );
            }
            RowState::NotFound { pan_hit: None, .. } => {
                self.toast(
                    self.lang
                        .pick(
                            "本地与网盘均未找到 · 按 X 手动匹配本地路径",
                            "Not found locally or on drive · press X to match a path manually",
                        )
                        .into(),
                    ToastKind::Info,
                );
            }
        }
    }
}

/// Computes grouped row states from rules, installed apps, active downloads, and stateless L1 scan results.
/// `manual_bindings` (user-confirmed loose matches) fill slots the strict rules missed.
pub fn compute_game_rows(
    games: &[GameEntry],
    installed: &HashMap<String, InstalledApp>,
    downloads: &[DownloadJob],
    pending_installs: &HashSet<String>,
    scan: &ScanSnapshot,
    pan_hits: &HashMap<String, Option<crate::pan::PanEntry>>,
    manual_bindings: &HashMap<String, crate::pan::ManualBinding>,
) -> Vec<GameRow> {
    let mut rows = Vec::with_capacity(games.len());

    for (original_index, game) in games.iter().enumerate() {
        // Match every declared slot against scan.results, falling back to the
        // user's manual binding for slots the strict rules could not find.
        let binding = manual_bindings.get(&game.id);
        let manual_match = binding.map(|b| crate::host::ScanMatch {
            volume: b.volume.clone(),
            label: b.label.clone(),
            display_path: b.display_path.clone(),
            zip_entry: None,
        });
        let mut slot_matches = Vec::with_capacity(game.slots.len());
        let mut missing_slots = Vec::new();
        let mut found_preview: Option<String> = None;
        let mut any_manual = false;

        for slot in &game.slots {
            let best = scan
                .results
                .iter()
                .find(|r| {
                    r.id == game.id
                        && r.asset == slot.asset
                        && (r.repo.is_empty() || game.repo.is_empty() || r.repo == game.repo)
                        && !r.matches.is_empty()
                })
                .and_then(|r| r.matches.first())
                .cloned()
                .or_else(|| manual_match.clone());

            if let Some(m) = best {
                let is_manual = scan
                    .results
                    .iter()
                    .find(|r| r.id == game.id && r.asset == slot.asset && !r.matches.is_empty())
                    .is_none();
                any_manual |= is_manual;
                if found_preview.is_none() {
                    found_preview = Some(format!("{}: {}/{}", slot.asset, m.label, m.display_path));
                }
                slot_matches.push((slot.asset.clone(), m));
            } else {
                missing_slots.push(slot.asset.clone());
            }
        }

        let all_slots_matched = !game.slots.is_empty() && missing_slots.is_empty();
        let loc = if all_slots_matched {
            let primary_asset = &game.slots[game.primary_slot_index()].asset;
            let primary = slot_matches
                .iter()
                .find(|(a, _)| a == primary_asset)
                .or_else(|| slot_matches.first())
                .map(|(_, m)| m.clone());
            primary.map(|m| {
                let extra_slots =
                    slot_matches.iter().filter(|(a, _)| a != primary_asset).map(|(a, _)| a.clone()).collect();
                MatchSummary {
                    volume_label: m.label,
                    display_path: m.display_path,
                    zip_entry: m.zip_entry,
                    extra_slots,
                    manual: any_manual,
                }
            })
        } else {
            None
        };

        let active_dl = downloads
            .iter()
            .find(|d| !d.removing && (d.id == game.id || (!game.repo.is_empty() && d.repo == game.repo)));

        let state = if let Some(inst) = installed.get(&game.id) {
            RowState::Installed { playability: Playability::from_opt(inst.playability.as_deref()), loc }
        } else if let Some(job) = active_dl {
            RowState::Installing { percent: job.percent(), stage: job.stage.clone(), loc }
        } else if !game.repo.is_empty() && pending_installs.contains(&game.repo) {
            RowState::Installing { percent: None, stage: Some("queued".into()), loc }
        } else if let Some(loc) = loc {
            RowState::Installable { loc }
        } else {
            let pan_hit = pan_hits.get(&game.id).cloned().flatten();
            RowState::NotFound { missing_slots, found_preview, pan_hit }
        };

        rows.push(GameRow { game: game.clone(), state, original_index });
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{RuleScanResult, ScanMatch};
    use crate::rules::SlotSpec;
    use std::collections::BTreeMap;

    fn sample_multi_slot_game() -> GameEntry {
        GameEntry {
            repo: "gizlet.io/idy/naomi-alien-front".into(),
            id: "io.gizlet.naomi.alien-front".into(),
            name: "Alien Front".into(),
            names: BTreeMap::from([("zh-CN".into(), "异形前线".into())]),
            slots: vec![
                SlotSpec { asset: "rom".into(), kind: "file".into() },
                SlotSpec { asset: "bios".into(), kind: "file".into() },
            ],
        }
    }

    #[test]
    fn installing_banner_says_how_to_answer_the_bar() {
        // On a device that has not granted system.open the missing-permission
        // warning is standing; the hint must not wait behind it.
        let zh = busy_banner_text(BusyKind::Installing, Lang::Zh);
        let en = busy_banner_text(BusyKind::Installing, Lang::En);
        assert!(zh.contains("3 个方向") && zh.contains("再按 A"), "{zh}");
        assert!(en.contains("3 directions") && en.contains("then A"), "{en}");
        // Directions come first, A last, in that order in the sentence.
        assert!(zh.find("方向").unwrap() < zh.find("再按 A").unwrap());
        // The other busy states keep their progress wording.
        assert!(busy_banner_text(BusyKind::Loading, Lang::Zh).contains("扫描"));
        assert!(busy_banner_text(BusyKind::RefreshingIndex, Lang::Zh).contains("刷新"));
    }

    #[test]
    fn toast_stays_longer_for_instructions_than_for_status() {
        // Short status line stays close to the old 4 s (a few chars add a fraction).
        assert!(App::toast_seconds("已取消安装") < 4.5);
        // The lockout hint is ~50 chars: must be readable, and capped.
        let hint = "本次确认未通过，重启掌机前无法再确认。请重启后重试：先按确认条上画出的 3 个方向键，最后再按 A";
        assert!(hint.chars().count() > 40);
        let secs = App::toast_seconds(hint);
        assert!(secs >= 7.0, "lockout hint only shows for {secs}s");
        assert_eq!(App::toast_seconds(&"x".repeat(2000)), 11.0);
    }

    #[test]
    fn multi_slot_game_requires_all_slots_to_be_installable() {
        let game = sample_multi_slot_game();
        // Only `rom` matched -> still NotFound with missing `bios` hint.
        let partial_scan = ScanSnapshot {
            unindexed_volumes: Vec::new(),
            results: vec![RuleScanResult {
                id: game.id.clone(),
                asset: "rom".into(),
                repo: game.repo.clone(),
                matches: vec![ScanMatch {
                    volume: "uuid:TF2".into(),
                    label: "EASYROMS".into(),
                    display_path: "roms/naomi/alienfnt.zip".into(),
                    zip_entry: None,
                }],
            }],
        };
        let rows = compute_game_rows(std::slice::from_ref(&game), &HashMap::new(), &[], &HashSet::new(), &partial_scan, &HashMap::new(), &HashMap::new());
        match &rows[0].state {
            RowState::NotFound { missing_slots, found_preview, .. } => {
                assert_eq!(missing_slots, &vec!["bios".to_string()]);
                assert!(found_preview.as_deref().unwrap().contains("alienfnt.zip"));
            }
            other => panic!("expected NotFound for partial match, got {other:?}"),
        }

        // Both `rom` and `bios` matched -> Installable with extra_slots = ["bios"].
        let mut full_scan = partial_scan;
        full_scan.results.push(RuleScanResult {
            id: game.id.clone(),
            asset: "bios".into(),
            repo: game.repo.clone(),
            matches: vec![ScanMatch {
                volume: "uuid:TF2".into(),
                label: "EASYROMS".into(),
                display_path: "bios/naomi.zip".into(),
                zip_entry: None,
            }],
        });
        let rows = compute_game_rows(&[game], &HashMap::new(), &[], &HashSet::new(), &full_scan, &HashMap::new(), &HashMap::new());
        match &rows[0].state {
            RowState::Installable { loc } => {
                assert_eq!(loc.volume_label, "EASYROMS");
                assert_eq!(loc.display_path, "roms/naomi/alienfnt.zip");
                assert_eq!(loc.extra_slots, vec!["bios".to_string()]);
            }
            other => panic!("expected Installable, got {other:?}"),
        }
    }

    #[test]
    fn pan_hit_surfaces_on_notfound_rows() {
        let game = sample_multi_slot_game();
        let hit = crate::pan::PanEntry {
            fid: "q1".into(),
            name: "alien-front.zip".into(),
            is_dir: false,
            size: 734_003_200,
            updated: 0,
        };
        let mut hits = HashMap::new();
        hits.insert(game.id.clone(), Some(hit));
        let rows = compute_game_rows(&[game], &HashMap::new(), &[], &HashSet::new(), &ScanSnapshot::default(), &hits, &HashMap::new());
        match &rows[0].state {
            RowState::NotFound { pan_hit: Some(e), .. } => {
                assert_eq!(e.name, "alien-front.zip");
                assert_eq!(e.size, 734_003_200);
            }
            other => panic!("expected NotFound with pan_hit, got {other:?}"),
        }
        // Searched but nothing on the drive -> pan_hit stays None.
        let mut none = HashMap::new();
        none.insert("io.gizlet.naomi.alien-front".to_string(), None);
        let game = sample_multi_slot_game();
        let rows = compute_game_rows(&[game], &HashMap::new(), &[], &HashSet::new(), &ScanSnapshot::default(), &none, &HashMap::new());
        assert!(matches!(&rows[0].state, RowState::NotFound { pan_hit: None, .. }));
    }

    #[test]
    fn manual_binding_fills_unmatched_slots() {
        let game = sample_multi_slot_game();
        let mut manual = HashMap::new();
        manual.insert(
            game.id.clone(),
            crate::pan::ManualBinding {
                volume: "uuid:TF2".into(),
                label: "EASYROMS".into(),
                display_path: "ports/my-game-data".into(),
            },
        );
        // Strict scan empty: the manual binding turns the row installable.
        let rows = compute_game_rows(
            std::slice::from_ref(&game),
            &HashMap::new(),
            &[],
            &HashSet::new(),
            &ScanSnapshot::default(),
            &HashMap::new(),
            &manual,
        );
        match &rows[0].state {
            RowState::Installable { loc } => {
                assert!(loc.manual, "loc must be flagged manual");
                assert_eq!(loc.display_path, "ports/my-game-data");
                assert_eq!(loc.volume_label, "EASYROMS");
            }
            other => panic!("expected Installable from manual binding, got {other:?}"),
        }

        // Strict match wins: the manual binding must NOT flag the row.
        let mut strict_scan = ScanSnapshot::default();
        for slot in &game.slots {
            strict_scan.results.push(crate::host::RuleScanResult {
                id: game.id.clone(),
                asset: slot.asset.clone(),
                repo: game.repo.clone(),
                matches: vec![crate::host::ScanMatch {
                    volume: "uuid:TF2".into(),
                    label: "EASYROMS".into(),
                    display_path: format!("roms/x/{0}.bin", slot.asset),
                    zip_entry: None,
                }],
            });
        }
        let rows = compute_game_rows(
            &[game],
            &HashMap::new(),
            &[],
            &HashSet::new(),
            &strict_scan,
            &HashMap::new(),
            &manual,
        );
        match &rows[0].state {
            RowState::Installable { loc } => assert!(!loc.manual, "strict match must not be manual"),
            other => panic!("expected Installable from strict scan, got {other:?}"),
        }
    }

    #[test]
    fn download_and_installed_states_take_precedence() {
        let game = sample_multi_slot_game();
        let dl = DownloadJob {
            id: game.id.clone(),
            name: "Alien Front".into(),
            repo: game.repo.clone(),
            active: true,
            removing: false,
            stage: Some("downloading".into()),
            done: 50,
            total: 100,
        };
        let rows = compute_game_rows(
            std::slice::from_ref(&game),
            &HashMap::new(),
            &[dl],
            &HashSet::new(),
            &ScanSnapshot::default(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert!(matches!(rows[0].state, RowState::Installing { percent: Some(50), .. }));

        let mut installed = HashMap::new();
        installed.insert(
            game.id.clone(),
            InstalledApp {
                id: game.id.clone(),
                name: "Alien Front".into(),
                localized_name: "异形前线".into(),
                playability: Some("missing".into()),
                version: "1.0.0".into(),
            },
        );
        let rows = compute_game_rows(&[game], &installed, &[], &HashSet::new(), &ScanSnapshot::default(), &HashMap::new(), &HashMap::new());
        assert!(matches!(rows[0].state, RowState::Installed { playability: Playability::Missing, .. }));
    }
}
