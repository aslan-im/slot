use slot::romm::api::{
    asset_path, content_path, device_name, parse_card, parse_installs, parse_pending, parse_poll,
    parse_rom, parse_version, report_body, status_error,
};
use slot::romm::{http_api, version_ok, ApiError, Outcome, Poll, RomFile, RommConf};

#[test]
fn version_table() {
    for (v, want) in [
        ("5.4.0", true),
        ("5.10.0", true),
        ("6.0.0", true),
        ("5.3.1", false),
        ("5.4.0-beta.1", true),
        ("development", true),
        ("garbage", true),
        ("5.x.0", false),
    ] {
        assert_eq!(version_ok(v), want, "{v}");
    }
}

#[test]
fn pairing_names_the_device_by_model() {
    assert_eq!(device_name(Some("rg35xxsp")), "slot on rg35xxsp");
    assert_eq!(device_name(None), "slot");
}

#[test]
fn rom_files_are_parsed() {
    let rom = parse_rom(
        r#"{"platform_slug":"gba","fs_name":"Folder","files":[{"id":7,"file_name":"Game.gba"}]}"#,
    )
    .unwrap();
    assert_eq!(
        rom.files,
        vec![RomFile {
            id: 7,
            file_name: "Game.gba".into()
        }]
    );
}

#[test]
fn poll_maps_every_pending_detail() {
    for (detail, want) in [
        ("authorization_pending", Poll::Waiting),
        ("slow_down", Poll::SlowDown),
        ("access_denied", Poll::Denied),
        ("expired_token", Poll::Expired),
    ] {
        let body = format!(r#"{{"detail":"{detail}"}}"#);
        assert_eq!(parse_poll(400, &body), Ok(want), "{detail}");
    }
}

#[test]
fn poll_success_carries_token_and_device() {
    let body = r#"{"access_token":"rmm_x","device_id":"d1","scopes":[],"expires_at":null}"#;
    assert_eq!(
        parse_poll(200, body),
        Ok(Poll::Paired {
            token: "rmm_x".into(),
            device_id: "d1".into()
        })
    );
}

#[test]
fn status_mapping() {
    assert_eq!(status_error(401), ApiError::Unauthorized);
    assert_eq!(status_error(404), ApiError::NotFound);
    assert_eq!(status_error(409), ApiError::Client(409));
    assert_eq!(status_error(503), ApiError::Server(503));
}

#[test]
fn connection_failure_is_offline() {
    let conf = RommConf {
        protocol: slot::romm::Protocol::Http,
        server: "127.0.0.1".into(),
        port: Some(1),
        device_id: Some("d".into()),
        token: Some("t".into()),
        ..RommConf::default()
    };
    assert_eq!(http_api(&conf).version(), Err(ApiError::Offline));
}

#[test]
fn parses_the_response_fixtures() {
    assert_eq!(
        parse_version(r#"{"SYSTEM":{"VERSION":"5.4.0"}}"#),
        Ok("5.4.0".into())
    );
    let pending = parse_pending(
        r#"{"device_code":"dc","user_code":"ABCD-EFGH","verification_path":"/pair/device","verification_path_complete":"/pair/device?user_code=ABCD-EFGH","expires_in":600,"interval":5}"#,
    )
    .unwrap();
    assert_eq!(pending.path, "/pair/device?user_code=ABCD-EFGH");
    assert_eq!(pending.interval, 5);
    let installs = parse_installs(
        r#"[{"id":"i1","user_id":1,"device_id":"d","rom_id":7,"file_ids":[3,4],"status":"taken"}]"#,
    )
    .unwrap();
    assert_eq!(installs[0].rom_id, 7);
    assert_eq!(installs[0].file_ids, vec![3, 4]);
    let rom = parse_rom(r#"{"platform_slug":"gba","fs_name":"Game (USA).zip"}"#).unwrap();
    assert_eq!(rom.platform_slug, "gba");
}

#[test]
fn builds_requests() {
    assert_eq!(
        content_path(7, "Game (USA).zip", &[1, 2]),
        "/api/roms/7/content/Game%20%28USA%29.zip?file_ids=1,2"
    );
    assert_eq!(report_body(&Outcome::Done), r#"{"status":"done"}"#);
    assert_eq!(
        report_body(&Outcome::Failed("no".into())),
        r#"{"reason":"no","status":"failed"}"#
    );
}

/// A game as `GET /api/roms/{id}` gives it, cut to the fields a page reads and a few beside.
const ROM: &str = r#"{
    "id": 263, "platform_slug": "gba", "name": "ChuChu Rocket!", "fs_name": "ChuChu Rocket! (Europe).gba",
    "fs_name_no_ext": "ChuChu Rocket! (Europe)", "fs_size_bytes": 4194304,
    "summary": "  Guide the mice\nto the rockets.  ",
    "metadatum": {"rom_id": 263, "genres": ["Puzzle", "Strategy"],
        "first_release_date": 992131200000, "average_rating": 70.1},
    "path_cover_large": "/assets/romm/resources/roms/4/263/cover/big.png?ts=2026-12-10 19:27:12",
    "path_cover_small": "/assets/romm/resources/roms/4/263/cover/small.png?ts=2026-12-10 19:27:12",
    "url_cover": "https://elsewhere.example/media.php?pass=x",
    "merged_screenshots": ["/assets/romm/resources/roms/4/263/screenshots/0.jpg",
        "https://elsewhere.example/shot.png"]
}"#;

#[test]
fn a_card_reads_what_a_page_shows() {
    let card = parse_card(ROM).unwrap();
    assert_eq!(card.id, 263);
    assert_eq!(card.name, "ChuChu Rocket!");
    assert_eq!(card.summary, "Guide the mice\nto the rockets.");
    assert_eq!(card.genres, vec!["Puzzle", "Strategy"]);
    assert_eq!(card.year, Some(2001), "992131200000 ms is June 2001");
    assert_eq!(card.size, 4194304);
    assert_eq!(
        card.cover.as_deref(),
        Some("/assets/romm/resources/roms/4/263/cover/big.png?ts=2026-12-10 19:27:12")
    );
    assert_eq!(
        card.shots,
        vec!["/assets/romm/resources/roms/4/263/screenshots/0.jpg"],
        "a picture elsewhere is left out"
    );
}

#[test]
fn a_card_without_metadata_still_reads() {
    let card = parse_card(
        r#"{"id": 5, "name": "", "fs_name_no_ext": "Hack (T-Rus)", "metadatum": null,
            "path_cover_large": null, "path_cover_small": "/assets/s.png",
            "merged_screenshots": null, "summary": null}"#,
    )
    .unwrap();
    assert_eq!(card.name, "Hack (T-Rus)");
    assert_eq!(card.summary, "");
    assert!(card.genres.is_empty());
    assert_eq!(card.year, None);
    assert_eq!(
        card.cover.as_deref(),
        Some("/assets/s.png"),
        "the small cover will do"
    );
    assert!(card.shots.is_empty());
    assert_eq!(parse_card("{}"), Err(ApiError::Server(200)));
}

#[test]
fn a_rom_knows_its_large_cover() {
    let rom = parse_rom(ROM).unwrap();
    assert_eq!(
        rom.cover.as_deref(),
        Some("/assets/romm/resources/roms/4/263/cover/big.png?ts=2026-12-10 19:27:12")
    );
}

#[test]
fn only_pictures_on_the_server_are_asked_for() {
    assert_eq!(
        asset_path("/assets/a/big.png?ts=2026-12-10 19:27:12").as_deref(),
        Some("/assets/a/big.png?ts=2026-12-10%2019:27:12")
    );
    assert_eq!(
        asset_path("/assets/caf\u{e9}.png").as_deref(),
        Some("/assets/caf%C3%A9.png")
    );
    assert_eq!(asset_path("https://elsewhere.example/a.png"), None);
    assert_eq!(asset_path("//elsewhere.example/a.png"), None);
    assert_eq!(asset_path("assets/a.png"), None);
    assert_eq!(asset_path("/a?u=http://elsewhere.example"), None);
}

mod loopback {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    use slot::romm::{http_api, ApiError, Cancel, Protocol, RommConf};

    fn serve(response: &'static [u8], hold: bool) -> (RommConf, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = sock.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                seen.extend_from_slice(&buf[..n]);
            }
            let _ = tx.send(String::from_utf8_lossy(&seen).to_string());
            sock.write_all(response).unwrap();
            if hold {
                thread::sleep(std::time::Duration::from_millis(300));
            }
        });
        let conf = RommConf {
            protocol: Protocol::Http,
            server: "127.0.0.1".into(),
            port: Some(port),
            device_id: Some("d".into()),
            token: Some("secret-token".into()),
            ..RommConf::default()
        };
        (conf, rx)
    }

    #[test]
    fn pairing_requests_send_no_authorization() {
        let body = r#"{"device_code":"dc","user_code":"U","verification_path_complete":"/p","expires_in":1,"interval":1}"#;
        let response: &'static [u8] = Box::leak(
            format!(
                "HTTP/1.1 201 Created\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_boxed_str()
            .into_boxed_bytes(),
        );
        let (conf, rx) = serve(response, false);
        http_api(&conf).pair_start(&conf).unwrap();
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("/api/auth/device/init"));
        assert!(!request.contains("authorization"));
    }

    #[test]
    fn authed_requests_send_the_bearer() {
        let (conf, rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
            false,
        );
        assert_eq!(http_api(&conf).claim(), Ok(vec![]));
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("authorization: bearer secret-token"));
    }

    #[test]
    fn a_picture_is_asked_for_with_the_bearer_and_its_bytes_kept() {
        let (conf, rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 4\r\nConnection: close\r\n\r\n\x89PNG",
            false,
        );
        let got = slot::romm::sync_api(&conf).asset("/assets/c/big.png?ts=1 2");
        assert_eq!(got, Ok(b"\x89PNG".to_vec()));
        let request = rx.recv().unwrap();
        assert!(
            request.starts_with("GET /assets/c/big.png?ts=1%202 "),
            "{request}"
        );
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer secret-token"));
    }

    #[test]
    fn a_picture_elsewhere_is_not_asked_for() {
        let conf = RommConf {
            protocol: Protocol::Http,
            server: "127.0.0.1".into(),
            port: Some(9),
            ..RommConf::default()
        };
        let got = http_api(&conf).asset("https://elsewhere.example/a.png");
        assert_eq!(got, Err(ApiError::NotFound));
    }

    #[test]
    fn short_body_is_truncated() {
        let (conf, _rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nabc",
            false,
        );
        let dir = tempfile::tempdir().unwrap();
        let result = http_api(&conf).download(
            1,
            "a.gba",
            &[],
            &dir.path().join("a.gba"),
            &Cancel::default(),
        );
        assert_eq!(result, Err(ApiError::Truncated));
    }

    #[test]
    fn cancel_before_the_request_never_connects() {
        let (conf, _rx) = serve(b"", false);
        let dir = tempfile::tempdir().unwrap();
        let cancel = Cancel::default();
        cancel.set();
        let result = http_api(&conf).download(1, "a.gba", &[], &dir.path().join("a.gba"), &cancel);
        assert_eq!(result, Err(ApiError::Cancelled));
        assert!(!dir.path().join("a.gba").exists());
    }

    #[test]
    fn unwritable_target_is_a_write_error() {
        let (conf, _rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",
            false,
        );
        let dir = tempfile::tempdir().unwrap();
        let result = http_api(&conf).download(
            1,
            "a.gba",
            &[],
            &dir.path().join("missing").join("a.gba"),
            &Cancel::default(),
        );
        assert!(matches!(result, Err(ApiError::Write(_))));
    }
}

mod save_sync {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    use slot::romm::api::{
        multipart, parse_negotiated, parse_platforms, parse_roms, parse_slot_saves, platform_for,
        roms_path, slot_saves_path, upload_path, SYNC_CONNECT_TIMEOUT,
    };
    use slot::romm::{
        sync_api, ApiError, Game, Protocol, RommConf, SaveUpload, Shelf, SlotSave, SyncAction,
        SyncOp,
    };
    use slot_store::Platform;

    #[test]
    fn only_the_game_boys_are_shelves() {
        let shelves = parse_platforms(
            r#"[{"id":1,"slug":"gba","fs_slug":"gba"},
                {"id":2,"slug":"nes","fs_slug":"nes"},
                {"id":3,"slug":"game-boy","fs_slug":"GB"},
                {"id":4,"slug":"gbc","fs_slug":"gbc","display_name":"Game Boy Color","rom_count":12},
                {"id":5,"slug":"nds","fs_slug":"nds"}]"#,
        )
        .unwrap();
        assert_eq!(
            shelves,
            vec![
                Shelf {
                    id: 1,
                    platform: Platform::Gba,
                    name: "gba".into(),
                    count: 0,
                },
                Shelf {
                    id: 3,
                    platform: Platform::Gb,
                    name: "game-boy".into(),
                    count: 0,
                },
                Shelf {
                    id: 4,
                    platform: Platform::Gbc,
                    name: "Game Boy Color".into(),
                    count: 12,
                },
            ]
        );
        assert_eq!(platform_for("nds", "nds"), None);
    }

    #[test]
    fn a_page_of_games_keeps_its_total() {
        let page = parse_roms(
            r#"{"items":[{"id":7,"fs_name":"Game (USA).gba","fs_name_no_ext":"Game (USA)"},
                         {"id":8,"fs_name":""},
                         {"id":9,"name":"Pocket","fs_name":"P.gba","fs_name_no_ext":"P",
                          "fs_size_bytes":4096,"has_multiple_files":true}],"total":501}"#,
            Platform::Gba,
        )
        .unwrap();
        assert_eq!(page.total, 501);
        assert_eq!(
            page.games,
            vec![
                Game {
                    id: 7,
                    platform: Platform::Gba,
                    fs_name: "Game (USA).gba".into(),
                    fs_name_no_ext: "Game (USA)".into(),
                    name: "Game (USA)".into(),
                    size: 0,
                    multi: false,
                },
                Game {
                    id: 9,
                    platform: Platform::Gba,
                    fs_name: "P.gba".into(),
                    fs_name_no_ext: "P".into(),
                    name: "Pocket".into(),
                    size: 4096,
                    multi: true,
                }
            ]
        );
        assert!(roms_path(1, 500, 100).contains("platform_ids=1&limit=100&offset=500"));
    }

    #[test]
    fn negotiation_keeps_the_three_known_actions() {
        let n = parse_negotiated(
            r#"{"session_id":9,"operations":[
                {"action":"upload","rom_id":1},
                {"action":"download","rom_id":2,"save_id":20},
                {"action":"conflict","rom_id":3,"save_id":30,"server_updated_at":"2026-01-02T03:04:05Z"},
                {"action":"no_op","rom_id":4}]}"#,
        )
        .unwrap();
        assert_eq!(n.session, Some(9));
        assert_eq!(n.ops.len(), 3);
        assert_eq!(
            n.ops[2],
            SyncOp {
                action: SyncAction::Conflict,
                rom_id: 3,
                save_id: Some(30),
                server_updated_at: Some("2026-01-02T03:04:05Z".into()),
                server_content_hash: None,
            }
        );
    }

    #[test]
    fn a_slots_saves_are_read_with_their_times() {
        assert_eq!(
            slot_saves_path(3, "autosave"),
            "/api/saves?rom_id=3&slot=autosave"
        );
        let saves = parse_slot_saves(
            r#"[{"id":8,"slot":"autosave","updated_at":"2026-01-01T00:00:00Z"},
                {"id":9},{"slot":"autosave"}]"#,
        )
        .unwrap();
        assert_eq!(
            saves,
            vec![
                SlotSave {
                    id: 8,
                    updated_at: Some("2026-01-01T00:00:00Z".into())
                },
                SlotSave {
                    id: 9,
                    updated_at: None
                }
            ]
        );
        assert!(parse_slot_saves("{}").is_err());
    }

    #[test]
    fn an_upload_goes_to_the_slot_it_names() {
        let to = SaveUpload {
            rom_id: 7,
            emulator: "mgba",
            content_hash: "abc",
            slot: Some("autosave"),
            session: Some(3),
            overwrite: true,
        };
        assert_eq!(
            upload_path(&to, "dev 1"),
            "/api/saves?rom_id=7&emulator=mgba&device_id=dev%201&content_hash=abc\
             &slot=autosave&session_id=3&overwrite=true"
        );
        let bare = SaveUpload {
            slot: None,
            session: None,
            overwrite: false,
            ..to
        };
        assert_eq!(
            upload_path(&bare, "d"),
            "/api/saves?rom_id=7&emulator=mgba&device_id=d&content_hash=abc"
        );
    }

    #[test]
    fn a_multipart_body_holds_the_file_whole() {
        let body = multipart("B", "saveFile", "Game \"1\".sav", &[0, 1, 2]);
        let mut want = b"--B\r\nContent-Disposition: form-data; name=\"saveFile\"; \
filename=\"Game _1_.sav\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            .to_vec();
        want.extend_from_slice(&[0, 1, 2]);
        want.extend_from_slice(b"\r\n--B--\r\n");
        assert_eq!(body, want);
    }

    fn serve(status: &'static str) -> (RommConf, mpsc::Receiver<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = sock.read(&mut buf).unwrap();
                seen.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&seen).to_ascii_lowercase();
                let Some(head) = text.find("\r\n\r\n") else {
                    continue;
                };
                let len = text
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if n == 0 || seen.len() >= head + 4 + len {
                    break;
                }
            }
            let _ = tx.send(seen);
            let reply =
                format!("HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            sock.write_all(reply.as_bytes()).unwrap();
        });
        let conf = RommConf {
            protocol: Protocol::Http,
            server: "127.0.0.1".into(),
            port: Some(port),
            device_id: Some("d1".into()),
            token: Some("secret-token".into()),
            ..RommConf::default()
        };
        (conf, rx)
    }

    #[test]
    fn a_save_is_sent_as_a_multipart_save_file() {
        let (conf, rx) = serve("201 Created");
        let to = SaveUpload {
            rom_id: 7,
            emulator: "mgba",
            content_hash: "abc",
            slot: Some("autosave"),
            session: None,
            overwrite: false,
        };
        sync_api(&conf)
            .upload_save(&to, "Game.sav", b"SAVE")
            .unwrap();
        let seen = rx.recv().unwrap();
        let text = String::from_utf8_lossy(&seen);
        let lower = text.to_ascii_lowercase();
        assert!(text.starts_with("POST /api/saves?rom_id=7&emulator=mgba&device_id=d1"));
        assert!(lower.contains("content-type: multipart/form-data; boundary=slot-save-abc"));
        assert!(lower.contains("authorization: bearer secret-token"));
        assert!(text.contains("name=\"saveFile\"; filename=\"Game.sav\""));
        assert!(text.contains("\r\n\r\nSAVE\r\n--slot-save-abc--\r\n"));
    }

    #[test]
    fn a_refused_upload_is_an_error() {
        let (conf, _rx) = serve("409 Conflict");
        let to = SaveUpload {
            rom_id: 7,
            emulator: "mgba",
            content_hash: "abc",
            slot: None,
            session: None,
            overwrite: false,
        };
        assert_eq!(
            sync_api(&conf).upload_save(&to, "Game.sav", b"SAVE"),
            Err(ApiError::Client(409))
        );
    }

    #[test]
    fn a_sync_gives_up_on_a_silent_server_quickly() {
        assert_eq!(SYNC_CONNECT_TIMEOUT.as_secs(), 2);
        let conf = RommConf {
            protocol: Protocol::Http,
            server: "127.0.0.1".into(),
            port: Some(1),
            device_id: Some("d".into()),
            token: Some("t".into()),
            ..RommConf::default()
        };
        assert_eq!(sync_api(&conf).platforms(), Err(ApiError::Offline));
    }
}
