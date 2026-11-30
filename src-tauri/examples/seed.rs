use accord_lib::{db::Db, synthetic};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().expect("usage: seed <db-path> [count]"));
    let count = args.next().map_or(50_000, |n| n.parse().expect("count must be a number"));
    let db = Db::open(&path).expect("open db");
    synthetic::seed(&db, count).expect("seed");
    println!("seeded {count} tracks into {}", path.display());
}
