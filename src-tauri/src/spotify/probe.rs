use super::http::{ApiError, Spotify};
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;
use specta::Type;
use std::path::PathBuf;

#[derive(Serialize, Type, Debug)]
pub struct ProbeRow {
    pub call: String,
    pub expected: String,
    pub status: u16,
    pub note: String,
}

fn probe_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.probe/spotify")
}

async fn call(spotify: &Spotify, path: &str, save_as: Option<&str>) -> Result<(u16, Value), ApiError> {
    let (status, body) = match spotify.send(Method::GET, path, None).await {
        Ok(r) => (r.status, r.body),
        Err(ApiError::Status { status, body }) => (status, body),
        Err(e) => return Err(e),
    };
    if let Some(name) = save_as {
        let dir = probe_dir();
        std::fs::create_dir_all(&dir).map_err(|e| ApiError::Network(e.to_string()))?;
        std::fs::write(dir.join(format!("{name}.json")), &body).map_err(|e| ApiError::Network(e.to_string()))?;
    }
    Ok((status, serde_json::from_str(&body).unwrap_or(Value::Null)))
}

fn has(v: &Value, pointer: &str) -> bool {
    v.pointer(pointer).is_some_and(|x| !x.is_null())
}

fn percent(part: usize, whole: usize) -> String {
    if whole == 0 { "n/a".into() } else { format!("{}%", part * 100 / whole) }
}

pub async fn run(spotify: &Spotify) -> Result<Vec<ProbeRow>, ApiError> {
    let mut rows = Vec::new();
    let mut row = |call: &str, expected: &str, status: u16, note: String| {
        rows.push(ProbeRow { call: call.into(), expected: expected.into(), status, note })
    };

    let (status, me) = call(spotify, "/me", Some("me")).await?;
    let my_id = me["id"].as_str().unwrap_or_default().to_owned();
    row(
        "GET /me",
        "200, id present, country absent",
        status,
        format!("id {}, country {}, product {}", has(&me, "/id"), has(&me, "/country"), me["product"].as_str().unwrap_or("?")),
    );

    let (status, tracks) = call(spotify, "/me/tracks?limit=50&market=from_token", Some("me_tracks")).await?;
    let items = tracks["items"].as_array().cloned().unwrap_or_default();
    let isrc = items.iter().filter(|i| has(i, "/track/external_ids/isrc")).count();
    let playable = items.iter().filter(|i| has(i, "/track/is_playable")).count();
    row(
        "GET /me/tracks?limit=50",
        "200; ISRC and is_playable coverage",
        status,
        format!(
            "{} items of {} total, ISRC {}, is_playable {}",
            items.len(),
            tracks["total"].as_u64().unwrap_or(0),
            percent(isrc, items.len()),
            percent(playable, items.len())
        ),
    );

    let (status, playlists) = call(spotify, "/me/playlists?limit=50", Some("me_playlists")).await?;
    let lists = playlists["items"].as_array().cloned().unwrap_or_default();
    let complete = lists
        .iter()
        .filter(|p| has(p, "/snapshot_id") && has(p, "/owner/id") && has(p, "/collaborative") && (has(p, "/items/total") || has(p, "/tracks/total")))
        .count();
    row(
        "GET /me/playlists",
        "200; snapshot_id, owner, collaborative, items.total",
        status,
        format!("{} playlists, {} complete", lists.len(), percent(complete, lists.len())),
    );

    let owned = lists.iter().find(|p| p["owner"]["id"].as_str() == Some(&my_id));
    let followed = lists.iter().find(|p| p["owner"]["id"].as_str().is_some_and(|o| o != my_id) && p["collaborative"] != true);
    for (label, expected, playlist, save_as) in
        [("owned", "200", owned, Some("playlist_items_owned")), ("followed", "403", followed, None)]
    {
        match playlist.and_then(|p| p["id"].as_str()) {
            Some(id) => {
                let (status, body) = call(spotify, &format!("/playlists/{id}/items?limit=5"), save_as).await?;
                let first = body.pointer("/items/0");
                let shape = match first {
                    Some(i) if has(i, "/item") => "entries use `item`",
                    Some(i) if has(i, "/track") => "entries use `track`",
                    Some(_) => "entries have neither",
                    None => "no entries",
                };
                row(&format!("GET /playlists/{{{label}}}/items"), expected, status, shape.into());
            }
            None => row(&format!("GET /playlists/{{{label}}}/items"), expected, 0, format!("no {label} playlist to test")),
        }
    }

    let (status, _) = call(spotify, "/search?q=love&type=track&limit=10", None).await?;
    row("GET /search limit=10", "200", status, String::new());
    let (status, _) = call(spotify, "/search?q=love&type=track&limit=11", None).await?;
    row("GET /search limit=11", "400", status, String::new());

    for r in &rows {
        log::info!("probe: {} expected {} got {} {}", r.call, r.expected, r.status, r.note);
    }
    Ok(rows)
}
