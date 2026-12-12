//! The save sync against a pretend RomM: no network, no real token. Modelled on unslot's tests
//! of its RomM client (cloudwithax/unslot, GPL-3.0).

use std::path::Path;
use std::sync::{Arc, Mutex};

use slot::romm::api::PAGE;
use slot::romm::sync::{
    backup, game_of, library, md5_hex, parse_rfc3339, resolve, rfc3339, sync_saves, Ledger,
    Library, SaveError, BACKUP_DIR, LEDGER,
};
use slot::romm::{
    ApiError, Choice, Conflict, Game, Negotiated, Page, RommConf, SaveApi, SaveUpload, Shelf,
    SlotSave, SyncAction, SyncOp,
};
use slot_store::{Cart, Core, Platform, StateRing};

#[derive(Clone, Debug, PartialEq)]
struct Upload {
    rom_id: u64,
    emulator: String,
    content_hash: String,
    slot: Option<String>,
    session: Option<u64>,
    overwrite: bool,
    file_name: String,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct State {
    shelves: Vec<Shelf>,
    games: Vec<Game>,
    pages: Vec<(u64, usize)>,
    asked: Vec<serde_json::Value>,
    answer: Option<Result<Negotiated, ApiError>>,
    uploads: Vec<Upload>,
    contents: Vec<(u64, Vec<u8>)>,
    downloaded: Vec<(u64, String)>,
    completed: Vec<(u64, usize, usize)>,
    /// What RomM answers an upload of a game's save with, when not a success.
    refused: Vec<(u64, ApiError)>,
    slots: Vec<(u64, SlotSave)>,
    slot_asks: Vec<(u64, String)>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn answer(self, session: Option<u64>, ops: Vec<SyncOp>) -> Fake {
        self.state().answer = Some(Ok(Negotiated { session, ops }));
        self
    }

    fn content(self, save_id: u64, bytes: &[u8]) -> Fake {
        self.state().contents.push((save_id, bytes.to_vec()));
        self
    }
}

impl SaveApi for Fake {
    fn platforms(&self) -> Result<Vec<Shelf>, ApiError> {
        Ok(self.state().shelves.clone())
    }

    fn roms(&self, shelf: &Shelf, offset: usize, limit: usize) -> Result<Page, ApiError> {
        let mut state = self.state();
        state.pages.push((shelf.id, offset));
        let all: Vec<Game> = state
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

    fn negotiate(&self, body: &serde_json::Value) -> Result<Negotiated, ApiError> {
        let mut state = self.state();
        state.asked.push(body.clone());
        state.answer.clone().unwrap_or(Ok(Negotiated {
            session: None,
            ops: vec![],
        }))
    }

    fn upload_save(&self, to: &SaveUpload, file_name: &str, bytes: &[u8]) -> Result<(), ApiError> {
        self.state().uploads.push(Upload {
            rom_id: to.rom_id,
            emulator: to.emulator.into(),
            content_hash: to.content_hash.into(),
            slot: to.slot.map(str::to_string),
            session: to.session,
            overwrite: to.overwrite,
            file_name: file_name.into(),
            bytes: bytes.to_vec(),
        });
        match self.state().refused.iter().find(|(id, _)| *id == to.rom_id) {
            Some((_, e)) => Err(e.clone()),
            None => Ok(()),
        }
    }

    fn slot_saves(&self, rom_id: u64, slot: &str) -> Result<Vec<SlotSave>, ApiError> {
        let mut state = self.state();
        state.slot_asks.push((rom_id, slot.to_string()));
        Ok(state
            .slots
            .iter()
            .filter(|(id, _)| *id == rom_id)
            .map(|(_, s)| s.clone())
            .collect())
    }

    fn save_content(&self, save_id: u64) -> Result<Vec<u8>, ApiError> {
        self.state()
            .contents
            .iter()
            .find(|(id, _)| *id == save_id)
            .map(|(_, b)| b.clone())
            .ok_or(ApiError::NotFound)
    }

    fn downloaded(&self, save_id: u64, content_hash: &str) -> Result<(), ApiError> {
        self.state()
            .downloaded
            .push((save_id, content_hash.to_string()));
        Ok(())
    }

    fn complete(&self, session: u64, done: usize, failed: usize) -> Result<(), ApiError> {
        self.state().completed.push((session, done, failed));
        Ok(())
    }
}

fn game(id: u64, platform: Platform, fs_name: &str) -> Game {
    let no_ext = fs_name.rsplit_once('.').map_or(fs_name, |(s, _)| s);
    Game {
        id,
        platform,
        fs_name: fs_name.into(),
        fs_name_no_ext: no_ext.into(),
        name: no_ext.into(),
        ..Default::default()
    }
}

/// A RomM holding Tennis and Tetris for the Game Boy and Emerald for the Advance.
fn romm() -> Fake {
    let fake = Fake::default();
    {
        let mut s = fake.state();
        s.shelves = vec![
            Shelf {
                id: 1,
                platform: Platform::Gb,
                ..Default::default()
            },
            Shelf {
                id: 3,
                platform: Platform::Gba,
                ..Default::default()
            },
        ];
        s.games = vec![
            game(1, Platform::Gb, "Tennis (World).gb"),
            game(2, Platform::Gb, "Tetris (World) (Rev 1).gb"),
            game(3, Platform::Gba, "Emerald (USA).gba"),
        ];
    }
    fake
}

fn paired() -> RommConf {
    RommConf {
        server: "romm.local".into(),
        device_id: Some("dev-1".into()),
        token: Some("t1".into()),
        saves: true,
        ..RommConf::default()
    }
}

/// A card holding `games`, as `(dir, file, save)`.
fn card_with(games: &[(&str, &str, Option<&[u8]>)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    for (dir, file, sav) in games {
        std::fs::create_dir_all(d.path().join("Games").join(dir)).unwrap();
        std::fs::create_dir_all(d.path().join("Saves").join(dir)).unwrap();
        std::fs::write(d.path().join("Games").join(dir).join(file), b"ROM").unwrap();
        if let Some(sav) = sav {
            let stem = file.rsplit_once('.').unwrap().0;
            std::fs::write(
                d.path().join("Saves").join(dir).join(format!("{stem}.sav")),
                sav,
            )
            .unwrap();
        }
    }
    d
}

fn sav(root: &Path, platform: Platform, stem: &str) -> Option<Vec<u8>> {
    slot::persist::read_sav(root, platform, stem).unwrap()
}

fn backups(root: &Path, dir: &str) -> Vec<(String, Vec<u8>)> {
    let at = root.join("Saves").join(dir).join(BACKUP_DIR);
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(at)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().to_string(),
                        std::fs::read(e.path()).unwrap(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn op(action: SyncAction, rom_id: u64, save_id: Option<u64>) -> SyncOp {
    SyncOp {
        action,
        rom_id,
        save_id,
        server_updated_at: None,
        server_content_hash: None,
    }
}

/// Records that the card's save of a game last matched RomM's when it was `bytes`.
fn synced_before(root: &Path, rom_id: u64, bytes: &[u8]) {
    let mut ledger = Ledger::load(root);
    ledger.set(&paired().server, rom_id, &md5_hex(bytes));
    ledger.store(root);
}

#[test]
fn a_save_only_on_the_card_goes_to_romm_in_grouts_slot() {
    let d = card_with(&[
        ("GB", "Tennis (World).gb", Some(b"SRAM")),
        ("GB", "Tetris (World) (Rev 1).gb", None),
    ]);
    let api = romm().answer(Some(5), vec![op(SyncAction::Upload, 1, None)]);
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.fetched, synced.failed), (1, 0, 0));
    assert!(synced.conflicts.is_empty());

    let state = api.state();
    let asked = &state.asked[0];
    assert_eq!(asked["device_id"], "dev-1");
    assert_eq!(asked["rom_ids"], serde_json::json!([1, 2]));
    assert_eq!(asked["restore_unlisted"], true);
    let saves = asked["saves"].as_array().unwrap();
    assert_eq!(saves.len(), 1, "Tetris has no save");
    assert_eq!(saves[0]["rom_id"], 1);
    assert_eq!(saves[0]["slot"], "autosave");
    assert_eq!(saves[0]["file_name"], "Tennis (World).sav");
    assert_eq!(saves[0]["content_hash"], "76bc59a384b8d14a16d9060104ffa81f");
    assert_eq!(saves[0]["file_size_bytes"], 4);
    assert_eq!(saves[0]["emulator"], "gambatte");
    assert!(saves[0]["updated_at"].as_str().unwrap().ends_with('Z'));

    assert_eq!(
        state.uploads,
        vec![Upload {
            rom_id: 1,
            emulator: "gambatte".into(),
            content_hash: "76bc59a384b8d14a16d9060104ffa81f".into(),
            slot: Some("autosave".into()),
            session: Some(5),
            overwrite: false,
            file_name: "Tennis (World).sav".into(),
            bytes: b"SRAM".to_vec(),
        }]
    );
    assert_eq!(state.completed, vec![(5, 1, 0)]);
}

#[test]
fn a_newer_save_from_romm_is_backed_up_over_and_puts_the_resume_aside() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    synced_before(d.path(), 3, b"OLD");
    let rings: Vec<StateRing> = [Core::Mgba, Core::Armgba, Core::Gpsp]
        .into_iter()
        .map(|core| StateRing::new(d.path(), Platform::Gba, core, "Emerald (USA)"))
        .collect();
    for ring in &rings {
        ring.write_resume(b"old state").unwrap();
    }
    let api = romm()
        .answer(Some(5), vec![op(SyncAction::Download, 3, Some(7))])
        .content(7, b"NEWER");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.fetched, synced.failed), (0, 1, 0));
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"NEWER".to_vec())
    );
    let kept = backups(d.path(), "GBA");
    assert_eq!(kept.len(), 1);
    assert!(kept[0].0.starts_with("Emerald (USA)."), "{}", kept[0].0);
    assert!(kept[0].0.ends_with(".sav"), "{}", kept[0].0);
    assert_eq!(kept[0].1, b"OLD");
    for ring in &rings {
        assert_eq!(ring.read_resume().unwrap(), None);
    }
    assert_eq!(
        api.state().downloaded,
        vec![(7, "c62122d172b000396b6b38a9e959fad3".to_string())]
    );
    assert_eq!(api.state().completed, vec![(5, 1, 0)]);
}

#[test]
fn a_save_for_a_game_with_none_on_the_card_needs_no_backup() {
    let d = card_with(&[("GB", "Tetris (World) (Rev 1).gb", None)]);
    let api = romm()
        .answer(None, vec![op(SyncAction::Download, 2, Some(8))])
        .content(8, b"FROM ROMM");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!(synced.fetched, 1);
    assert_eq!(
        sav(d.path(), Platform::Gb, "Tetris (World) (Rev 1)"),
        Some(b"FROM ROMM".to_vec())
    );
    assert!(backups(d.path(), "GB").is_empty());
}

#[test]
fn a_failed_backup_leaves_the_cards_save_alone() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    synced_before(d.path(), 3, b"OLD");
    std::fs::write(d.path().join("Saves/GBA").join(BACKUP_DIR), b"in the way").unwrap();
    let api = romm()
        .answer(Some(5), vec![op(SyncAction::Download, 3, Some(7))])
        .content(7, b"NEWER");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.fetched, synced.failed), (0, 1));
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"OLD".to_vec())
    );
    assert!(api.state().downloaded.is_empty());
    assert_eq!(api.state().completed, vec![(5, 0, 1)]);
}

#[test]
fn an_empty_save_from_romm_is_not_written() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    synced_before(d.path(), 3, b"OLD");
    let api = romm()
        .answer(None, vec![op(SyncAction::Download, 3, Some(7))])
        .content(7, b"");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!(synced.failed, 1);
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"OLD".to_vec())
    );
    assert!(backups(d.path(), "GBA").is_empty());
}

#[test]
fn saves_changed_on_both_sides_are_handed_back_untouched() {
    let d = card_with(&[
        ("GB", "Tennis (World).gb", Some(b"CARD1")),
        ("GBA", "Emerald (USA).gba", Some(b"CARD3")),
    ]);
    let mut theirs = op(SyncAction::Conflict, 3, Some(9));
    theirs.server_updated_at = Some("2026-01-02T03:04:05+00:00".into());
    let api = romm()
        .answer(Some(5), vec![theirs, op(SyncAction::Upload, 1, None)])
        .content(9, b"ROMM3");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.fetched, synced.failed), (1, 0, 0));
    assert_eq!(synced.conflicts.len(), 1);
    let c = &synced.conflicts[0];
    assert_eq!(
        (c.rom_id, c.save_id, c.platform, c.stem.as_str()),
        (3, 9, Platform::Gba, "Emerald (USA)")
    );
    assert_eq!(c.server_at, parse_rfc3339("2026-01-02T03:04:05Z"));
    assert!(c.local_at > 0);
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"CARD3".to_vec())
    );
    let state = api.state();
    assert!(state.uploads.iter().all(|u| u.rom_id != 3));
    assert!(state.downloaded.is_empty());
    assert!(backups(d.path(), "GBA").is_empty());
}

fn emerald_conflict() -> Conflict {
    Conflict {
        rom_id: 3,
        save_id: 9,
        platform: Platform::Gba,
        stem: "Emerald (USA)".into(),
        local_at: 0,
        server_at: None,
    }
}

#[test]
fn keeping_the_cards_save_overwrites_romms_slot() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    let api = romm();
    resolve(
        &api,
        &paired(),
        d.path(),
        Core::Gambatte,
        &emerald_conflict(),
        Choice::KeepLocal,
    )
    .unwrap();
    let state = api.state();
    assert_eq!(state.uploads.len(), 1);
    let up = &state.uploads[0];
    assert_eq!(up.rom_id, 3);
    assert_eq!(up.slot.as_deref(), Some("autosave"));
    assert!(up.overwrite);
    assert_eq!(up.bytes, b"CARD3");
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"CARD3".to_vec())
    );
}

#[test]
fn taking_romms_save_backs_up_the_cards_first() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    let api = romm().content(9, b"ROMM3");
    resolve(
        &api,
        &paired(),
        d.path(),
        Core::Gambatte,
        &emerald_conflict(),
        Choice::TakeRomm,
    )
    .unwrap();
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"ROMM3".to_vec())
    );
    let kept = backups(d.path(), "GBA");
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].1, b"CARD3");
    assert!(api.state().uploads.is_empty());
    assert_eq!(api.state().downloaded.len(), 1);
}

#[test]
fn taking_romms_save_without_a_backup_is_refused() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    std::fs::write(d.path().join("Saves/GBA").join(BACKUP_DIR), b"in the way").unwrap();
    let api = romm().content(9, b"ROMM3");
    let done = resolve(
        &api,
        &paired(),
        d.path(),
        Core::Gambatte,
        &emerald_conflict(),
        Choice::TakeRomm,
    );
    assert!(matches!(done, Err(SaveError::Card(_))), "{done:?}");
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"CARD3".to_vec())
    );
}

#[test]
fn only_game_boy_saves_are_synced() {
    let d = card_with(&[
        ("GBAV", "Movie.gba", Some(b"X")),
        ("GBA", "Emerald (USA).gba", Some(b"E")),
    ]);
    let api = romm();
    api.state().shelves.push(Shelf {
        id: 9,
        platform: Platform::Gbav,
        ..Default::default()
    });
    api.state()
        .games
        .push(game(40, Platform::Gbav, "Movie.gba"));
    sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    let asked = &api.state().asked[0];
    assert_eq!(asked["rom_ids"], serde_json::json!([3]));
    assert_eq!(asked["saves"].as_array().unwrap().len(), 1);
}

#[test]
fn ops_for_games_not_on_the_card_are_ignored() {
    let d = card_with(&[("GB", "Tennis (World).gb", Some(b"SRAM"))]);
    let api = romm()
        .answer(Some(5), vec![op(SyncAction::Download, 2, Some(8))])
        .content(8, b"TETRIS");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.fetched, synced.failed), (0, 0, 0));
    assert_eq!(sav(d.path(), Platform::Gb, "Tetris (World) (Rev 1)"), None);
}

#[test]
fn an_offline_romm_changes_nothing() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"E"))]);
    let api = romm();
    api.state().answer = Some(Err(ApiError::Offline));
    assert_eq!(
        sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false),
        Err(ApiError::Offline)
    );
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"E".to_vec())
    );
}

#[test]
fn a_library_is_read_a_page_at_a_time() {
    let api = romm();
    {
        let mut s = api.state();
        s.games.clear();
        for i in 0..(PAGE as u64 + 3) {
            s.games
                .push(game(100 + i, Platform::Gba, &format!("Game {i}.gba")));
        }
    }
    let lib: Library = library(&api).unwrap();
    assert_eq!(lib[&Platform::Gba].len(), PAGE + 3);
    assert_eq!(api.state().pages, vec![(1, 0), (3, 0), (3, PAGE)]);
}

fn cart(platform: Platform, file: &str) -> Cart {
    let stem = file.rsplit_once('.').unwrap().0;
    Cart {
        platform,
        stem: stem.into(),
        rom: Path::new("/card/Games")
            .join(platform.dir_name())
            .join(file),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        sealed: false,
        tags: Vec::new(),
    }
}

#[test]
fn a_cart_is_matched_by_system_then_file_or_bare_name() {
    let mut lib: Library = Library::new();
    lib.insert(
        Platform::Gba,
        vec![
            game(1, Platform::Gba, "Emerald (USA).zip"),
            game(2, Platform::Gba, "Ruby (USA).gba"),
        ],
    );
    lib.insert(Platform::Gb, vec![game(3, Platform::Gb, "Ruby (USA).gb")]);
    let id = |c: &Cart| game_of(&lib, c).map(|g| g.id);
    assert_eq!(id(&cart(Platform::Gba, "Emerald (USA).gba")), Some(1));
    assert_eq!(id(&cart(Platform::Gba, "Ruby (USA).gba")), Some(2));
    assert_eq!(id(&cart(Platform::Gb, "Ruby (USA).gb")), Some(3));
    assert_eq!(id(&cart(Platform::Gbc, "Ruby (USA).gbc")), None);
}

#[test]
fn a_second_backup_in_the_same_second_keeps_the_first() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"ONE"))]);
    let stamp = "2026-12-12_10-00-00";
    let first = backup(d.path(), Platform::Gba, "Emerald (USA)", stamp)
        .unwrap()
        .unwrap();
    std::fs::write(d.path().join("Saves/GBA/Emerald (USA).sav"), b"TWO").unwrap();
    let second = backup(d.path(), Platform::Gba, "Emerald (USA)", stamp)
        .unwrap()
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(std::fs::read(first).unwrap(), b"ONE");
    assert_eq!(std::fs::read(second).unwrap(), b"TWO");
}

#[test]
fn romms_times_are_read_with_their_offsets() {
    assert_eq!(parse_rfc3339("1970-01-02T00:00:00Z"), Some(86_400));
    assert_eq!(
        parse_rfc3339("1970-01-02T01:00:00.123456+01:00"),
        Some(86_400)
    );
    assert_eq!(parse_rfc3339("1970-01-01T23:00:00-01:00"), Some(86_400));
    assert_eq!(parse_rfc3339("soon"), None);
    assert_eq!(rfc3339(86_400 + 3661), "1970-01-02T01:01:01Z");
}

#[test]
fn a_sync_told_to_stop_touches_no_more_saves() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    synced_before(d.path(), 3, b"OLD");
    let api = romm()
        .answer(Some(5), vec![op(SyncAction::Download, 3, Some(7))])
        .content(7, b"NEWER");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| true).unwrap();
    assert_eq!((synced.fetched, synced.failed), (0, 0));
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"OLD".to_vec())
    );
    assert_eq!(api.state().completed, vec![(5, 0, 0)]);
}

/// The card's save of a game RomM would replace, never matched with RomM's on this console.
fn emerald_from_romm() -> (tempfile::TempDir, Fake) {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    let mut theirs = op(SyncAction::Download, 3, Some(7));
    theirs.server_updated_at = Some("2026-01-02T03:04:05Z".into());
    let api = romm().answer(Some(5), vec![theirs]).content(7, b"NEWER");
    (d, api)
}

fn left_alone(d: &Path, api: &Fake) {
    assert_eq!(
        sav(d, Platform::Gba, "Emerald (USA)"),
        Some(b"OLD".to_vec())
    );
    assert!(backups(d, "GBA").is_empty());
    assert!(api.state().downloaded.is_empty());
}

#[test]
fn a_save_from_romm_over_one_never_synced_here_is_a_conflict() {
    let (d, api) = emerald_from_romm();
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.fetched, synced.failed), (0, 0, 0));
    assert_eq!(synced.conflicts.len(), 1);
    let c = &synced.conflicts[0];
    assert_eq!(
        (c.rom_id, c.save_id, c.stem.as_str()),
        (3, 7, "Emerald (USA)")
    );
    assert_eq!(c.server_at, parse_rfc3339("2026-01-02T03:04:05Z"));
    left_alone(d.path(), &api);
    assert_eq!(api.state().completed, vec![(5, 0, 0)]);
}

#[test]
fn a_save_played_since_it_last_matched_romms_is_a_conflict() {
    let (d, api) = emerald_from_romm();
    synced_before(d.path(), 3, b"EARLIER");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!(synced.conflicts.len(), 1);
    left_alone(d.path(), &api);
}

#[test]
fn a_match_on_another_server_does_not_count_here() {
    let (d, api) = emerald_from_romm();
    let mut ledger = Ledger::load(d.path());
    ledger.set("other.local", 3, &md5_hex(b"OLD"));
    ledger.store(d.path());
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!(synced.conflicts.len(), 1);
    left_alone(d.path(), &api);
}

#[test]
fn a_card_already_holding_romms_save_is_only_reported() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    let mut theirs = op(SyncAction::Download, 3, Some(7));
    theirs.server_content_hash = Some(md5_hex(b"OLD"));
    let api = romm().answer(None, vec![theirs]).content(7, b"OLD");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.fetched, synced.failed), (0, 0));
    assert!(synced.conflicts.is_empty());
    assert!(backups(d.path(), "GBA").is_empty());
    assert_eq!(api.state().downloaded, vec![(7, md5_hex(b"OLD"))]);
    assert!(Ledger::load(d.path()).matches(&paired().server, 3, &md5_hex(b"OLD")));
}

#[test]
fn a_save_sent_to_romm_may_be_replaced_by_its_next_one() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"OLD"))]);
    let api = romm().answer(Some(5), vec![op(SyncAction::Upload, 3, None)]);
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!(synced.sent, 1);
    assert!(d.path().join("Saves").join(LEDGER).is_file());

    let api = romm()
        .answer(Some(6), vec![op(SyncAction::Download, 3, Some(7))])
        .content(7, b"NEWER");
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.fetched, synced.conflicts.len()), (1, 0));
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"NEWER".to_vec())
    );
    assert!(Ledger::load(d.path()).matches(&paired().server, 3, &md5_hex(b"NEWER")));
}

#[test]
fn a_settled_conflict_counts_as_matched() {
    for (choice, now) in [
        (Choice::KeepLocal, b"CARD3".as_slice()),
        (Choice::TakeRomm, b"ROMM3".as_slice()),
    ] {
        let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
        let api = romm().content(9, b"ROMM3");
        resolve(
            &api,
            &paired(),
            d.path(),
            Core::Gambatte,
            &emerald_conflict(),
            choice,
        )
        .unwrap();
        assert!(
            Ledger::load(d.path()).matches(&paired().server, 3, &md5_hex(now)),
            "{choice:?}"
        );
    }
}

#[test]
fn a_ledger_keeps_one_hash_a_game_and_skips_what_it_cannot_read() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Saves")).unwrap();
    std::fs::write(
        d.path().join("Saves").join(LEDGER),
        "romm.local\t3\taaa\nbroken line\nromm.local\tx\tbbb\n",
    )
    .unwrap();
    let mut ledger = Ledger::load(d.path());
    assert!(ledger.matches("romm.local", 3, "aaa"));
    ledger.set("romm.local", 3, "ccc");
    ledger.set("bad\tserver", 4, "ddd");
    ledger.store(d.path());
    let again = Ledger::load(d.path());
    assert!(!again.matches("romm.local", 3, "aaa"));
    assert!(again.matches("romm.local", 3, "ccc"));
    assert!(!again.matches("bad\tserver", 4, "ddd"));
    assert_eq!(
        std::fs::read_to_string(d.path().join("Saves").join(LEDGER)).unwrap(),
        "romm.local\t3\tccc\n"
    );
}

mod worker {
    use super::*;
    use slot::romm::jobs::{spawn, Runner};
    use slot::romm::{Api, RommEvent, RommJob, RommJobs};

    fn queue(root: &Path, api: Fake) -> Box<dyn RommJobs> {
        let runner = Runner::new(
            root.to_path_buf(),
            Box::new(|_: &RommConf| -> Box<dyn Api> { panic!("no claims here") }),
            |_, _| false,
        )
        .with_saves(Arc::new(move |_| Box::new(api.clone())));
        spawn(runner)
    }

    fn events_until(
        jobs: &mut Box<dyn RommJobs>,
        done: impl Fn(&RommEvent) -> bool,
    ) -> Vec<RommEvent> {
        let mut seen = Vec::new();
        for _ in 0..500 {
            while let Some(e) = jobs.take() {
                let last = done(&e);
                seen.push(e);
                if last {
                    return seen;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("never finished: {seen:?}");
    }

    #[test]
    fn a_sync_runs_in_the_background_and_says_how_it_went() {
        let d = card_with(&[("GB", "Tennis (World).gb", Some(b"SRAM"))]);
        let api = romm().answer(Some(5), vec![op(SyncAction::Upload, 1, None)]);
        let mut jobs = queue(d.path(), api.clone());
        jobs.ask(RommJob::Sync {
            conf: paired(),
            gb_core: Core::Gambatte,
        });
        let seen = events_until(&mut jobs, |e| matches!(e, RommEvent::Synced(_)));
        assert_eq!(seen[0], RommEvent::SyncStarted);
        assert!(matches!(seen.last(), Some(RommEvent::Synced(s)) if s.sent == 1));
        assert_eq!(api.state().uploads.len(), 1);
    }

    #[test]
    fn a_settled_conflict_says_so() {
        let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
        let api = romm().content(9, b"ROMM3");
        let mut jobs = queue(d.path(), api);
        jobs.ask(RommJob::Resolve {
            conf: paired(),
            gb_core: Core::Gambatte,
            conflict: emerald_conflict(),
            choice: Choice::TakeRomm,
        });
        let seen = events_until(&mut jobs, |e| matches!(e, RommEvent::Resolved { .. }));
        assert!(matches!(
            seen.last(),
            Some(RommEvent::Resolved { done: true, .. })
        ));
        assert_eq!(
            sav(d.path(), Platform::Gba, "Emerald (USA)"),
            Some(b"ROMM3".to_vec())
        );
    }
}

/// RomM asking for the card's save but then refusing it, because its slot moved on since this
/// device last synced, is a conflict for the player rather than a failure.
#[test]
fn an_upload_romm_refuses_as_out_of_date_becomes_a_conflict() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    let api = romm().answer(Some(5), vec![op(SyncAction::Upload, 3, None)]);
    {
        let mut s = api.state();
        s.refused.push((3, ApiError::Client(409)));
        s.slots.push((
            3,
            SlotSave {
                id: 8,
                updated_at: Some("2026-01-01T00:00:00Z".into()),
            },
        ));
        s.slots.push((
            3,
            SlotSave {
                id: 9,
                updated_at: Some("2026-01-02T03:04:05+00:00".into()),
            },
        ));
    }
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.fetched, synced.failed), (0, 0, 0));
    assert_eq!(synced.conflicts.len(), 1);
    let c = &synced.conflicts[0];
    assert_eq!(
        (c.rom_id, c.save_id, c.stem.as_str()),
        (3, 9, "Emerald (USA)")
    );
    assert_eq!(c.server_at, parse_rfc3339("2026-01-02T03:04:05Z"));
    assert_eq!(
        sav(d.path(), Platform::Gba, "Emerald (USA)"),
        Some(b"CARD3".to_vec())
    );
    let state = api.state();
    assert_eq!(state.slot_asks, vec![(3, "autosave".to_string())]);
    assert!(state.downloaded.is_empty());
    assert_eq!(state.completed, vec![(5, 0, 0)]);
}

#[test]
fn a_refused_upload_takes_the_save_romm_named() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    let mut theirs = op(SyncAction::Upload, 3, Some(7));
    theirs.server_updated_at = Some("2026-01-02T03:04:05Z".into());
    let api = romm().answer(None, vec![theirs]);
    api.state().refused.push((3, ApiError::Client(409)));
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!(synced.conflicts.len(), 1);
    assert_eq!(synced.conflicts[0].save_id, 7);
    assert_eq!(
        synced.conflicts[0].server_at,
        parse_rfc3339("2026-01-02T03:04:05Z")
    );
    assert!(api.state().slot_asks.is_empty());
}

#[test]
fn a_refused_upload_with_an_empty_slot_fails() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    let api = romm().answer(Some(5), vec![op(SyncAction::Upload, 3, None)]);
    api.state().refused.push((3, ApiError::Client(409)));
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.failed), (0, 1));
    assert!(synced.conflicts.is_empty());
    assert_eq!(api.state().completed, vec![(5, 0, 1)]);
}

#[test]
fn other_refusals_of_an_upload_still_fail() {
    let d = card_with(&[("GBA", "Emerald (USA).gba", Some(b"CARD3"))]);
    let api = romm().answer(None, vec![op(SyncAction::Upload, 3, Some(7))]);
    api.state().refused.push((3, ApiError::Client(400)));
    let synced = sync_saves(&api, &paired(), d.path(), Core::Gambatte, &|| false).unwrap();
    assert_eq!((synced.sent, synced.failed), (0, 1));
    assert!(synced.conflicts.is_empty());
}
