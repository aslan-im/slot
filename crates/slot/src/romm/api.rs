use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use slot_store::Platform;

use super::conf::RommConf;
use crate::update::CONNECT_TIMEOUT;

const READ_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK: usize = 64 * 1024;
const SCOPES: [&str; 6] = [
    "devices.read",
    "devices.write",
    "roms.read",
    "platforms.read",
    "assets.read",
    "assets.write",
];
/// A save sync gives up on a server that does not answer this fast, so a game is never kept
/// waiting on one that is off.
pub const SYNC_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How many games one page of the library holds.
pub const PAGE: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub device_code: String,
    pub user_code: String,
    pub path: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Poll {
    Waiting,
    SlowDown,
    Denied,
    Expired,
    Paired { token: String, device_id: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Install {
    pub id: String,
    pub rom_id: u64,
    pub file_ids: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RomFile {
    pub id: u64,
    pub file_name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RomInfo {
    pub platform_slug: String,
    pub fs_name: String,
    pub files: Vec<RomFile>,
    /// Where on the server its large cover is, when it has one.
    pub cover: Option<String>,
}

/// What RomM tells of one game, for its page in the library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub id: u64,
    pub name: String,
    pub summary: String,
    pub genres: Vec<String>,
    /// The year it first came out, when RomM knows it.
    pub year: Option<i64>,
    /// The size of its file, in bytes, or 0 when RomM did not say.
    pub size: u64,
    /// Where on the server its cover is, when it has one.
    pub cover: Option<String>,
    /// Where on the server its screenshots are.
    pub shots: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Cancel {
    own: Arc<AtomicBool>,
    halt: Arc<AtomicBool>,
}

impl Cancel {
    pub fn new(halt: Arc<AtomicBool>) -> Cancel {
        Cancel {
            own: Arc::default(),
            halt,
        }
    }

    pub fn set(&self) {
        self.own.store(true, Ordering::SeqCst);
    }

    pub fn is_set(&self) -> bool {
        self.own.load(Ordering::SeqCst) || self.halt.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done,
    AlreadyInstalled,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ApiError {
    Unauthorized,
    NotFound,
    Client(u16),
    Server(u16),
    Offline,
    Cancelled,
    Truncated,
    Write(String),
}

pub trait Api: Send {
    fn version(&self) -> Result<String, ApiError>;
    fn pair_start(&self, conf: &RommConf) -> Result<Pending, ApiError>;
    fn pair_poll(&self, device_code: &str) -> Result<Poll, ApiError>;
    fn enable_install(&self, device_id: &str, token: &str) -> Result<(), ApiError>;
    fn claim(&self) -> Result<Vec<Install>, ApiError>;
    fn device_exists(&self) -> Result<bool, ApiError>;
    fn rom(&self, id: u64) -> Result<RomInfo, ApiError>;
    fn download(
        &self,
        rom: u64,
        name: &str,
        file_ids: &[u64],
        to: &Path,
        cancel: &Cancel,
    ) -> Result<(), ApiError>;
    fn report(&self, id: &str, outcome: &Outcome) -> Result<(), ApiError>;
    fn delete_device(&self) -> Result<(), ApiError>;
    /// A picture RomM keeps, such as a cover, by its path on the server.
    fn asset(&self, _path: &str) -> Result<Vec<u8>, ApiError> {
        Err(ApiError::NotFound)
    }
}

/// A system in the RomM library that slot plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    pub id: u64,
    pub platform: Platform,
    /// RomM's name for it, to show.
    pub name: String,
    /// How many games RomM holds for it.
    pub count: u64,
}

/// One game in the RomM library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    pub id: u64,
    pub platform: Platform,
    pub fs_name: String,
    pub fs_name_no_ext: String,
    /// RomM's name for it, to show: its title, or its file's name without the extension.
    pub name: String,
    /// The size of its file, in bytes, or 0 when RomM did not say.
    pub size: u64,
    /// Whether it is more than one file, which slot does not install.
    pub multi: bool,
}

/// One page of a system's games, and how many it has in all.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub games: Vec<Game>,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SyncAction {
    Upload,
    Download,
    Conflict,
}

/// What RomM asks of the device for one game's save.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncOp {
    pub action: SyncAction,
    pub rom_id: u64,
    pub save_id: Option<u64>,
    pub server_updated_at: Option<String>,
    pub server_content_hash: Option<String>,
}

/// A save RomM holds in a game's slot.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotSave {
    pub id: u64,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Negotiated {
    pub session: Option<u64>,
    pub ops: Vec<SyncOp>,
}

/// Where a save goes when it is sent to RomM.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveUpload<'a> {
    pub rom_id: u64,
    pub emulator: &'a str,
    pub content_hash: &'a str,
    pub slot: Option<&'a str>,
    pub session: Option<u64>,
    pub overwrite: bool,
}

/// RomM's side of a save sync.
pub trait SaveApi: Send {
    fn platforms(&self) -> Result<Vec<Shelf>, ApiError>;
    fn roms(&self, shelf: &Shelf, offset: usize, limit: usize) -> Result<Page, ApiError>;
    fn negotiate(&self, body: &serde_json::Value) -> Result<Negotiated, ApiError>;
    fn upload_save(&self, to: &SaveUpload, file_name: &str, bytes: &[u8]) -> Result<(), ApiError>;
    /// The saves RomM holds for a game in one slot.
    fn slot_saves(&self, rom_id: u64, slot: &str) -> Result<Vec<SlotSave>, ApiError>;
    fn save_content(&self, save_id: u64) -> Result<Vec<u8>, ApiError>;
    fn downloaded(&self, save_id: u64, content_hash: &str) -> Result<(), ApiError>;
    fn complete(&self, session: u64, done: usize, failed: usize) -> Result<(), ApiError>;
    /// What RomM tells of one game, for its page.
    fn card(&self, _rom_id: u64) -> Result<Card, ApiError> {
        Err(ApiError::NotFound)
    }
    /// A picture RomM keeps, such as a cover, by its path on the server.
    fn asset(&self, _path: &str) -> Result<Vec<u8>, ApiError> {
        Err(ApiError::NotFound)
    }
}

/// The system a RomM platform is, by its slug or its folder's. Only the systems whose saves are
/// a `.sav` slot writes itself.
pub fn platform_for(slug: &str, fs_slug: &str) -> Option<Platform> {
    let named = |s: &str| match s.to_ascii_lowercase().as_str() {
        "gb" => Some(Platform::Gb),
        "gbc" => Some(Platform::Gbc),
        "gba" => Some(Platform::Gba),
        _ => None,
    };
    named(slug).or_else(|| named(fs_slug))
}

pub fn parse_platforms(json: &str) -> Result<Vec<Shelf>, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let list = v.as_array().ok_or(ApiError::Server(200))?;
    Ok(list
        .iter()
        .filter_map(|p| {
            let s = |k: &str| p[k].as_str().unwrap_or_default();
            Some(Shelf {
                id: p["id"].as_u64()?,
                platform: platform_for(s("slug"), s("fs_slug"))?,
                name: [s("display_name"), s("name"), s("slug")]
                    .into_iter()
                    .find(|n| !n.is_empty())
                    .unwrap_or_default()
                    .to_string(),
                count: p["rom_count"].as_u64().unwrap_or(0),
            })
        })
        .collect())
}

pub fn parse_roms(json: &str, platform: Platform) -> Result<Page, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let items = v["items"].as_array().ok_or(ApiError::Server(200))?;
    Ok(Page {
        games: items
            .iter()
            .filter_map(|r| {
                let s = |k: &str| r[k].as_str().unwrap_or_default().to_string();
                let fs_name_no_ext = s("fs_name_no_ext");
                Some(Game {
                    id: r["id"].as_u64()?,
                    platform,
                    fs_name: Some(s("fs_name")).filter(|n| !n.is_empty())?,
                    name: Some(s("name"))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| fs_name_no_ext.clone()),
                    fs_name_no_ext,
                    size: r["fs_size_bytes"].as_u64().unwrap_or(0),
                    multi: r["has_multiple_files"].as_bool().unwrap_or(false),
                })
            })
            .collect(),
        total: v["total"].as_u64().unwrap_or(0) as usize,
    })
}

pub fn parse_negotiated(json: &str) -> Result<Negotiated, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    Ok(Negotiated {
        session: v["session_id"].as_u64(),
        ops: v["operations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|op| {
                Some(SyncOp {
                    action: match op["action"].as_str()? {
                        "upload" => SyncAction::Upload,
                        "download" => SyncAction::Download,
                        "conflict" => SyncAction::Conflict,
                        _ => return None,
                    },
                    rom_id: op["rom_id"].as_u64()?,
                    save_id: op["save_id"].as_u64(),
                    server_updated_at: op["server_updated_at"].as_str().map(str::to_string),
                    server_content_hash: op["server_content_hash"].as_str().map(str::to_string),
                })
            })
            .collect(),
    })
}

pub fn parse_slot_saves(json: &str) -> Result<Vec<SlotSave>, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let list = v.as_array().ok_or(ApiError::Server(200))?;
    Ok(list
        .iter()
        .filter_map(|s| {
            Some(SlotSave {
                id: s["id"].as_u64()?,
                updated_at: s["updated_at"].as_str().map(str::to_string),
            })
        })
        .collect())
}

pub fn slot_saves_path(rom_id: u64, slot: &str) -> String {
    format!("/api/saves?rom_id={rom_id}&slot={}", percent_encode(slot))
}

pub fn roms_path(platform_id: u64, offset: usize, limit: usize) -> String {
    format!(
        "/api/roms?platform_ids={platform_id}&limit={limit}&offset={offset}\
         &order_by=name&order_dir=asc&with_char_index=false&with_filter_values=false"
    )
}

pub fn upload_path(to: &SaveUpload, device_id: &str) -> String {
    let mut path = format!(
        "/api/saves?rom_id={}&emulator={}&device_id={}&content_hash={}",
        to.rom_id,
        percent_encode(to.emulator),
        percent_encode(device_id),
        percent_encode(to.content_hash),
    );
    if let Some(slot) = to.slot {
        path.push_str(&format!("&slot={}", percent_encode(slot)));
    }
    if let Some(id) = to.session {
        path.push_str(&format!("&session_id={id}"));
    }
    if to.overwrite {
        path.push_str("&overwrite=true");
    }
    path
}

/// A `multipart/form-data` body holding one file, as `field`, named `file_name`.
pub fn multipart(boundary: &str, field: &str, file_name: &str, bytes: &[u8]) -> Vec<u8> {
    let name = file_name.replace(['"', '\r', '\n'], "_");
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// A boundary no save holds: one made from the save's own hash cannot be inside it by chance
/// more often than a hash collides.
pub fn boundary_for(content_hash: &str) -> String {
    format!("slot-save-{content_hash}")
}

pub fn version_ok(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next().and_then(|p| p.parse::<u64>().ok());
    if major.is_none() {
        return true;
    }
    let minor = parts.next().and_then(|p| p.parse::<u64>().ok());
    let patch = parts.next().and_then(|p| p.parse::<u64>().ok());
    match (major, minor, patch, parts.next()) {
        (Some(major), Some(minor), Some(_), None) => (major, minor) >= (5, 4),
        _ => false,
    }
}

pub fn status_error(status: u16) -> ApiError {
    match status {
        401 => ApiError::Unauthorized,
        404 => ApiError::NotFound,
        400..=499 => ApiError::Client(status),
        _ => ApiError::Server(status),
    }
}

pub fn parse_version(json: &str) -> Result<String, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    v["SYSTEM"]["VERSION"]
        .as_str()
        .map(str::to_string)
        .ok_or(ApiError::Server(200))
}

pub fn parse_pending(json: &str) -> Result<Pending, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let text = |key: &str| v[key].as_str().map(str::to_string);
    Ok(Pending {
        device_code: text("device_code").ok_or(ApiError::Server(200))?,
        user_code: text("user_code").ok_or(ApiError::Server(200))?,
        path: text("verification_path_complete").ok_or(ApiError::Server(200))?,
        interval: v["interval"].as_u64().unwrap_or(5),
        expires_in: v["expires_in"].as_u64().unwrap_or(600),
    })
}

pub fn parse_poll(status: u16, body: &str) -> Result<Poll, ApiError> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    match status {
        200 => {
            let token = v["access_token"].as_str().ok_or(ApiError::Server(200))?;
            let device_id = v["device_id"].as_str().ok_or(ApiError::Server(200))?;
            Ok(Poll::Paired {
                token: token.to_string(),
                device_id: device_id.to_string(),
            })
        }
        400 => match v["detail"].as_str() {
            Some("authorization_pending") => Ok(Poll::Waiting),
            Some("slow_down") => Ok(Poll::SlowDown),
            Some("access_denied") => Ok(Poll::Denied),
            Some("expired_token") => Ok(Poll::Expired),
            _ => Err(ApiError::Client(400)),
        },
        other => Err(status_error(other)),
    }
}

pub fn parse_installs(json: &str) -> Result<Vec<Install>, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let list = v.as_array().ok_or(ApiError::Server(200))?;
    list.iter()
        .map(|item| {
            Ok(Install {
                id: item["id"]
                    .as_str()
                    .ok_or(ApiError::Server(200))?
                    .to_string(),
                rom_id: item["rom_id"].as_u64().ok_or(ApiError::Server(200))?,
                file_ids: item["file_ids"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|n| n.as_u64()).collect())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

pub fn parse_rom(json: &str) -> Result<RomInfo, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    Ok(RomInfo {
        platform_slug: v["platform_slug"]
            .as_str()
            .ok_or(ApiError::Server(200))?
            .to_string(),
        fs_name: v["fs_name"]
            .as_str()
            .ok_or(ApiError::Server(200))?
            .to_string(),
        files: v["files"]
            .as_array()
            .map(|files| {
                files
                    .iter()
                    .filter_map(|file| {
                        Some(RomFile {
                            id: file["id"].as_u64()?,
                            file_name: file["file_name"].as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        cover: v["path_cover_large"]
            .as_str()
            .filter(|p| asset_path(p).is_some())
            .map(str::to_string),
    })
}

/// The year a RomM date in milliseconds since 1970 falls in.
fn year_of(ms: i64) -> i64 {
    slot_store::civil_from_days(ms.div_euclid(1000).div_euclid(86_400)).0
}

pub fn parse_card(json: &str) -> Result<Card, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
    let meta = &v["metadatum"];
    let date = &meta["first_release_date"];
    let ms = date.as_i64().or_else(|| date.as_f64().map(|f| f as i64));
    let path = |p: &serde_json::Value| {
        p.as_str()
            .filter(|p| asset_path(p).is_some())
            .map(str::to_string)
    };
    Ok(Card {
        id: v["id"].as_u64().ok_or(ApiError::Server(200))?,
        name: Some(s("name"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| s("fs_name_no_ext")),
        summary: s("summary"),
        genres: meta["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g.as_str().map(str::trim))
            .filter(|g| !g.is_empty())
            .map(str::to_string)
            .collect(),
        year: ms.map(year_of),
        size: v["fs_size_bytes"].as_u64().unwrap_or(0),
        cover: path(&v["path_cover_large"]).or_else(|| path(&v["path_cover_small"])),
        shots: v["merged_screenshots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(path)
            .collect(),
    })
}

/// A picture's path on the RomM server, made safe to ask for: only a path on the server
/// itself, never a link elsewhere, with spaces and the like written as `%XX`.
pub fn asset_path(path: &str) -> Option<String> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains("://") {
        return None;
    }
    let mut out = String::new();
    for byte in path.bytes() {
        match byte {
            0x21..=0x7E => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    Some(out)
}

pub fn bearer(token: Option<&str>) -> Option<String> {
    token.map(|t| format!("Bearer {t}"))
}

pub fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn content_path(rom: u64, name: &str, file_ids: &[u64]) -> String {
    let mut path = format!("/api/roms/{rom}/content/{}", percent_encode(name));
    if !file_ids.is_empty() {
        let ids: Vec<String> = file_ids.iter().map(u64::to_string).collect();
        path.push_str(&format!("?file_ids={}", ids.join(",")));
    }
    path
}

pub fn report_body(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Done => serde_json::json!({"status": "done"}),
        Outcome::AlreadyInstalled => serde_json::json!({"status": "already_installed"}),
        Outcome::Failed(reason) => serde_json::json!({"status": "failed", "reason": reason}),
    }
    .to_string()
}

pub fn device_name(model: Option<&str>) -> String {
    match model {
        Some(model) => format!("slot on {model}"),
        None => "slot".to_string(),
    }
}

pub fn pair_body(conf: &RommConf) -> String {
    serde_json::json!({
        "client_device_identifier": conf.client_id,
        "name": device_name(
            crate::baseos::var("BASEOS_MODEL")
                .and_then(|model| crate::server::model_name(&model))
                .as_deref(),
        ),
        "client": "slot",
        "platform": "linux",
        "client_version": crate::build_info::Build::current().version,
        "requested_scopes": SCOPES,
    })
    .to_string()
}

struct HttpApi {
    agent: ureq::Agent,
    origin: String,
    device_id: Option<String>,
    token: Option<String>,
}

pub fn http_api(conf: &RommConf) -> Box<dyn Api> {
    Box::new(HttpApi::new(conf, CONNECT_TIMEOUT))
}

/// RomM for a save sync, which gives up on a server that does not answer within
/// [`SYNC_CONNECT_TIMEOUT`].
pub fn sync_api(conf: &RommConf) -> Box<dyn SaveApi> {
    Box::new(HttpApi::new(conf, SYNC_CONNECT_TIMEOUT))
}

fn agent(conf: &RommConf, connect: Duration) -> ureq::Agent {
    let mut builder = ureq::Agent::config_builder()
        .timeout_connect(Some(connect))
        .timeout_per_read(Some(READ_TIMEOUT))
        .http_status_as_error(false)
        .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
        .user_agent(format!(
            "slot/{}",
            crate::build_info::Build::current().version
        ));
    if conf.self_signed {
        builder = builder.tls_config(
            ureq::tls::TlsConfig::builder()
                .disable_verification(true)
                .build(),
        );
    }
    builder.build().into()
}

type Reply = ureq::http::Response<ureq::Body>;

impl HttpApi {
    fn new(conf: &RommConf, connect: Duration) -> HttpApi {
        HttpApi {
            agent: agent(conf, connect),
            origin: conf.origin(),
            device_id: conf.device_id.clone(),
            token: conf.token.clone(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.origin, path)
    }

    fn device(&self) -> Result<&str, ApiError> {
        self.device_id.as_deref().ok_or(ApiError::Unauthorized)
    }

    fn auth(&self, token: Option<&str>) -> Option<String> {
        bearer(token)
    }

    fn get(&self, path: &str) -> Result<Reply, ApiError> {
        let mut req = self.agent.get(self.url(path));
        if let Some(h) = self.auth(self.token.as_deref()) {
            req = req.header("Authorization", h);
        }
        req.call().map_err(|_| ApiError::Offline)
    }

    fn bodyless(&self, method: &str, path: &str) -> Result<Reply, ApiError> {
        let url = self.url(path);
        let header = self.auth(self.token.as_deref());
        let reply = match method {
            "DELETE" => {
                let mut req = self.agent.delete(url);
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.call()
            }
            _ => {
                let mut req = self.agent.post(url);
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.send_empty()
            }
        };
        reply.map_err(|_| ApiError::Offline)
    }

    fn with_json(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: String,
    ) -> Result<Reply, ApiError> {
        let url = self.url(path);
        let header = self.auth(token);
        let reply = match method {
            "PUT" => {
                let mut req = self
                    .agent
                    .put(url)
                    .header("Content-Type", "application/json");
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.send(body)
            }
            _ => {
                let mut req = self
                    .agent
                    .post(url)
                    .header("Content-Type", "application/json");
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.send(body)
            }
        };
        reply.map_err(|_| ApiError::Offline)
    }
}

fn bytes(mut reply: Reply, limit: u64) -> Result<Vec<u8>, ApiError> {
    reply
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| ApiError::Offline)
}

/// The most a save fetched from RomM may hold. A GBA save is 128 KiB at most.
const MAX_SAVE: u64 = 4 * 1024 * 1024;

/// The most a picture fetched from RomM may hold. A large cover is about 1 MB.
pub const MAX_ASSET: u64 = 8 * 1024 * 1024;

impl HttpApi {
    fn asset_bytes(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        let path = asset_path(path).ok_or(ApiError::NotFound)?;
        bytes(ok(self.get(&path)?)?, MAX_ASSET)
    }
}

fn ok(reply: Reply) -> Result<Reply, ApiError> {
    match reply.status().as_u16() {
        200..=299 => Ok(reply),
        other => Err(status_error(other)),
    }
}

fn text(mut reply: Reply) -> Result<String, ApiError> {
    reply
        .body_mut()
        .read_to_string()
        .map_err(|_| ApiError::Offline)
}

impl Api for HttpApi {
    fn version(&self) -> Result<String, ApiError> {
        parse_version(&text(ok(self.get("/api/heartbeat")?)?)?)
    }

    fn pair_start(&self, conf: &RommConf) -> Result<Pending, ApiError> {
        let reply = self.with_json("POST", "/api/auth/device/init", None, pair_body(conf))?;
        parse_pending(&text(ok(reply)?)?)
    }

    fn pair_poll(&self, device_code: &str) -> Result<Poll, ApiError> {
        let body = serde_json::json!({"device_code": device_code}).to_string();
        let reply = self.with_json("POST", "/api/auth/device/token", None, body)?;
        let status = reply.status().as_u16();
        parse_poll(status, &text(reply)?)
    }

    fn enable_install(&self, device_id: &str, token: &str) -> Result<(), ApiError> {
        let body = r#"{"capabilities":{"remote_install":true}}"#.to_string();
        let path = format!("/api/devices/{device_id}");
        ok(self.with_json("PUT", &path, Some(token), body)?).map(|_| ())
    }

    fn claim(&self) -> Result<Vec<Install>, ApiError> {
        let path = format!("/api/devices/{}/installs/claim", self.device()?);
        parse_installs(&text(ok(self.bodyless("POST", &path)?)?)?)
    }

    fn device_exists(&self) -> Result<bool, ApiError> {
        let path = format!("/api/devices/{}", self.device()?);
        match ok(self.get(&path)?) {
            Ok(_) => Ok(true),
            Err(ApiError::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn rom(&self, id: u64) -> Result<RomInfo, ApiError> {
        parse_rom(&text(ok(self.get(&format!("/api/roms/{id}"))?)?)?)
    }

    fn download(
        &self,
        rom: u64,
        name: &str,
        file_ids: &[u64],
        to: &Path,
        cancel: &Cancel,
    ) -> Result<(), ApiError> {
        if cancel.is_set() {
            return Err(ApiError::Cancelled);
        }
        let reply = ok(self.get(&content_path(rom, name, file_ids))?)?;
        let expected = reply
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let mut reader = reply.into_body().into_reader();
        let mut file = File::create(to).map_err(|e| ApiError::Write(e.to_string()))?;
        let mut buf = vec![0u8; CHUNK];
        let mut total = 0u64;
        loop {
            if cancel.is_set() {
                return Err(ApiError::Cancelled);
            }
            let n = match reader.read(&mut buf) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Err(ApiError::Truncated)
                }
                Err(_) => return Err(ApiError::Offline),
            };
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| ApiError::Write(e.to_string()))?;
            total += n as u64;
        }
        file.flush().map_err(|e| ApiError::Write(e.to_string()))?;
        match expected {
            Some(len) if total < len => Err(ApiError::Truncated),
            _ => Ok(()),
        }
    }

    fn report(&self, id: &str, outcome: &Outcome) -> Result<(), ApiError> {
        let path = format!("/api/devices/{}/installs/{id}", self.device()?);
        ok(self.with_json("PUT", &path, self.token.as_deref(), report_body(outcome))?).map(|_| ())
    }

    fn delete_device(&self) -> Result<(), ApiError> {
        let path = format!("/api/devices/{}", self.device()?);
        ok(self.bodyless("DELETE", &path)?).map(|_| ())
    }

    fn asset(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        self.asset_bytes(path)
    }
}

impl SaveApi for HttpApi {
    fn platforms(&self) -> Result<Vec<Shelf>, ApiError> {
        parse_platforms(&text(ok(self.get("/api/platforms")?)?)?)
    }

    fn roms(&self, shelf: &Shelf, offset: usize, limit: usize) -> Result<Page, ApiError> {
        parse_roms(
            &text(ok(self.get(&roms_path(shelf.id, offset, limit))?)?)?,
            shelf.platform,
        )
    }

    fn negotiate(&self, body: &serde_json::Value) -> Result<Negotiated, ApiError> {
        let reply = self.with_json(
            "POST",
            "/api/sync/negotiate",
            self.token.as_deref(),
            body.to_string(),
        )?;
        parse_negotiated(&text(ok(reply)?)?)
    }

    fn upload_save(&self, to: &SaveUpload, file_name: &str, bytes: &[u8]) -> Result<(), ApiError> {
        let boundary = boundary_for(to.content_hash);
        let mut req = self
            .agent
            .post(self.url(&upload_path(to, self.device()?)))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            );
        if let Some(h) = self.auth(self.token.as_deref()) {
            req = req.header("Authorization", h);
        }
        let reply = req
            .send(multipart(&boundary, "saveFile", file_name, bytes))
            .map_err(|_| ApiError::Offline)?;
        ok(reply).map(|_| ())
    }

    fn slot_saves(&self, rom_id: u64, slot: &str) -> Result<Vec<SlotSave>, ApiError> {
        parse_slot_saves(&text(ok(self.get(&slot_saves_path(rom_id, slot))?)?)?)
    }

    fn save_content(&self, save_id: u64) -> Result<Vec<u8>, ApiError> {
        let path = format!(
            "/api/saves/{save_id}/content?device_id={}&optimistic=false",
            percent_encode(self.device()?)
        );
        bytes(ok(self.get(&path)?)?, MAX_SAVE)
    }

    fn downloaded(&self, save_id: u64, content_hash: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({"device_id": self.device()?, "content_hash": content_hash})
            .to_string();
        let path = format!("/api/saves/{save_id}/downloaded");
        ok(self.with_json("POST", &path, self.token.as_deref(), body)?).map(|_| ())
    }

    fn complete(&self, session: u64, done: usize, failed: usize) -> Result<(), ApiError> {
        let body = serde_json::json!({
            "operations_completed": done,
            "operations_failed": failed,
        })
        .to_string();
        let path = format!("/api/sync/sessions/{session}/complete");
        ok(self.with_json("POST", &path, self.token.as_deref(), body)?).map(|_| ())
    }

    fn card(&self, rom_id: u64) -> Result<Card, ApiError> {
        parse_card(&text(ok(self.get(&format!("/api/roms/{rom_id}"))?)?)?)
    }

    fn asset(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        self.asset_bytes(path)
    }
}
