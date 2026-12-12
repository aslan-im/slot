mod common;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, KeyboardFor, Phase};
use slot::romm::{
    ApiError, Choice, Conflict, PairFail, Protocol, RommConf, RommEvent, RommJob, RommJobs, Synced,
};
use slot_input::{Action, Btn, Millis};
use slot_store::{write_slot_state, Platform, SlotState};
use slot_ui::QuickRow;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

fn booted() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    common::connect(&mut a);
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "the bar never reached {row:?}");
}

fn pair(a: &mut App) {
    a.romm.server = "romm.local".into();
    a.romm.device_id = Some("d1".into());
    a.romm.token = Some("t1".into());
}

fn shown(a: &App, page: &[QuickRow]) -> Vec<QuickRow> {
    page[0].shown(&a.hidden_rows())
}

#[test]
fn romm_row_reads_setup_until_paired() {
    let (_d, a) = booted();
    assert_eq!(a.romm_texts()[0], "SETUP");
}

#[test]
fn romm_row_reads_offline_when_paired_and_not_yet_heard_from() {
    let (_d, mut a) = booted();
    pair(&mut a);
    assert_eq!(a.romm_texts()[0], "OFFLINE");
    assert_eq!(a.romm_texts()[1], "romm.local");
}

#[test]
fn tools_lists_romm_after_gamebit() {
    assert_eq!(
        QuickRow::NETWORK.map(QuickRow::label),
        [
            "Gamebit",
            "RomM",
            "Fetch Missing Art",
            #[cfg(feature = "nds")]
            "Fetch Box Art",
        ]
    );
    let (_d, mut a) = booted();
    open_at(&mut a, QuickRow::Romm);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::RommProtocol));
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Romm));
}

#[test]
fn setup_rows_in_order() {
    let (_d, a) = booted();
    assert_eq!(
        shown(&a, &QuickRow::ROMM)
            .into_iter()
            .map(QuickRow::label)
            .collect::<Vec<_>>(),
        ["Protocol", "Server", "Port", "Accept Self-Signed", "Pair"]
    );
}

#[test]
fn http_hides_accept_self_signed() {
    let (_d, mut a) = booted();
    open_at(&mut a, QuickRow::RommProtocol);
    press(&mut a, Btn::A);
    assert_eq!(a.romm.protocol, Protocol::Http);
    assert!(!shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommSelfSigned));
    press(&mut a, Btn::Right);
    assert_eq!(a.romm.protocol, Protocol::Https);
    assert!(shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommSelfSigned));
}

#[test]
fn server_keyboard_saves_to_conf() {
    let (d, mut a) = booted();
    open_at(&mut a, QuickRow::RommServer);
    press(&mut a, Btn::A);
    assert_eq!(a.keyboard_for(), Some(&KeyboardFor::RommServer));
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!(a.romm.server, "q");
    let saved = RommConf::load(d.path());
    assert_eq!(saved.server, "q");
    assert!(!saved.client_id.is_empty());
}

#[test]
fn port_rejects_above_65535() {
    let (d, mut a) = booted();
    open_at(&mut a, QuickRow::RommPort);
    press(&mut a, Btn::A);
    assert_eq!(a.keyboard_for(), Some(&KeyboardFor::RommPort));
    for _ in 0..5 {
        press(&mut a, Btn::A);
    }
    assert_eq!(a.keyboard().map(|k| k.text()), Some("77777".to_string()));
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_some());
    assert_eq!(
        a.update_text(),
        Some(("Invalid Port".to_string(), String::new()))
    );
    assert_eq!(a.romm.port, None);
    assert_eq!(RommConf::load(d.path()).port, None);
}

#[test]
fn blank_port_is_none() {
    let (d, mut a) = booted();
    a.romm.port = Some(80);
    open_at(&mut a, QuickRow::RommPort);
    press(&mut a, Btn::A);
    assert_eq!(a.keyboard().map(|k| k.text()), Some("80".to_string()));
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!(a.romm.port, None);
    assert_eq!(RommConf::load(d.path()).port, None);
}

#[test]
fn port_keeps_a_valid_number() {
    let (d, mut a) = booted();
    open_at(&mut a, QuickRow::RommPort);
    press(&mut a, Btn::A);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert_eq!(a.romm.port, Some(7));
    assert_eq!(RommConf::load(d.path()).port, Some(7));
}

#[test]
fn pair_refuses_an_empty_server() {
    let (_d, mut a) = booted();
    open_at(&mut a, QuickRow::RommPair);
    press(&mut a, Btn::A);
    let (title, _) = a.update_text().expect("a message");
    assert_eq!(title, "Enter a server first");
}

#[test]
fn pair_saves_the_conf_with_a_client_id() {
    let (d, mut a) = booted();
    a.romm.server = "romm.local".into();
    open_at(&mut a, QuickRow::RommPair);
    press(&mut a, Btn::A);
    assert!(!RommConf::load(d.path()).client_id.is_empty());
    assert!(!a.romm.client_id.is_empty());
}

#[test]
fn paired_page_shows_status_server_disconnect() {
    let (_d, mut a) = booted();
    pair(&mut a);
    open_at(&mut a, QuickRow::Romm);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::RommStatus));
    assert_eq!(
        shown(&a, &QuickRow::ROMM),
        [
            QuickRow::RommStatus,
            QuickRow::RommPairedServer,
            QuickRow::RommLibrary,
            QuickRow::RommSaveSync,
            QuickRow::RommDisconnect,
        ]
    );
}

#[derive(Clone, Default)]
struct Script {
    asked: Arc<Mutex<Vec<RommJob>>>,
    events: Arc<Mutex<Vec<RommEvent>>>,
}

impl RommJobs for Script {
    fn ask(&mut self, job: RommJob) {
        self.asked.lock().unwrap().push(job);
    }

    fn take(&mut self) -> Option<RommEvent> {
        let mut events = self.events.lock().unwrap();
        match events.is_empty() {
            true => None,
            false => Some(events.remove(0)),
        }
    }
}

fn pairing(a: &mut App) -> Script {
    let script = Script::default();
    a.set_romm_jobs(Box::new(script.clone()));
    a.romm.server = "romm.example.com".into();
    open_at(a, QuickRow::RommPair);
    press(a, Btn::A);
    script
}

fn pump(a: &mut App) {
    let now = a.now();
    a.tick_ms(now + 1);
}

fn texts(a: &App) -> Vec<String> {
    a.pair_view()
        .unwrap()
        .lines
        .into_iter()
        .map(|(_, t)| t)
        .collect()
}

#[test]
fn pair_screen_shows_code_and_b_cancels() {
    let (_d, mut a) = booted();
    let script = pairing(&mut a);
    assert!(matches!(a.phase(), Phase::RommPair));
    assert!(matches!(
        script.asked.lock().unwrap().as_slice(),
        [RommJob::Pair(conf)] if conf.server == "romm.example.com" && !conf.client_id.is_empty()
    ));
    script.events.lock().unwrap().push(RommEvent::PairShow {
        url: "https://romm.example.com/pair/device?user_code=K7M2QX9P".into(),
        code: "K7M2QX9P".into(),
    });
    pump(&mut a);
    let view = a.pair_view().unwrap();
    assert_eq!(
        view.url.as_deref(),
        Some("https://romm.example.com/pair/device?user_code=K7M2QX9P")
    );
    assert_eq!(
        texts(&a),
        ["Scan with", "Your phone", "Or enter", "K7M2QX9P", "Waiting"]
    );
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::RommPair));
    assert_eq!(
        script.asked.lock().unwrap().last(),
        Some(&RommJob::CancelPair)
    );
}

#[test]
fn expired_offers_retry() {
    let (_d, mut a) = booted();
    let script = pairing(&mut a);
    script
        .events
        .lock()
        .unwrap()
        .push(RommEvent::PairFailed(PairFail::Expired));
    pump(&mut a);
    assert_eq!(texts(&a), ["Pairing", "expired"]);
    assert!(a.pair_view().unwrap().url.is_none());
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::RommPair));
    assert_eq!(texts(&a), ["Connecting"]);
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert!(matches!(asked[1], RommJob::Pair(_)));
}

#[test]
fn too_old_offers_no_retry() {
    let (_d, mut a) = booted();
    let script = pairing(&mut a);
    script
        .events
        .lock()
        .unwrap()
        .push(RommEvent::PairFailed(PairFail::TooOld));
    pump(&mut a);
    press(&mut a, Btn::A);
    assert_eq!(script.asked.lock().unwrap().len(), 1);
    assert!(matches!(a.phase(), Phase::RommPair));
}

#[test]
fn paired_writes_token_to_conf() {
    let (d, mut a) = booted();
    let script = pairing(&mut a);
    script.events.lock().unwrap().push(RommEvent::Paired {
        token: "rmm_secret".into(),
        device_id: "dev-9".into(),
    });
    pump(&mut a);
    let saved = RommConf::load(d.path());
    assert_eq!(saved.token.as_deref(), Some("rmm_secret"));
    assert_eq!(saved.device_id.as_deref(), Some("dev-9"));
    assert!(a.romm.paired());
    assert!(matches!(a.phase(), Phase::QuickMenu { .. }));
    assert_eq!(a.quick_menu(), Some(QuickRow::RommStatus));
}

#[test]
fn paired_after_leaving_the_screen_is_still_stored() {
    let (d, mut a) = booted();
    let script = pairing(&mut a);
    press(&mut a, Btn::B);
    assert!(!matches!(a.phase(), Phase::RommPair));
    script.events.lock().unwrap().push(RommEvent::Paired {
        token: "late".into(),
        device_id: "dev-7".into(),
    });
    pump(&mut a);
    let saved = RommConf::load(d.path());
    assert_eq!(saved.token.as_deref(), Some("late"));
    assert_eq!(saved.device_id.as_deref(), Some("dev-7"));
    assert!(a.romm.paired());
    assert!(!matches!(a.phase(), Phase::RommPair));
}

fn scripted(a: &mut App) -> Script {
    let script = Script::default();
    a.set_romm_jobs(Box::new(script.clone()));
    script
}

fn claims(script: &Script) -> usize {
    let asked = script.asked.lock().unwrap();
    asked.iter().filter(|j| **j == RommJob::Claim).count()
}

fn advance(a: &mut App, ms: u64) {
    let now = a.now();
    a.tick_ms(now + ms as Millis);
}

fn paired_on_the_shelf() -> (TempDir, App, Script) {
    let (d, mut a) = booted();
    pair(&mut a);
    a.romm.save(d.path()).unwrap();
    let script = scripted(&mut a);
    (d, a, script)
}

#[test]
fn start_goes_out_at_boot_when_paired() {
    let (_d, _a, script) = paired_on_the_shelf();
    assert!(matches!(
        script.asked.lock().unwrap().as_slice(),
        [RommJob::Start(conf)] if conf.device_id.as_deref() == Some("d1")
    ));
}

#[test]
fn no_start_at_boot_when_not_paired() {
    let (_d, mut a) = booted();
    let script = scripted(&mut a);
    assert!(script.asked.lock().unwrap().is_empty());
}

#[test]
fn start_goes_out_right_after_paired() {
    let (_d, mut a) = booted();
    let script = pairing(&mut a);
    script.events.lock().unwrap().push(RommEvent::Paired {
        token: "t".into(),
        device_id: "d".into(),
    });
    pump(&mut a);
    assert!(script
        .asked
        .lock()
        .unwrap()
        .iter()
        .any(|j| matches!(j, RommJob::Start(c) if c.token.as_deref() == Some("t"))));
}

#[test]
fn polls_every_thirty_seconds_on_the_shelf() {
    let (_d, mut a, script) = paired_on_the_shelf();
    advance(&mut a, 1);
    assert_eq!(claims(&script), 1);
    advance(&mut a, 29_000);
    assert_eq!(claims(&script), 1);
    advance(&mut a, 1_000);
    assert_eq!(claims(&script), 2);
    advance(&mut a, 29_000);
    assert_eq!(claims(&script), 2);
    advance(&mut a, 1_000);
    assert_eq!(claims(&script), 3);
}

#[test]
fn does_not_poll_in_a_game() {
    let (_d, mut a, script) = paired_on_the_shelf();
    a.apply(Action::Insert);
    assert!(a.seated_cart().is_some());
    advance(&mut a, 60_000);
    assert_eq!(claims(&script), 0);
}

#[test]
fn insert_stops_the_download() {
    let (_d, mut a, script) = paired_on_the_shelf();
    a.apply(Action::Insert);
    assert_eq!(script.asked.lock().unwrap().last(), Some(&RommJob::Stop));
}

#[test]
fn doze_stops_the_download_and_the_polls() {
    let (_d, mut a, script) = paired_on_the_shelf();
    a.apply(Action::LidClose);
    assert_eq!(script.asked.lock().unwrap().last(), Some(&RommJob::Stop));
    advance(&mut a, 1);
    assert_eq!(claims(&script), 0);
}

#[test]
fn losing_wifi_stops_and_its_return_claims_once_at_once() {
    let (_d, mut a, script) = paired_on_the_shelf();
    advance(&mut a, 1);
    assert_eq!(claims(&script), 1);
    a.set_wifi(slot::wifi::Wifi::inline(Box::new(slot::wifi::Fake::demo())));
    advance(&mut a, 1);
    assert!(!a.wifi_up());
    assert_eq!(script.asked.lock().unwrap().last(), Some(&RommJob::Stop));
    let asked = script.asked.lock().unwrap().len();
    advance(&mut a, 60_000);
    assert_eq!(script.asked.lock().unwrap().len(), asked);
    common::connect(&mut a);
    assert!(a.wifi_up());
    assert_eq!(claims(&script), 2);
    advance(&mut a, 1);
    assert_eq!(claims(&script), 2);
}

#[test]
fn waking_reopens_with_a_claim_at_once() {
    let (_d, mut a, script) = paired_on_the_shelf();
    advance(&mut a, 1);
    assert_eq!(claims(&script), 1);
    a.apply(Action::LidClose);
    advance(&mut a, 1);
    assert_eq!(claims(&script), 1);
    a.apply(Action::LidOpen);
    common::connect(&mut a);
    assert!(a.wifi_up());
    assert_eq!(claims(&script), 2);
}

#[test]
fn losing_wifi_closes_the_keyboard_under_the_notice() {
    let (_d, mut a) = booted();
    open_at(&mut a, QuickRow::RommPort);
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_some());
    a.set_wifi(slot::wifi::Wifi::inline(Box::new(slot::wifi::Fake::demo())));
    advance(&mut a, 1);
    assert!(a.keyboard().is_none());
    assert!(a.update_text().is_some());
}

#[test]
fn a_gift_arriving_in_a_game_waits_for_the_shelf_to_write() {
    let (d, mut a, script) = paired_on_the_shelf();
    a.apply(Action::Insert);
    std::fs::write(d.path().join("Games/GBA/Sent.gba"), vec![0u8; 0x100]).unwrap();
    script.events.lock().unwrap().push(RommEvent::Installed {
        carts: slot_store::scan(d.path()).unwrap(),
        platform: Platform::Gba,
        stem: "Sent".into(),
    });
    pump(&mut a);
    assert!(!d.path().join(slot::romm::GIFTS).exists());
    a.apply(Action::Eject);
    for _ in 0..600 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(slot::romm::Gifts::load(d.path()).holds(Platform::Gba, "Sent"));
}

#[test]
fn does_not_poll_when_not_paired() {
    let (_d, mut a) = booted();
    let script = scripted(&mut a);
    advance(&mut a, 60_000);
    assert_eq!(claims(&script), 0);
}

#[test]
fn does_not_poll_when_wifi_is_down() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    pair(&mut a);
    let script = scripted(&mut a);
    assert!(!a.wifi_up());
    advance(&mut a, 60_000);
    assert_eq!(claims(&script), 0);
}

#[test]
fn installed_adopts_the_rescan() {
    let (d, mut a, script) = paired_on_the_shelf();
    a.take_rescanned();
    std::fs::write(d.path().join("Games/GBA/Sent.gba"), vec![0u8; 0x100]).unwrap();
    script.events.lock().unwrap().push(RommEvent::Installed {
        carts: slot_store::scan(d.path()).unwrap(),
        platform: Platform::Gba,
        stem: "Sent".into(),
    });
    pump(&mut a);
    assert!(a.carts().any(|c| c.stem == "Sent"));
    assert!(a.take_rescanned());
}

#[test]
fn installed_during_a_game_waits_for_the_shelf() {
    let (d, mut a, script) = paired_on_the_shelf();
    a.apply(Action::Insert);
    a.take_rescanned();
    std::fs::write(d.path().join("Games/GBA/Sent.gba"), vec![0u8; 0x100]).unwrap();
    script.events.lock().unwrap().push(RommEvent::Installed {
        carts: slot_store::scan(d.path()).unwrap(),
        platform: Platform::Gba,
        stem: "Sent".into(),
    });
    pump(&mut a);
    assert!(!a.carts().any(|c| c.stem == "Sent"));
    assert!(!a.take_rescanned());
    a.apply(Action::Eject);
    for _ in 0..600 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(a.carts().any(|c| c.stem == "Sent"));
    assert!(a.take_rescanned());
}

#[test]
fn disconnect_asks_the_worker_and_keeps_the_pairing_until_it_answers() {
    let (d, mut a, script) = paired_on_the_shelf();
    open_at(&mut a, QuickRow::RommDisconnect);
    press(&mut a, Btn::A);
    assert!(matches!(
        script.asked.lock().unwrap().last(),
        Some(RommJob::Disconnect(conf)) if conf.device_id.as_deref() == Some("d1")
    ));
    assert!(a.romm.paired());
    script.events.lock().unwrap().push(RommEvent::Unpaired);
    pump(&mut a);
    assert!(!a.romm.paired());
    assert!(!RommConf::load(d.path()).paired());
    assert_eq!(a.quick_menu(), Some(QuickRow::RommProtocol));
}

#[test]
fn unpaired_on_the_shelf_stays_on_the_shelf() {
    let (d, mut a, script) = paired_on_the_shelf();
    script.events.lock().unwrap().push(RommEvent::Unpaired);
    pump(&mut a);
    assert!(!RommConf::load(d.path()).paired());
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn romm_row_follows_whether_the_server_answers() {
    let (_d, mut a, script) = paired_on_the_shelf();
    assert_eq!(a.romm_texts()[0], "OFFLINE");
    script.events.lock().unwrap().push(RommEvent::Online(true));
    pump(&mut a);
    assert_eq!(a.romm_texts()[0], "ONLINE");
    script.events.lock().unwrap().push(RommEvent::Online(false));
    pump(&mut a);
    assert_eq!(a.romm_texts()[0], "OFFLINE");
}

#[test]
fn romm_row_reads_setup_again_after_unpairing() {
    let (_d, mut a, script) = paired_on_the_shelf();
    script.events.lock().unwrap().push(RommEvent::Online(true));
    pump(&mut a);
    script.events.lock().unwrap().push(RommEvent::Unpaired);
    pump(&mut a);
    assert_eq!(a.romm_texts()[0], "SETUP");
}

#[test]
fn a_note_shows_in_status_until_cleared() {
    let (_d, mut a, script) = paired_on_the_shelf();
    assert_eq!(a.romm_texts()[3], "Paired");
    script
        .events
        .lock()
        .unwrap()
        .push(RommEvent::Note("Off".into()));
    pump(&mut a);
    assert_eq!(a.romm_texts()[3], "Off");
    script.events.lock().unwrap().push(RommEvent::NoteCleared);
    pump(&mut a);
    assert_eq!(a.romm_texts()[3], "Paired");
}

fn paired_on_card(root: &std::path::Path) {
    RommConf {
        server: "romm.local".into(),
        device_id: Some("d1".into()),
        token: Some("t1".into()),
        ..RommConf::default()
    }
    .save(root)
    .unwrap();
}

#[test]
fn a_lone_cart_ejects_once_paired_so_romm_can_send_another() {
    let d = tmp_root_with_carts(&["Emerald"]);
    paired_on_card(d.path());
    let mut a = common::app_playing_in(d.path(), "Emerald");
    assert!(!a.single_cart());
    a.apply(Action::Eject);
    assert!(
        matches!(a.phase(), Phase::Ejecting { .. }),
        "{:?}",
        a.phase()
    );
}

#[test]
fn a_lone_cart_boots_to_the_shelf_once_paired() {
    let d = tmp_root_with_carts(&["Emerald"]);
    paired_on_card(d.path());
    let a = common::boot(d.path());
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
}

#[test]
fn a_lone_cart_still_locks_in_without_romm() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    assert!(a.single_cart());
    a.apply(Action::Eject);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

fn syncing_on_the_shelf() -> (TempDir, App, Script) {
    let (d, mut a) = booted();
    pair(&mut a);
    a.romm.saves = true;
    a.romm.save(d.path()).unwrap();
    let script = scripted(&mut a);
    (d, a, script)
}

fn syncs(script: &Script) -> usize {
    let asked = script.asked.lock().unwrap();
    asked
        .iter()
        .filter(|j| matches!(j, RommJob::Sync { .. }))
        .count()
}

fn conflict(stem: &str) -> Conflict {
    Conflict {
        rom_id: 3,
        save_id: 9,
        platform: Platform::Gba,
        stem: stem.into(),
        local_at: 1_765_533_600,
        server_at: None,
    }
}

fn synced_with(a: &mut App, script: &Script, conflicts: Vec<Conflict>) {
    script
        .events
        .lock()
        .unwrap()
        .push(RommEvent::Synced(Synced {
            sent: 0,
            fetched: 0,
            failed: 0,
            conflicts,
        }));
    pump(a);
}

#[test]
fn save_sync_is_off_until_turned_on_and_is_kept_on_the_card() {
    let (d, mut a) = booted();
    pair(&mut a);
    a.romm.save(d.path()).unwrap();
    assert!(!shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommSyncNow));
    open_at(&mut a, QuickRow::RommSaveSync);
    press(&mut a, Btn::A);
    assert!(a.romm.saves);
    assert!(RommConf::load(d.path()).saves);
    assert!(shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommSyncNow));
}

#[test]
fn no_sync_while_save_sync_is_off() {
    let (_d, mut a, script) = paired_on_the_shelf();
    advance(&mut a, 60_000);
    assert_eq!(syncs(&script), 0);
}

#[test]
fn a_sync_goes_out_at_start_and_once_only() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    assert_eq!(syncs(&script), 1);
    assert!(script.asked.lock().unwrap().iter().any(
        |j| matches!(j, RommJob::Sync { conf, .. } if conf.device_id.as_deref() == Some("d1"))
    ));
    advance(&mut a, 60_000);
    assert_eq!(syncs(&script), 1);
}

#[test]
fn no_sync_in_a_game_and_one_after_it() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    a.apply(Action::Insert);
    advance(&mut a, 60_000);
    assert_eq!(syncs(&script), 0);
    a.apply(Action::Eject);
    for _ in 0..600 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(syncs(&script), 1);
}

#[test]
fn a_sync_waits_for_the_one_running_then_sync_now_asks_again() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    assert_eq!(syncs(&script), 1);
    open_at(&mut a, QuickRow::RommSyncNow);
    press(&mut a, Btn::A);
    assert_eq!(syncs(&script), 1, "the first is still running");
    synced_with(&mut a, &script, vec![]);
    assert_eq!(syncs(&script), 2);
}

#[test]
fn a_sync_reads_how_it_went() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    script.events.lock().unwrap().push(RommEvent::SyncStarted);
    pump(&mut a);
    assert_eq!(a.romm_texts()[4], "Syncing");
    synced_with(&mut a, &script, vec![]);
    assert_eq!(a.romm_texts()[4], "Synced");
    script
        .events
        .lock()
        .unwrap()
        .push(RommEvent::SyncFailed(ApiError::Offline));
    pump(&mut a);
    assert_eq!(a.romm_texts()[4], "Offline");
    script
        .events
        .lock()
        .unwrap()
        .push(RommEvent::SyncFailed(ApiError::Client(403)));
    pump(&mut a);
    assert_eq!(a.romm_texts()[4], "Pair Again");
}

#[test]
fn a_conflict_waits_for_the_player_and_keeping_the_card_save_sends_it() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    assert!(!shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommConflicts));
    synced_with(&mut a, &script, vec![conflict("Emerald")]);
    let texts = a.romm_texts();
    assert_eq!(texts[4], "1 Conflict");
    assert_eq!(texts[5], "1");
    assert_eq!(texts[6], "Emerald");
    assert_ne!(texts[7], "Unknown");
    assert_eq!(texts[8], "Unknown");
    assert!(!script
        .asked
        .lock()
        .unwrap()
        .iter()
        .any(|j| matches!(j, RommJob::Resolve { .. })));
    open_at(&mut a, QuickRow::RommConflicts);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::RommKeepLocal));
    press(&mut a, Btn::A);
    assert!(script.asked.lock().unwrap().iter().any(|j| matches!(
        j,
        RommJob::Resolve { conflict, choice: Choice::KeepLocal, .. } if conflict.stem == "Emerald"
    )));
    assert_eq!(a.quick_menu(), Some(QuickRow::RommSyncNow));
    assert!(!shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommConflicts));
}

#[test]
fn conflicts_go_one_at_a_time_and_a_skip_settles_nothing() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    synced_with(
        &mut a,
        &script,
        vec![conflict("Emerald"), conflict("Fusion")],
    );
    assert_eq!(a.romm_texts()[4], "2 Conflicts");
    open_at(&mut a, QuickRow::RommConflicts);
    press(&mut a, Btn::A);
    for _ in 0..2 {
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::RommSkip));
    press(&mut a, Btn::A);
    assert_eq!(a.romm_texts()[6], "Fusion");
    assert_eq!(a.quick_menu(), Some(QuickRow::RommSkip));
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    let asked = script.asked.lock().unwrap();
    let resolves: Vec<_> = asked
        .iter()
        .filter_map(|j| match j {
            RommJob::Resolve {
                conflict, choice, ..
            } => Some((conflict.stem.clone(), *choice)),
            _ => None,
        })
        .collect();
    assert_eq!(resolves, vec![("Fusion".to_string(), Choice::TakeRomm)]);
}

#[test]
fn a_failed_settling_brings_the_conflict_back() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    script.events.lock().unwrap().push(RommEvent::Resolved {
        conflict: conflict("Emerald"),
        done: false,
    });
    pump(&mut a);
    assert_eq!(a.romm_texts()[4], "Failed");
    assert!(shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommConflicts));
}

#[test]
fn turning_save_sync_off_drops_the_conflicts() {
    let (_d, mut a, script) = syncing_on_the_shelf();
    advance(&mut a, 1);
    synced_with(&mut a, &script, vec![conflict("Emerald")]);
    open_at(&mut a, QuickRow::RommSaveSync);
    press(&mut a, Btn::A);
    assert!(!a.romm.saves);
    assert!(!shown(&a, &QuickRow::ROMM).contains(&QuickRow::RommConflicts));
}

mod library {
    use super::*;
    use slot::romm::art::{ArtSlot, Picture};
    use slot::romm::{Card, Game, Library, Outcome, Shelf};
    use slot::romm_browse::{
        PageView, BUSY, GETTING, LOADING, MULTI_FILE, OFFLINE, ON_CARD, PAIR_AGAIN, READING, SEARCH,
    };

    fn game(id: u64, name: &str, file: &str, size: u64, multi: bool) -> Game {
        Game {
            id,
            platform: Platform::Gba,
            name: name.into(),
            fs_name: file.into(),
            fs_name_no_ext: file.rsplit_once('.').unwrap().0.into(),
            size,
            multi,
        }
    }

    /// RomM's Advance games: Emerald, which the card holds, one in many files, and Quest.
    fn library() -> Library {
        Library {
            server: "romm.local".into(),
            shelves: vec![Shelf {
                id: 3,
                platform: Platform::Gba,
                name: "Game Boy Advance".into(),
                count: 3,
            }],
            games: vec![
                game(1, "Emerald", "Emerald.gba", 16 << 20, false),
                game(2, "Pair", "Pair.gba", 4096, true),
                game(3, "Quest", "Quest.gba", 8192, false),
            ],
            at: 0,
            complete: true,
        }
    }

    fn opened() -> (TempDir, App, Script) {
        let (d, mut a) = booted();
        pair(&mut a);
        let script = scripted(&mut a);
        open_at(&mut a, QuickRow::RommLibrary);
        press(&mut a, Btn::A);
        (d, a, script)
    }

    fn told(a: &mut App, script: &Script, event: RommEvent) {
        script.events.lock().unwrap().push(event);
        pump(a);
    }

    fn lines(a: &App) -> Vec<(String, Option<String>)> {
        a.network_screen()
            .unwrap()
            .lines
            .into_iter()
            .map(|l| (l.label, l.value))
            .collect()
    }

    fn picked(a: &App) -> (String, Option<String>) {
        let screen = a.network_screen().unwrap();
        let l = &screen.lines[screen.selected];
        (l.label.clone(), l.value.clone())
    }

    fn line(label: &str, value: Option<&str>) -> (String, Option<String>) {
        (label.to_string(), value.map(str::to_string))
    }

    #[test]
    fn the_library_row_asks_for_the_library_and_shows_its_systems() {
        let (_d, mut a, script) = opened();
        assert!(
            matches!(a.phase(), Phase::RommShelves { at: 0 }),
            "{:?}",
            a.phase()
        );
        assert!(script
            .asked
            .lock()
            .unwrap()
            .iter()
            .any(|j| matches!(j, RommJob::Library(c) if c.server == "romm.local")));
        assert_eq!(a.network_screen().unwrap().message, Some(LOADING));
        assert_eq!(a.network_action(), None);
        told(&mut a, &script, RommEvent::Library(library()));
        assert_eq!(lines(&a), vec![line("Game Boy Advance", Some("3 Games"))]);
        assert_eq!(a.network_screen().unwrap().message, None);
        assert_eq!(a.network_action(), Some("Open"));
    }

    #[test]
    fn a_library_that_cannot_be_read_says_why() {
        let (_d, mut a, script) = opened();
        told(&mut a, &script, RommEvent::LibraryFailed(ApiError::Offline));
        assert_eq!(a.network_screen().unwrap().message, Some(OFFLINE));
        told(
            &mut a,
            &script,
            RommEvent::LibraryFailed(ApiError::Unauthorized),
        );
        assert_eq!(a.network_screen().unwrap().message, Some(PAIR_AGAIN));
    }

    #[test]
    fn a_system_lists_its_games_under_the_search() {
        let (_d, mut a, script) = opened();
        told(&mut a, &script, RommEvent::Library(library()));
        press(&mut a, Btn::A);
        assert!(
            matches!(
                a.phase(),
                Phase::RommGames {
                    platform: Platform::Gba,
                    at: 1,
                    ..
                }
            ),
            "{:?}",
            a.phase()
        );
        assert_eq!(
            lines(&a),
            vec![
                line(SEARCH, None),
                line("Emerald", Some(ON_CARD)),
                line("Pair", Some(MULTI_FILE)),
                line("Quest", Some("8 KB")),
            ]
        );
        assert_eq!(picked(&a), line("Emerald", Some(ON_CARD)));
        assert_eq!(a.network_action(), Some("Open"), "A opens the game's page");
        let scroll = a.network_screen().unwrap().scroll;
        assert_eq!(scroll, Some((1, 4)));
    }

    /// The library open on Quest's page.
    fn on_quest() -> (TempDir, App, Script) {
        let (d, mut a, script) = opened();
        told(&mut a, &script, RommEvent::Library(library()));
        press(&mut a, Btn::A);
        press(&mut a, Btn::Down);
        press(&mut a, Btn::Down);
        press(&mut a, Btn::A);
        (d, a, script)
    }

    fn page(a: &App) -> PageView {
        a.game_page_view().expect("a game's page is open")
    }

    fn card(id: u64) -> Card {
        Card {
            id,
            name: "Quest".into(),
            summary: "A  long\nquest.".into(),
            genres: vec![
                "Role Playing Game".into(),
                "Adventure".into(),
                "Puzzle".into(),
            ],
            year: Some(2003),
            size: 8192,
            cover: Some("/assets/cover.png".into()),
            shots: vec!["/assets/0.png".into(), "/assets/1.png".into()],
        }
    }

    fn picture(side: u32) -> Picture {
        Picture {
            rgba: std::sync::Arc::new(vec![255; (side * side * 4) as usize]),
            w: side,
            h: side,
        }
    }

    fn art(a: &mut App, script: &Script, rom_id: u64, slot: ArtSlot, side: u32) {
        told(
            a,
            script,
            RommEvent::Art {
                rom_id,
                slot,
                picture: picture(side),
            },
        );
    }

    #[test]
    fn a_game_opens_its_page_which_asks_romm_of_it() {
        let (_d, a, script) = on_quest();
        assert!(
            matches!(
                a.phase(),
                Phase::RommGame {
                    rom_id: 3,
                    at: 3,
                    shot: 0,
                    ..
                }
            ),
            "{:?}",
            a.phase()
        );
        assert!(script
            .asked
            .lock()
            .unwrap()
            .iter()
            .any(|j| matches!(j, RommJob::Card { rom_id: 3, .. })));
        assert!(!script
            .asked
            .lock()
            .unwrap()
            .iter()
            .any(|j| matches!(j, RommJob::Get { .. })));
        let shown = page(&a);
        assert_eq!(shown.title, "Quest");
        assert_eq!(shown.info, vec!["8 KB".to_string()]);
        assert_eq!(shown.about, READING);
        assert_eq!(shown.art, None);
        assert_eq!(shown.dots, (0, 0));
        assert_eq!(a.network_action(), Some("Get"));
        assert!(a.network_screen().is_none());
    }

    #[test]
    fn the_page_shows_what_romm_tells_and_left_and_right_turn_the_pictures() {
        let (_d, mut a, script) = on_quest();
        told(
            &mut a,
            &script,
            RommEvent::Card {
                rom_id: 3,
                card: card(3),
            },
        );
        let shown = page(&a);
        assert_eq!(
            shown.info,
            vec![
                "2003".to_string(),
                "Role Playing Game, Adventure".to_string(),
                "8 KB".to_string()
            ]
        );
        assert_eq!(shown.about, "A long quest.");
        art(&mut a, &script, 3, ArtSlot::Shot(0), 20);
        art(&mut a, &script, 3, ArtSlot::Cover, 30);
        assert_eq!(page(&a).art.map(|p| p.w), Some(30), "the cover comes first");
        assert_eq!(page(&a).dots, (0, 2));
        press(&mut a, Btn::Right);
        assert_eq!(page(&a).art.map(|p| p.w), Some(20));
        assert_eq!(page(&a).dots, (1, 2));
        press(&mut a, Btn::Right);
        assert_eq!(page(&a).dots, (0, 2), "right from the last goes round");
        press(&mut a, Btn::Left);
        assert_eq!(page(&a).dots, (1, 2));
    }

    #[test]
    fn another_games_card_does_not_change_the_page() {
        let (_d, mut a, script) = on_quest();
        let mut other = card(1);
        other.summary = "Emerald".into();
        told(
            &mut a,
            &script,
            RommEvent::Card {
                rom_id: 1,
                card: other,
            },
        );
        art(&mut a, &script, 1, ArtSlot::Cover, 30);
        told(
            &mut a,
            &script,
            RommEvent::CardFailed {
                rom_id: 1,
                error: ApiError::Offline,
            },
        );
        let shown = page(&a);
        assert_eq!(shown.about, READING);
        assert_eq!(shown.art, None);
    }

    #[test]
    fn a_page_romm_cannot_tell_says_why() {
        let (_d, mut a, script) = on_quest();
        told(
            &mut a,
            &script,
            RommEvent::CardFailed {
                rom_id: 3,
                error: ApiError::Offline,
            },
        );
        assert_eq!(page(&a).about, OFFLINE);
        assert_eq!(a.network_action(), Some("Get"), "the game can still be got");
    }

    #[test]
    fn b_goes_back_from_the_page_to_the_same_row_and_search() {
        let (_d, mut a, script) = opened();
        told(&mut a, &script, RommEvent::Library(library()));
        press(&mut a, Btn::A);
        press(&mut a, Btn::Up);
        press(&mut a, Btn::A);
        press(&mut a, Btn::A);
        press(&mut a, Btn::Start);
        assert_eq!(picked(&a), line("Quest", Some("8 KB")));
        press(&mut a, Btn::A);
        assert!(matches!(a.phase(), Phase::RommGame { rom_id: 3, .. }));
        press(&mut a, Btn::B);
        assert!(
            matches!(a.phase(), Phase::RommGames { at: 1, query, .. } if query == "q"),
            "{:?}",
            a.phase()
        );
        assert_eq!(picked(&a), line("Quest", Some("8 KB")));
    }

    #[test]
    fn a_game_is_got_once_and_shows_how_it_went() {
        let (_d, mut a, script) = opened();
        told(&mut a, &script, RommEvent::Library(library()));
        press(&mut a, Btn::A);
        press(&mut a, Btn::Down);
        press(&mut a, Btn::A);
        assert_eq!(a.network_action(), None, "Pair is many files");
        press(&mut a, Btn::B);
        press(&mut a, Btn::Down);
        assert_eq!(a.network_action(), Some("Open"));
        press(&mut a, Btn::A);
        assert_eq!(a.network_action(), Some("Get"));
        press(&mut a, Btn::A);
        press(&mut a, Btn::A);
        let gets = |s: &Script| {
            s.asked
                .lock()
                .unwrap()
                .iter()
                .filter(|j| matches!(j, RommJob::Get { rom_id: 3, .. }))
                .count()
        };
        assert_eq!(gets(&script), 1);
        assert_eq!(page(&a).info.last().map(String::as_str), Some(GETTING));
        assert_eq!(a.network_action(), None);
        told(
            &mut a,
            &script,
            RommEvent::Got {
                rom_id: 3,
                outcome: Outcome::Failed("Could not reach RomM".into()),
            },
        );
        assert_eq!(
            page(&a).info.last().map(String::as_str),
            Some("Could not reach RomM")
        );
        assert_eq!(a.network_action(), Some("Get"));
        press(&mut a, Btn::A);
        assert_eq!(gets(&script), 2);
        press(&mut a, Btn::B);
        assert_eq!(picked(&a), line("Quest", Some(GETTING)));
    }

    #[test]
    fn a_search_narrows_the_games_and_b_goes_back_a_page_at_a_time() {
        let (_d, mut a, script) = opened();
        told(&mut a, &script, RommEvent::Library(library()));
        press(&mut a, Btn::A);
        press(&mut a, Btn::Up);
        assert_eq!(a.network_action(), Some("Search"));
        press(&mut a, Btn::A);
        assert_eq!(a.keyboard_for(), Some(&KeyboardFor::RommSearch));
        press(&mut a, Btn::A);
        press(&mut a, Btn::Start);
        assert!(a.keyboard().is_none());
        assert_eq!(
            lines(&a),
            vec![line(SEARCH, Some("q")), line("Quest", Some("8 KB"))]
        );
        assert_eq!(picked(&a), line("Quest", Some("8 KB")));
        press(&mut a, Btn::B);
        assert!(
            matches!(a.phase(), Phase::RommShelves { at: 0 }),
            "{:?}",
            a.phase()
        );
        press(&mut a, Btn::B);
        assert_eq!(a.quick_menu(), Some(QuickRow::RommLibrary));
    }

    #[test]
    fn a_long_library_shows_only_a_screen_of_games() {
        let (_d, mut a, script) = opened();
        let mut lib = library();
        lib.games = (0..500)
            .map(|i| {
                game(
                    10 + i,
                    &format!("Game {i:03}"),
                    &format!("G{i}.gba"),
                    1,
                    false,
                )
            })
            .collect();
        told(&mut a, &script, RommEvent::Library(lib));
        press(&mut a, Btn::A);
        let shown = a.network_screen().unwrap().lines.len();
        assert!(shown < 20, "{shown} lines made for one screen");
        press(&mut a, Btn::Right);
        let Phase::RommGames { at, .. } = a.phase() else {
            panic!("{:?}", a.phase());
        };
        assert!(*at > 1, "right moves a screen down");
        press(&mut a, Btn::Up);
        press(&mut a, Btn::Left);
        press(&mut a, Btn::Left);
        assert!(matches!(a.phase(), Phase::RommGames { at: 0, .. }));
        press(&mut a, Btn::Up);
        assert_eq!(
            picked(&a),
            line("Game 499", Some("1 KB")),
            "up from the top wraps"
        );
    }

    #[test]
    fn a_game_refused_while_another_comes_can_be_asked_for_again() {
        let (_d, mut a, script) = on_quest();
        press(&mut a, Btn::A);
        told(
            &mut a,
            &script,
            RommEvent::Getting {
                rom_id: 3,
                started: false,
            },
        );
        assert_eq!(page(&a).info.last().map(String::as_str), Some(BUSY));
        assert_eq!(a.network_action(), Some("Get"));
    }
}
