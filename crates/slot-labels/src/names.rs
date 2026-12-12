//! No-Intro dumps by title. A translation, a hack or a bad dump has a checksum no dump has, so its
//! label is the one of the game it was made from, found by the title in its filename.
use std::collections::HashMap;
use std::sync::OnceLock;

use slot_store::Platform;

use crate::source::title;

const TABLE: &str = include_str!("../data/nointro.tsv");

type Dumps = Vec<(u32, &'static str)>;

fn table() -> &'static HashMap<(&'static str, String), Dumps> {
    static TITLES: OnceLock<HashMap<(&'static str, String), Dumps>> = OnceLock::new();
    TITLES.get_or_init(|| {
        let mut titles: HashMap<(&'static str, String), Dumps> = HashMap::new();
        for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.splitn(3, '\t');
            let (Some(platform), Some(crc), Some(name)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let Ok(crc) = u32::from_str_radix(crc, 16) else {
                continue;
            };
            titles
                .entry((platform, title(name)))
                .or_default()
                .push((crc, name));
        }
        titles
    })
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
    let own: Vec<String> = tags(stem)
        .into_iter()
        .filter(|t| REGIONS.contains(&t.as_str()))
        .collect();
    let title = title(stem);
    let words: Vec<&str> = title.split(' ').filter(|w| !w.is_empty()).collect();
    for drop in 0..=words.len().saturating_sub(KEPT_WORDS) {
        let wanted = words[..words.len() - drop].join(" ");
        if wanted.is_empty() {
            break;
        }
        let mut ranked = Vec::new();
        for (shelf, name) in platforms(platform).iter().enumerate() {
            for (crc, dump) in table().get(&(*name, wanted.clone())).into_iter().flatten() {
                ranked.push(((shelf, tier(dump, &own)), dump, *crc));
            }
        }
        if ranked.is_empty() {
            continue;
        }
        ranked.sort();
        let mut out: Vec<u32> = Vec::new();
        for (_, _, crc) in ranked {
            if !out.contains(&crc) {
                out.push(crc);
            }
        }
        return out;
    }
    Vec::new()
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
    fn a_game_boy_cart_on_the_color_shelf_is_found() {
        let crcs = crcs_by_name(Platform::Gbc, "Tetris (World) [T+Rus]");
        assert!(crcs.contains(&0x46DF_91AD), "{crcs:x?}");
    }
}
