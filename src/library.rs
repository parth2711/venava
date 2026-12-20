use lofty::{config::ParseOptions, prelude::*, probe::Probe};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

pub type Song = Arc<Track>;
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Source {
    Local(PathBuf),
    Online(String),
    #[serde(other)]
    Unsupported,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Track {
    pub source: Source,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub secs: u64,
    #[serde(default)]
    pub art: Option<String>,
}
impl Track {
    pub fn matches(&self, filter: &str) -> bool {
        filter.is_empty()
            || [&self.title, &self.artist, &self.album]
                .iter()
                .any(|v| v.to_lowercase().contains(filter))
    }
    pub fn uri(&self) -> String {
        match &self.source {
            Source::Local(path) => format!(
                "file:///{}",
                encode(&path.to_string_lossy().replace('\\', "/"), true)
            ),
            Source::Online(id) => format!("https://music.youtube.com/watch?v={id}"),
            Source::Unsupported => String::new(),
        }
    }
    pub fn online_id(&self) -> Option<&str> {
        match &self.source {
            Source::Online(id) => Some(id.as_str()),
            _ => None,
        }
    }
}

pub fn encode(value: &str, path: bool) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) || (path && b"/:".contains(&b)) {
            s.push(b as char)
        } else {
            write!(&mut s, "%{b:02X}").unwrap()
        }
    }
    s
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub songs: Vec<Song>,
    pub likes: Vec<Song>,
    pub recent: Vec<Song>,
    pub volume: Option<f64>,
}

impl Library {
    pub fn remember(&mut self, t: &Song) {
        self.recent.retain(|x| x.source != t.source);
        self.recent.insert(0, t.clone());
        self.recent.truncate(100);
    }
    pub fn like(&mut self, t: &Song) {
        if let Some(i) = self.likes.iter().position(|x| x.source == t.source) {
            self.likes.remove(i);
        } else {
            self.likes.insert(0, t.clone());
        }
    }
    pub fn merge(&mut self, items: Vec<Song>) {
        let replaced: HashSet<_> = items.iter().map(|t| t.uri()).collect();
        self.songs.retain(|t| !replaced.contains(&t.uri()));
        self.songs.extend(items);
        self.songs.sort_by_cached_key(|t| t.title.to_lowercase());
    }
    fn path() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Venava")
            .join("library.json")
    }
    pub fn load() -> std::io::Result<Self> {
        Self::load_from(&Self::path())
    }
    fn load_from(path: &Path) -> std::io::Result<Self> {
        // Import the previous library only when no Venava state exists.
        let old = path
            .parent()
            .unwrap()
            .with_file_name("Flay")
            .join("library.json");
        let file = if !path.try_exists()? && old.try_exists()? {
            old.as_path()
        } else {
            path
        };
        match fs::read(file) {
            Ok(bytes) => {
                let mut lib: Self = serde_json::from_slice(&bytes)?;
                lib.songs.retain(|t| t.source != Source::Unsupported);
                lib.likes.retain(|t| t.source != Source::Unsupported);
                lib.recent.retain(|t| t.source != Source::Unsupported);
                Ok(lib)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, path)
    }
}

fn tags(path: &Path) -> Option<lofty::file::TaggedFile> {
    Probe::open(path)
        .ok()?
        .options(ParseOptions::new().read_cover_art(false))
        .read()
        .ok()
}
fn local(path: PathBuf) -> Song {
    let file = tags(&path);
    let tag = file
        .as_ref()
        .and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let (artist, title) = name.split_once(" - ").unwrap_or(("Unknown artist", &name));
    Arc::new(Track {
        title: tag
            .and_then(|t| t.title())
            .as_deref()
            .unwrap_or(title)
            .to_string(),
        artist: tag
            .and_then(|t| t.artist())
            .as_deref()
            .unwrap_or(artist)
            .to_string(),
        album: tag.and_then(|t| t.album()).unwrap_or_default().into_owned(),
        secs: file
            .map(|f| f.properties().duration().as_secs())
            .unwrap_or(0),
        source: Source::Local(path),
        art: None,
    })
}

pub fn scan(root: PathBuf) -> Vec<Song> {
    let mut pending = vec![root];
    let mut out = Vec::new();
    while let Some(p) = pending.pop() {
        if p.is_dir() {
            if let Ok(iter) = p.read_dir() {
                pending.extend(
                    iter.flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_dir()))
                        .map(|e| e.path()),
                );
            }
        } else if let Some(ext) = p.extension().and_then(|x| x.to_str())
            && matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp3" | "m4a" | "aac" | "flac" | "wav" | "wma" | "ogg" | "opus"
            )
        {
            out.push(local(p));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_and_query() {
        assert_eq!(encode("A+B / 夏", false), "A%2BB%20%2F%20%E5%A4%8F");
        let song = local(r"C:\Music\K - a #1.mp3".into());
        assert_eq!(song.uri(), "file:///C:/Music/K%20-%20a%20%231.mp3");
        assert_eq!(song.artist, "K");
        assert!(song.matches("#1"));
    }
    #[test]
    fn imports_legacy_once() {
        let dir = std::env::temp_dir().join(format!("venava-test-{}", std::process::id()));
        let path = dir.join("Venava/library.json");
        let old = dir.join("Flay/library.json");
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::write(&old, br#"{"volume":0.3}"#).unwrap();
        assert_eq!(Library::load_from(&path).unwrap().volume, Some(0.3));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, br#"{"volume":0.6}"#).unwrap();
        assert_eq!(Library::load_from(&path).unwrap().volume, Some(0.6));
        fs::remove_file(path).unwrap();
        fs::remove_file(old).unwrap();
        fs::remove_dir(dir.join("Venava")).unwrap();
        fs::remove_dir(dir.join("Flay")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn collections() {
        let t = local("sample.flac".into());
        let mut l = Library::default();
        for _ in 0..2 {
            l.merge(vec![t.clone()]);
            l.like(&t);
            l.remember(&t)
        }
        let copy: Library = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(
            (copy.songs.len(), copy.likes.len(), copy.recent.len()),
            (1, 0, 1)
        );
    }
}
