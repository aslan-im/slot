//! The RomM library as the console reads, keeps and searches it. Modelled on unslot's tests of
//! its RomM library (cloudwithax/unslot, GPL-3.0).

use std::sync::{Arc, Mutex};

use slot::romm::api::{Negotiated, Page, SaveUpload, SlotSave};
use slot::romm::library::{answers, fetch, on_card, size_text, Library, BROWSE_PAGE, CACHE};
use slot::romm::{ApiError, Game, SaveApi, Shelf};
use slot_store::{Cart, Platform};

#[derive(Default)]
struct State {
    shelves: Vec<Shelf>,
    games: Vec<Game>,
    asked: Vec<(u64, usize, usize)>,
    fail_at: Option<usize>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl SaveApi for Fake {
    fn platforms(&self) -> Result<Vec<Shelf>, ApiError> {
        Ok(self.0.lock().unwrap().shelves.clone())
    }

    fn roms(&self, shelf: &Shelf, offset: usize, limit: usize) -> Result<Page, ApiError> {
        let mut s = self.0.lock().unwrap();
        if s.fail_at == Some(s.asked.len()) {
            return Err(ApiError::Offline);
        }
        s.asked.push((shelf.id, offset, limit));
        let all: Vec<Game> = s
            .games
            .iter()
            .filter(|g| g.platform == shelf.platform)
            .cloned()
            .collect();
        Ok(Page {
            total: all.len(),
            games: all.into_iter().skip(offset).take(limit).collect(),
        })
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
}

fn game(id: u64, platform: Platform, name: &str, file: &str) -> Game {
    Game {
        id,
        platform,
        name: name.into(),
        fs_name: file.into(),
        fs_name_no_ext: file.rsplit_once('.').map_or(file, |(s, _)| s).into(),
        size: 4096,
        multi: false,
    }
}

/// A RomM holding `gba` Advance games and two for the Game Boy.
fn romm(gba: u64) -> Fake {
    let fake = Fake::default();
    {
        let mut s = fake.0.lock().unwrap();
        s.shelves = vec![
            Shelf {
                id: 3,
                platform: Platform::Gba,
                name: "Game Boy Advance".into(),
                count: gba,
            },
            Shelf {
                id: 1,
                platform: Platform::Gb,
                name: "Game Boy".into(),
                count: 2,
            },
        ];
        s.games = (0..gba)
            .map(|i| {
                game(
                    100 + i,
                    Platform::Gba,
                    &format!("Game {i:03}"),
                    &format!("G{i}.gba"),
                )
            })
            .chain([
                game(1, Platform::Gb, "Tetris", "Tetris (World).gb"),
                game(2, Platform::Gb, "Kirby's Dream Land", "Kirby (USA).gb"),
            ])
            .collect();
    }
    fake
}

#[test]
fn the_library_comes_a_page_at_a_time_and_shows_each() {
    let api = romm(BROWSE_PAGE as u64 + 30);
    let mut seen: Vec<(usize, bool)> = Vec::new();
    let lib = fetch(
        &api,
        "romm.local",
        5,
        &mut |l| seen.push((l.games.len(), l.complete)),
        &|| false,
    )
    .unwrap();
    assert!(lib.complete);
    assert_eq!(lib.games.len(), BROWSE_PAGE + 32);
    assert_eq!(lib.at, 5);
    assert_eq!(
        api.0.lock().unwrap().asked,
        vec![
            (1, 0, BROWSE_PAGE),
            (3, 0, BROWSE_PAGE),
            (3, BROWSE_PAGE, BROWSE_PAGE)
        ]
    );
    assert_eq!(
        seen,
        vec![
            (0, false),
            (2, false),
            (BROWSE_PAGE + 2, false),
            (BROWSE_PAGE + 32, false),
            (BROWSE_PAGE + 32, true)
        ]
    );
    assert_eq!(lib.games_of(Platform::Gb).count(), 2);
}

#[test]
fn a_read_cut_off_is_not_kept() {
    let d = tempfile::tempdir().unwrap();
    let api = romm(3);
    api.0.lock().unwrap().fail_at = Some(1);
    let mut last = Library::default();
    let got = fetch(&api, "romm.local", 0, &mut |l| last = l.clone(), &|| false);
    assert_eq!(got, Err(ApiError::Offline));
    assert_eq!(last.games.len(), 2, "the Game Boy page came first");
    last.store(d.path()).unwrap();
    assert!(!d.path().join(CACHE).exists());
}

#[test]
fn a_read_told_to_stop_ends_unfinished() {
    let api = romm(3);
    let lib = fetch(&api, "romm.local", 0, &mut |_| {}, &|| true).unwrap();
    assert!(!lib.complete);
    assert!(lib.games.is_empty());
}

#[test]
fn a_kept_library_comes_back_only_for_its_server() {
    let d = tempfile::tempdir().unwrap();
    let mut lib = fetch(&romm(3), "romm.local", 9, &mut |_| {}, &|| false).unwrap();
    lib.games[0].multi = true;
    lib.store(d.path()).unwrap();
    assert_eq!(Library::load(d.path(), "romm.local"), Some(lib));
    assert_eq!(Library::load(d.path(), "other.local"), None);
    std::fs::write(d.path().join(CACHE), "not json").unwrap();
    assert_eq!(Library::load(d.path(), "romm.local"), None);
}

#[test]
fn a_search_wants_every_word_in_the_name_or_file_in_any_case() {
    let kirby = game(2, Platform::Gb, "Kirby's Dream Land", "Kirby (USA).gb");
    assert!(answers(&kirby, ""));
    assert!(answers(&kirby, "kirby"));
    assert!(answers(&kirby, "DREAM kirby"));
    assert!(answers(&kirby, "usa"));
    assert!(!answers(&kirby, "kirby mirror"));
}

fn cart(platform: Platform, file: &str) -> Cart {
    let stem = file.rsplit_once('.').unwrap().0;
    Cart {
        platform,
        stem: stem.into(),
        rom: std::path::PathBuf::from(format!("/card/Games/{}/{file}", platform.dir_name())),
        label: None,
        title: stem.into(),
        code: String::new(),
        shell: None,
        sealed: false,
        tags: vec![],
    }
}

#[test]
fn a_game_is_on_the_card_by_system_and_file_or_bare_name() {
    let tetris = game(1, Platform::Gb, "Tetris", "Tetris (World).gb");
    assert!(on_card(&[cart(Platform::Gb, "Tetris (World).gb")], &tetris));
    assert!(on_card(
        &[cart(Platform::Gb, "Tetris (World).zip")],
        &tetris
    ));
    assert!(!on_card(
        &[cart(Platform::Gbc, "Tetris (World).gb")],
        &tetris
    ));
    assert!(!on_card(&[cart(Platform::Gb, "Tetris DX.gb")], &tetris));
}

#[test]
fn a_game_is_on_the_card_under_a_differently_tagged_name() {
    let kart = game(
        3,
        Platform::Gba,
        "Mario Kart: Super Circuit",
        "Mario Kart - Super Circuit (USA).gba",
    );
    assert!(on_card(
        &[cart(
            Platform::Gba,
            "Mario Kart - Super Circuit (Europe) (Rev 1).gba"
        )],
        &kart
    ));
}

#[test]
fn sizes_read_in_kb_then_mb() {
    assert_eq!(size_text(0), "");
    assert_eq!(size_text(1), "1 KB");
    assert_eq!(size_text(8 * 1024), "8 KB");
    assert_eq!(size_text(16 * 1024 * 1024), "16.0 MB");
    assert_eq!(size_text(3 * 1024 * 1024 / 2), "1.5 MB");
}
