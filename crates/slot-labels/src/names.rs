//! No-Intro dumps by game code and by title. A translation, a hack, a trimmed or a bad dump has a
//! checksum no dump has, so its label is the one of the game it was made from: found by the game
//! code in its header, which a translation or a trimmed dump keeps, else by the title in its
//! filename.
use std::collections::HashMap;
use std::sync::OnceLock;

use slot_store::Platform;

use crate::source::title;

const TABLE: &str = include_str!("../data/nointro.tsv");

type Dumps = Vec<(u32, &'static str)>;

#[derive(Default)]
struct Table {
    titles: HashMap<(&'static str, String), Dumps>,
    codes: HashMap<(&'static str, &'static str), Dumps>,
}

fn table() -> &'static Table {
    static TABLE_: OnceLock<Table> = OnceLock::new();
    TABLE_.get_or_init(|| {
        let mut table = Table::default();
        for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.splitn(4, '\t');
            let (Some(platform), Some(crc), Some(code), Some(name)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let Ok(crc) = u32::from_str_radix(crc, 16) else {
                continue;
            };
            table
                .titles
                .entry((platform, title(name)))
                .or_default()
                .push((crc, name));
            if is_code(code) {
                table
                    .codes
                    .entry((platform, code))
                    .or_default()
                    .push((crc, name));
            }
        }
        // Prototypes, kiosk demos and test carts borrow other games' codes: a code that names
        // more than one game names none.
        table
            .codes
            .retain(|_, dumps| dumps.iter().all(|(_, n)| title(n) == title(dumps[0].1)));
        table
    })
}

/// A retail GBA game code: four capital letters or digits.
fn is_code(code: &str) -> bool {
    code.len() == 4
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// The table's names for a cart's platform, its own first. Game Boy and Game Boy Color share ROM
/// extensions, so a cart may sit on either shelf.
fn platforms(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Gba | Platform::Gbav => &["GBA"],
        Platform::Gb => &["GB", "GBC"],
        Platform::Gbc => &["GBC", "GB"],
        #[cfg(feature = "nds")]
        Platform::Nds => &[],
    }
}

/// The words inside a name's brackets, lowercase: "Game (USA, Europe) [T+Rus]" holds "usa",
/// "europe" and "t+rus".
fn tags(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = name;
    while let Some(at) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[at] == b'(' {
            ')'
        } else {
            ']'
        };
        let Some(end) = rest[at + 1..].find(close) else {
            break;
        };
        let inside = &rest[at + 1..at + 1 + end];
        out.extend(inside.split(',').map(|t| t.trim().to_lowercase()));
        rest = &rest[at + 2 + end..];
    }
    out
}

const REGIONS: [&str; 4] = ["usa", "world", "europe", "japan"];
const ASIDE: [&str; 7] = [
    "beta",
    "proto",
    "demo",
    "sample",
    "kiosk",
    "virtual console",
    "pirate",
];

/// Lower is better: a retail dump before a prototype or a re-release, then the region the cart's
/// own name gives, then USA, World, Europe and Japan.
fn tier(dump: &str, own: &[String]) -> (bool, usize) {
    let tags = tags(dump);
    let aside = tags.iter().any(|t| {
        ASIDE
            .iter()
            .any(|a| t == a || t.starts_with(&format!("{a} ")))
    });
    let region = match tags.iter().any(|t| own.contains(t)) {
        true => 0,
        false => tags
            .iter()
            .filter_map(|t| REGIONS.iter().position(|r| r == t))
            .min()
            .map_or(REGIONS.len() + 1, |i| i + 1),
    };
    (aside, region)
}

/// The fewest words a shortened title keeps: "Sonic Advance 3 RUS" is "Sonic Advance 3", but one
/// word left names too much to trust.
const KEPT_WORDS: usize = 2;

/// The checksums of the dumps a cart's filename names, best first: those that share a region with
/// it, then the usual regions in order. A title no dump has is tried again a word shorter at a
/// time, as a translation's or a hack's own mark often sits outside brackets. Empty when nothing
/// matches on the cart's platform.
pub fn crcs_by_name(platform: Platform, stem: &str) -> Vec<u32> {
    let own = own_regions(stem);
    let title = title(stem);
    let words: Vec<&str> = title.split(' ').filter(|w| !w.is_empty()).collect();
    for drop in 0..=words.len().saturating_sub(KEPT_WORDS) {
        let wanted = words[..words.len() - drop].join(" ");
        if wanted.is_empty() {
            break;
        }
        let mut ranked = Vec::new();
        for (shelf, name) in platforms(platform).iter().enumerate() {
            let dumps = table().titles.get(&(*name, wanted.clone()));
            for (crc, dump) in dumps.into_iter().flatten() {
                ranked.push(((shelf, tier(dump, &own)), dump, *crc));
            }
        }
        if !ranked.is_empty() {
            return best_first(ranked);
        }
    }
    Vec::new()
}

/// The checksums of the dumps a GBA cart's header game code names, best first as by name. A
/// translation and a trimmed dump keep the code of the game they were made from, while their
/// filenames often name it in words No-Intro does not use: "Jimmy Neutron vs Jimmy Negatron" is
/// AJXE, "Adventures of Jimmy Neutron Boy Genius vs. Jimmy Negatron, The". Empty for any other
/// platform, and for a code no dump has or that names more than one game.
pub fn crcs_by_code(platform: Platform, code: &str, stem: &str) -> Vec<u32> {
    if platform.hardware() != Platform::Gba || !is_code(code) {
        return Vec::new();
    }
    let own = own_regions(stem);
    let ranked = table()
        .codes
        .get(&("GBA", code))
        .into_iter()
        .flatten()
        .map(|(crc, dump)| ((0, tier(dump, &own)), dump, *crc))
        .collect();
    best_first(ranked)
}

type Ranked<'a> = Vec<((usize, (bool, usize)), &'a &'static str, u32)>;

fn best_first(mut ranked: Ranked<'_>) -> Vec<u32> {
    ranked.sort();
    let mut out: Vec<u32> = Vec::new();
    for (_, _, crc) in ranked {
        if !out.contains(&crc) {
            out.push(crc);
        }
    }
    out
}

fn own_regions(stem: &str) -> Vec<String> {
    tags(stem)
        .into_iter()
        .filter(|t| REGIONS.contains(&t.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_translation_finds_the_dump_of_its_own_region() {
        let usa = crcs_by_name(Platform::Gba, "Sonic Advance 3 (USA) [T+Rus]");
        assert_eq!(usa.first(), Some(&0x49DD_A5E6));
        let europe = crcs_by_name(Platform::Gba, "Sonic Advance 3 (Europe) (Rus)");
        assert_eq!(europe.first(), Some(&0x5BF8_3456));
    }

    #[test]
    fn a_name_without_a_region_takes_the_usa_dump_and_the_re_release_last() {
        let crcs = crcs_by_name(Platform::Gba, "Sonic_Advance_3 [rus]");
        assert_eq!(
            crcs,
            [0x49DD_A5E6, 0x5BF8_3456, 0x4375_F1D6, 0x1F36_892F],
            "USA, Europe, Japan, then the Virtual Console release"
        );
    }

    #[test]
    fn a_mark_outside_brackets_is_dropped_from_the_title() {
        let crcs = crcs_by_name(Platform::Gba, "Sonic Advance 3 RUS");
        assert_eq!(crcs.first(), Some(&0x49DD_A5E6));
        let crcs = crcs_by_name(Platform::Gba, "Sonic Advance 3 Russian v1.2");
        assert_eq!(crcs.first(), Some(&0x49DD_A5E6));
    }

    #[test]
    fn a_title_no_dump_has_finds_nothing() {
        assert!(crcs_by_name(Platform::Gba, "My Homebrew Game (USA)").is_empty());
        assert!(crcs_by_name(Platform::Gba, "(USA)").is_empty());
    }

    #[test]
    fn a_game_code_finds_the_game_a_renamed_or_trimmed_dump_was_made_from() {
        // Named nothing like No-Intro's "Adventures of Jimmy Neutron Boy Genius vs. Jimmy
        // Negatron, The", so the title finds nothing; the header's code finds both dumps.
        assert!(crcs_by_name(Platform::Gba, "Jimmy Neutron vs Jimmy Negatron").is_empty());
        let crcs = crcs_by_code(Platform::Gba, "AJXE", "Jimmy Neutron vs Jimmy Negatron");
        assert_eq!(crcs, [0xD2CE_D674]);
        let crcs = crcs_by_code(Platform::Gba, "BJNE", "Jimmy Neutron-Jet Fusion");
        assert_eq!(crcs, [0x6775_6000]);
    }

    #[test]
    fn a_code_shared_by_different_games_or_no_code_finds_nothing() {
        // Batman - Vengeance and a Quake prototype both carry ABTE.
        assert!(crcs_by_code(Platform::Gba, "ABTE", "Batman").is_empty());
        assert!(crcs_by_code(Platform::Gba, "", "Batman").is_empty());
        assert!(crcs_by_code(Platform::Gba, "ZZZZ", "Batman").is_empty());
        assert!(crcs_by_code(Platform::Gb, "AJXE", "Jimmy").is_empty());
    }

    #[test]
    fn a_game_boy_cart_on_the_color_shelf_is_found() {
        let crcs = crcs_by_name(Platform::Gbc, "Tetris (World) [T+Rus]");
        assert!(crcs.contains(&0x46DF_91AD), "{crcs:x?}");
    }
}
