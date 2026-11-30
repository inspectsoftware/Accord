use super::{AppleError, AppleMusic};
use crate::db::{Db, NewAlbum, NewTrack, upsert_track};
use rusqlite::{Transaction, params};
use serde_json::Value;
use std::sync::Arc;

pub const SERVICE: &str = "apple_music";
const PAGE_LIMIT: u32 = 100;
const CATALOG_BATCH: usize = 100;

#[derive(Debug, PartialEq)]
pub struct AppleSong {
    pub library_id: String,
    pub catalog_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub disc_no: u32,
    pub track_no: u32,
    pub duration_ms: u32,
}

impl AppleSong {
    pub fn service_id(&self) -> &str {
        self.catalog_id.as_deref().unwrap_or(&self.library_id)
    }
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

fn number(v: &Value, key: &str) -> u32 {
    v[key].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

pub fn map_library_songs(page: &Value) -> Vec<AppleSong> {
    let Some(items) = page["data"].as_array() else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| {
            let library_id = item["id"].as_str()?.to_owned();
            let a = &item["attributes"];
            let title = text(a, "name");
            if title.is_empty() {
                return None;
            }
            let catalog_id = a["playParams"]["catalogId"]
                .as_str()
                .or_else(|| item["relationships"]["catalog"]["data"][0]["id"].as_str())
                .filter(|id| !id.is_empty())
                .map(str::to_owned);
            Some(AppleSong {
                library_id,
                catalog_id,
                title,
                artist: text(a, "artistName"),
                album: text(a, "albumName"),
                disc_no: number(a, "discNumber").max(1),
                track_no: number(a, "trackNumber"),
                duration_ms: number(a, "durationInMillis"),
            })
        })
        .collect()
}

pub fn next_page(page: &Value) -> Option<String> {
    let next = page["next"].as_str()?;
    if !next.starts_with("/v1/me/library/songs") {
        return None;
    }
    Some(if next.contains("limit=") { next.to_owned() } else { format!("{next}&limit={PAGE_LIMIT}") })
}

pub fn map_isrcs(catalog: &Value) -> Vec<(String, String)> {
    catalog["data"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|s| Some((s["id"].as_str()?.to_owned(), s["attributes"]["isrc"].as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn store_songs(tx: &Transaction, songs: &[AppleSong], generation: i64) -> rusqlite::Result<()> {
    for song in songs {
        let album_key = format!("{}\u{1f}{}", song.artist, song.album);
        let track_id = upsert_track(
            tx,
            SERVICE,
            &NewTrack {
                service_id: song.service_id(),
                title: &song.title,
                artist_display: &song.artist,
                album: (!song.album.is_empty()).then(|| NewAlbum {
                    service_id: &album_key,
                    title: &song.album,
                    artist_display: &song.artist,
                    image_url: None,
                    release_date: None,
                }),
                disc_no: song.disc_no,
                track_no: song.track_no,
                duration_ms: song.duration_ms,
                isrc: None,
            },
        )?;
        tx.prepare_cached(
            "INSERT INTO library (track_id, service, added_at, seen_gen)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), ?3)
             ON CONFLICT (track_id, service) DO UPDATE SET seen_gen = excluded.seen_gen",
        )?
        .execute(params![track_id, SERVICE, generation])?;
    }
    Ok(())
}

pub fn store_isrcs(tx: &Transaction, isrcs: &[(String, String)]) -> rusqlite::Result<()> {
    for (catalog_id, isrc) in isrcs {
        tx.prepare_cached(
            "UPDATE tracks SET isrc = ?2
             WHERE id = (SELECT track_id FROM track_sources WHERE service = ?3 AND service_id = ?1) AND isrc IS NOT ?2",
        )?
        .execute(params![catalog_id, isrc, SERVICE])?;
    }
    Ok(())
}

pub fn sweep(tx: &Transaction, generation: i64) -> rusqlite::Result<usize> {
    let removed = tx.execute("DELETE FROM library WHERE service = ?1 AND seen_gen < ?2", params![SERVICE, generation])?;
    purge_orphans(tx)?;
    Ok(removed)
}

pub fn purge_service(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM library WHERE service = ?1", [SERVICE])?;
    tx.execute("DELETE FROM track_sources WHERE service = ?1", [SERVICE])?;
    purge_orphans(tx)?;
    tx.execute(
        "DELETE FROM albums WHERE service = ?1 AND id NOT IN (SELECT album_id FROM tracks WHERE album_id IS NOT NULL)",
        [SERVICE],
    )?;
    Ok(())
}

fn purge_orphans(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM tracks WHERE id NOT IN (SELECT track_id FROM library)
           AND id NOT IN (SELECT track_id FROM playlist_items)
           AND id NOT IN (SELECT track_id FROM play_history)
           AND id NOT IN (SELECT track_id FROM track_sources WHERE service <> ?1)",
        [SERVICE],
    )?;
    Ok(())
}

#[derive(Debug, Default, PartialEq)]
pub struct SyncReport {
    pub songs: usize,
    pub removed: usize,
    pub isrcs: usize,
}

pub type Alive = Arc<dyn Fn() -> bool + Send + Sync>;

async fn write<T: Send + 'static>(
    db: &Arc<Db>,
    alive: &Alive,
    f: impl FnOnce(&Transaction) -> rusqlite::Result<T> + Send + 'static,
) -> Result<T, AppleError> {
    let (db, alive) = (Arc::clone(db), Arc::clone(alive));
    tauri::async_runtime::spawn_blocking(move || db.write(|tx| if alive() { f(tx).map(Some) } else { Ok(None) }))
        .await
        .map_err(|e| AppleError::Network(e.to_string()))?
        .map_err(|e| AppleError::Network(format!("database: {e}")))?
        .ok_or(AppleError::NotConnected)
}

pub fn next_generation(tx: &Transaction, now: i64) -> rusqlite::Result<i64> {
    let highest: i64 =
        tx.query_row("SELECT COALESCE(MAX(seen_gen), 0) FROM library WHERE service = ?1", [SERVICE], |r| r.get(0))?;
    Ok(now.max(highest + 1))
}

pub async fn run(apple: &AppleMusic, db: &Arc<Db>, now: i64, alive: Alive, on_progress: impl Fn(usize)) -> Result<SyncReport, AppleError> {
    let generation = write(db, &alive, move |tx| next_generation(tx, now)).await?;
    let mut report = SyncReport::default();
    let mut catalog_ids = Vec::new();
    let mut path = Some(format!("/v1/me/library/songs?limit={PAGE_LIMIT}"));
    while let Some(current) = path {
        let page = apple.get(&current).await?;
        let songs = map_library_songs(&page);
        report.songs += songs.len();
        catalog_ids.extend(songs.iter().filter_map(|s| s.catalog_id.clone()));
        write(db, &alive, move |tx| store_songs(tx, &songs, generation)).await?;
        on_progress(report.songs);
        path = next_page(&page);
    }
    report.removed = write(db, &alive, move |tx| sweep(tx, generation)).await?;
    on_progress(report.songs);

    let storefront = apple.get("/v1/me/storefront").await?;
    let Some(storefront) = storefront["data"][0]["id"].as_str().map(str::to_owned) else { return Ok(report) };
    for batch in catalog_ids.chunks(CATALOG_BATCH) {
        let ids = batch.join(",");
        let catalog = apple.get(&format!("/v1/catalog/{storefront}/songs?ids={ids}")).await?;
        let isrcs = map_isrcs(&catalog);
        report.isrcs += isrcs.len();
        write(db, &alive, move |tx| store_isrcs(tx, &isrcs)).await?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::temp_db;
    use serde_json::json;

    fn page() -> Value {
        json!({
            "next": "/v1/me/library/songs?offset=100",
            "meta": { "total": 3 },
            "data": [
                { "id": "i.AAA", "type": "library-songs", "attributes": {
                    "name": "Hoppípolla", "artistName": "Sigur Rós", "albumName": "Takk...",
                    "discNumber": 1, "trackNumber": 3, "durationInMillis": 268000,
                    "playParams": { "id": "i.AAA", "kind": "song", "isLibrary": true, "catalogId": "1442853361" } } },
                { "id": "i.BBB", "type": "library-songs", "attributes": {
                    "name": "Home demo", "artistName": "Me", "albumName": "",
                    "durationInMillis": 60000, "playParams": { "id": "i.BBB", "kind": "song", "isLibrary": true } } },
                { "id": "i.CCC", "type": "library-songs", "attributes": { "name": "" } }
            ]
        })
    }

    #[test]
    fn maps_library_songs() {
        let songs = map_library_songs(&page());
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].service_id(), "1442853361");
        assert_eq!(songs[0].track_no, 3);
        assert_eq!(songs[1].service_id(), "i.BBB");
        assert_eq!(songs[1].disc_no, 1);
        assert!(map_library_songs(&json!({})).is_empty());
    }

    #[test]
    fn pages_only_within_the_library() {
        assert_eq!(next_page(&page()).as_deref(), Some("/v1/me/library/songs?offset=100&limit=100"));
        assert_eq!(next_page(&json!({"next": "/v1/me/library/songs?offset=200&limit=100"})).as_deref(), Some("/v1/me/library/songs?offset=200&limit=100"));
        assert_eq!(next_page(&json!({"next": "https://evil.example/x"})), None);
        assert_eq!(next_page(&json!({})), None);
    }

    #[test]
    fn stores_sweeps_and_enriches() {
        let (_d, db) = temp_db();
        db.write(|tx| store_songs(tx, &map_library_songs(&page()), 1)).unwrap();
        db.write(|tx| store_isrcs(tx, &map_isrcs(&json!({"data": [{"id": "1442853361", "attributes": {"isrc": "GBAAA0500123"}}]}))))
            .unwrap();
        let snap = db.read(crate::db::snapshot).unwrap();
        assert_eq!(snap.ids.len(), 2);
        assert_eq!(snap.services, vec![crate::db::SERVICE_APPLE_MUSIC; 2]);
        let isrc: Option<String> = db.read(|c| c.query_row("SELECT isrc FROM tracks WHERE title = 'Hoppípolla'", [], |r| r.get(0))).unwrap();
        assert_eq!(isrc.as_deref(), Some("GBAAA0500123"));

        let first_added: String = db.read(|c| c.query_row("SELECT added_at FROM library l JOIN tracks t ON t.id = l.track_id WHERE t.title = 'Hoppípolla'", [], |r| r.get(0))).unwrap();
        let only_first = vec![map_library_songs(&page()).remove(0)];
        db.write(|tx| store_songs(tx, &only_first, 2)).unwrap();
        assert_eq!(db.write(|tx| sweep(tx, 2)).unwrap(), 1);
        let left = db.read(crate::db::snapshot).unwrap();
        assert_eq!(left.titles, vec!["Hoppípolla".to_string()]);
        let still_added: String = db.read(|c| c.query_row("SELECT added_at FROM library l JOIN tracks t ON t.id = l.track_id WHERE t.title = 'Hoppípolla'", [], |r| r.get(0))).unwrap();
        assert_eq!(first_added, still_added);
    }

    #[test]
    fn generations_only_move_forward() {
        let (_d, db) = temp_db();
        assert_eq!(db.write(|tx| next_generation(tx, 100)).unwrap(), 100);
        db.write(|tx| store_songs(tx, &map_library_songs(&page()), 500)).unwrap();
        assert_eq!(db.write(|tx| next_generation(tx, 100)).unwrap(), 501);
        assert_eq!(db.write(|tx| next_generation(tx, 900)).unwrap(), 900);
    }

    #[test]
    fn resync_keeps_known_isrcs() {
        let (_d, db) = temp_db();
        db.write(|tx| store_songs(tx, &map_library_songs(&page()), 1)).unwrap();
        db.write(|tx| store_isrcs(tx, &[("1442853361".into(), "GBAAA0500123".into())])).unwrap();
        db.write(|tx| store_songs(tx, &map_library_songs(&page()), 2)).unwrap();
        let isrc: Option<String> =
            db.read(|c| c.query_row("SELECT isrc FROM tracks WHERE title = 'Hoppípolla'", [], |r| r.get(0))).unwrap();
        assert_eq!(isrc.as_deref(), Some("GBAAA0500123"));
    }

    #[test]
    fn purge_keeps_other_services() {
        let (_d, db) = temp_db();
        crate::synthetic::seed(&db, 3).unwrap();
        db.write(|tx| store_songs(tx, &map_library_songs(&page()), 1)).unwrap();
        db.write(purge_service).unwrap();
        let snap = db.read(crate::db::snapshot).unwrap();
        assert_eq!(snap.ids.len(), 3);
        assert!(snap.services.iter().all(|s| *s == crate::db::SERVICE_SPOTIFY));
        let apple_albums: i64 = db.read(|c| c.query_row("SELECT count(*) FROM albums WHERE service = 'apple_music'", [], |r| r.get(0))).unwrap();
        assert_eq!(apple_albums, 0);
    }
}
