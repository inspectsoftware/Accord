CREATE TABLE albums (
  id INTEGER PRIMARY KEY,
  service TEXT NOT NULL,
  service_id TEXT NOT NULL,
  title TEXT NOT NULL,
  artist_display TEXT NOT NULL,
  image_url TEXT,
  release_date TEXT,
  saved_at TEXT,
  UNIQUE (service, service_id)
);
CREATE TABLE tracks (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  artist_display TEXT NOT NULL,
  album_id INTEGER REFERENCES albums(id) ON DELETE SET NULL,
  disc_no INTEGER NOT NULL DEFAULT 1,
  track_no INTEGER NOT NULL DEFAULT 0,
  duration_ms INTEGER NOT NULL,
  isrc TEXT
);
CREATE INDEX tracks_isrc ON tracks(isrc) WHERE isrc IS NOT NULL;
CREATE INDEX tracks_album ON tracks(album_id, disc_no, track_no);
CREATE TABLE track_sources (
  track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  service TEXT NOT NULL,
  service_id TEXT NOT NULL,
  playable INTEGER NOT NULL DEFAULT 1,
  quality_note TEXT,
  PRIMARY KEY (service, service_id)
) WITHOUT ROWID;
CREATE INDEX track_sources_track ON track_sources(track_id);
CREATE TABLE library (
  track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  service TEXT NOT NULL,
  added_at TEXT NOT NULL,
  seen_gen INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (track_id, service)
) WITHOUT ROWID;
CREATE INDEX library_added ON library(service, added_at DESC);
CREATE TABLE playlists (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  origin_service TEXT,
  service_id TEXT,
  owner_name TEXT,
  image_url TEXT,
  items_readable INTEGER NOT NULL DEFAULT 1,
  editable INTEGER NOT NULL DEFAULT 0,
  is_local INTEGER NOT NULL DEFAULT 0,
  rules_json TEXT,
  sort_key INTEGER NOT NULL DEFAULT 0,
  UNIQUE (origin_service, service_id)
);
CREATE TABLE playlist_items (
  playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  added_at TEXT,
  PRIMARY KEY (playlist_id, position)
) WITHOUT ROWID;
CREATE INDEX playlist_items_track ON playlist_items(track_id);
CREATE TABLE play_history (
  id INTEGER PRIMARY KEY,
  track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  played_at TEXT NOT NULL,
  ms_played INTEGER NOT NULL
);
CREATE TABLE sync_state (
  service TEXT NOT NULL,
  resource TEXT NOT NULL,
  cursor TEXT,
  synced_at TEXT,
  PRIMARY KEY (service, resource)
) WITHOUT ROWID;
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE VIRTUAL TABLE tracks_fts USING fts5(
  title, artist_display, album,
  tokenize = 'unicode61 remove_diacritics 2',
  prefix = '1 2 3'
);
CREATE TRIGGER tracks_ai AFTER INSERT ON tracks BEGIN
  INSERT INTO tracks_fts(rowid, title, artist_display, album)
  VALUES (new.id, new.title, new.artist_display, COALESCE((SELECT title FROM albums WHERE id = new.album_id), ''));
END;
CREATE TRIGGER tracks_ad AFTER DELETE ON tracks BEGIN
  DELETE FROM tracks_fts WHERE rowid = old.id;
END;
CREATE TRIGGER tracks_au AFTER UPDATE OF title, artist_display, album_id ON tracks BEGIN
  UPDATE tracks_fts SET title = new.title, artist_display = new.artist_display,
    album = COALESCE((SELECT title FROM albums WHERE id = new.album_id), '')
  WHERE rowid = new.id;
END;
CREATE TRIGGER albums_au AFTER UPDATE OF title ON albums BEGIN
  UPDATE tracks_fts SET album = new.title WHERE rowid IN (SELECT id FROM tracks WHERE album_id = new.id);
END;
