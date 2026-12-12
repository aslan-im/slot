//! A library game's page as the console reads it from RomM and keeps it on the card: its card,
//! its cover and screenshots made small, and the oldest kept pages dropped past the limit.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use slot::romm::api::{Negotiated, Page, SaveUpload, SlotSave};
use slot::romm::art::{
    decode, dir, fitted, load_card, load_picture, read, slots, store_card, store_picture, trim,
    ArtSlot, Picture, ART_DIR,
};
use slot::romm::{ApiError, Card, RommEvent, SaveApi, Shelf};

#[derive(Default)]
struct State {
    card: Option<Result<Card, ApiError>>,
    assets: HashMap<String, Vec<u8>>,
    asked: Vec<String>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn asked(&self) -> Vec<String> {
        self.0.lock().unwrap().asked.clone()
    }
}

impl SaveApi for Fake {
    fn platforms(&self) -> Result<Vec<Shelf>, ApiError> {
        unreachable!()
    }
    fn roms(&self, _: &Shelf, _: usize, _: usize) -> Result<Page, ApiError> {
        unreachable!()
    }
    fn negotiate(&self, _: &serde_json::Value) -> Result<Negotiated, ApiError> {
        unreachable!()
    }
    fn upload_save(&self, _: &SaveUpload, _: &str, _: &[u8]) -> Result<(), ApiError> {
        unreachable!()
    }
    fn slot_saves(&self, _: u64, _: &str) -> Result<Vec<SlotSave>, ApiError> {
        unreachable!()
    }
    fn save_content(&self, _: u64) -> Result<Vec<u8>, ApiError> {
        unreachable!()
    }
    fn downloaded(&self, _: u64, _: &str) -> Result<(), ApiError> {
        unreachable!()
    }
    fn complete(&self, _: u64, _: usize, _: usize) -> Result<(), ApiError> {
        unreachable!()
    }
    fn card(&self, rom_id: u64) -> Result<Card, ApiError> {
        let s = self.0.lock().unwrap();
        match &s.card {
            Some(Ok(card)) if card.id == rom_id => Ok(card.clone()),
            Some(Err(e)) => Err(e.clone()),
            _ => Err(ApiError::NotFound),
        }
    }
    fn asset(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        let mut s = self.0.lock().unwrap();
        s.asked.push(path.to_string());
        s.assets.get(path).cloned().ok_or(ApiError::NotFound)
    }
}

fn png(w: u32, h: u32, color: png::ColorType) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        let per = match color {
            png::ColorType::Rgba => 4,
            png::ColorType::Indexed => {
                enc.set_palette(vec![0, 0, 0, 255, 0, 0]);
                1
            }
            _ => 3,
        };
        let pixels: Vec<u8> = (0..w * h * per)
            .map(|i| match color {
                png::ColorType::Indexed => (i % 2) as u8,
                _ => (i % 256) as u8,
            })
            .collect();
        enc.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    out
}

fn webp(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let rgba = vec![200u8; (w * h * 4) as usize];
    image_webp::WebPEncoder::new(&mut out)
        .encode(&rgba, w, h, image_webp::ColorType::Rgba8)
        .unwrap();
    out
}

fn card(id: u64) -> Card {
    Card {
        id,
        name: "Quest".into(),
        summary: "A long quest.".into(),
        genres: vec!["Puzzle".into()],
        year: Some(2001),
        size: 8192,
        cover: Some("/assets/cover.png".into()),
        shots: vec!["/assets/0.jpg".into(), "/assets/1.png".into()],
    }
}

fn fake_with(card: Card) -> Fake {
    let fake = Fake::default();
    {
        let mut s = fake.0.lock().unwrap();
        s.card = Some(Ok(card));
        s.assets.insert(
            "/assets/cover.png".into(),
            png(705, 700, png::ColorType::Rgba),
        );
        s.assets.insert(
            "/assets/0.jpg".into(),
            png(240, 160, png::ColorType::Indexed),
        );
        s.assets.insert("/assets/1.png".into(), webp(40, 30));
    }
    fake
}

fn run(api: &Fake, root: &Path, rom_id: u64) -> Vec<RommEvent> {
    let mut events = Vec::new();
    read(api, root, rom_id, &|| false, &mut |e| events.push(e));
    events
}

/// What the events say, shortly: `card`, `failed`, or the picture and its size.
fn told(events: &[RommEvent]) -> Vec<String> {
    events
        .iter()
        .map(|e| match e {
            RommEvent::Card { rom_id, .. } => format!("card {rom_id}"),
            RommEvent::CardFailed { error, .. } => format!("failed {error:?}"),
            RommEvent::Art { slot, picture, .. } => {
                format!("{slot:?} {}x{}", picture.w, picture.h)
            }
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn pictures_are_read_whatever_they_say_they_are() {
    for (bytes, size) in [
        (png(7, 5, png::ColorType::Rgb), (7, 5)),
        (png(7, 5, png::ColorType::Rgba), (7, 5)),
        (png(7, 5, png::ColorType::Indexed), (7, 5)),
        (webp(9, 4), (9, 4)),
    ] {
        let (rgba, w, h) = decode(&bytes).expect("a picture");
        assert_eq!((w, h), size);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }
    assert_eq!(decode(b"<html>"), None);
}

#[test]
fn a_picture_is_made_to_fit_its_box_keeping_its_shape() {
    let big = fitted(&png(705, 700, png::ColorType::Rgba), 300, 300).unwrap();
    assert_eq!((big.w, big.h), (300, 297));
    let wide = fitted(&png(240, 160, png::ColorType::Indexed), 300, 300).unwrap();
    assert_eq!(
        (wide.w, wide.h),
        (240, 160),
        "a small one is not made bigger"
    );
    assert_eq!(wide.rgba.len(), 240 * 160 * 4);
}

#[test]
fn a_page_is_read_from_romm_and_kept_on_the_card() {
    let d = tempfile::tempdir().unwrap();
    let api = fake_with(card(3));
    let events = run(&api, d.path(), 3);
    assert_eq!(
        told(&events),
        vec![
            "card 3",
            "Cover 300x297",
            "Shot(0) 240x160",
            "Shot(1) 40x30"
        ]
    );
    assert_eq!(
        api.asked(),
        vec!["/assets/cover.png", "/assets/0.jpg", "/assets/1.png"]
    );
    assert_eq!(load_card(d.path(), 3), Some(card(3)));
    let kept = load_picture(d.path(), 3, ArtSlot::Cover).unwrap();
    assert_eq!((kept.w, kept.h), (300, 297));
}

#[test]
fn a_kept_page_shows_at_once_and_is_not_fetched_again() {
    let d = tempfile::tempdir().unwrap();
    let api = fake_with(card(3));
    run(&api, d.path(), 3);
    let again = fake_with(card(3));
    let events = run(&again, d.path(), 3);
    assert_eq!(
        told(&events),
        vec![
            "card 3",
            "Cover 300x297",
            "Shot(0) 240x160",
            "Shot(1) 40x30"
        ]
    );
    assert!(again.asked().is_empty(), "{:?}", again.asked());
}

#[test]
fn a_kept_page_shows_without_the_network() {
    let d = tempfile::tempdir().unwrap();
    run(&fake_with(card(3)), d.path(), 3);
    let offline = Fake::default();
    offline.0.lock().unwrap().card = Some(Err(ApiError::Offline));
    let events = run(&offline, d.path(), 3);
    assert_eq!(
        told(&events),
        vec![
            "card 3",
            "Cover 300x297",
            "Shot(0) 240x160",
            "Shot(1) 40x30"
        ],
        "no failure when a page was kept"
    );
}

#[test]
fn a_page_never_read_says_why_it_cannot_be() {
    let d = tempfile::tempdir().unwrap();
    let offline = Fake::default();
    offline.0.lock().unwrap().card = Some(Err(ApiError::Offline));
    assert_eq!(told(&run(&offline, d.path(), 3)), vec!["failed Offline"]);
}

#[test]
fn a_new_cover_on_the_server_replaces_the_kept_one() {
    let d = tempfile::tempdir().unwrap();
    run(&fake_with(card(3)), d.path(), 3);
    let mut moved = card(3);
    moved.cover = Some("/assets/cover2.png".into());
    let api = fake_with(moved.clone());
    api.0.lock().unwrap().assets.insert(
        "/assets/cover2.png".into(),
        png(10, 20, png::ColorType::Rgb),
    );
    let events = run(&api, d.path(), 3);
    assert_eq!(
        told(&events),
        vec![
            "card 3",
            "Cover 300x297",
            "Shot(0) 240x160",
            "Shot(1) 40x30",
            "card 3",
            "Cover 10x20",
        ]
    );
    assert_eq!(api.asked(), vec!["/assets/cover2.png"]);
    assert_eq!(load_card(d.path(), 3), Some(moved));
}

#[test]
fn a_picture_romm_does_not_give_is_left_out() {
    let d = tempfile::tempdir().unwrap();
    let api = fake_with(card(3));
    api.0.lock().unwrap().assets.remove("/assets/0.jpg");
    api.0
        .lock()
        .unwrap()
        .assets
        .insert("/assets/1.png".into(), b"<html>".to_vec());
    assert_eq!(
        told(&run(&api, d.path(), 3)),
        vec!["card 3", "Cover 300x297"]
    );
}

#[test]
fn a_stopped_read_tells_nothing_more() {
    let d = tempfile::tempdir().unwrap();
    let api = fake_with(card(3));
    let mut events = Vec::new();
    read(&api, d.path(), 3, &|| true, &mut |e| events.push(e));
    assert!(events.is_empty(), "{events:?}");
    assert!(api.asked().is_empty());
}

#[test]
fn a_page_shows_at_most_eight_shots() {
    let mut many = card(3);
    many.shots = (0..12).map(|n| format!("/assets/s{n}.png")).collect();
    assert_eq!(slots(&many).count(), 9, "the cover and eight shots");
    many.cover = None;
    assert_eq!(slots(&many).next(), Some(ArtSlot::Shot(0)));
}

fn aged(root: &Path, rom_id: u64, secs_ago: u64, bytes: usize) {
    store_card(root, &card(rom_id)).unwrap();
    let picture = Picture {
        rgba: Arc::new(vec![7; bytes]),
        w: (bytes / 4) as u32,
        h: 1,
    };
    store_picture(root, rom_id, ArtSlot::Cover, &picture).unwrap();
    let when = SystemTime::now() - Duration::from_secs(secs_ago);
    std::fs::File::options()
        .append(true)
        .open(dir(root, rom_id).join("card.json"))
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn folder_bytes(root: &Path, rom_id: u64) -> u64 {
    std::fs::read_dir(dir(root, rom_id))
        .unwrap()
        .flatten()
        .map(|e| e.metadata().unwrap().len())
        .sum()
}

#[test]
fn the_pages_looked_at_longest_ago_go_first_past_the_limit() {
    let d = tempfile::tempdir().unwrap();
    aged(d.path(), 1, 300, 40_000);
    aged(d.path(), 2, 200, 40_000);
    aged(d.path(), 3, 100, 40_000);
    let each = folder_bytes(d.path(), 1);
    trim(d.path(), 3, each * 2);
    assert!(!dir(d.path(), 1).exists(), "the oldest went");
    assert!(dir(d.path(), 2).exists());
    assert!(dir(d.path(), 3).exists());
    trim(d.path(), 2, 1);
    assert!(dir(d.path(), 2).exists(), "the page open stays");
    assert!(!dir(d.path(), 3).exists());
    assert!(d.path().join(ART_DIR).is_dir());
}

#[test]
fn reading_a_page_marks_it_as_looked_at() {
    let d = tempfile::tempdir().unwrap();
    aged(d.path(), 1, 300, 40_000);
    aged(d.path(), 2, 200, 40_000);
    load_card(d.path(), 1).unwrap();
    let each = folder_bytes(d.path(), 1);
    trim(d.path(), 99, each);
    assert!(dir(d.path(), 1).exists(), "the page just read stays");
    assert!(!dir(d.path(), 2).exists());
}
