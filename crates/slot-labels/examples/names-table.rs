//! Builds `data/nointro.tsv`: every No-Intro dump's name and CRC32, so a cart whose own checksum
//! names no dump, such as a translation or a hack, can still find the label of the game it was
//! made from by its title.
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
    println!("# No-Intro dump names by platform and CRC32. Built by `task labels:names`;");
    println!("# do not edit by hand.");
    for (platform, path) in [("GB", gb), ("GBC", gbc), ("GBA", gba)] {
        let mut dumps = dat::dumps(std::path::Path::new(path));
        dumps.sort_by(|a, b| a.name.cmp(&b.name).then(a.crc.cmp(&b.crc)));
        dumps.dedup_by(|a, b| a.name == b.name && a.crc == b.crc);
        for dump in dumps {
            if dump.name.contains(['\t', '\n']) {
                continue;
            }
            println!("{platform}\t{:08X}\t{}", dump.crc, dump.name);
        }
    }
}
