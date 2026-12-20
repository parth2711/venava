//! Official Spotify Web API client using OAuth 2.0 PKCE.
//! No client secret is needed. Tokens are stored in %LOCALAPPDATA%\Venava\spotify.json.
use crate::{
    draw::wide,
    library::{Song, Source, Track, encode},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    ffi::c_void,
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Networking::WinHttp::*,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

pub const REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
const SCOPES: &str = "user-read-private user-read-playback-state user-modify-playback-state user-read-currently-playing user-library-read user-library-modify user-read-recently-played playlist-read-private playlist-read-collaborative";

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

pub fn http_request(
    method: &str,
    url: &str,
    auth_bearer: Option<&str>,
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
    if let Some(token) = auth_bearer {
        headers.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if let Some(ct) = content_type {
        headers.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    let body_bytes = body.unwrap_or(&[]);
    let path_str = format!("/{path}");
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide("Venava/0.3").as_ptr(),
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
    let (status, data) = http_request("GET", url, None, None, None, limit).ok()?;
    (status == 200).then_some(data)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Minimal pure-Rust SHA-256 (FIPS 180-4) for PKCE S256 challenge.
fn sha256(msg: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut data = msg.to_vec();
    let bit_len = (msg.len() as u64) * 8;
    data.push(0x80);
    while (data.len() % 64) != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h = [
            h[0].wrapping_add(a),
            h[1].wrapping_add(b),
            h[2].wrapping_add(c),
            h[3].wrapping_add(d),
            h[4].wrapping_add(e),
            h[5].wrapping_add(f),
            h[6].wrapping_add(g),
            h[7].wrapping_add(hh),
        ];
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64url(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(input.len() * 4 / 3 + 2);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        }
    }
    out
}

fn random_bytes(len: usize) -> Vec<u8> {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = Vec::with_capacity(len);
    let mut i = 0u64;
    while out.len() < len {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        );
        out.extend_from_slice(&h.finish().to_le_bytes());
        i += 1;
    }
    out.truncate(len);
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Auth {
    pub client_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub product: String,
}

impl Auth {
    pub fn is_connected(&self) -> bool {
        !self.client_id.is_empty() && !self.refresh_token.is_empty()
    }
    fn path() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Venava")
            .join("spotify.json")
    }
    pub fn load() -> Self {
        fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, path)
    }
    pub fn clear() {
        let _ = fs::remove_file(Self::path());
    }
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub art: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PlaybackState {
    pub playing: bool,
    pub progress_secs: f64,
    pub duration_secs: f64,
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: bool,
    pub device_name: String,
    pub track: Option<Song>,
}

#[derive(Clone)]
pub struct Client {
    auth: Arc<Mutex<Auth>>,
}

impl Client {
    pub fn new(auth: Auth) -> Self {
        Self {
            auth: Arc::new(Mutex::new(auth)),
        }
    }
    pub fn auth(&self) -> Auth {
        self.auth.lock().unwrap().clone()
    }
    pub fn set_auth(&self, auth: Auth) {
        *self.auth.lock().unwrap() = auth;
    }
    pub fn is_connected(&self) -> bool {
        self.auth.lock().unwrap().is_connected()
    }
    pub fn disconnect(&self) {
        *self.auth.lock().unwrap() = Auth::default();
        Auth::clear();
    }

    fn access_token(&self) -> Result<String, String> {
        let current = self.auth();
        if !current.is_connected() {
            return Err("Connect Spotify first.".into());
        }
        if !current.access_token.is_empty() && now_secs() + 60 < current.expires_at {
            return Ok(current.access_token);
        }
        self.refresh()
    }

    fn refresh(&self) -> Result<String, String> {
        let mut auth = self.auth();
        let form = format!(
            "grant_type=refresh_token&refresh_token={}&client_id={}",
            encode(&auth.refresh_token, false),
            encode(&auth.client_id, false)
        );
        let (status, body) = http_request(
            "POST",
            "https://accounts.spotify.com/api/token",
            None,
            Some("application/x-www-form-urlencoded"),
            Some(form.as_bytes()),
            65536,
        )?;
        if status != 200 {
            return Err("Spotify session expired. Reconnect your account.".into());
        }
        let v: Value = serde_json::from_slice(&body).map_err(|_| "Invalid token response.")?;
        let token = v["access_token"]
            .as_str()
            .ok_or("Missing access token.")?
            .to_string();
        auth.access_token = token.clone();
        if let Some(rt) = v["refresh_token"].as_str() {
            auth.refresh_token = rt.to_string();
        }
        auth.expires_at = now_secs() + v["expires_in"].as_u64().unwrap_or(3600);
        let _ = auth.save();
        self.set_auth(auth);
        Ok(token)
    }

    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u32, Vec<u8>), String> {
        let token = self.access_token()?;
        let url = format!("https://api.spotify.com/v1{path}");
        let encoded = body.map(|v| serde_json::to_vec(v).unwrap_or_default());
        let (mut status, mut data) = http_request(
            method,
            &url,
            Some(&token),
            encoded.as_ref().map(|_| "application/json"),
            encoded.as_deref(),
            4 * 1024 * 1024,
        )?;
        if status == 401 {
            let new_token = self.refresh()?;
            (status, data) = http_request(
                method,
                &url,
                Some(&new_token),
                encoded.as_ref().map(|_| "application/json"),
                encoded.as_deref(),
                4 * 1024 * 1024,
            )?;
        }
        Ok((status, data))
    }

    fn api_json(&self, path: &str) -> Result<Value, String> {
        let (status, data) = self.api("GET", path, None)?;
        if status == 204 {
            return Ok(Value::Null);
        }
        if !(200..300).contains(&status) {
            let msg = serde_json::from_slice::<Value>(&data)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(String::from))
                .unwrap_or_else(|| format!("Spotify error ({status})"));
            return Err(msg);
        }
        serde_json::from_slice(&data).map_err(|_| "Invalid Spotify response.".into())
    }

    pub fn login_pkce(client_id: &str) -> Result<Auth, String> {
        let client_id = client_id.trim();
        if client_id.len() < 16 || !client_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("Enter a valid Spotify Client ID from developer.spotify.com.".into());
        }
        let verifier = base64url(&random_bytes(48));
        let challenge = base64url(&sha256(verifier.as_bytes()));
        let state = base64url(&random_bytes(16));

        let listener = TcpListener::bind("127.0.0.1:8888")
            .map_err(|_| "Port 8888 is in use. Close any app using it and try again.".to_string())?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "Could not configure login listener.")?;

        let auth_url = format!(
            "https://accounts.spotify.com/authorize?client_id={}&response_type=code&redirect_uri={}&code_challenge_method=S256&code_challenge={}&scope={}&state={}",
            encode(client_id, false),
            encode(REDIRECT_URI, false),
            encode(&challenge, false),
            encode(SCOPES, false),
            encode(&state, false),
        );
        let opened = unsafe {
            ShellExecuteW(
                null_mut(),
                windows_sys::core::w!("open"),
                wide(&auth_url).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            ) as isize
                > 32
        };
        if !opened {
            return Err("Could not open your browser for Spotify sign-in.".into());
        }

        let start = std::time::Instant::now();
        let code = loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("");
                    let query = path.split_once('?').map_or("", |x| x.1);
                    let mut got_code = None;
                    let mut got_state = None;
                    let mut got_err = None;
                    for pair in query.split('&') {
                        if let Some((k, v)) = pair.split_once('=') {
                            match k {
                                "code" => got_code = Some(v.to_string()),
                                "state" => got_state = Some(v.to_string()),
                                "error" => got_err = Some(v.to_string()),
                                _ => (),
                            }
                        }
                    }
                    let html = if got_code.is_some() && got_state.as_deref() == Some(&state) {
                        "<html><body style='background:#0d0d0d;color:#f5f5f5;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:90vh'><div style='text-align:center'><h2 style='color:#f59b00'>Venava connected</h2><p>You can close this tab and return to Venava.</p></div></body></html>"
                    } else {
                        "<html><body style='background:#0d0d0d;color:#f5f5f5;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:90vh'><div style='text-align:center'><h2>Sign-in failed</h2><p>Return to Venava and try again.</p></div></body></html>"
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                        html.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    if let Some(err) = got_err {
                        return Err(format!("Spotify sign-in denied: {err}"));
                    }
                    if got_state.as_deref() != Some(&state) {
                        return Err("Spotify sign-in state mismatch.".into());
                    }
                    if let Some(c) = got_code {
                        break c;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if start.elapsed() > Duration::from_secs(180) {
                        return Err("Spotify sign-in timed out.".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(_) => return Err("Login listener failed.".into()),
            }
        };

        let form = format!(
            "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
            encode(&code, false),
            encode(REDIRECT_URI, false),
            encode(client_id, false),
            encode(&verifier, false),
        );
        let (status, body) = http_request(
            "POST",
            "https://accounts.spotify.com/api/token",
            None,
            Some("application/x-www-form-urlencoded"),
            Some(form.as_bytes()),
            65536,
        )?;
        if status != 200 {
            let msg = serde_json::from_slice::<Value>(&body)
                .ok()
                .and_then(|v| v["error_description"].as_str().map(String::from))
                .unwrap_or_else(|| format!("Token exchange failed ({status})."));
            return Err(msg);
        }
        let v: Value = serde_json::from_slice(&body).map_err(|_| "Invalid token response.")?;
        let mut auth = Auth {
            client_id: client_id.to_string(),
            access_token: v["access_token"]
                .as_str()
                .ok_or("Missing access token.")?
                .to_string(),
            refresh_token: v["refresh_token"]
                .as_str()
                .ok_or("Missing refresh token.")?
                .to_string(),
            expires_at: now_secs() + v["expires_in"].as_u64().unwrap_or(3600),
            user_name: String::new(),
            product: String::new(),
        };
        let temp = Client::new(auth.clone());
        if let Ok(me) = temp.api_json("/me") {
            auth.user_name = me["display_name"]
                .as_str()
                .or_else(|| me["id"].as_str())
                .unwrap_or("Spotify")
                .to_string();
            auth.product = me["product"].as_str().unwrap_or("").to_string();
        }
        let _ = auth.save();
        Ok(auth)
    }

    pub fn search(&self, query: &str) -> Result<Vec<Song>, String> {
        let q = encode(query.trim(), false);
        if q.is_empty() {
            return Ok(vec![]);
        }
        // Development Mode allows up to 10 results per search request.
        let v = self.api_json(&format!("/search?q={q}&type=track&limit=10"))?;
        Ok(v["tracks"]["items"]
            .as_array()
            .map(|items| items.iter().filter_map(parse_track).collect())
            .unwrap_or_default())
    }

    pub fn saved_tracks(&self) -> Result<Vec<Song>, String> {
        let v = self.api_json("/me/tracks?limit=50")?;
        Ok(v["items"]
            .as_array()
            .map(|items| items.iter().filter_map(|i| parse_track(&i["track"])).collect())
            .unwrap_or_default())
    }

    pub fn recent_tracks(&self) -> Result<Vec<Song>, String> {
        let v = self.api_json("/me/player/recently-played?limit=40")?;
        Ok(v["items"]
            .as_array()
            .map(|items| items.iter().filter_map(|i| parse_track(&i["track"])).collect())
            .unwrap_or_default())
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, String> {
        let v = self.api_json("/me/playlists?limit=30")?;
        Ok(v["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|p| {
                        let id = p["id"].as_str()?.to_string();
                        let name = p["name"].as_str()?.to_string();
                        let count = p["tracks"]["total"]
                            .as_u64()
                            .or_else(|| p["items"]["total"].as_u64())
                            .unwrap_or(0) as usize;
                        let art = pick_image(&p["images"]);
                        Some(Playlist {
                            id,
                            name,
                            count,
                            art,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Song>, String> {
        let id = encode(playlist_id, false);
        let v = self
            .api_json(&format!("/playlists/{id}/tracks?limit=50"))
            .or_else(|_| self.api_json(&format!("/playlists/{id}/items?limit=50")))?;
        Ok(v["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| {
                        let t = if i["track"].is_object() {
                            &i["track"]
                        } else {
                            &i["item"]
                        };
                        parse_track(t)
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn player_state(&self) -> Result<Option<PlaybackState>, String> {
        let v = self.api_json("/me/player")?;
        if v.is_null() {
            return Ok(None);
        }
        let playing = v["is_playing"].as_bool().unwrap_or(false);
        let progress_secs = v["progress_ms"].as_f64().unwrap_or(0.) / 1000.;
        let track = parse_track(&v["item"]);
        let duration_secs = track
            .as_ref()
            .map(|t| t.secs as f64)
            .unwrap_or(0.)
            .max(v["item"]["duration_ms"].as_f64().unwrap_or(0.) / 1000.);
        let volume = v["device"]["volume_percent"].as_f64().unwrap_or(65.) / 100.;
        let shuffle = v["shuffle_state"].as_bool().unwrap_or(false);
        let repeat = v["repeat_state"].as_str().unwrap_or("off") != "off";
        let device_name = v["device"]["name"].as_str().unwrap_or("").to_string();
        Ok(Some(PlaybackState {
            playing,
            progress_secs,
            duration_secs,
            volume,
            shuffle,
            repeat,
            device_name,
            track,
        }))
    }

    fn first_device(&self) -> Result<Option<String>, String> {
        let v = self.api_json("/me/player/devices")?;
        let devices = match v["devices"].as_array() {
            Some(d) => d,
            None => return Ok(None),
        };
        let active = devices.iter().find(|d| d["is_active"] == true);
        let picked = active
            .or_else(|| devices.iter().find(|d| d["type"] == "Computer"))
            .or_else(|| devices.first());
        Ok(picked.and_then(|d| d["id"].as_str().map(String::from)))
    }

    pub fn play_uris(&self, uris: &[String], offset: usize) -> Result<(), String> {
        let payload = json!({
            "uris": uris,
            "offset": { "position": offset }
        });
        let (status, data) = self.api("PUT", "/me/player/play", Some(&payload))?;
        if (200..300).contains(&status) {
            return Ok(());
        }
        if status == 404
            && let Some(dev) = self.first_device()?
        {
            let path = format!("/me/player/play?device_id={}", encode(&dev, false));
            let (s2, d2) = self.api("PUT", &path, Some(&payload))?;
            if (200..300).contains(&s2) {
                return Ok(());
            }
            return Err(api_err(s2, &d2));
        }
        Err(api_err(status, &data))
    }

    pub fn resume(&self) -> Result<(), String> {
        let (status, data) = self.api("PUT", "/me/player/play", None)?;
        if (200..300).contains(&status) {
            return Ok(());
        }
        if status == 404
            && let Some(dev) = self.first_device()?
        {
            let path = format!("/me/player/play?device_id={}", encode(&dev, false));
            let (s2, d2) = self.api("PUT", &path, None)?;
            if (200..300).contains(&s2) {
                return Ok(());
            }
            return Err(api_err(s2, &d2));
        }
        Err(api_err(status, &data))
    }

    pub fn pause(&self) -> Result<(), String> {
        let (status, data) = self.api("PUT", "/me/player/pause", None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn next(&self) -> Result<(), String> {
        let (status, data) = self.api("POST", "/me/player/next", None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn previous(&self) -> Result<(), String> {
        let (status, data) = self.api("POST", "/me/player/previous", None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn seek(&self, ms: u64) -> Result<(), String> {
        let (status, data) = self.api("PUT", &format!("/me/player/seek?position_ms={ms}"), None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn set_volume(&self, volume: f64) -> Result<(), String> {
        let pct = (volume.clamp(0., 1.) * 100.).round() as u32;
        let (status, data) =
            self.api("PUT", &format!("/me/player/volume?volume_percent={pct}"), None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn set_shuffle(&self, on: bool) -> Result<(), String> {
        let (status, data) = self.api("PUT", &format!("/me/player/shuffle?state={on}"), None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn set_repeat(&self, track: bool) -> Result<(), String> {
        let mode = if track { "track" } else { "off" };
        let (status, data) = self.api("PUT", &format!("/me/player/repeat?state={mode}"), None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }

    pub fn set_saved(&self, id: &str, saved: bool) -> Result<(), String> {
        let method = if saved { "PUT" } else { "DELETE" };
        let (status, data) = self.api(method, &format!("/me/tracks?ids={}", encode(id, false)), None)?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(api_err(status, &data))
        }
    }
}

fn api_err(status: u32, data: &[u8]) -> String {
    if status == 404 {
        return "No active Spotify device found. Open Spotify Desktop briefly to wake it.".into();
    }
    if status == 403 {
        return "Spotify Premium is required for playback control.".into();
    }
    serde_json::from_slice::<Value>(data)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| format!("Spotify error ({status})"))
}

fn pick_image(images: &Value) -> Option<String> {
    let arr = images.as_array()?;
    // Prefer medium ~300px image for crisp thumbnails without excessive RAM.
    arr.get(1)
        .or_else(|| arr.first())
        .and_then(|img| img["url"].as_str().map(String::from))
}

pub fn parse_track(v: &Value) -> Option<Song> {
    let id = v["id"].as_str()?;
    if id.is_empty() {
        return None;
    }
    let title = v["name"].as_str()?.to_string();
    let artist = v["artists"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown artist".into());
    let album = v["album"]["name"].as_str().unwrap_or("").to_string();
    let secs = v["duration_ms"].as_u64().unwrap_or(0) / 1000;
    let art = pick_image(&v["album"]["images"]);
    Some(Arc::new(Track {
        source: Source::Spotify(id.to_string()),
        title,
        artist,
        album,
        secs,
        art,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_sha256_known_vector() {
        let digest = sha256(b"abc");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    #[test]
    fn parses_spotify_track() {
        let v = json!({
            "id": "4cOdK2wGLETKBW3PvgPWqT",
            "name": "Never Gonna Give You Up",
            "duration_ms": 213573,
            "artists": [{"name": "Rick Astley"}],
            "album": {
                "name": "Whenever You Need Somebody",
                "images": [
                    {"url": "https://i.scdn.co/image/large"},
                    {"url": "https://i.scdn.co/image/med"}
                ]
            }
        });
        let song = parse_track(&v).unwrap();
        assert_eq!(song.title, "Never Gonna Give You Up");
        assert_eq!(song.artist, "Rick Astley");
        assert_eq!(song.secs, 213);
        assert_eq!(song.uri(), "spotify:track:4cOdK2wGLETKBW3PvgPWqT");
        assert_eq!(song.art.as_deref(), Some("https://i.scdn.co/image/med"));
    }
}
