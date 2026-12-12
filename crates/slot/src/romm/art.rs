//! Pictures of library games kept on the card: a game's card and its cover and screenshots,
//! already made small enough for its page, so a page opened again shows at once and without
//! the network.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::api::{Card, SaveApi};
use super::jobs::RommEvent;

/// Where the pictures of library games are kept, a folder for each game.
pub const ART_DIR: &str = "Cache/romm-art";
/// How much the pictures may take on the card; the games looked at longest ago go first.
pub const ART_LIMIT: u64 = 50 * 1024 * 1024;
/// The most screenshots a game's page shows.
pub const MAX_SHOTS: usize = 8;

const CARD_FILE: &str = "card.json";

/// Which of a game's pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtSlot {
    Cover,
    Shot(usize),
}

impl ArtSlot {
    fn file(self) -> String {
        match self {
            ArtSlot::Cover => "cover.png".to_string(),
            ArtSlot::Shot(n) => format!("shot-{n}.png"),
        }
    }
}

/// A picture ready to draw: RGBA pixels and their size.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub rgba: Arc<Vec<u8>>,
    pub w: u32,
    pub h: u32,
}

/// A picture's pixels from its bytes, whatever they say they are: PNG (with a palette too),
/// JPEG or WebP, told apart by their first bytes.
pub fn decode(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let png = crate::art::make::as_png(bytes)?;
    slot_ui::decode_png_bytes(&png)
}

/// A picture from its bytes, made to fit inside `max_w` by `max_h`, its shape kept; a small
/// one is not made bigger.
pub fn fitted(bytes: &[u8], max_w: u32, max_h: u32) -> Option<Picture> {
    let (rgba, w, h) = decode(bytes)?;
    if w == 0 || h == 0 {
        return None;
    }
    let (rgba, w, h) = slot_ui::thumbnail(&rgba, w, h, max_w, max_h);
    Some(Picture {
        rgba: Arc::new(rgba),
        w,
        h,
    })
}

/// Reads a game's page: the card and pictures kept on the card at once, then RomM's, each
/// picture told as it is ready, until `stop` says to give up. A picture RomM does not give is
/// left out; the page shows the rest.
pub fn read(
    api: &dyn SaveApi,
    root: &Path,
    rom_id: u64,
    stop: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(RommEvent),
) {
    let (max_w, max_h) = slot_ui::GAME_ART;
    let kept = load_card(root, rom_id);
    let mut shown: Vec<ArtSlot> = Vec::new();
    if let Some(card) = &kept {
        emit(RommEvent::Card {
            rom_id,
            card: card.clone(),
        });
        for slot in slots(card) {
            if let Some(picture) = load_picture(root, rom_id, slot) {
                emit(RommEvent::Art {
                    rom_id,
                    slot,
                    picture,
                });
                shown.push(slot);
            }
        }
    }
    if stop() {
        return;
    }
    let card = match api.card(rom_id) {
        Ok(card) => card,
        Err(error) => {
            eprintln!("slot: romm: card {rom_id}: {error:?}");
            if kept.is_none() {
                emit(RommEvent::CardFailed { rom_id, error });
            }
            return;
        }
    };
    if kept.as_ref() != Some(&card) {
        if let Err(e) = store_card(root, &card) {
            eprintln!("slot: romm: card {rom_id}: keep: {e}");
        }
        if let Some(kept) = &kept {
            shown.retain(|slot| !moved(kept, &card, *slot));
        }
        emit(RommEvent::Card {
            rom_id,
            card: card.clone(),
        });
    }
    let paths = card.cover.iter().chain(card.shots.iter().take(MAX_SHOTS));
    for (slot, path) in slots(&card).zip(paths) {
        if stop() {
            return;
        }
        if shown.contains(&slot) {
            continue;
        }
        let bytes = match api.asset(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("slot: romm: card {rom_id}: {slot:?}: {e:?}");
                continue;
            }
        };
        let Some(picture) = fitted(&bytes, max_w, max_h) else {
            eprintln!("slot: romm: card {rom_id}: {slot:?}: not a picture");
            continue;
        };
        if let Err(e) = store_picture(root, rom_id, slot, &picture) {
            eprintln!("slot: romm: card {rom_id}: keep {slot:?}: {e}");
        }
        emit(RommEvent::Art {
            rom_id,
            slot,
            picture,
        });
    }
    trim(root, rom_id, ART_LIMIT);
}

/// Whether a picture of a game changed on the server between two of its cards.
pub fn moved(was: &Card, now: &Card, slot: ArtSlot) -> bool {
    match slot {
        ArtSlot::Cover => was.cover != now.cover,
        ArtSlot::Shot(_) => was.shots != now.shots,
    }
}

/// The pictures a card has, in the order its page shows them: the cover, then the shots.
pub fn slots(card: &Card) -> impl Iterator<Item = ArtSlot> {
    let cover = card.cover.is_some().then_some(ArtSlot::Cover);
    let shots = card.shots.len().min(MAX_SHOTS);
    cover.into_iter().chain((0..shots).map(ArtSlot::Shot))
}

pub fn dir(root: &Path, rom_id: u64) -> PathBuf {
    root.join(ART_DIR).join(rom_id.to_string())
}

/// The card kept for a game, if any. Reading it marks the game as looked at now.
pub fn load_card(root: &Path, rom_id: u64) -> Option<Card> {
    let path = dir(root, rom_id).join(CARD_FILE);
    let text = std::fs::read_to_string(&path).ok()?;
    let card = card_from_json(&text)?;
    touch(&path);
    (card.id == rom_id).then_some(card)
}

/// Keeps a game's card. When its pictures changed on the server, the old ones go.
pub fn store_card(root: &Path, card: &Card) -> io::Result<()> {
    let at = dir(root, card.id);
    let kept = load_card(root, card.id);
    if kept.as_ref().is_some_and(|k| k.cover != card.cover) {
        let _ = std::fs::remove_file(at.join(ArtSlot::Cover.file()));
    }
    if kept.as_ref().is_some_and(|k| k.shots != card.shots) {
        for n in 0..MAX_SHOTS {
            let _ = std::fs::remove_file(at.join(ArtSlot::Shot(n).file()));
        }
    }
    std::fs::create_dir_all(&at)?;
    slot_store::atomic_write(&at.join(CARD_FILE), card_to_json(card).as_bytes())
}

pub fn load_picture(root: &Path, rom_id: u64, slot: ArtSlot) -> Option<Picture> {
    let bytes = std::fs::read(dir(root, rom_id).join(slot.file())).ok()?;
    let (rgba, w, h) = slot_ui::decode_png_bytes(&bytes)?;
    Some(Picture {
        rgba: Arc::new(rgba),
        w,
        h,
    })
}

pub fn store_picture(root: &Path, rom_id: u64, slot: ArtSlot, picture: &Picture) -> io::Result<()> {
    let at = dir(root, rom_id);
    std::fs::create_dir_all(&at)?;
    let png = encode(picture).ok_or_else(|| io::Error::other("picture could not be encoded"))?;
    slot_store::atomic_write(&at.join(slot.file()), &png)
}

fn encode(picture: &Picture) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, picture.w, picture.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .ok()?
            .write_image_data(&picture.rgba)
            .ok()?;
    }
    Some(out)
}

fn touch(path: &Path) {
    if let Ok(file) = std::fs::File::options().append(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Drops the games looked at longest ago until what is kept fits in `limit` bytes. The game
/// `keep` stays whatever it takes.
pub fn trim(root: &Path, keep: u64, limit: u64) {
    let Ok(entries) = std::fs::read_dir(root.join(ART_DIR)) else {
        return;
    };
    let mut games: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let size = folder_size(&path);
        total += size;
        if path.file_name().and_then(|n| n.to_str()) == Some(keep.to_string().as_str()) {
            continue;
        }
        let seen = std::fs::metadata(path.join(CARD_FILE))
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        games.push((seen, size, path));
    }
    games.sort_by_key(|(seen, _, _)| *seen);
    for (_, size, path) in games {
        if total <= limit {
            break;
        }
        if std::fs::remove_dir_all(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

fn folder_size(path: &Path) -> u64 {
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub fn card_to_json(card: &Card) -> String {
    serde_json::json!({
        "id": card.id,
        "name": card.name,
        "summary": card.summary,
        "genres": card.genres,
        "year": card.year,
        "size": card.size,
        "cover": card.cover,
        "shots": card.shots,
    })
    .to_string()
}

pub fn card_from_json(text: &str) -> Option<Card> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let list = |k: &str| -> Vec<String> {
        v[k].as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g.as_str().map(str::to_string))
            .collect()
    };
    Some(Card {
        id: v["id"].as_u64()?,
        name: s("name"),
        summary: s("summary"),
        genres: list("genres"),
        year: v["year"].as_i64(),
        size: v["size"].as_u64().unwrap_or(0),
        cover: v["cover"].as_str().map(str::to_string),
        shots: list("shots"),
    })
}
