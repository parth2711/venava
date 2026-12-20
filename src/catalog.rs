use crate::library::{Song, Source, Track, encode};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::Win32::Networking::WinHttp::*;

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
pub fn get(url: &str, limit: usize) -> Option<Vec<u8>> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    if !host.contains('.')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
    {
        return None;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide("Venava/0.2").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 12000);
        let server = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            null(),
            wide(&format!("/{path}")).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut len = 4;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut len,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            if WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as _, &mut n) == 0
                || data.len() + n as usize > limit
            {
                return None;
            }
            if n == 0 {
                return Some(data);
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
    }
}

pub fn search(term: &str) -> Option<Vec<Song>> {
    let route = if term.is_empty() {
        "trending?time=week&limit=32".to_string()
    } else {
        format!("search?query={}&limit=40", encode(term, false))
    };
    let bytes = get(
        &format!("https://api.audius.co/v1/tracks/{route}"),
        3 * 1024 * 1024,
    )?;
    parse(&bytes)
}
fn parse(bytes: &[u8]) -> Option<Vec<Song>> {
    let result: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    Some(
        result["data"]
            .as_array()?
            .iter()
            .filter_map(|v| {
                let id = v["id"].as_str()?;
                if id.is_empty()
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric())
                    || v["access"]["stream"] != true
                    || v["is_streamable"] == false
                    || v["is_stream_gated"] == true
                {
                    return None;
                }
                Some(Arc::new(Track {
                    source: Source::Audius(id.to_owned()),
                    title: v["title"].as_str()?.to_owned(),
                    artist: v["user"]["name"].as_str()?.to_owned(),
                    album: v["genre"].as_str().unwrap_or("Audius").to_string(),
                    secs: v["duration"].as_u64().unwrap_or_default(),
                }))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrestricted_only() {
        let songs = parse(
            br#"{"data":[
            {"id":"D7KyD","access":{"stream":true},"title":"One","user":{"name":"DJ"}},
            {"id":"other","access":{"stream":false},"title":"Two","user":{"name":"DJ"}},
            {"id":"../path","access":{"stream":true},"title":"Three","user":{"name":"DJ"}}
        ]}"#,
        )
        .unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(
            songs[0].uri(),
            "https://api.audius.co/v1/tracks/D7KyD/stream"
        );
    }
    #[test]
    #[ignore = "Contacts Audius"]
    fn live_catalog() {
        for term in ["", "synthwave"] {
            let songs = search(term).unwrap();
            assert!(!songs.is_empty());
            println!("{} results, first track {}", songs.len(), songs[0].title);
        }
    }
}
