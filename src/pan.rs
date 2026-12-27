//! 夸克网盘 (Quark Cloud Drive) client: QR login, directory browsing, filename
//! search and game download, running on a background worker thread so the UI
//! never stalls. Desktop `--demo` mode provides an offline fake cloud drive.
//!
//! Login state (cookies) and options live in `quark.json` next to the binary
//! (override with `INSTALLER_PAN_CONFIG`):
//!
//! ```json
//! {
//!   "cookies": { "__puus": "...", "__pus": "..." },
//!   "root_dir": "tf2",
//!   "download_dir": "pan-downloads"
//! }
//! ```
//!
//! Endpoints reverse-engineered from the Quark PC client web API
//! (`drive-pc.quark.cn/1/clouddrive`, `pr=ucpro&fr=pc`).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) quark-cloud-drive/3.14.2 Chrome/112.0.5615.165 Electron/24.1.3.8 Safari/537.36 Channel/pckk_other_ch";
const DRIVE: &str = "https://drive-pc.quark.cn/1/clouddrive";
const ROOT_FID: &str = "0";

pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("INSTALLER_PAN_CONFIG") {
        return PathBuf::from(p);
    }
    // Gizlet OS: the launcher points GIZLET_SAVE_DIR at the app's private
    // per-profile data directory (writable). Prefer it when set.
    if let Ok(dir) = std::env::var("GIZLET_SAVE_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir).join("quark.json");
        }
    }
    // Otherwise prefer the directory of the executable, but only if it is
    // writable: on Gizlet OS apps are installed under /media/tf1 which is
    // mounted read-only, so the exe directory probe fails there and we fall
    // back to the process CWD.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            if dir_writable(d) {
                return d.join("quark.json");
            }
        }
    }
    std::env::current_dir()
        .map(|d| d.join("quark.json"))
        .unwrap_or_else(|_| PathBuf::from("quark.json"))
}

/// Cheap writability probe: try to create+append a probe file in `dir`.
fn dir_writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(".write-probe");
    match std::fs::OpenOptions::new().create(true).append(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanEntry {
    pub fid: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub updated: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSeg {
    pub fid: String,
    pub name: String,
}

/// One user-confirmed manual match: the game's data root on a local volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualBinding {
    pub volume: String,
    pub label: String,
    pub display_path: String,
}

#[derive(Clone, Debug)]
pub struct PanConfig {
    pub cookie: String,
    pub root_dir: String,
    pub download_dir: PathBuf,
    /// game id -> manual binding, persisted in `quark.json` under `manual_bindings`.
    pub manual_bindings: BTreeMap<String, ManualBinding>,
}

impl PanConfig {
    fn load() -> Self {
        let mut cfg = Self {
            cookie: String::new(),
            root_dir: "tf2".into(),
            download_dir: PathBuf::from("pan-downloads"),
            manual_bindings: BTreeMap::new(),
        };
        let path = config_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(map) = v["cookies"].as_object() {
                    let parts: Vec<String> =
                        map.iter().map(|(k, val)| format!("{}={}", k.trim(), val.as_str().unwrap_or_default().trim())).collect();
                    cfg.cookie = parts.join("; ");
                } else if let Some(s) = v["cookie"].as_str() {
                    cfg.cookie = s.trim().to_string();
                }
                if let Some(s) = v["root_dir"].as_str() {
                    cfg.root_dir = s.trim().trim_matches('/').to_string();
                }
                if let Some(s) = v["download_dir"].as_str() {
                    if !s.trim().is_empty() {
                        cfg.download_dir = PathBuf::from(s.trim());
                    }
                }
                if let Some(map) = v["manual_bindings"].as_object() {
                    for (gid, val) in map {
                        let binding = ManualBinding {
                            volume: val["volume"].as_str().unwrap_or_default().to_string(),
                            label: val["label"].as_str().unwrap_or_default().to_string(),
                            display_path: val["display_path"].as_str().unwrap_or_default().to_string(),
                        };
                        if !binding.display_path.is_empty() {
                            cfg.manual_bindings.insert(gid.clone(), binding);
                        }
                    }
                }
            }
        }
        // Anchor a relative download dir under GIZLET_SAVE_DIR (Gizlet OS's
        // writable per-app data dir); absolute paths are kept as configured.
        if cfg.download_dir.is_relative() {
            if let Ok(dir) = std::env::var("GIZLET_SAVE_DIR") {
                if !dir.trim().is_empty() {
                    cfg.download_dir = PathBuf::from(dir.trim()).join(&cfg.download_dir);
                }
            }
        }
        cfg
    }

    fn save_cookies(cookie_map: &BTreeMap<String, String>) -> Result<(), String> {
        let path = config_path();
        let mut v = serde_json::from_str::<Value>(&std::fs::read_to_string(&path).unwrap_or_default()).unwrap_or_else(|_| json!({}));
        if v.get("root_dir").is_none() {
            v["root_dir"] = json!("tf2");
        }
        if v.get("download_dir").is_none() {
            v["download_dir"] = json!("pan-downloads");
        }
        v["cookies"] = cookie_map.iter().map(|(k, val)| (k.clone(), json!(val))).collect::<serde_json::Map<String, Value>>().into();
        let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("写入 {} 失败：{e}", path.display()))
    }

    /// Read-modify-write `manual_bindings` in `quark.json`, preserving cookies and options.
    fn save_manual_bindings(bindings: &BTreeMap<String, ManualBinding>) -> Result<(), String> {
        let path = config_path();
        let mut v = serde_json::from_str::<Value>(&std::fs::read_to_string(&path).unwrap_or_default()).unwrap_or_else(|_| json!({}));
        let obj = bindings
            .iter()
            .map(|(gid, b)| {
                (
                    gid.clone(),
                    json!({ "volume": b.volume, "label": b.label, "display_path": b.display_path }),
                )
            })
            .collect::<serde_json::Map<String, Value>>();
        if obj.is_empty() {
            v.as_object_mut().map(|o| o.remove("manual_bindings"));
        } else {
            v["manual_bindings"] = Value::Object(obj);
        }
        let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("写入 {} 失败：{e}", path.display()))
    }
}

#[derive(Debug)]
pub enum PanCmd {
    ReloadConfig,
    LoginStart,
    LoginPoll,
    LoginRegen,
    /// List the directory at the end of `path`. Empty path = resolve the
    /// configured root folder (default `tf2`) from the drive root.
    ListDir { path: Vec<PathSeg> },
    Search { q: String },
    Download { fid: String, name: String, size: u64 },
    CancelDownload,
    /// Replace the persisted manual bindings with `bindings` (full-map write).
    SetManualBindings { bindings: BTreeMap<String, ManualBinding> },
}

#[derive(Clone, Debug)]
pub enum PanReply {
    Config {
        logged_in: bool,
        root_dir: String,
        download_dir: String,
        manual_bindings: BTreeMap<String, ManualBinding>,
        error: Option<String>,
    },
    Qr { content: String },
    LoginStatus { state: i64, msg: String, done: bool },
    LoginDone { ok: bool, msg: String },
    Entries { path: Vec<PathSeg>, items: Vec<PanEntry>, total: usize, error: Option<String> },
    SearchDone { q: String, items: Vec<PanEntry>, total: usize, error: Option<String> },
    Progress { fid: String, done: u64, total: u64 },
    DownloadDone { fid: String, name: String, dest: String, ok: bool, msg: String },
    Info { msg: String },
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn rid() -> String {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 | (d.as_secs() << 20)).unwrap_or(0);
    format!("{n:016x}")
}

struct Client {
    agent: ureq::Agent,
    cfg: PanConfig,
}

impl Client {
    fn new(cfg: PanConfig) -> Self {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build();
        Self { agent, cfg }
    }

    fn api_get(&self, path: &str, query: &str) -> Result<Value, String> {
        let url = format!("{DRIVE}{path}?pr=ucpro&fr=pc&{query}");
        let mut req = self.agent.get(&url).set("User-Agent", UA).set("Referer", "https://pan.quark.cn/");
        if !self.cfg.cookie.is_empty() {
            req = req.set("Cookie", &self.cfg.cookie);
        }
        let resp = req.call().map_err(|e| format!("GET {path}: {e}"))?;
        let text = resp.into_string().map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("解析响应失败：{e}"))
    }

    fn api_post(&self, path: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{DRIVE}{path}?pr=ucpro&fr=pc");
        let mut req = self
            .agent
            .post(&url)
            .set("User-Agent", UA)
            .set("Referer", "https://pan.quark.cn/")
            .set("Content-Type", "application/json;charset=UTF-8");
        if !self.cfg.cookie.is_empty() {
            req = req.set("Cookie", &self.cfg.cookie);
        }
        let resp = req.send_string(&body.to_string()).map_err(|e| format!("POST {path}: {e}"))?;
        let text = resp.into_string().map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("解析响应失败：{e}"))
    }

    /// One page of a directory listing (dirs first, newest first).
    fn list_page(&self, pdir_fid: &str, page: usize) -> Result<(Vec<PanEntry>, usize), String> {
        let query = format!(
            "pdir_fid={pdir_fid}&_page={page}&_size=100&_fetch_total=1&_sort=file_type:asc,updated_at:desc"
        );
        let d = self.api_get("/file/sort", &query)?;
        if d["code"].as_i64().unwrap_or(-1) != 0 {
            return Err(format!("网盘返回错误：{} ({})", d["message"].as_str().unwrap_or("?"), d["code"].as_i64().unwrap_or(-1)));
        }
        let mut items = Vec::new();
        if let Some(list) = d["data"]["list"].as_array() {
            for it in list {
                items.push(PanEntry {
                    fid: it["fid"].as_str().unwrap_or_default().to_string(),
                    name: it["file_name"].as_str().unwrap_or_default().to_string(),
                    is_dir: it["dir"].as_bool().unwrap_or(false) || it["file_type"].as_i64().unwrap_or(0) == 0,
                    size: it["size"].as_u64().unwrap_or(0),
                    updated: it["updated_at"].as_i64().unwrap_or(0),
                });
            }
        }
        let total = d["metadata"]["_total"].as_u64().or_else(|| d["metadata"]["total"].as_u64()).unwrap_or(items.len() as u64) as usize;
        Ok((items, total))
    }

    fn list_dir(&self, pdir_fid: &str) -> Result<(Vec<PanEntry>, usize), String> {
        let mut all = Vec::new();
        let mut total = 0;
        for page in 1..=20 {
            let (items, t) = self.list_page(pdir_fid, page)?;
            total = if t > 0 { t } else { all.len() + items.len() };
            let got = items.len();
            all.extend(items);
            if got < 100 || all.len() >= total.max(got) {
                break;
            }
        }
        let n = all.len();
        Ok((all, n))
    }

    /// Find the configured root folder (e.g. `tf2`) from the drive root, following
    /// one path segment at a time so `a/b` also works.
    fn resolve_root(&self, root: &str) -> Result<Vec<PathSeg>, String> {
        let mut path = vec![PathSeg { fid: ROOT_FID.into(), name: String::new() }];
        if root.is_empty() {
            return Ok(path);
        }
        let mut cur = ROOT_FID.to_string();
        for seg in root.split('/').filter(|s| !s.is_empty()) {
            let (items, _) = self.list_dir(&cur)?;
            let found = items.iter().find(|e| e.is_dir && e.name.eq_ignore_ascii_case(seg));
            let Some(found) = found else {
                return Err(format!("网盘根目录下未找到文件夹「{seg}」"));
            };
            path.push(PathSeg { fid: found.fid.clone(), name: found.name.clone() });
            cur = found.fid.clone();
        }
        Ok(path)
    }

    fn search(&self, q: &str) -> Result<(Vec<PanEntry>, usize), String> {
        let query = format!("q={}&_page=1&_size=100&_fetch_total=1&_sort=file_type:asc,__change:desc", percent_encode(q));
        let d = self.api_get("/file/search", &query)?;
        if d["code"].as_i64().unwrap_or(-1) != 0 {
            return Err(format!("搜索失败：{} ({})", d["message"].as_str().unwrap_or("?"), d["code"].as_i64().unwrap_or(-1)));
        }
        let mut items = Vec::new();
        if let Some(list) = d["data"]["list"].as_array() {
            for it in list {
                items.push(PanEntry {
                    fid: it["fid"].as_str().unwrap_or_default().to_string(),
                    name: it["file_name"].as_str().unwrap_or_default().to_string(),
                    is_dir: it["dir"].as_bool().unwrap_or(false) || it["file_type"].as_i64().unwrap_or(0) == 0,
                    size: it["size"].as_u64().unwrap_or(0),
                    updated: it["updated_at"].as_i64().unwrap_or(0),
                });
            }
        }
        let total = d["metadata"]["_total"].as_u64().or_else(|| d["metadata"]["total"].as_u64()).unwrap_or(items.len() as u64) as usize;
        Ok((items, total))
    }

    fn download_url(&self, fid: &str) -> Result<(String, u64), String> {
        let d = self.api_post("/file/download", &json!({ "fids": [fid] }))?;
        if d["code"].as_i64().unwrap_or(-1) != 0 {
            return Err(format!("获取下载链接失败：{}", d["message"].as_str().unwrap_or("?")));
        }
        let entry = d["data"].as_array().and_then(|a| a.first()).ok_or("下载接口未返回数据")?;
        let url = entry["download_url"].as_str().ok_or("缺少 download_url")?.to_string();
        let size = entry["size"].as_u64().unwrap_or(0);
        Ok((url, size))
    }
}

// ---------------------------------------------------------------------------
// QR login
// ---------------------------------------------------------------------------

fn qr_token(c: &Client) -> Result<String, String> {
    let url = format!("https://uop.quark.cn/cas/ajax/getTokenForQrcodeLogin?client_id=532&v=1.2&request_id={}", rid());
    let resp = c.agent.get(&url).set("User-Agent", UA).call().map_err(|e| e.to_string())?;
    let d: Value = serde_json::from_str(&resp.into_string().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    d["data"]["members"]["token"].as_str().map(str::to_string).ok_or_else(|| "获取登录 token 失败".into())
}

fn qr_content(token: &str) -> String {
    format!(
        "https://su.quark.cn/4_eMHBJ?token={}&client_id=532&ssb=weblogin&uc_param_str=&uc_biz_str=S:custom%7COPT:SAREA@0%7COPT:IMMERSIVE@1%7COPT:BACK_BTN_STYLE@0",
        percent_encode(token)
    )
}

fn qr_poll(c: &Client, token: &str) -> Result<(i64, String, Option<String>), String> {
    let url = format!(
        "https://uop.quark.cn/cas/ajax/getServiceTicketByQrcodeToken?client_id=532&v=1.2&token={}&request_id={}",
        percent_encode(token),
        rid()
    );
    let resp = c.agent.get(&url).set("User-Agent", UA).call().map_err(|e| e.to_string())?;
    let d: Value = serde_json::from_str(&resp.into_string().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let st = d["status"].as_i64().unwrap_or(0);
    let msg = d["message"].as_str().unwrap_or("").to_string();
    if st == 2_000_000 {
        let ticket = d["data"]["members"]["service_ticket"].as_str().map(str::to_string).ok_or("缺少 service_ticket")?;
        Ok((st, msg, Some(ticket)))
    } else {
        Ok((st, msg, None))
    }
}

fn exchange_ticket(c: &Client, ticket: &str) -> Result<BTreeMap<String, String>, String> {
    let url = format!("https://pan.quark.cn/account/info?st={}&lw=scan", percent_encode(ticket));
    let resp = c
        .agent
        .get(&url)
        .set("User-Agent", UA)
        .set("Referer", "https://pan.quark.cn/")
        .call()
        .map_err(|e| format!("兑换登录态失败：{e}"))?;
    let mut map = BTreeMap::new();
    for v in resp.all("set-cookie") {
        let kv = v.split(';').next().unwrap_or_default();
        if let Some((k, val)) = kv.split_once('=') {
            let k = k.trim().to_string();
            if !val.trim().is_empty() {
                map.insert(k, val.trim().to_string());
            }
        }
    }
    if map.is_empty() {
        return Err("未收到任何登录 Cookie".into());
    }
    Ok(map)
}

// ---------------------------------------------------------------------------
// Demo provider (offline fake cloud drive)
// ---------------------------------------------------------------------------

fn demo_tree() -> Vec<PanEntry> {
    let dir = |n: &str| PanEntry { fid: format!("demo-dir-{n}"), name: n.into(), is_dir: true, size: 0, updated: 1_760_000_000 };
    let file = |n: &str, mb: u64| PanEntry {
        fid: format!("demo-file-{n}"),
        name: n.into(),
        is_dir: false,
        size: mb * 1_048_576,
        updated: 1_760_000_000,
    };
    vec![
        dir("恶魔城-月下夜想曲"),
        dir("寂静岭"),
        file("雷神之锤3-竞技场.zip", 612),
        file("虚幻竞技场2004.pck", 3900),
        file("半条命.gpk", 1870),
        file("gta-vc-port.zip", 1280),
        dir("状态说明-演示数据"),
        file("README.txt", 1),
    ]
}

// ---------------------------------------------------------------------------
// Worker
// ---------------------------------------------------------------------------

pub struct PanWorker {
    tx: Sender<PanCmd>,
    outbox: Arc<Mutex<Vec<PanReply>>>,
}

impl PanWorker {
    pub fn start(is_demo: bool) -> Self {
        let (tx, rx) = channel::<PanCmd>();
        let outbox: Arc<Mutex<Vec<PanReply>>> = Arc::new(Mutex::new(Vec::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let ob = outbox.clone();
        thread::Builder::new().name("quark-pan".into()).spawn(move || worker_loop(rx, ob, cancel, is_demo)).expect("spawn pan worker");
        Self { tx, outbox }
    }

    pub fn send(&self, cmd: PanCmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn poll(&self) -> Vec<PanReply> {
        let mut ob = self.outbox.lock().expect("pan outbox poisoned");
        std::mem::take(&mut *ob)
    }
}

fn push(ob: &Mutex<Vec<PanReply>>, r: PanReply) {
    ob.lock().expect("pan outbox poisoned").push(r);
}

struct WorkerState {
    is_demo: bool,
    client: Option<Client>,
    cfg: PanConfig,
    qr_token: Option<String>,
    path: Vec<PathSeg>,
    demo_polls: u32,
}

fn worker_loop(rx: Receiver<PanCmd>, ob: Arc<Mutex<Vec<PanReply>>>, cancel: Arc<AtomicBool>, is_demo: bool) {
    let cfg = PanConfig::load();
    let mut st = WorkerState {
        is_demo,
        client: if is_demo { None } else { Some(Client::new(cfg.clone())) },
        qr_token: None,
        path: vec![PathSeg { fid: ROOT_FID.into(), name: String::new() }],
        cfg,
        demo_polls: 0,
    };
    push(&ob, PanReply::Config {
        logged_in: st.is_demo || !st.cfg.cookie.is_empty(),
        root_dir: st.cfg.root_dir.clone(),
        download_dir: st.cfg.download_dir.display().to_string(),
        manual_bindings: st.cfg.manual_bindings.clone(),
        error: None,
    });

    while let Ok(cmd) = rx.recv() {
        match cmd {
            PanCmd::ReloadConfig => {
                st.cfg = PanConfig::load();
                st.client = if st.is_demo { None } else { Some(Client::new(st.cfg.clone())) };
                push(&ob, PanReply::Config {
                    logged_in: st.is_demo || !st.cfg.cookie.is_empty(),
                    root_dir: st.cfg.root_dir.clone(),
                    download_dir: st.cfg.download_dir.display().to_string(),
                    manual_bindings: st.cfg.manual_bindings.clone(),
                    error: None,
                });
            }
            PanCmd::SetManualBindings { bindings } => {
                st.cfg.manual_bindings = bindings.clone();
                let msg = match PanConfig::save_manual_bindings(&bindings) {
                    Ok(()) => String::new(),
                    Err(e) => e,
                };
                if !msg.is_empty() {
                    push(&ob, PanReply::Info { msg });
                }
            }
            PanCmd::LoginStart | PanCmd::LoginRegen => {
                if st.is_demo {
                    push(&ob, PanReply::Qr { content: "DEMO-LOGIN".into() });
                    continue;
                }
                let Some(c) = st.client.as_ref() else { continue };
                match qr_token(c) {
                    Ok(tok) => {
                        let content = qr_content(&tok);
                        st.qr_token = Some(tok);
                        push(&ob, PanReply::Qr { content });
                    }
                    Err(e) => push(&ob, PanReply::LoginStatus { state: -1, msg: e, done: false }),
                }
            }
            PanCmd::LoginPoll => {
                if st.is_demo {
                    // Demo "login" completes on the third poll.
                    st.demo_polls += 1;
                    if st.demo_polls >= 3 {
                        st.demo_polls = 0;
                        push(&ob, PanReply::LoginDone { ok: true, msg: "演示登录成功".into() });
                    } else {
                        push(&ob, PanReply::LoginStatus { state: 0, msg: "等待扫码…（演示）".into(), done: false });
                    }
                    continue;
                }
                let Some(c) = st.client.as_ref() else { continue };
                let Some(tok) = st.qr_token.clone() else { continue };
                match qr_poll(c, &tok) {
                    Ok((s, msg, Some(ticket))) => {
                        let _ = (s, &msg);
                        match exchange_ticket(c, &ticket) {
                            Ok(cookies) => {
                                st.cfg.cookie = cookies.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
                                if let Some(cl) = st.client.as_mut() {
                                    cl.cfg.cookie = st.cfg.cookie.clone();
                                }
                                let msg = match PanConfig::save_cookies(&cookies) {
                                    Ok(()) => "扫码登录成功，登录态已保存".into(),
                                    Err(e) => format!("登录成功，但保存配置失败：{e}"),
                                };
                                push(&ob, PanReply::LoginDone { ok: true, msg });
                            }
                            Err(e) => push(&ob, PanReply::LoginDone { ok: false, msg: e }),
                        }
                    }
                    Ok((s, msg, None)) => {
                        let text = match s {
                            500_040_02 => "二维码已过期，请重新生成".to_string(),
                            _ => msg,
                        };
                        push(&ob, PanReply::LoginStatus { state: s, msg: text, done: false });
                    }
                    Err(e) => push(&ob, PanReply::LoginStatus { state: -1, msg: e, done: false }),
                }
            }
            PanCmd::ListDir { path } => {
                if st.is_demo {
                    let out_path = if path.is_empty() {
                        vec![PathSeg { fid: "0".into(), name: String::new() }, PathSeg { fid: "demo-root".into(), name: st.cfg.root_dir.clone() }]
                    } else {
                        path
                    };
                    push(&ob, PanReply::Entries { path: out_path, items: demo_tree(), total: 8, error: None });
                    continue;
                }
                let Some(c) = st.client.as_ref() else { continue };
                if c.cfg.cookie.is_empty() {
                    push(&ob, PanReply::Info { msg: "尚未登录夸克网盘，无法浏览".into() });
                    continue;
                }
                let res = (|| {
                    let (target_fid, out_path) = if path.is_empty() {
                        let p = c.resolve_root(&c.cfg.root_dir)?;
                        (p.last().unwrap().fid.clone(), p)
                    } else {
                        (path.last().unwrap().fid.clone(), path)
                    };
                    let (items, total) = c.list_dir(&target_fid)?;
                    Ok::<_, String>((out_path, items, total))
                })();
                match res {
                    Ok((path, items, total)) => {
                        st.path = path.clone();
                        push(&ob, PanReply::Entries { path, items, total, error: None });
                    }
                    Err(e) => push(&ob, PanReply::Entries { path: st.path.clone(), items: Vec::new(), total: 0, error: Some(e) }),
                }
            }
            PanCmd::Search { q } => {
                if st.is_demo {
                    let q_l = q.to_lowercase();
                    let items: Vec<PanEntry> = demo_tree()
                        .into_iter()
                        .filter(|e| e.name.to_lowercase().contains(&q_l))
                        .collect();
                    push(&ob, PanReply::SearchDone { q, items, total: 8, error: None });
                    continue;
                }
                let Some(c) = st.client.as_ref() else { continue };
                if c.cfg.cookie.is_empty() {
                    push(&ob, PanReply::Info { msg: "尚未登录夸克网盘，无法搜索".into() });
                    continue;
                }
                match c.search(&q) {
                    Ok((items, total)) => push(&ob, PanReply::SearchDone { q, items, total, error: None }),
                    Err(e) => push(&ob, PanReply::SearchDone { q, items: Vec::new(), total: 0, error: Some(e) }),
                }
            }
            PanCmd::Download { fid, name, size } => {
                let dest = st.cfg.download_dir.join(&name);
                if st.is_demo {
                    demo_download(&ob, &cancel, &fid, &name, &dest, size);
                    continue;
                }
                let Some(c) = st.client.as_ref() else { continue };
                download_file(&rx, &ob, &cancel, c, &fid, &name, &dest, size);
            }
            PanCmd::CancelDownload => {
                cancel.store(true, Ordering::Relaxed);
            }
        }
    }
}

fn demo_download(ob: &Mutex<Vec<PanReply>>, cancel: &AtomicBool, fid: &str, name: &str, dest: &std::path::Path, size: u64) {
    let size = if size == 0 { 250 * 1_048_576 } else { size };
    let mut done = 0u64;
    while done < size {
        if cancel.swap(false, Ordering::Relaxed) {
            push(ob, PanReply::DownloadDone { fid: fid.into(), name: name.into(), dest: dest.display().to_string(), ok: false, msg: "已取消".into() });
            return;
        }
        done = (done + size / 40).min(size);
        push(ob, PanReply::Progress { fid: fid.into(), done, total: size });
        thread::sleep(Duration::from_millis(60));
    }
    push(ob, PanReply::DownloadDone {
        fid: fid.into(),
        name: name.into(),
        dest: dest.display().to_string(),
        ok: true,
        msg: "演示下载完成（未写入真实文件）".into(),
    });
}

fn download_file(
    rx: &Receiver<PanCmd>,
    ob: &Mutex<Vec<PanReply>>,
    cancel: &AtomicBool,
    c: &Client,
    fid: &str,
    name: &str,
    dest: &std::path::Path,
    size_hint: u64,
) {
    let done = |d: u64, t: u64| push(ob, PanReply::Progress { fid: fid.into(), done: d, total: t });
    let finish = |ok: bool, msg: String| {
        push(ob, PanReply::DownloadDone { fid: fid.into(), name: name.into(), dest: dest.display().to_string(), ok, msg });
    };

    if let Err(e) = std::fs::create_dir_all(dest.parent().unwrap_or_else(|| std::path::Path::new("."))) {
        finish(false, format!("创建下载目录失败：{e}"));
        return;
    }
    let (url, size) = match c.download_url(fid) {
        Ok(v) => v,
        Err(e) => {
            finish(false, e);
            return;
        }
    };
    let size = if size > 0 { size } else { size_hint };
    let resp = match c
        .agent
        .get(&url)
        .set("User-Agent", UA)
        .set("Referer", "https://pan.quark.cn/")
        .set("Cookie", &c.cfg.cookie)
        .call()
    {
        Ok(r) => r,
        Err(e) => {
            finish(false, format!("连接下载服务器失败：{e}"));
            return;
        }
    };
    let mut file = match std::fs::File::create(dest) {
        Ok(f) => f,
        Err(e) => {
            finish(false, format!("创建文件失败：{e}"));
            return;
        }
    };
    let mut reader = resp.into_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut got = 0u64;
    let mut last_report = 0u64;
    loop {
        // Drain any queued commands (e.g. cancel) while streaming.
        loop {
            match rx.try_recv() {
                Ok(PanCmd::CancelDownload) => {
                    cancel.store(true, Ordering::Relaxed);
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        if cancel.swap(false, Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(dest);
            finish(false, "已取消下载".into());
            return;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if file.write_all(&buf[..n]).is_err() {
                    finish(false, "写入文件失败（磁盘空间不足？）".into());
                    return;
                }
                got += n as u64;
                if got - last_report >= 1_048_576 {
                    last_report = got;
                    done(got, size);
                }
            }
            Err(e) => {
                finish(false, format!("下载中断：{e}"));
                return;
            }
        }
    }
    let _ = file.flush();
    done(got, got.max(1));
    finish(true, format!("下载完成（{} 字节）", got));
}
