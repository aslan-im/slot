//! Builds `data/nointro.tsv`: every No-Intro dump's name, CRC32 and game code, so a cart whose
//! own checksum names no dump, such as a translation, a hack or a trimmed dump, can still find the
//! label of the game it was made from by the code in its header or by its title.
//!
//!     names-table GB.dat GBC.dat GBA.dat > data/nointro.tsv
//!
//! The dats are libretro-database's metadat/no-intro files. `task labels:names` fetches them.
#[path = "shared/dat.rs"]
mod dat;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [gb, gbc, gba] = args.as_slice() else {
        eprintln!("usage: names-table GB.dat GBC.dat GBA.dat");
        std::process::exit(2);
    };
    println!("# No-Intro dumps: platform, CRC32, game code (may be empty), name. Built by");
    println!("# `task labels:names`; do not edit by hand.");
    for (platform, path) in [("GB", gb), ("GBC", gbc), ("GBA", gba)] {
        let mut dumps = dat::dumps(std::path::Path::new(path));
        dumps.sort_by(|a, b| a.name.cmp(&b.name).then(a.crc.cmp(&b.crc)));
        dumps.dedup_by(|a, b| a.name == b.name && a.crc == b.crc);
        for dump in dumps {
            if dump.name.contains(['\t', '\n']) || dump.serial.contains(['\t', '\n']) {
                continue;
            }
            println!(
                "{platform}\t{:08X}\t{}\t{}",
                dump.crc, dump.serial, dump.name
            );
        }
    }
}
