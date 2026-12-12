//! Keeps the card's battery saves in step with RomM's.
//!
//! Ported from unslot's RomM client (cloudwithax/unslot, `crates/slot/src/romm.rs`: `sync_saves`,
//! `send_save`, `fetch_save`, `game_of`, `library`, `rfc3339`, `parse_rfc3339`, `md5_hex`),
//! licensed under the GNU General Public License v3.0. Changed for slot: only `.sav` saves of
//! Game Boy, Game Boy Color and Game Boy Advance games are synced, never save states; the card's
//! save is backed up before RomM's replaces it, and is not replaced when that backup fails; and a
//! save changed on both sides is left alone and handed back as a [`Conflict`] for the player to
//! settle, where unslot kept the newer one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::{Cart, Core, Platform, StateRing};

use super::api::{ApiError, Game, SaveApi, SaveUpload, SyncAction, PAGE};
use super::conf::RommConf;

/// The slot a game's save is paired on across devices, as Grout names it, so a save made on a
/// handheld running Grout and one made here are the same save.
pub const SLOT: &str = "autosave";

/// Where a save RomM replaced is kept, inside `Saves/<SYS>`.
pub const BACKUP_DIR: &str = ".romm-backup";

/// The card's record of what each game's save was when it last matched RomM's, in `Saves`.
pub const LEDGER: &str = ".romm-synced";

/// The most games whose saves RomM is asked to send down even when the card has none yet.
const RESTORE_MAX: usize = 500;

pub type Library = HashMap<Platform, Vec<Game>>;

/// What a sync of the saves came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Synced {
    pub sent: usize,
    pub fetched: usize,
    pub failed: usize,
    pub conflicts: Vec<Conflict>,
}

/// A game whose save changed both on the card and in RomM since they last matched.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub rom_id: u64,
    pub save_id: u64,
    pub platform: Platform,
    pub stem: String,
    /// When the card's save was last written, in seconds since 1970.
    pub local_at: i64,
    /// When RomM's save was last written, in seconds since 1970, when RomM said.
    pub server_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    KeepLocal,
    TakeRomm,
}

/// Why one save could not be synced.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveError {
    Api(ApiError),
    /// The card's save could not be read, backed up or written.
    Card(String),
    /// RomM named no save, or sent an empty one.
    Empty,
}

impl From<ApiError> for SaveError {
    fn from(e: ApiError) -> SaveError {
        SaveError::Api(e)
    }
}

/// Whether a system keeps its saves as a `.sav` slot writes, which is what the sync handles.
pub fn saves_here(platform: Platform) -> bool {
    matches!(platform, Platform::Gb | Platform::Gbc | Platform::Gba)
}

/// The whole library, by system, a page of [`PAGE`] games at a time.
pub fn library(api: &dyn SaveApi) -> Result<Library, ApiError> {
    let mut all: Library = HashMap::new();
    for shelf in api.platforms()? {
        let games = all.entry(shelf.platform).or_default();
        let mut seen = 0;
        loop {
            let page = api.roms(&shelf, seen, PAGE)?;
            let got = page.games.len();
            seen += got;
            games.extend(page.games);
            if got == 0 || got < PAGE || seen >= page.total {
                break;
            }
        }
    }
    Ok(all)
}

/// The library's game a cart on the card is, matched by system and then by file name, or by
/// name without its extension.
pub fn game_of<'a>(library: &'a Library, cart: &Cart) -> Option<&'a Game> {
    let file = cart.rom.file_name().and_then(|f| f.to_str()).unwrap_or("");
    let games = library.get(&cart.platform)?;
    games
        .iter()
        .find(|g| g.fs_name == file)
        .or_else(|| games.iter().find(|g| g.fs_name_no_ext == cart.stem))
}

/// A game on the card with its save, as the sync knows it.
struct Kept {
    rom_id: u64,
    platform: Platform,
    stem: String,
    core: Core,
    sav: Option<Vec<u8>>,
    at: i64,
}

impl Kept {
    fn file_name(&self) -> String {
        format!("{}.sav", self.stem)
    }
}

/// Keeps the card's saves in step with RomM's. RomM says which way each goes; a save changed on
/// both sides is left as it is on both and handed back in [`Synced::conflicts`]. `stop` is asked
/// before each save, so a game put in the slot meanwhile is not raced.
pub fn sync_saves(
    api: &dyn SaveApi,
    conf: &RommConf,
    root: &Path,
    gb_core: Core,
    stop: &dyn Fn() -> bool,
) -> Result<Synced, ApiError> {
    let library = library(api)?;
    let carts = slot_store::scan(root).map_err(|_| ApiError::Write("scan".into()))?;
    let mut kept: Vec<Kept> = Vec::new();
    for cart in carts.into_iter().filter(|c| saves_here(c.platform)) {
        let Some(rom_id) = game_of(&library, &cart).map(|g| g.id) else {
            continue;
        };
        if kept.iter().any(|k| k.rom_id == rom_id) {
            continue;
        }
        let Ok(sav) = crate::persist::read_sav(root, cart.platform, &cart.stem) else {
            continue;
        };
        kept.push(Kept {
            rom_id,
            core: slot_store::core_for_platform(root, &cart.stem, cart.platform, gb_core),
            at: written_at(root, cart.platform, &cart.stem),
            platform: cart.platform,
            stem: cart.stem,
            sav,
        });
    }
    let saves: Vec<serde_json::Value> = kept
        .iter()
        .filter_map(|k| {
            let sav = k.sav.as_ref()?;
            Some(serde_json::json!({
                "rom_id": k.rom_id,
                "file_name": k.file_name(),
                "slot": SLOT,
                "emulator": k.core.as_str(),
                "content_hash": md5_hex(sav),
                "updated_at": rfc3339(k.at),
                "file_size_bytes": sav.len(),
            }))
        })
        .collect();
    let mut ask = serde_json::json!({
        "device_id": conf.device_id.as_deref().unwrap_or_default(),
        "saves": saves,
    });
    if kept.len() <= RESTORE_MAX {
        ask["rom_ids"] = kept.iter().map(|k| k.rom_id).collect();
        ask["restore_unlisted"] = true.into();
    }
    let negotiated = api.negotiate(&ask)?;
    let session = negotiated.session;
    let mut synced = Synced::default();
    let mut ledger = Ledger::load(root);
    let server = conf.server.as_str();
    for op in negotiated.ops {
        if stop() {
            break;
        }
        let Some(k) = kept.iter().find(|k| k.rom_id == op.rom_id) else {
            continue;
        };
        let done = match op.action {
            SyncAction::Upload => match send_save(api, k, session, false) {
                // RomM's slot moved on since this device last synced it, though it asked for
                // the card's save: the player settles it like any other conflict.
                Err(SaveError::Api(ApiError::Client(409))) => {
                    match slot_head(api, k.rom_id, op.save_id, op.server_updated_at) {
                        Some((save_id, server_at)) => synced.conflicts.push(Conflict {
                            rom_id: k.rom_id,
                            save_id,
                            platform: k.platform,
                            stem: k.stem.clone(),
                            local_at: k.at,
                            server_at,
                        }),
                        None => {
                            eprintln!("slot: romm: sync: {}: 409 with no save in the slot", k.stem);
                            synced.failed += 1;
                        }
                    }
                    continue;
                }
                sent => sent.map(|hash| {
                    ledger.set(server, k.rom_id, &hash);
                    synced.sent += 1
                }),
            },
            SyncAction::Download => {
                let card = k.sav.as_deref().map(md5_hex);
                match card {
                    // The card already holds RomM's save: RomM is told so, nothing is written.
                    Some(hash) if op.server_content_hash.as_deref() == Some(hash.as_str()) => {
                        let told = match op.save_id {
                            Some(id) => api.downloaded(id, &hash).map_err(SaveError::from),
                            None => Ok(()),
                        };
                        told.map(|()| ledger.set(server, k.rom_id, &hash))
                    }
                    // The card's save changed since it last matched RomM's, or never did here:
                    // replacing it would lose play RomM has not seen, so the player decides.
                    Some(hash) if !ledger.matches(server, k.rom_id, &hash) => {
                        match op.save_id {
                            Some(save_id) => synced.conflicts.push(Conflict {
                                rom_id: k.rom_id,
                                save_id,
                                platform: k.platform,
                                stem: k.stem.clone(),
                                local_at: k.at,
                                server_at: op.server_updated_at.as_deref().and_then(parse_rfc3339),
                            }),
                            None => synced.failed += 1,
                        }
                        continue;
                    }
                    _ => fetch_save(api, root, k, op.save_id).map(|hash| {
                        ledger.set(server, k.rom_id, &hash);
                        synced.fetched += 1
                    }),
                }
            }
            SyncAction::Conflict => {
                match (op.save_id, &k.sav) {
                    (Some(save_id), Some(_)) => synced.conflicts.push(Conflict {
                        rom_id: k.rom_id,
                        save_id,
                        platform: k.platform,
                        stem: k.stem.clone(),
                        local_at: k.at,
                        server_at: op.server_updated_at.as_deref().and_then(parse_rfc3339),
                    }),
                    _ => synced.failed += 1,
                }
                continue;
            }
        };
        if let Err(e) = done {
            eprintln!("slot: romm: sync: {}: {e:?}", k.stem);
            synced.failed += 1;
        }
    }
    ledger.store(root);
    if let Some(id) = session {
        if let Err(e) = api.complete(id, synced.sent + synced.fetched, synced.failed) {
            eprintln!("slot: romm: sync: complete: {e:?}");
        }
    }
    Ok(synced)
}

/// The save at the head of a game's slot in RomM, and when it was written: the one RomM named,
/// or else the newest it lists.
fn slot_head(
    api: &dyn SaveApi,
    rom_id: u64,
    named: Option<u64>,
    named_at: Option<String>,
) -> Option<(u64, Option<i64>)> {
    if let Some(id) = named {
        return Some((id, named_at.as_deref().and_then(parse_rfc3339)));
    }
    let saves = match api.slot_saves(rom_id, SLOT) {
        Ok(saves) => saves,
        Err(e) => {
            eprintln!("slot: romm: sync: slot of {rom_id}: {e:?}");
            return None;
        }
    };
    saves
        .into_iter()
        .map(|s| (s.id, s.updated_at.as_deref().and_then(parse_rfc3339)))
        .max_by_key(|&(id, at)| (at, id))
}

/// Settles a conflict as the player chose: the card's save goes over RomM's, or RomM's over the
/// card's once the card's is backed up.
pub fn resolve(
    api: &dyn SaveApi,
    conf: &RommConf,
    root: &Path,
    gb_core: Core,
    conflict: &Conflict,
    choice: Choice,
) -> Result<(), SaveError> {
    let (platform, stem) = (conflict.platform, conflict.stem.as_str());
    let sav = crate::persist::read_sav(root, platform, stem)
        .map_err(|e| SaveError::Card(e.to_string()))?;
    let k = Kept {
        rom_id: conflict.rom_id,
        platform,
        stem: stem.to_string(),
        core: slot_store::core_for_platform(root, stem, platform, gb_core),
        sav,
        at: written_at(root, platform, stem),
    };
    let hash = match choice {
        Choice::KeepLocal => send_save(api, &k, None, true),
        Choice::TakeRomm => fetch_save(api, root, &k, Some(conflict.save_id)),
    }?;
    let mut ledger = Ledger::load(root);
    ledger.set(&conf.server, conflict.rom_id, &hash);
    ledger.store(root);
    Ok(())
}

/// Sends a game's save to RomM, into the slot Grout uses, and answers its hash.
fn send_save(
    api: &dyn SaveApi,
    k: &Kept,
    session: Option<u64>,
    overwrite: bool,
) -> Result<String, SaveError> {
    let sav = k.sav.as_deref().ok_or(SaveError::Empty)?;
    let hash = md5_hex(sav);
    let to = SaveUpload {
        rom_id: k.rom_id,
        emulator: k.core.as_str(),
        content_hash: &hash,
        slot: Some(SLOT),
        session,
        overwrite,
    };
    api.upload_save(&to, &k.file_name(), sav)?;
    Ok(hash)
}

/// Puts RomM's save for a game on the card, once the card's own is backed up. A resume made
/// before carries the old save and would put it back once loaded, so it is moved aside where
/// the player can still pick it. Answers the hash of the save put there.
fn fetch_save(
    api: &dyn SaveApi,
    root: &Path,
    k: &Kept,
    save_id: Option<u64>,
) -> Result<String, SaveError> {
    let id = save_id.ok_or(SaveError::Empty)?;
    let bytes = api.save_content(id)?;
    if bytes.is_empty() {
        return Err(SaveError::Empty);
    }
    let (platform, stem) = (k.platform, k.stem.as_str());
    let stamp = slot_store::stamp_now();
    backup(root, platform, stem, &stamp).map_err(|e| SaveError::Card(e.to_string()))?;
    crate::persist::write_sav(root, platform, stem, &bytes)
        .map_err(|e| SaveError::Card(e.to_string()))?;
    for core in Core::ALL.into_iter().filter(|c| c.runs(platform)) {
        StateRing::new(root, platform, core, stem)
            .retire_resume(&stamp)
            .map_err(|e| SaveError::Card(e.to_string()))?;
    }
    let hash = md5_hex(&bytes);
    api.downloaded(id, &hash)?;
    Ok(hash)
}

/// What each game's save was, by its hash, when the card's and RomM's last matched, for each
/// server: a save that still hashes the same has not been played since, so RomM's newer one
/// may replace it.
#[derive(Debug, Default)]
pub struct Ledger {
    entries: Vec<(String, u64, String)>,
    changed: bool,
}

impl Ledger {
    pub fn path(root: &Path) -> PathBuf {
        crate::root::saves_dir(root).join(LEDGER)
    }

    /// The card's ledger, or an empty one when there is none or it cannot be read: then every
    /// save RomM would replace is asked about.
    pub fn load(root: &Path) -> Ledger {
        let text = std::fs::read_to_string(Ledger::path(root)).unwrap_or_default();
        let entries = text
            .lines()
            .filter_map(|line| {
                let mut f = line.split('\t');
                let (server, id, hash) = (f.next()?, f.next()?, f.next()?);
                Some((server.to_string(), id.parse().ok()?, hash.to_string()))
            })
            .collect();
        Ledger {
            entries,
            changed: false,
        }
    }

    pub fn matches(&self, server: &str, rom_id: u64, hash: &str) -> bool {
        self.entries
            .iter()
            .any(|(s, id, h)| s == server && *id == rom_id && h == hash)
    }

    pub fn set(&mut self, server: &str, rom_id: u64, hash: &str) {
        if server.contains(['\t', '\n', '\r']) || self.matches(server, rom_id, hash) {
            return;
        }
        self.entries
            .retain(|(s, id, _)| !(s == server && *id == rom_id));
        self.entries
            .push((server.to_string(), rom_id, hash.to_string()));
        self.changed = true;
    }

    /// Writes the ledger back when it changed. A ledger that cannot be written only makes the
    /// next sync ask about more saves.
    pub fn store(&self, root: &Path) {
        if !self.changed {
            return;
        }
        let text: String = self
            .entries
            .iter()
            .map(|(s, id, h)| format!("{s}\t{id}\t{h}\n"))
            .collect();
        if let Err(e) = slot_store::atomic_write(&Ledger::path(root), text.as_bytes()) {
            eprintln!("slot: romm: sync: ledger: {e}");
        }
    }
}

/// Copies the card's save for a game into `Saves/<SYS>/.romm-backup/<stem>.<stamp>.<ext>`, and
/// answers where. A game with no save on the card needs none.
pub fn backup(
    root: &Path,
    platform: Platform,
    stem: &str,
    stamp: &str,
) -> std::io::Result<Option<PathBuf>> {
    let dir = crate::root::saves_dir(root).join(platform.dir_name());
    let Some((from, ext)) = ["sav", "srm"]
        .into_iter()
        .map(|ext| (dir.join(format!("{stem}.{ext}")), ext))
        .find(|(p, _)| p.is_file())
    else {
        return Ok(None);
    };
    let bytes = std::fs::read(&from)?;
    let into = dir.join(BACKUP_DIR);
    std::fs::create_dir_all(&into)?;
    let first = into.join(format!("{stem}.{stamp}.{ext}"));
    let to = match first.exists() {
        false => first,
        true => (2u32..)
            .map(|n| into.join(format!("{stem}.{stamp}-{n}.{ext}")))
            .find(|p| !p.exists())
            .unwrap_or(first),
    };
    slot_store::atomic_write(&to, &bytes)?;
    if std::fs::read(&to)? != bytes {
        return Err(std::io::Error::other("backup reads back changed"));
    }
    Ok(Some(to))
}

/// When a game's save was last written, in seconds since 1970, or 0 when it has none.
fn written_at(root: &Path, platform: Platform, stem: &str) -> i64 {
    let dir = crate::root::saves_dir(root).join(platform.dir_name());
    ["sav", "srm"]
        .into_iter()
        .find_map(|ext| std::fs::metadata(dir.join(format!("{stem}.{ext}"))).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// A time as RomM writes one, in UTC.
pub fn rfc3339(secs: i64) -> String {
    let (y, m, d) = slot_store::civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

/// A time RomM wrote, as seconds since 1970: its offset is taken off, its fraction left off.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let days = slot_store::days_from_civil(num(0..4)?, num(5..7)?, num(8..10)?);
    let secs = days * 86_400 + num(11..13)? * 3600 + num(14..16)? * 60 + num(17..19)?;
    let rest = s
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match rest.as_bytes().first() {
        Some(sign @ (b'+' | b'-')) => {
            let hm = rest.get(1..)?.replace(':', "");
            let at =
                hm.get(0..2)?.parse::<i64>().ok()? * 3600 + hm.get(2..4)?.parse::<i64>().ok()? * 60;
            match sign {
                b'+' => at,
                _ => -at,
            }
        }
        _ => 0,
    };
    Some(secs - offset)
}

pub fn md5_hex(bytes: &[u8]) -> String {
    format!("{:x}", md5::compute(bytes))
}
