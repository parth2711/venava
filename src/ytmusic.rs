//! Direct YouTube Music catalog search via InnerTube JSON API + audio stream
//! resolution via yt-dlp. Zero accounts, zero API keys, zero background apps.
use crate::library::{Song, Source, Track};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::c_void,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Option<Self> {
        (!h.is_null()).then(|| Self(h))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn http_request(
    method: &str,
    url: &str,
    content_type: Option<&str>,
    body: Option<&[u8]>,
    limit: usize,
) -> Result<(u32, Vec<u8>), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Only HTTPS URLs are supported.".to_string())?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
    {
        return Err("Invalid host.".into());
    }
    let mut headers = String::new();
    if let Some(ct) = content_type {
        headers.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    let body_bytes = body.unwrap_or(&[]);
    let path_str = format!("/{path}");
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide("Venava/0.4").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))
        .ok_or_else(|| "Could not initialize HTTP session.".to_string())?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 15000);
        let server = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))
            .ok_or_else(|| "Could not connect to server.".to_string())?;
        let verb = wide(method);
        let req = Handle::new(WinHttpOpenRequest(
            server.0,
            verb.as_ptr(),
            wide(&path_str).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))
        .ok_or_else(|| "Could not open HTTP request.".to_string())?;
        let hdr_w = if headers.is_empty() {
            None
        } else {
            Some(wide(&headers))
        };
        let hdr_ptr = hdr_w.as_ref().map_or(null(), |v| v.as_ptr());
        let hdr_len = if headers.is_empty() { 0 } else { u32::MAX };
        let body_ptr = if body_bytes.is_empty() {
            null()
        } else {
            body_bytes.as_ptr().cast()
        };
        if WinHttpSendRequest(
            req.0,
            hdr_ptr,
            hdr_len,
            body_ptr,
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        ) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err("Network request failed. Check your connection.".into());
        }
        let mut status = 0u32;
        let mut len = 4u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut len,
            null_mut(),
        ) == 0
        {
            return Err("Could not read HTTP status.".into());
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return Err("Failed reading HTTP response.".into());
            }
            if n == 0 {
                break;
            }
            if data.len() + n as usize > limit {
                return Err("Response too large.".into());
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
        Ok((status, data))
    }
}

pub fn download_bytes(url: &str, limit: usize) -> Option<Vec<u8>> {
    let (status, data) = http_request("GET", url, None, None, limit).ok()?;
    (status == 200).then_some(data)
}

/// Search YouTube Music songs (official tracks, original artists, real album art).
pub fn search(query: &str) -> Result<Vec<Song>, String> {
    let term = query.trim();
    if term.is_empty() {
        return Ok(vec![]);
    }
    let payload = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20240101.01.00",
                "hl": "en",
                "gl": "IN"
            }
        },
        "query": term,
        // Songs-only filter on YouTube Music
        "params": "EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D"
    });
    let body = serde_json::to_vec(&payload).map_err(|_| "Could not encode search query.")?;
    let (status, data) = http_request(
        "POST",
        "https://music.youtube.com/youtubei/v1/search",
        Some("application/json"),
        Some(&body),
        4 * 1024 * 1024,
    )?;
    if status != 200 {
        return Err(format!("Search failed (HTTP {status})."));
    }
    let v: Value = serde_json::from_slice(&data).map_err(|_| "Invalid search response.")?;
    Ok(parse_search(&v))
}

fn parse_duration(s: &str) -> u64 {
    let mut total = 0u64;
    for part in s.trim().split(':') {
        let Ok(n) = part.parse::<u64>() else {
            return 0;
        };
        total = total.saturating_mul(60).saturating_add(n);
    }
    total
}

fn upgrade_thumb(url: &str) -> String {
    url.replace("=w120-h120", "=w360-h360")
        .replace("=w60-h60", "=w360-h360")
}

fn parse_search(v: &Value) -> Vec<Song> {
    let sections = v["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]
        ["content"]["sectionListRenderer"]["contents"]
        .as_array();
    let Some(sections) = sections else {
        return vec![];
    };
    let mut out = Vec::new();
    for section in sections {
        let Some(items) = section["musicShelfRenderer"]["contents"].as_array() else {
            continue;
        };
        for item in items {
            let r = &item["musicResponsiveListItemRenderer"];
            let Some(video_id) = r["playlistItemData"]["videoId"].as_str() else {
                continue;
            };
            if video_id.is_empty() {
                continue;
            }
            let title = r["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]
                ["runs"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_string();
            if title.is_empty() {
                continue;
            }
            let mut artist = String::new();
            let mut album = String::new();
            let mut secs = 0u64;
            if let Some(runs) =
                r["flexColumns"][1]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"]
                    .as_array()
            {
                let parts: Vec<&str> = runs
                    .iter()
                    .filter_map(|x| x["text"].as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "•" && *s != "&" && *s != ",")
                    .collect();
                if let Some(first) = parts.first() {
                    artist = (*first).to_string();
                }
                for p in parts.iter().skip(1) {
                    if p.contains(':') && p.bytes().all(|b| b.is_ascii_digit() || b == b':') {
                        secs = parse_duration(p);
                    } else if album.is_empty() && !p.to_lowercase().ends_with("plays") {
                        album = (*p).to_string();
                    }
                }
            }
            let art = r["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
                .as_array()
                .and_then(|arr| arr.last())
                .and_then(|t| t["url"].as_str())
                .map(upgrade_thumb);
            out.push(Arc::new(Track {
                source: Source::Online(video_id.to_string()),
                title,
                artist: if artist.is_empty() {
                    "Unknown artist".into()
                } else {
                    artist
                },
                album,
                secs,
                art,
            }));
        }
    }
    out
}

/// Locate yt-dlp.exe next to Venava.exe, in %LOCALAPPDATA%\Venava, or on PATH.
pub fn find_ytdlp() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let beside = dir.join("yt-dlp.exe");
        if beside.is_file() {
            return Some(beside);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("Venava").join("yt-dlp.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("yt-dlp.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

// Short-lived in-memory cache of resolved direct audio URLs (30 min TTL).
static URL_CACHE: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, (String, Instant)>> {
    URL_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn cached_stream(video_id: &str) -> Option<String> {
    let mut map = cache().lock().ok()?;
    map.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(1800));
    map.get(video_id).map(|(u, _)| u.clone())
}

pub fn invalidate_stream(video_id: &str) {
    if let Ok(mut map) = cache().lock() {
        map.remove(video_id);
    }
}

/// Resolve a YouTube Music video ID to a direct HTTPS M4A/AAC audio stream URL.
pub fn resolve_stream(video_id: &str) -> Result<String, String> {
    if !video_id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Invalid track ID.".into());
    }
    if let Some(url) = cached_stream(video_id) {
        return Ok(url);
    }
    let ytdlp = find_ytdlp()
        .ok_or_else(|| "yt-dlp.exe not found next to Venava.exe or on PATH.".to_string())?;
    let mut cmd = Command::new(ytdlp);
    cmd.args([
        "--no-warnings",
        "--no-playlist",
        "-f",
        "bestaudio[ext=m4a]/bestaudio",
        "-g",
        &format!("https://music.youtube.com/watch?v={video_id}"),
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = cmd
        .output()
        .map_err(|_| "Could not run yt-dlp.exe.".to_string())?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.lines().next().unwrap_or("Stream resolution failed.");
        return Err(msg.to_string());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let url = stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("https://"))
        .ok_or_else(|| "No playable audio stream found for this track.".to_string())?
        .to_string();
    if let Ok(mut map) = cache().lock() {
        map.insert(video_id.to_string(), (url.clone(), Instant::now()));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_duration_strings() {
        assert_eq!(parse_duration("3:22"), 202);
        assert_eq!(parse_duration("1:02:03"), 3723);
        assert_eq!(parse_duration("bad"), 0);
    }
    #[test]
    fn parses_innertube_search_item() {
        let v = json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "playlistItemData": {"videoId": "J7p4bzqLvCw"},
                                                    "flexColumns": [
                                                        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Blinding Lights"}]}}},
                                                        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                                            {"text": "The Weeknd"},
                                                            {"text": " • "},
                                                            {"text": "After Hours"},
                                                            {"text": " • "},
                                                            {"text": "3:22"}
                                                        ]}}}
                                                    ],
                                                    "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [
                                                        {"url": "https://yt3.googleusercontent.com/abc=w120-h120-l90-rj"}
                                                    ]}}}
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let songs = parse_search(&v);
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Blinding Lights");
        assert_eq!(songs[0].artist, "The Weeknd");
        assert_eq!(songs[0].album, "After Hours");
        assert_eq!(songs[0].secs, 202);
        assert_eq!(
            songs[0].art.as_deref(),
            Some("https://yt3.googleusercontent.com/abc=w360-h360-l90-rj")
        );
    }
}
