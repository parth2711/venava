//! Keep short-lived Audius redirects in memory. These are addresses, not
//! media buffers. Playback always falls back to Audius if one is stale.
use crate::{
    catalog,
    library::{Song, Source},
};
use std::{
    sync::{
        Mutex, OnceLock,
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

struct Route {
    id: String,
    uri: String,
    created: Instant,
}
static ROUTES: Mutex<Vec<Route>> = Mutex::new(Vec::new());
static PENDING: OnceLock<SyncSender<Song>> = OnceLock::new();

fn cached(id: &str) -> Option<String> {
    let mut routes = ROUTES.lock().ok()?;
    routes.retain(|r| r.created.elapsed() < Duration::from_secs(240));
    routes.iter().find(|r| r.id == id).map(|r| r.uri.clone())
}
pub fn prepared(t: &Song) -> Option<String> {
    if let Source::Audius(id) = &t.source {
        cached(id)
    } else {
        None
    }
}
fn address(bytes: &[u8]) -> Option<String> {
    let data: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let url = data["data"].as_str()?;
    let (host, rest) = url.strip_prefix("https://")?.split_once('/')?;
    if !host.ends_with(".audius.co")
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || !rest.starts_with("tracks/")
    {
        return None;
    }
    Some(url.to_owned())
}
pub fn resolve(t: &Song) {
    let Source::Audius(id) = &t.source else {
        return;
    };
    if cached(id).is_some() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return;
    }
    let Some(uri) =
        catalog::get(&format!("{}?no_redirect=true", t.uri()), 8192).and_then(|b| address(&b))
    else {
        return;
    };
    if let Ok(mut routes) = ROUTES.lock() {
        if routes.len() == 6 {
            routes.remove(0);
        }
        routes.push(Route {
            id: id.clone(),
            uri,
            created: Instant::now(),
        });
    }
}
pub fn prepare(t: &Song) {
    if !matches!(t.source, Source::Audius(_)) || prepared(t).is_some() {
        return;
    }
    let queue = PENDING.get_or_init(|| {
        let (tx, rx) = sync_channel::<Song>(2);
        std::thread::spawn(move || {
            for song in rx {
                resolve(&song)
            }
        });
        tx
    });
    let _ = queue.try_send(t.clone());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redirects_are_limited_to_media() {
        assert!(
            address(br#"{"data":"https://creatornode.audius.co/tracks/cidstream/abc?ts=123"}"#)
                .is_some()
        );
        for url in [
            "file:///music.mp3",
            "https://example.org/tracks/x",
            "https://audius.co@host.audius.co/tracks/x",
            "https://node.audius.co/page",
            "http://node.audius.co/tracks/x",
        ] {
            assert!(address(format!(r#"{{"data":"{url}"}}"#).as_bytes()).is_none())
        }
    }
}
