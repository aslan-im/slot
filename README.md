<div align="center">

<img align="top" src=".github/resources/hero.webp" width="100%" alt="slot. A bespoke, Game Boy-centric frontend for the Anbernic RG SP.">

</div>

---

# What is slot?

[slot](https://github.com/slot-cfw/slot) by Brandon Kowalski is a bespoke, Game Boy-centric
frontend for the Anbernic RG SP. Brandon wrote slot and its guide.

This repository is a fork of [pvaibhav's fork](https://github.com/pvaibhav/slot), which gave slot
120 Hz, Authentic shaders, colour calibration, RetroAchievements, cheats and armGBA. On top of
that it adds RomM and labels for translations and hacks. Neither upstream takes pull requests,
so the work here stays here.

Has support for GBA, GBC, and GB titles only.

> [!IMPORTANT]
> ROMs must be unzipped. slot does not read `.zip` or `.7z` files.

The user guide is upstream's, at [slot-cfw.fyi](https://slot-cfw.fyi). This fork's own pages,
RomM included, are in [`site/docs/guide`](site/docs/guide/settings.md), and its changes are in the
[changelog](CHANGELOG.md) under **Unreleased**.

## What this fork adds

- **RomM in every device build.** Pair slot with your RomM server from
  **Settings > Tools > RomM**, and games RomM sends land on the card. A card holding one game can
  still eject once paired, so a second game can arrive.
- **[RomM save sync.](site/docs/guide/settings.md#romm-save-sync)** **Save Sync** keeps the battery
  saves of your GB, GBC and GBA games in step with RomM. It is off until you turn it on, and save
  states are not synced. Your save is backed up to `Saves/<system>/.romm-backup/` before RomM's
  replaces it, and a save changed on both sides waits in **Conflicts** for you to choose. Needs
  RomM 5.4.0 or later. A device paired before has to pair again.
- **[RomM library.](site/docs/guide/settings.md#romm-library)** **Library** lists your server's GB,
  GBC and GBA games by system, with search. A game opens its page, with cover, screenshots, year,
  genres, size and description, and A puts it on the card. The list and pages are kept on the card
  (`Cache/romm-library.json`, `Cache/romm-art/`), so they show at once and offline.
- **Labels for translations and hacks.** A fan translation, a hack or a trimmed dump has a checksum
  no No-Intro dump has. Its label now comes from the game it was made from, found by the game code
  in a GBA cart's header, then by the title in the file name. A RomM game slot still has no label
  for takes its RomM cover.
- **Delete Game.** Select on a cart in the studio offers to delete its ROM. Saves, states and the
  label stay. Kid Mode hides it.
- **Wi-Fi comes back after ejecting a cart.** It used to stay off until you turned it off and on.

The save sync and the library are ported from [unslot](https://github.com/cloudwithax/unslot)
by cloudwithax (GPL-3.0).

## From pvaibhav's fork

Each feature links to pvaibhav's [wiki](https://github.com/pvaibhav/slot/wiki) page.

- **[Lower input lag with automatic 120 Hz](https://github.com/pvaibhav/slot/wiki/120-Hz-and-run-ahead)**
  on supported RG SP, RG34XX SP and RG34XX panels.
- **[Automatic CPU scaling](https://github.com/pvaibhav/slot/wiki/CPU-speed-and-battery)** with
  `schedutil`. GBA games on mGBA use `performance` to keep frames on time.
- **armGBA is the default GBA core.** Press Start on a cart to move it to mGBA or gpSP, or back.
  Save states belong to the core that made them; battery saves work on every core.
- **[Authentic LCD shaders](https://github.com/pvaibhav/slot/wiki/Authentic-shader)** under
  **Settings > Screen > your system > Shader**.
- **[Colour calibration](https://github.com/pvaibhav/slot/wiki/Panel-colour-calibration)** for the
  RG SP and RG34XXSP panels.
- **[Wi-Fi stays connected while you play](https://github.com/pvaibhav/slot/wiki/RetroAchievements#wi-fi-during-a-game)**,
  so RetroAchievements stay online.
- **[RetroAchievements](https://github.com/pvaibhav/slot/wiki/RetroAchievements)**, softcore, online
  or offline. Put your account in `Config/retroachievements.toml`.
- **[Cheats](https://github.com/pvaibhav/slot/wiki/Cheats)** from `Cheats.pack` or your own `.cht`
  files, on the mGBA and armGBA cores.

## Getting it

This fork has no releases. Build it and put it on your device yourself:

- `task build:device` builds `target-device/device/slot` in an arm64 container (Docker), unless the
  machine is already arm64 Linux.
- `task deploy:device` builds it with its cores and pushes it onto a device over adb.

> [!NOTE]
> **System > Check for Updates** looks only at this fork's releases, never at pvaibhav's or
> upstream's, which have none of its features. While this fork has no release, it says slot is up
> to date: update this build by hand. BaseOS is updated only when a release of this fork names a
> BaseOS version.

---

# What does it look like?

Authentic on Game Boy, Game Boy Color and Game Boy Advance, rendered from captured game
frames at 720×480 with this release's shaders and bezels.

<p align="center">
<img src=".github/resources/screenshots/authentic-gb.png" width="32%" alt="Metroid II on the Authentic Game Boy screen, green panel and blue-green dots, in the grey dmg-3x bezel with its battery light">
<img src=".github/resources/screenshots/authentic-gbc.png" width="32%" alt="Super Mario Bros. Deluxe on the Authentic Game Boy Color screen, dark reflective colours and pixel grid, in the black Pocket bezel">
<img src=".github/resources/screenshots/authentic-gba.png" width="32%" alt="Advance Wars on the Authentic Game Boy Advance screen, cool reflective colours and pixel grid">
</p>

<p align="center">Game Boy · Game Boy Color · Game Boy Advance</p>


<p align="center">
<img src=".github/resources/screenshots/carousel.gif" width="48%" alt="Scrolling the cart carousel across the Game Boy Advance, Game Boy and Game Boy Color shelves">
<img src=".github/resources/screenshots/core-picker.gif" width="48%" alt="Flipping a cart to its circuit board to choose mGBA, armGBA or gpSP">
</p>

<p align="center">
<img src=".github/resources/screenshots/link.gif" width="96.5%" alt="Two SPs racing in Mario Kart over the emulated link">
</p>

---

# Supported Devices

| Device                | Since Version |
|-----------------------|---------------|
| Anbernic RG SP        | Always        |
| Anbernic RG 34XX      | 1.4.0         |
| Anbernic RG 34XXSP    | 1.4.0         |

## Devices I never wanted to support that slot works on

| Device                | Since Version |
|-----------------------|---------------|
| Anbernic RG 35XXSP    | 1.5.0         |
| Anbernic RG 35XX Plus | 1.5.0         |
| Anbernic RG 35XX-H    | 1.7.0         |
| Anbernic RG 35XX Pro  | 1.15.0        |
| Anbernic RG 28XX      | 1.6.0         |

---

# AI Disclosure

From upstream:

The Rust frontend, and the SVGs on [slot-cfw.fyi](https://slot-cfw.fyi), were put together by Claude.
I reviewed everything that was produced. All documentation is 100% free-range, meatbag prose.

My goal with this project was to recreate the feeling of playing my GBA SP in the back seat as a kid,
but with a few modern creature comforts.

Nothing about this project is exciting or groundbreaking from a technological perspective, and as a
result, I delegated the glue code. mGBA, gpSP and Gambatte have been around forever and are the true stars of
this show. The incredible skeuomorphic art is the work of [Markus](https://github.com/MarkusMaribu), an
artist who saw the bare-bones version and offered to dress it up.

I understand if my use of AI is a dealbreaker for you. Just know it's the least interesting part of
what's here.

pvaibhav's additions and this fork's were written with AI assistance too.

Figured I should share the end result of all the wasted water. ✌🏻

---

# Spread Joy!

I've spent a lot of time building slot.

If you enjoy using it and feel inclined to pay it forward, go do something nice for someone! ❤️
