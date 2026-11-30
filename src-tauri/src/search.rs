use rusqlite::{Connection, params};

const MIN_RANKED_TOKEN_CHARS: usize = 3;

fn tokens(input: &str) -> Vec<String> {
    input
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn fts_query(input: &str) -> Option<String> {
    let tokens = tokens(input);
    (!tokens.is_empty()).then(|| tokens.iter().map(|t| format!("\"{t}\"*")).collect::<Vec<_>>().join(" "))
}

pub fn search(conn: &Connection, input: &str, limit: u32) -> rusqlite::Result<Vec<u32>> {
    let Some(query) = fts_query(input) else { return Ok(Vec::new()) };
    let too_broad_to_rank = tokens(input).iter().all(|t| t.chars().count() < MIN_RANKED_TOKEN_CHARS);
    let sql = if too_broad_to_rank {
        "SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?1 ORDER BY rowid LIMIT ?2"
    } else {
        "SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?1 ORDER BY rank LIMIT ?2"
    };
    conn.prepare_cached(sql)?.query_map(params![query, limit], |r| r.get(0))?.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::temp_db;
    use crate::synthetic;
    use std::time::{Duration, Instant};

    #[test]
    fn query_building() {
        assert_eq!(fts_query(""), None);
        assert_eq!(fts_query("  /- "), None);
        assert_eq!(fts_query("AC/DC"), Some("\"ac\"* \"dc\"*".into()));
        assert_eq!(fts_query("he said \"hi\" -x: (y*"), Some("\"he\"* \"said\"* \"hi\"* \"x\"* \"y\"*".into()));
        assert_eq!(fts_query("Beyoncé"), Some("\"beyoncé\"*".into()));
    }

    #[test]
    fn finds_across_diacritics_and_prefixes() {
        let (_d, db) = temp_db();
        synthetic::seed(&db, 500).unwrap();
        db.read(|c| {
            for q in ["beyonce", "Beyoncé", "sigur ro", "ac/dc", "b", "motley crue"] {
                assert!(!search(c, q, 200)?.is_empty(), "no hits for {q}");
            }
            assert!(search(c, "", 200)?.is_empty());
            assert!(search(c, "zzzzqqq", 200)?.is_empty());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    #[ignore]
    fn bench_search_50k() {
        let (_d, db) = temp_db();
        synthetic::seed(&db, 50_000).unwrap();
        let started = Instant::now();
        let snap = db.read(crate::db::snapshot).unwrap();
        let snapshot_ms = started.elapsed().as_millis();
        assert_eq!(snap.ids.len(), 50_000);
        println!("snapshot: {snapshot_ms} ms");
        let mut slow = Vec::new();
        db.read(|c| {
            for q in ["b", "be", "beyo", "sigur ros", "love night", "a", "the", "l", "lo", "lov", "love n"] {
                let mut times: Vec<Duration> = (0..100)
                    .map(|_| {
                        let t = Instant::now();
                        search(c, q, 200).unwrap();
                        t.elapsed()
                    })
                    .collect();
                times.sort();
                let p95 = times[94];
                println!("{q:>10}: p95 {p95:?}");
                if p95 >= Duration::from_millis(5) {
                    slow.push(q);
                }
            }
            Ok(())
        })
        .unwrap();
        assert!(slow.is_empty(), "over budget: {slow:?}");
        assert!(snapshot_ms < 80, "snapshot {snapshot_ms} ms");
    }
}
