use crate::db::{Db, NewAlbum, NewTrack, save_to_library, upsert_track};

const ARTISTS: &[&str] = &[
    "Beyoncé", "Sigur Rós", "Björk", "Mötley Crüe", "AC/DC", "Röyksopp", "Daft Punk", "Nina Simone",
    "Radiohead", "Ólafur Arnalds", "The Beatles", "Kendrick Lamar", "Hiromi", "Rosalía", "Massive Attack",
];
const WORDS: &[&str] = &[
    "love", "night", "blue", "river", "fire", "dream", "city", "light", "ghost", "summer", "gold", "heart",
    "storm", "echo", "midnight", "silver", "wild", "ocean", "shadow", "dawn", "glass", "paper", "electric", "velvet",
];

pub fn seed(db: &Db, n: usize) -> rusqlite::Result<()> {
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    db.write(|tx| {
        for i in 0..n {
            let album_no = i / 12;
            let artist = ARTISTS[album_no % ARTISTS.len()];
            let title = format!("{} {} {i}", WORDS[next() % WORDS.len()], WORDS[next() % WORDS.len()]);
            let album_title = format!("{} {album_no}", WORDS[album_no % WORDS.len()]);
            let service_id = format!("track{i}");
            let album_id = format!("album{album_no}");
            let id = upsert_track(
                tx,
                "spotify",
                &NewTrack {
                    service_id: &service_id,
                    title: &title,
                    artist_display: artist,
                    album: Some(NewAlbum {
                        service_id: &album_id,
                        title: &album_title,
                        artist_display: artist,
                        image_url: None,
                        release_date: None,
                    }),
                    disc_no: 1,
                    track_no: (i % 12 + 1) as u32,
                    duration_ms: 120_000 + (next() % 240_000) as u32,
                    isrc: None,
                },
            )?;
            save_to_library(tx, id, "spotify", &format!("2026-01-01T00:00:00.{:09}Z", n - i), 1)?;
        }
        tx.execute("INSERT INTO tracks_fts(tracks_fts) VALUES ('optimize')", [])?;
        Ok(())
    })
}
