use rusqlite::{Connection, OptionalExtension, Transaction, params};
use rusqlite_migration::{M, Migrations};
use serde::Serialize;
use specta::Type;
use std::path::Path;
use std::sync::Mutex;

const MIGRATIONS: &[M] = &[M::up(include_str!("../migrations/001_init.sql"))];

pub type BoxError = Box<dyn std::error::Error>;

pub struct Db {
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
}

pub struct NewAlbum<'a> {
    pub service_id: &'a str,
    pub title: &'a str,
    pub artist_display: &'a str,
    pub image_url: Option<&'a str>,
    pub release_date: Option<&'a str>,
}

pub struct NewTrack<'a> {
    pub service_id: &'a str,
    pub title: &'a str,
    pub artist_display: &'a str,
    pub album: Option<NewAlbum<'a>>,
    pub disc_no: u32,
    pub track_no: u32,
    pub duration_ms: u32,
    pub isrc: Option<&'a str>,
}

#[derive(Serialize, Type, Default, Debug)]
pub struct Snapshot {
    pub ids: Vec<u32>,
    pub titles: Vec<String>,
    pub artists: Vec<String>,
    pub albums: Vec<String>,
    pub durations: Vec<u32>,
    pub liked: Vec<bool>,
    pub services: Vec<u8>,
}

pub const SERVICE_SPOTIFY: u8 = 1;
pub const SERVICE_APPLE_MUSIC: u8 = 2;

fn open_conn(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=2000;",
    )?;
    Ok(conn)
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, BoxError> {
        let mut writer = open_conn(path)?;
        Migrations::from_slice(MIGRATIONS).to_latest(&mut writer)?;
        let reader = open_conn(path)?;
        Ok(Self { writer: Mutex::new(writer), reader: Mutex::new(reader) })
    }

    pub fn write<T>(&self, f: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        let mut conn = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        f(&self.reader.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

pub fn upsert_album(tx: &Transaction, service: &str, a: &NewAlbum) -> rusqlite::Result<i64> {
    let changed = tx
        .prepare_cached(
            "INSERT INTO albums (service, service_id, title, artist_display, image_url, release_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (service, service_id) DO UPDATE SET
               title = excluded.title, artist_display = excluded.artist_display,
               image_url = excluded.image_url, release_date = excluded.release_date
             WHERE title IS NOT excluded.title OR artist_display IS NOT excluded.artist_display
               OR image_url IS NOT excluded.image_url OR release_date IS NOT excluded.release_date
             RETURNING id",
        )?
        .query_row(params![service, a.service_id, a.title, a.artist_display, a.image_url, a.release_date], |r| r.get(0))
        .optional()?;
    match changed {
        Some(id) => Ok(id),
        None => tx
            .prepare_cached("SELECT id FROM albums WHERE service = ?1 AND service_id = ?2")?
            .query_row(params![service, a.service_id], |r| r.get(0)),
    }
}

pub fn upsert_track(tx: &Transaction, service: &str, t: &NewTrack) -> rusqlite::Result<i64> {
    let album_id = t.album.as_ref().map(|a| upsert_album(tx, service, a)).transpose()?;
    let existing: Option<i64> = tx
        .prepare_cached("SELECT track_id FROM track_sources WHERE service = ?1 AND service_id = ?2")?
        .query_row(params![service, t.service_id], |r| r.get(0))
        .optional()?;
    match existing {
        Some(id) => {
            tx.prepare_cached(
                "UPDATE tracks SET title = ?1, artist_display = ?2, album_id = ?3, disc_no = ?4,
                   track_no = ?5, duration_ms = ?6, isrc = COALESCE(?7, isrc)
                 WHERE id = ?8 AND (title IS NOT ?1 OR artist_display IS NOT ?2 OR album_id IS NOT ?3
                   OR disc_no IS NOT ?4 OR track_no IS NOT ?5 OR duration_ms IS NOT ?6
                   OR (?7 IS NOT NULL AND isrc IS NOT ?7))",
            )?
            .execute(params![t.title, t.artist_display, album_id, t.disc_no, t.track_no, t.duration_ms, t.isrc, id])?;
            Ok(id)
        }
        None => {
            tx.prepare_cached(
                "INSERT INTO tracks (title, artist_display, album_id, disc_no, track_no, duration_ms, isrc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![t.title, t.artist_display, album_id, t.disc_no, t.track_no, t.duration_ms, t.isrc])?;
            let id = tx.last_insert_rowid();
            tx.prepare_cached("INSERT INTO track_sources (track_id, service, service_id) VALUES (?1, ?2, ?3)")?
                .execute(params![id, service, t.service_id])?;
            Ok(id)
        }
    }
}

pub fn save_to_library(tx: &Transaction, track_id: i64, service: &str, added_at: &str, generation: i64) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "INSERT INTO library (track_id, service, added_at, seen_gen) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (track_id, service) DO UPDATE SET added_at = excluded.added_at, seen_gen = excluded.seen_gen",
    )?
    .execute(params![track_id, service, added_at, generation])?;
    Ok(())
}

pub fn snapshot(conn: &Connection) -> rusqlite::Result<Snapshot> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, t.title, t.artist_display, COALESCE(a.title, ''), t.duration_ms,
                EXISTS (SELECT 1 FROM library l WHERE l.track_id = t.id),
                (SELECT COALESCE(SUM(DISTINCT CASE s.service WHEN 'spotify' THEN ?1 WHEN 'apple_music' THEN ?2 ELSE 0 END), 0)
                 FROM track_sources s WHERE s.track_id = t.id)
         FROM tracks t LEFT JOIN albums a ON a.id = t.album_id ORDER BY t.id",
    )?;
    let mut s = Snapshot::default();
    let mut rows = stmt.query([SERVICE_SPOTIFY, SERVICE_APPLE_MUSIC])?;
    while let Some(r) = rows.next()? {
        s.ids.push(r.get(0)?);
        s.titles.push(r.get(1)?);
        s.artists.push(r.get(2)?);
        s.albums.push(r.get(3)?);
        s.durations.push(r.get(4)?);
        s.liked.push(r.get(5)?);
        s.services.push(r.get(6)?);
    }
    Ok(s)
}

pub fn liked_ids(conn: &Connection) -> rusqlite::Result<Vec<u32>> {
    conn.prepare_cached("SELECT track_id FROM library ORDER BY added_at DESC, track_id DESC")?
        .query_map([], |r| r.get(0))?
        .collect()
}

pub fn service_id(conn: &Connection, track_id: u32, service: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached("SELECT service_id FROM track_sources WHERE track_id = ?1 AND service = ?2")?
        .query_row(params![track_id, service], |r| r.get(0))
        .optional()
}

pub fn kv_get(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached("SELECT value FROM kv WHERE key = ?1")?.query_row([key], |r| r.get(0)).optional()
}

pub fn kv_set(tx: &Transaction, key: &str, value: &str) -> rusqlite::Result<()> {
    tx.prepare_cached("INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value")?
        .execute([key, value])?;
    Ok(())
}

pub fn kv_delete_prefix(tx: &Transaction, prefix: &str) -> rusqlite::Result<()> {
    tx.prepare_cached("DELETE FROM kv WHERE substr(key, 1, length(?1)) = ?1")?.execute([prefix])?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn temp_db() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("t.db")).unwrap();
        (dir, db)
    }

    fn track<'a>(id: &'a str, title: &'a str, album: &'a str) -> NewTrack<'a> {
        NewTrack {
            service_id: id,
            title,
            artist_display: "Björk",
            album: Some(NewAlbum { service_id: "al1", title: album, artist_display: "Björk", image_url: None, release_date: None }),
            disc_no: 1,
            track_no: 1,
            duration_ms: 1000,
            isrc: None,
        }
    }

    fn fts_rows(db: &Db, q: &str) -> Vec<i64> {
        db.read(|c| {
            c.prepare("SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?1")?
                .query_map([q], |r| r.get(0))?
                .collect()
        })
        .unwrap()
    }

    #[test]
    fn migration_is_reentrant() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        drop(Db::open(&path).unwrap());
        Db::open(&path).unwrap();
    }

    #[test]
    fn upsert_is_idempotent_and_keeps_fts_in_sync() {
        let (_d, db) = temp_db();
        let id = db.write(|tx| upsert_track(tx, "spotify", &track("t1", "Joga", "Homogenic"))).unwrap();
        let again = db.write(|tx| upsert_track(tx, "spotify", &track("t1", "Joga", "Homogenic"))).unwrap();
        assert_eq!(id, again);
        assert_eq!(fts_rows(&db, "joga"), vec![id]);
        assert_eq!(fts_rows(&db, "homogenic"), vec![id]);
        assert_eq!(fts_rows(&db, "bjork"), vec![id]);

        db.write(|tx| upsert_track(tx, "spotify", &track("t1", "Jóga", "Homogenic"))).unwrap();
        assert_eq!(fts_rows(&db, "joga"), vec![id]);

        db.write(|tx| upsert_track(tx, "spotify", &track("t1", "Hunter", "Homogenic (Remastered)"))).unwrap();
        assert!(fts_rows(&db, "joga").is_empty());
        assert_eq!(fts_rows(&db, "hunter"), vec![id]);
        assert_eq!(fts_rows(&db, "remastered"), vec![id]);
    }

    #[test]
    fn unchanged_upsert_writes_nothing() {
        let (_d, db) = temp_db();
        db.write(|tx| upsert_track(tx, "spotify", &track("t1", "Joga", "Homogenic"))).unwrap();
        let writes = db
            .write(|tx| {
                let before: i64 = tx.query_row("SELECT total_changes()", [], |r| r.get(0))?;
                upsert_track(tx, "spotify", &track("t1", "Joga", "Homogenic"))?;
                let after: i64 = tx.query_row("SELECT total_changes()", [], |r| r.get(0))?;
                Ok(after - before)
            })
            .unwrap();
        assert_eq!(writes, 0);
    }

    #[test]
    fn album_rename_updates_fts_and_deletes_cascade() {
        let (_d, db) = temp_db();
        let id = db.write(|tx| upsert_track(tx, "spotify", &track("t1", "Joga", "Homogenic"))).unwrap();
        db.write(|tx| tx.execute("UPDATE albums SET title = 'Vespertine'", [])).unwrap();
        assert_eq!(fts_rows(&db, "vespertine"), vec![id]);

        db.write(|tx| {
            save_to_library(tx, id, "spotify", "2026-01-01T00:00:00Z", 1)?;
            tx.execute("DELETE FROM albums", [])
        })
        .unwrap();
        let album: Option<i64> = db.read(|c| c.query_row("SELECT album_id FROM tracks", [], |r| r.get(0))).unwrap();
        assert_eq!(album, None);

        db.write(|tx| tx.execute("DELETE FROM tracks", [])).unwrap();
        let left: i64 = db
            .read(|c| {
                c.query_row("SELECT (SELECT count(*) FROM library) + (SELECT count(*) FROM track_sources)", [], |r| r.get(0))
            })
            .unwrap();
        assert_eq!(left, 0);
        assert!(fts_rows(&db, "joga").is_empty());
    }

    #[test]
    fn kv_roundtrip_and_prefix_delete() {
        let (_d, db) = temp_db();
        db.write(|tx| {
            kv_set(tx, "spotify.a", "1")?;
            kv_set(tx, "spotify.a", "2")?;
            kv_set(tx, "spotify_b", "3")?;
            kv_set(tx, "other", "4")
        })
        .unwrap();
        assert_eq!(db.read(|c| kv_get(c, "spotify.a")).unwrap().as_deref(), Some("2"));
        db.write(|tx| kv_delete_prefix(tx, "spotify.")).unwrap();
        assert_eq!(db.read(|c| kv_get(c, "spotify.a")).unwrap(), None);
        assert_eq!(db.read(|c| kv_get(c, "spotify_b")).unwrap().as_deref(), Some("3"));
        assert_eq!(db.read(|c| kv_get(c, "other")).unwrap().as_deref(), Some("4"));
    }

    #[test]
    fn snapshot_and_liked_order() {
        let (_d, db) = temp_db();
        db.write(|tx| {
            let a = upsert_track(tx, "spotify", &track("t1", "Joga", "Homogenic"))?;
            let b = upsert_track(tx, "spotify", &track("t2", "Hunter", "Homogenic"))?;
            upsert_track(tx, "spotify", &track("t3", "Bachelorette", "Homogenic"))?;
            save_to_library(tx, a, "spotify", "2026-01-01T00:00:00Z", 1)?;
            save_to_library(tx, b, "spotify", "2026-02-01T00:00:00Z", 1)
        })
        .unwrap();
        let s = db.read(snapshot).unwrap();
        assert_eq!(s.ids, vec![1, 2, 3]);
        assert_eq!(s.liked, vec![true, true, false]);
        assert_eq!(s.services, vec![SERVICE_SPOTIFY; 3]);
        db.write(|tx| tx.execute("INSERT INTO track_sources (track_id, service, service_id) VALUES (1, 'apple_music', 'am1')", []))
            .unwrap();
        assert_eq!(db.read(snapshot).unwrap().services[0], SERVICE_SPOTIFY | SERVICE_APPLE_MUSIC);
        assert_eq!(s.albums[0], "Homogenic");
        assert_eq!(db.read(liked_ids).unwrap(), vec![2, 1]);
    }
}
