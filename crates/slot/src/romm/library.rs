// SPDX-License-Identifier: GPL-3.0-or-later
//
// Browsing the RomM library from the console. The pages of systems and games, and how a game is
// found on the card, follow unslot's RomM library (cloudwithax/unslot, crates/slot/src/romm.rs
// and its library pages in crates/slot/src/app.rs), licensed GPL-3.0.

use std::path::{Path, PathBuf};

use slot_store::{clean_label, Cart, Platform};

use super::api::{ApiError, Game, SaveApi, Shelf};

/// Where the last library read is kept on the card, so it shows at once and without a network.
pub const CACHE: &str = "Cache/romm-library.json";

/// How many games one request for the library asks for: small, so the first page shows soon
/// and a dropped connection loses little.
pub const BROWSE_PAGE: usize = 100;

/// The library's GB, GBC and GBA systems and games, as RomM last said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    /// The server it came from: a cache from another one is not shown.
    pub server: String,
    pub shelves: Vec<Shelf>,
    /// Every system's games, in RomM's order by name.
    pub games: Vec<Game>,
    /// When it was read, in seconds since 1970.
    pub at: i64,
    /// Whether every page came, rather than the read stopping partway.
    pub complete: bool,
}

impl Library {
    pub fn path(root: &Path) -> PathBuf {
        root.join(CACHE)
    }

    /// The library kept on the card from `server`, if any.
    pub fn load(root: &Path, server: &str) -> Option<Library> {
        let text = std::fs::read_to_string(Library::path(root)).ok()?;
        let lib = Library::from_json(&text)?;
        (lib.server == server).then_some(lib)
    }

    /// Keeps the library on the card. Only a whole one is kept, so a cut read does not hide
    /// games the last whole one had.
    pub fn store(&self, root: &Path) -> std::io::Result<()> {
        if !self.complete {
            return Ok(());
        }
        let path = Library::path(root);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        slot_store::atomic_write(&path, self.to_json().as_bytes())
    }

    pub fn to_json(&self) -> String {
        let shelves: Vec<serde_json::Value> = self
            .shelves
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id,
                    "platform": s.platform.dir_name(),
                    "name": s.name,
                    "count": s.count,
                })
            })
            .collect();
        let games: Vec<serde_json::Value> = self
            .games
            .iter()
            .map(|g| {
                serde_json::json!({
                    "id": g.id,
                    "platform": g.platform.dir_name(),
                    "name": g.name,
                    "fs_name": g.fs_name,
                    "fs_name_no_ext": g.fs_name_no_ext,
                    "size": g.size,
                    "multi": g.multi,
                })
            })
            .collect();
        serde_json::json!({
            "server": self.server,
            "at": self.at,
            "shelves": shelves,
            "games": games,
        })
        .to_string()
    }

    pub fn from_json(text: &str) -> Option<Library> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let platform = |x: &serde_json::Value| {
            let dir = x["platform"].as_str()?;
            Platform::ALL.into_iter().find(|p| p.dir_name() == dir)
        };
        let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or_default().to_string();
        let shelves = v["shelves"]
            .as_array()?
            .iter()
            .filter_map(|x| {
                Some(Shelf {
                    id: x["id"].as_u64()?,
                    platform: platform(x)?,
                    name: s(x, "name"),
                    count: x["count"].as_u64().unwrap_or(0),
                })
            })
            .collect();
        let games = v["games"]
            .as_array()?
            .iter()
            .filter_map(|x| {
                Some(Game {
                    id: x["id"].as_u64()?,
                    platform: platform(x)?,
                    name: s(x, "name"),
                    fs_name: Some(s(x, "fs_name")).filter(|n| !n.is_empty())?,
                    fs_name_no_ext: s(x, "fs_name_no_ext"),
                    size: x["size"].as_u64().unwrap_or(0),
                    multi: x["multi"].as_bool().unwrap_or(false),
                })
            })
            .collect();
        Some(Library {
            server: v["server"].as_str()?.to_string(),
            at: v["at"].as_i64().unwrap_or(0),
            shelves,
            games,
            complete: true,
        })
    }

    /// The games of one system, in RomM's order.
    pub fn games_of(&self, platform: Platform) -> impl Iterator<Item = &Game> {
        self.games.iter().filter(move |g| g.platform == platform)
    }
}

/// Reads the whole library, a page of [`BROWSE_PAGE`] games at a time, handing `seen` the
/// library so far after each page. `stop` is asked before each page.
pub fn fetch(
    api: &dyn SaveApi,
    server: &str,
    now: i64,
    seen: &mut dyn FnMut(&Library),
    stop: &dyn Fn() -> bool,
) -> Result<Library, ApiError> {
    let mut shelves = api.platforms()?;
    shelves.sort_by_key(|s| s.platform.dir_name());
    let mut lib = Library {
        server: server.to_string(),
        shelves,
        at: now,
        ..Library::default()
    };
    seen(&lib);
    for shelf in lib.shelves.clone() {
        let mut got_here = 0;
        loop {
            if stop() {
                return Ok(lib);
            }
            let page = api.roms(&shelf, got_here, BROWSE_PAGE)?;
            let got = page.games.len();
            got_here += got;
            lib.games.extend(page.games);
            seen(&lib);
            if got == 0 || got < BROWSE_PAGE || got_here >= page.total {
                break;
            }
        }
    }
    lib.complete = true;
    seen(&lib);
    Ok(lib)
}

/// Whether a game of the library is on the card: a cart of its system with its file's name, its
/// name without the extension, or the same name once region and revision tags are dropped (so a
/// differently-tagged dump of the same game still counts).
pub fn on_card<'a>(carts: impl IntoIterator<Item = &'a Cart>, game: &Game) -> bool {
    let bare = clean_label(&game.fs_name_no_ext).to_lowercase();
    carts.into_iter().any(|c| {
        c.platform == game.platform
            && (c.rom.file_name().and_then(|f| f.to_str()) == Some(game.fs_name.as_str())
                || c.stem == game.fs_name_no_ext
                || clean_label(&c.stem).to_lowercase() == bare)
    })
}

/// Whether a game answers a search: each word of `query`, in any case, is in its name or its
/// file's name. An empty search answers every game.
pub fn answers(game: &Game, query: &str) -> bool {
    let name = game.name.to_lowercase();
    let file = game.fs_name.to_lowercase();
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .all(|w| name.contains(&w) || file.contains(&w))
}

/// A size as the list shows it: in KB under a megabyte, else in MB.
pub fn size_text(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    match bytes {
        0 => String::new(),
        b if b < MB => format!("{} KB", b.div_ceil(1024)),
        b => format!("{:.1} MB", b as f64 / MB as f64),
    }
}
