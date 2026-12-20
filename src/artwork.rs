//! Lightweight async album art cache for real Spotify covers.
//! Downloads on a background worker thread, caches on disk + memory,
//! and notifies the Win32 window when a cover finishes loading.
use crate::{spotify::download_bytes, win::READY};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        mpsc::{Sender, channel},
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

struct Cache {
    mem: HashMap<String, Vec<u8>>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
static QUEUE: OnceLock<Sender<(String, usize)>> = OnceLock::new();

fn state() -> &'static Mutex<Cache> {
    CACHE.get_or_init(|| {
        Mutex::new(Cache {
            mem: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
        })
    })
}

fn cache_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Venava")
        .join("art_cache")
}

fn key_hash(url: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}.img")
}

fn worker() -> &'static Sender<(String, usize)> {
    QUEUE.get_or_init(|| {
        let (tx, rx) = channel::<(String, usize)>();
        std::thread::spawn(move || {
            for (url, hwnd) in rx {
                let path = cache_dir().join(key_hash(&url));
                let bytes = fs::read(&path)
                    .ok()
                    .filter(|b| !b.is_empty())
                    .or_else(|| {
                        let data = download_bytes(&url, 2 * 1024 * 1024)?;
                        if let Some(dir) = path.parent() {
                            let _ = fs::create_dir_all(dir);
                        }
                        let _ = fs::write(&path, &data);
                        Some(data)
                    });
                if let Ok(mut c) = state().lock() {
                    c.in_flight.remove(&url);
                    if let Some(data) = bytes {
                        if c.mem.len() > 220 {
                            if let Some(k) = c.mem.keys().next().cloned() {
                                c.mem.remove(&k);
                            }
                        }
                        c.mem.insert(url, data);
                        unsafe {
                            PostMessageW(hwnd as _, READY, 0, 0);
                        }
                    } else {
                        c.failed.insert(url);
                    }
                }
            }
        });
        tx
    })
}

/// Returns cached cover bytes if available, otherwise queues a background fetch.
pub fn get_or_fetch(url: &str, hwnd: usize) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut c = state().lock().ok()?;
    if let Some(bytes) = c.mem.get(url) {
        return Some(bytes.clone());
    }
    if c.in_flight.contains(url) || c.failed.contains(url) {
        return None;
    }
    c.in_flight.insert(url.to_string());
    drop(c);
    let _ = worker().send((url.to_string(), hwnd));
    None
}
