//! The RomM library pages in Settings → Tools → RomM: its systems, then one system's games with
//! a search on top. Only the rows on screen are made into lines, so a long library stays cheap.

use slot_store::{Cart, Platform};

use crate::networks::{Line, NetScreen};
use crate::romm::api::{ApiError, Card, Game};
use crate::romm::art::{ArtSlot, Picture};
use crate::romm::library::{answers, on_card, size_text, Library};

pub const LOADING: &str = "Reading the library";
pub const OFFLINE: &str = "Could not reach RomM";
pub const PAIR_AGAIN: &str = "Pair again to see the library";
pub const NO_SYSTEMS: &str = "No GB, GBC or GBA games in RomM";
pub const NO_GAMES: &str = "No games for this system";
pub const NO_MATCH: &str = "No games match";

/// Every message the pages may show, made into faces once.
pub const MESSAGES: [&str; 6] = [LOADING, OFFLINE, PAIR_AGAIN, NO_SYSTEMS, NO_GAMES, NO_MATCH];

pub const SEARCH: &str = "Search";
pub const SEARCH_TITLE: &str = "Search Games";
pub const ON_CARD: &str = "On Card";
pub const GETTING: &str = "Getting";
pub const MULTI_FILE: &str = "Not Supported";
/// A game asked for while another was still coming.
pub const BUSY: &str = "Busy";
/// A game's page before RomM told of it.
pub const READING: &str = "Reading the game";
pub const PAIR_AGAIN_SHORT: &str = "Pair again";
pub const GONE: &str = "Game is gone from the server";
/// How many genres a game's page names.
const GENRES: usize = 2;

/// What the library pages know besides the library itself.
pub struct View<'a> {
    pub library: Option<&'a Library>,
    pub failed: Option<&'a ApiError>,
    pub carts: Vec<&'a Cart>,
    pub getting: Option<u64>,
    /// The last word on a game asked for, as `(rom_id, text)`.
    pub said: Option<&'a (u64, String)>,
}

fn failed_message(failed: Option<&ApiError>) -> &'static str {
    match failed {
        Some(ApiError::Unauthorized | ApiError::Client(403)) => PAIR_AGAIN,
        Some(_) => OFFLINE,
        None => LOADING,
    }
}

/// The library's systems that hold games, in its order.
pub fn shelves(lib: &Library) -> Vec<(Platform, String, u64)> {
    lib.shelves
        .iter()
        .map(|s| {
            let loaded = lib.games_of(s.platform).count() as u64;
            let count = match lib.complete {
                true => loaded,
                false => s.count.max(loaded),
            };
            let name = match s.name.is_empty() {
                true => s.platform.dir_name().to_string(),
                false => s.name.clone(),
            };
            (s.platform, name, count)
        })
        .filter(|(_, _, count)| *count > 0)
        .collect()
}

fn games_text(n: u64) -> String {
    match n {
        1 => "1 Game".into(),
        n => format!("{n} Games"),
    }
}

/// The rows of `total` that fit on screen around `at`, and `at` among them.
fn window(canvas: slot_ui::Canvas, total: usize, at: usize) -> (usize, usize) {
    slot_ui::net_window(canvas, total, at.min(total.saturating_sub(1)))
}

pub fn shelves_screen(canvas: slot_ui::Canvas, view: &View, at: usize) -> NetScreen {
    let Some(lib) = view.library else {
        return NetScreen {
            lines: vec![],
            selected: 0,
            message: Some(failed_message(view.failed)),
            scroll: None,
        };
    };
    let rows = shelves(lib);
    let (start, len) = window(canvas, rows.len(), at);
    NetScreen {
        lines: rows[start..start + len]
            .iter()
            .map(|(_, name, n)| Line::text(name, Some(games_text(*n))))
            .collect(),
        selected: at.min(rows.len().saturating_sub(1)) - start,
        message: match rows.is_empty() {
            true if !lib.complete => Some(LOADING),
            true => Some(NO_SYSTEMS),
            false => None,
        },
        scroll: Some((at, rows.len())),
    }
}

/// The games of a system that answer `query`, by their place in the library.
pub fn found(lib: &Library, platform: Platform, query: &str) -> Vec<usize> {
    lib.games
        .iter()
        .enumerate()
        .filter(|(_, g)| g.platform == platform && answers(g, query))
        .map(|(i, _)| i)
        .collect()
}

/// What a game's row says on its right.
pub fn game_value(view: &View, game: &Game) -> String {
    if view.getting == Some(game.id) {
        return GETTING.into();
    }
    if let Some((_, said)) = view.said.filter(|(id, _)| *id == game.id) {
        return said.clone();
    }
    if on_card(view.carts.iter().copied(), game) {
        return ON_CARD.into();
    }
    if game.multi {
        return MULTI_FILE.into();
    }
    size_text(game.size)
}

/// The games page: the search first, then the games found. `found` is what [`found`] gave.
pub fn games_screen(
    canvas: slot_ui::Canvas,
    view: &View,
    found: &[usize],
    at: usize,
    query: &str,
) -> NetScreen {
    let total = found.len() + 1;
    let at = at.min(total - 1);
    let (start, len) = window(canvas, total, at);
    let lib = view.library;
    let lines = (start..start + len)
        .filter_map(|row| match row {
            0 => Some(Line::text(
                SEARCH,
                Some(query.to_string()).filter(|q| !q.is_empty()),
            )),
            n => {
                let game = &lib?.games[found[n - 1]];
                Some(Line::text(&game.name, Some(game_value(view, game))))
            }
        })
        .collect();
    let message = match (lib, found.is_empty()) {
        (None, _) => Some(failed_message(view.failed)),
        (Some(_), true) if !query.trim().is_empty() => Some(NO_MATCH),
        (Some(lib), true) if !lib.complete => Some(LOADING),
        (Some(_), true) => Some(NO_GAMES),
        _ => None,
    };
    NetScreen {
        lines,
        selected: at - start,
        message,
        scroll: Some((at, total)),
    }
}

/// Whether a game may be asked for: not on the card, one file, and nothing else coming.
pub fn can_get(view: &View, game: &Game) -> bool {
    view.getting.is_none() && !game.multi && !on_card(view.carts.iter().copied(), game)
}

/// What a game's page shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PageView {
    pub title: String,
    /// The year, the genres and the size or how the game stands, as RomM told them.
    pub info: Vec<String>,
    pub about: String,
    pub art: Option<Picture>,
    /// Which picture is shown, and how many there are.
    pub dots: (usize, usize),
}

/// A game's page: what the library holds of it at once, then what RomM tells of it. `art` is
/// its pictures so far, in order, and `shot` the one picked.
pub fn page_view(
    view: &View,
    game: &Game,
    card: Option<&Card>,
    failed: Option<&ApiError>,
    art: &[(ArtSlot, Picture)],
    shot: usize,
) -> PageView {
    let mut info = Vec::new();
    if let Some(year) = card.and_then(|c| c.year) {
        info.push(year.to_string());
    }
    if let Some(card) = card.filter(|c| !c.genres.is_empty()) {
        info.push(card.genres[..card.genres.len().min(GENRES)].join(", "));
    }
    info.push(game_value(view, game));
    let about = match (card, failed) {
        (Some(card), _) => card.summary.clone(),
        (None, Some(ApiError::Unauthorized | ApiError::Client(403))) => PAIR_AGAIN_SHORT.into(),
        (None, Some(ApiError::NotFound)) => GONE.into(),
        (None, Some(_)) => OFFLINE.into(),
        (None, None) => READING.into(),
    };
    let shot = shot.min(art.len().saturating_sub(1));
    PageView {
        title: game.name.clone(),
        info,
        about: about.split_whitespace().collect::<Vec<_>>().join(" "),
        art: art.get(shot).map(|(_, p)| p.clone()),
        dots: (shot, art.len()),
    }
}
