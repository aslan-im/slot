# Settings Explained

Tap <kbd>MENU</kbd> on the shelf to open settings. 

All settings save as soon as you change an option.

## Shelf

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Theme | Dark, Light | Dark | The look of the shelf and menus |
| Wallpaper | None, Random, Per Shelf, any file in `Wallpapers/` | Slot | What's behind the shelf |
| Wallpaper Tint | Off, 25%, 45%, 65% | Off | Darkens the wallpaper so carts stand out. Hidden for None |
| Shelf Mode | All, Collections | All | Collections hides the system shelves and puts your [collections](collections.md) in the row |
| Recents | Show, Hide | Hide | A shelf of your last 10 games |
| Game Titles | Show, Hide | Hide | Shows the name of the cart you're on |
| Kid Mode | Off, One Shelf, Shelves | Off | Locks slot so a kid can only pick a game and play it, see [Kid Mode](#kid-mode) |
| Kid Shelf | All Games, any shelf | All Games | The one shelf a kid sees.<br>Only shows for One Shelf |

Random picks a different wallpaper each boot.

The `Per Shelf` option gives each shelf its own wallpaper, see [Wallpapers](customizing.md#wallpapers).

### Kid Mode

Kid Mode lets them have fun retro gaming without the fear of messing up any settings.

When kid mode is enabled a teddy bear will appear in the status bar.

- **One Shelf** shows a single shelf. Pick it with Kid Shelf: All Games puts every game on one shelf from A to Z, or
  choose one of your shelves or collections.
- **Shelves** keeps the shelves you have now, and L1, R1, L2 and R2 still move between them.

On the shelf, the menu, favoriting, collections, the core picker and Cart Studio are all disabled. 

In a game, a tap of menu saves and goes back to the shelf. L2 and R2 turn the brightness down and up. Rewind, fast forward, save states, screenshots and every shortcut are disabled. Volume, power and the lid work as usual.

To disable kid mode, hold <kbd>START + SELECT + L2 + R2</kbd> while turning the device on. Kid Mode
is off until the next restart, so you can change settings or turn it off for good. Restart without the buttons and it
locks again.

A slot device in Kid Mode can still link up with other slot devices, see [Linking with Kid Mode](linking.md#linking-with-kid-mode).

## Gameplay

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Fast Forward | Off, 1.5x, 2x, 3x, 4x, 6x | 6x | The top speed when fast-forwarding |
| Fast Forward Sound | On, Off | Off | Sound while fast-forwarding |
| Rewind | On, Off | On | Hold <kbd>L2</kbd> to go back |
| Rumble | On, Off | On | For games with a rumble pak |
| Left Stick as D-Pad | On, Off | On | Only on devices with a left stick |
| Resume on Insert | On, Off | On | Inserting a cart picks up where you left off |
| Resume on Power On | On, Off | On | Powering on mid-game picks up where you left off |

## Controls

See [Controls](controls.md).

## Screen

### General

| Setting | Choices | Default |
| --- | --- | --- |
| Brightness | 0 to 9 | 5 |
| Blue Light | Off, 1 to 9 | Off |
| Saturation | Off, 1 to 9 | Off |
| Contrast | Off, 1 to 9 | Off |

### Game Boy Advance, Game Boy Color and Game Boy

Each system has its own page.

| Setting | Choices | Default |
| --- | --- | --- |
| Shader | GBA: Off, LCD, Grid, Dot, Shimmerless (4:3 devices only). GB and GBC: Off, LCD, Grid, Simpletex, Shimmerless | Grid on GBA, Simpletex on GB and GBC |
| Overlay | Off, your own. Only shows when you have one | Off |
| Color Correction | On, Off | Off |
| Frame Blending | Off, Mix, Ghosting | Off |
| Palette | Game Boy only. Auto, then 48 palettes | Auto |
| Bezel | None, Default, AGS-102, your own | AGS-102 on 640×480 devices, None elsewhere |
| Scale | GBA: Fit, Integer, Full Screen. GB and GBC: SP Screen, Integer, Fit | Fit on GBA, SP Screen on GB and GBC |
| Stretch | GB and GBC only. Classic, Full Screen | Classic |

See [The Screen](screen.md) for what Overlay, Scale, Stretch, Frame Blending, Saturation and Contrast do.

## Tools

| Setting | Does |
| --- | --- |
| Gamebit | See [Gamebit](gamebit.md) |
| RomM | Pairs slot with your RomM server |
| Fetch Missing Art | Downloads labels for carts that have none |

All three need Wi-Fi.

### RomM save sync

Once slot is paired, Tools → RomM has these rows:

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Save Sync | On, Off | Off | Keeps the battery saves (`.sav`) of your Game Boy, Game Boy Color and Game Boy Advance games in step with RomM. Save states are not synced |
| Sync Now | | | Syncs at once, and shows how the last sync went |
| Conflicts | | | Shows when a save changed both on the card and in RomM since they last matched |

A sync runs when slot starts, when Wi-Fi connects, after you eject a game and from Sync Now, and only while no game is in the slot. It gives up on a server it cannot connect to within 2 seconds. A game's save pairs with RomM's on the `autosave` slot, as Grout uses, and only for games on your card.

Before a save from RomM replaces yours, slot copies yours to `Saves/<system>/.romm-backup/`. If that copy fails, your save is left as it is. Your resume for that game is put aside, so it does not bring the old save back.

A save from RomM replaces yours only if yours has not changed since it last matched RomM's on this console. slot keeps that record in `Saves/.romm-synced`. A save this console has never synced, such as one on a card that was used before Save Sync was on, is shown as a conflict instead.

slot never settles a conflict on its own. Open Conflicts to see the game and when each save was written, then pick Keep Card Save, Take RomM Save or Skip. A skipped conflict comes back at the next sync.

Save sync needs RomM 5.4.0 or later. A device paired before Save Sync existed has to pair again to be allowed to read and write saves: Sync Now then reads Pair Again.

### RomM library

Tools → RomM → Library shows the Game Boy, Game Boy Color and Game Boy Advance games on your RomM server, without a computer.

1. Pick a system to see its games, by name.
2. The first row, Search, opens the keyboard. Type any words of a game's name or file. Leave it empty to see every game again.
3. Press A on a game to open its page: its cover, year, genres, size and description, as your RomM server has them.
4. On the page, Left and Right turn from the cover to the screenshots and back. Press A to put the game on the card. The page reads Getting until it arrives on the shelf, and then On Card. B goes back to the same game in the list.

In the list, Left and Right move a screen of games at a time. B goes back a page.

When slot's own label art has nothing for a game you get, its RomM cover becomes the cartridge label, cut to the label's shape. A label already on the card stays.

A game of many files reads Not Supported, as slot installs one file per game. One game comes at a time.

slot keeps the pages you open in `Cache/romm-art/`, made small enough for the screen, up to about 50 MB; the ones you looked at longest ago go first. A page you opened before shows at once, even with no network.

slot keeps the last whole library it read in `Cache/romm-library.json`. The list shows from it at once, even with no network, while slot reads the server again in the background. A list read partway, because the connection dropped, is not kept.

## System

| Setting | Choices | Default | Does |
| --- | --- | --- | --- |
| Wi-Fi | | | Turns Wi-Fi on or off and picks a network |
| Date & Time | | | Sets the clock, your city and 12 or 24-hour time |
| Nickname | Up to 29 letters | The device's name | The name other players see when you host a link |
| Lid Power Off | 1, 3, 5, 10, 15, 30 min | 3 min | How long slot sleeps before powering off |
| Battery Display | Both, Icon, Percentage | Both | Whether the battery shows as an icon, a percentage or both |
| Check for Updates | | | Downloads and installs a new release of this fork of slot. While the fork has no release, it says slot is up to date |
| About | | | Your device's sticker, with the version of slot and more. Press <kbd>X</kbd> to restart |

## The in-game menu

Tap <kbd>MENU</kbd> while playing for Resume, States, Screenshots, Settings and Exit Game.

Settings while in-game has the Screen and Gameplay pages for the system you're playing, and the In-Game controls. Shortcuts and shelf keys can only be customized from settings accessed from the shelf.
