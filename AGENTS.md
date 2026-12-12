# Правила для агентов в slot

Это форк `aslan-im/slot` поверх `pvaibhav/slot`: прошивка-фронтенд для консоли (RG 35XX SP / H700, aarch64). Игры GB, GBC, GBA, опционально NDS.

## Общение и безопасность
- Пишем пользователю по-русски, коротко и по делу, без длинных тире. Единицы только метрические.
- Не гадать. Каждое утверждение берётся из прочитанного кода или выполненной команды, иначе пишем «не проверено».
- Если код или доки расходятся с задачей, остановиться и сказать.
- `/Users/n0mad/developer/unslot` только читать, никогда не менять. Код оттуда переносим с атрибуцией GPL-3.0 (cloudwithax/unslot) в заголовке файла и в CHANGELOG.
- Токены и пароли не печатать, не логировать и не коммитить. `Config/romm.conf` и `Config/wifi.conf` на карте не читать, даже grep.
- Без разрушительных git-команд (`reset --hard`, `push --force`, `clean -fdx`, `branch -D`). Push только после показа команды и явного «да».
- Коммиты заканчиваются строкой `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Сообщения коммитов по-английски, в стиле репозитория.

## Ветки
- Интеграционная ветка `aslan-improvements` собирает всё наше. Каждая новая ветка режется от неё.
- После зелёных fmt, clippy и тестов ветку вливаем в `aslan-improvements` сами, без вопроса, перемоткой: `git fetch . <ветка>:aslan-improvements`. Push только с согласия.
- В основной папке могут работать другие сессии, ветки там не переключать. Новая работа идёт в своём worktree: `git worktree add -b <ветка> ../slot-<имя> aslan-improvements`.

## CHANGELOG.md
- Каждое изменение, которое видит игрок или которое меняет файлы на карте, записывается в `CHANGELOG.md` в том же коммите или ветке, в раздел `## Unreleased`, в подраздел по теме (например `### RomM`).
- Пишем, что изменилось для игрока, а не как устроен код. Новые файлы на карте называем путём (например `Saves/.romm-synced`).
- Перенос из unslot отмечаем строкой с атрибуцией GPL-3.0.
- Доки для игрока (`site/docs/guide/*.md`) обновляем вместе с CHANGELOG.

## Сборка и тесты (только Docker)
На Mac нет нужного Rust (нужен 1.96), `task` не установлен. Всё собираем и тестируем в Docker, arm64.

Образ для тестов `slot-test:local`: `rust:1-bookworm` плюс `libasound2-dev libudev-dev pkg-config`, `clippy`, `rustfmt`.

Тесты и clippy (подставить путь worktree в `<wt>`):

    docker run --rm --platform linux/arm64 \
      -v slot-cargo-registry:/usr/local/cargo/registry \
      -v slot-rustup-bookworm:/usr/local/rustup \
      -v slot-test-target-bookworm:/target -e CARGO_TARGET_DIR=/target \
      -v /Users/n0mad/developer/slot/.git:/Users/n0mad/developer/slot/.git:ro \
      -v <wt>:/src -w /src slot-test:local sh -c '
        export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
        cargo fmt --all --check
        cargo clippy -p slot --features romm --lib --test romm_ui -- -D warnings
        cargo test -p slot --features romm --no-fail-fast --test romm_sync --test romm_ui'

- Полный прогон в Linux: `cargo test -p slot --features romm --lib` со всеми `--test`, кроме рендер-тестов на HeadlessSurface (они только на macOS, например `render_studio`), затем `cargo test --workspace --exclude slot --exclude slot-gfx` и `cargo test -p slot-gfx --lib`. Список `--test` без рендер-тестов надо собрать заново из `crates/slot/tests/*.rs`.
- Clippy для устройства: `cargo clippy -p slot --no-default-features --features device,romm -- -D warnings` (и `device,nds,romm`).
- Известные падения в Docker под root, не связанные с RomM: `eject::an_unchanged_battery_save_is_not_rewritten`, `romm_install::rename_failure_says_it_could_not_save`, `header_index_boot::boot_drops_index_entries_for_games_no_longer_on_the_card`, `slot-store` `header_index::keeping_every_entry_leaves_the_index_saved`.
- Диск Docker VM 24 ГБ. Перед большими прогонами смотреть `df -h /target` в контейнере. Если места мало, удалять старые тестовые бинарники в `/target/debug/deps` (это только кэш), а не весь target.
- Рапортовать реальный вывод (`test result:`, `Finished`), а не «должно работать».

## Сборка для консоли

    docker run --rm --platform linux/arm64 \
      -v slot-cargo-registry:/usr/local/cargo/registry -v slot-rustup:/usr/local/rustup \
      -v /Users/n0mad/developer/slot/.git:/Users/n0mad/developer/slot/.git:ro \
      -v <wt>:/src -w /src rust:1-bullseye sh -c '
        git config --global --add safe.directory "*"
        cargo build -j 4 --profile device --target-dir target-device \
          -p slot --no-default-features --features device,romm'
    file target-device/device/slot   # должно быть ARM aarch64
    shasum -a 256 target-device/device/slot

- Холодный worktree ускоряет клон кэша: `cp -Rc /Users/n0mad/developer/slot/target-device <wt>/target-device` (APFS, мгновенно).
- SIGBUS у rustc в контейнере это сбой bind-mount. Повторить с `-j 4`.

## Заливка на консоль
- Консоль: `root@192.168.0.78`, карта `/mnt/sdcard`. Сначала `ping` и `ssh -o BatchMode=yes -o ConnectTimeout=8`.
- Какая карта вставлена: смотреть `sha256sum /mnt/sdcard/System/slot slot.prev` и размер (`df -h /mnt/sdcard`). Рабочая карта 59,6 ГБ, тестовая 14,6 ГБ.
- Заливать на рабочую карту только после явного «да» пользователя.
- Заливка:

      scp -O target-device/device/slot root@192.168.0.78:/mnt/sdcard/System/slot.new
      ssh root@192.168.0.78 'cd /mnt/sdcard/System && sha256sum slot.new && mv -f slot.new slot && sync'

  sha256 на консоли сверять с локальным.
- `System/slot.prev` на рабочей карте хранит исходный бинарник до работы с RomM (sha256 `8f0fd40d…8505`). Его не перезаписывать. Откат: `mv -f slot.prev slot && sync`.
- После заливки пользователь сам перезагружает консоль. Лог: `/mnt/sdcard/Logs/slot.log`, строки `slot: romm:`.

## Бекапы карты
- Перед любыми изменениями сейвов на рабочей карте сделать бекап на Mac: `ssh root@192.168.0.78 'cd /mnt/sdcard && tar -cf - Saves States System/slot' > card.tar`, рядом `card.tar.sha256`. `Config` не брать.
- Бекапы лежат в `/Users/n0mad/Library/CloudStorage/SynologyDrive-sync/backups/rg-sp/`:
  - `prod-20261212-0853/card.tar`: Saves, States и slot рабочей карты до первого синка.
  - `romm-versions-20261212-0920/romm-versions.tar`: версии 4 сейвов из RomM, которые были заменены и потом возвращены.
- Сравнение карты с бекапом: md5 всех файлов `Saves` и `States` на карте против распакованного архива.

## Что сделано (на 2026-12-12)
Всё в `aslan-improvements`, не запушено.
- Синк сейвов RomM (62e4132..644ef9d): `saves=romm|off` в `romm.conf`, `.sav` только GB/GBC/GBA, бекап в `Saves/<SYS>/.romm-backup/`, конфликты решает игрок (Keep Card Save, Take RomM Save, Skip). 409 на загрузке становится конфликтом. Учёт `Saves/.romm-synced`: сейв из RomM заменяет карточный только если тот не менялся с последней сверки.
- Библиотека RomM (6ef6343..4c93219): Tools → RomM → Library, системы, игры, Search с клавиатурой, A ставит игру. Кэш `Cache/romm-library.json`. Строки рисуются окном видимых, через `slot_ui::NetworkList`.
- be82a92 (другая сессия): метка по имени игры, когда CRC не нашёл дамп.
- Страница игры в библиотеке (5265b4e, d725865): A на игре открывает страницу (обложка и скриншоты Left/Right, год, жанры, размер, описание), A на странице ставит игру. Кэш `Cache/romm-art/<rom_id>/` до 50 МБ. Обложка RomM становится меткой, если своей метки нет.
- На рабочей карте стоит сборка d725865 (sha256 `2d426852…7a02`).
- Пересинк после замены: 4 сейва (Kirby's Dream Land 2, Super Mario Land 2, Kirby And The Amazing Mirror, Wario Land 4) возвращены с карты, сверены с бекапом.

## Открыто
- Страница игры не проверена на консоли глазами: вид, листание скриншотов, метка из обложки.
- На сервере не проверены поля RomM `display_name`, `rom_count`, `fs_size_bytes`, `has_multiple_files` и размер страницы `/api/roms`.
- Не проверены на консоли: старт без сети и Take RomM Save.
- Уже спаренные консоли надо спарить заново: у синка новые scopes.
