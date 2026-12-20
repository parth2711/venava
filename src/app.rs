use crate::{
    catalog,
    draw::*,
    library::{self, Library, Song},
    player::Player,
    ui::*,
    win::*,
};
use std::{
    cell::Cell,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub enum Update {
    Spotify(bool),
    Featured(Vec<Song>),
    Tracks(usize, Option<Vec<Song>>, bool),
    Files(Vec<Song>),
}
pub struct App {
    pub hwnd: HWND,
    pub edit: HWND,
    pub res: Resources,
    pub w: i32,
    pub h: i32,
    pub dpi: i32,
    pub player: Player,
    pub lib: Library,
    pub rows: Vec<Song>,
    online: Vec<Song>,
    trending: Vec<Song>,
    pub page: usize,
    pub title: String,
    pub filter: String,
    pub query: String,
    pub editing: bool,
    pub scroll: i32,
    pub max_scroll: Cell<i32>,
    pub hover: Action,
    pub mood: [f32; 6],
    pub animate_at: std::time::Instant,
    featured: Vec<Song>,
    pub hits: Vec<(Box2, Action)>,
    pub drag: Action,
    pub dock: bool,
    pub old: RECT,
    pub loading: bool,
    pub scanning: bool,
    pub error: String,
    pub notice: String,
    pub alternate: bool,
    clicks: u8,
    request: usize,
    term: String,
    rx: Receiver<Update>,
    tx: Sender<Update>,
    pub brush: HBRUSH,
    pub tray: bool,
    pub timer: bool,
    pub maximized: bool,
}
impl App {
    pub fn new(hwnd: HWND, edit: HWND, lib: Library) -> windows::core::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let player = Player::new(hwnd as usize, lib.volume.unwrap_or(0.65).clamp(0., 1.))?;
        Ok(Self {
            hwnd,
            edit,
            lib,
            player,
            res: Resources::default(),
            w: 0,
            h: 0,
            dpi: 96,
            rows: vec![],
            online: vec![],
            trending: vec![],
            page: 0,
            title: String::new(),
            filter: String::new(),
            query: String::new(),
            editing: false,
            scroll: 0,
            max_scroll: Cell::new(0),
            hover: Action::None,
            mood: [0.; 6],
            animate_at: std::time::Instant::now(),
            featured: vec![],
            hits: vec![],
            drag: Action::None,
            dock: false,
            old: RECT::default(),
            loading: false,
            scanning: false,
            error: String::new(),
            notice: String::new(),
            alternate: false,
            clicks: 0,
            request: 0,
            term: String::new(),
            tx,
            rx,
            brush: unsafe { CreateSolidBrush(rgb(FIELD)) },
            tray: false,
            timer: false,
            maximized: false,
        })
    }
    pub fn toast(&mut self, s: &str) {
        self.notice = s.into();
        unsafe {
            SetTimer(self.hwnd, 2, 3500, None);
        }
    }
    pub fn save(&mut self) {
        self.lib.volume = Some(self.player.volume);
        if self.lib.save().is_err() {
            self.toast("Could not save your library. Check the available disk space.")
        }
    }
    pub fn update(&mut self) {
        let need = self.player.playing && !self.tray;
        unsafe {
            if need != self.timer {
                if need {
                    SetTimer(self.hwnd, 1, 500, None);
                } else {
                    KillTimer(self.hwnd, 1);
                }
                self.timer = need;
            }
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }
    fn spawn(&self, job: impl FnOnce() -> Update + Send + 'static) {
        let window = self.hwnd as usize;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if tx.send(job()).is_ok() {
                unsafe {
                    PostMessageW(window as _, READY, 0, 0);
                }
            }
        });
    }
    pub fn warm_mix(&self) {
        self.spawn(|| {
            let songs = catalog::search("synthwave").unwrap_or_default();
            if let Some(first) = songs.first() {
                crate::streams::prepare(first);
            }
            Update::Featured(songs)
        })
    }
    pub fn receive(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Update::Spotify(false) => {
                    self.toast("Start playback in Spotify Desktop to enable its controls.")
                }
                Update::Featured(songs) => self.featured = songs,
                Update::Tracks(id, result, play) if self.request == id => {
                    self.loading = false;
                    if result.is_none() {
                        self.error = "Audius is unavailable. Retry or play your local music.".into()
                    }
                    let songs = result.unwrap_or_default();
                    if !play && let Some(first) = songs.first() {
                        crate::streams::prepare(first);
                    }
                    if self.page == 0 {
                        self.trending = songs
                    } else {
                        self.online = songs
                    }
                    self.rebuild();
                    if play && !self.rows.is_empty() {
                        self.select(0)
                    }
                }
                Update::Files(files) => {
                    self.scanning = false;
                    let count = files.len();
                    self.lib.merge(files);
                    self.nav(1);
                    self.toast(&format!("Found {count} tracks in this folder."));
                    self.save()
                }
                _ => (),
            }
        }
    }
    pub fn scan(&mut self, path: PathBuf) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        self.spawn(move || Update::Files(library::scan(path)));
    }
    pub fn fetch(&mut self, term: &str, title: &str, play: bool) {
        self.clear_search();
        self.request += 1;
        let id = self.request;
        self.term = term.into();
        self.title = title.into();
        self.page = if term.is_empty() { 0 } else { 5 };
        self.loading = true;
        self.error.clear();
        self.rows.clear();
        self.scroll = 0;
        if term == "synthwave" && play && !self.featured.is_empty() {
            self.online = self.featured.clone();
            self.loading = false;
            self.rebuild();
            self.select(0);
            return;
        }
        let q = self.term.clone();
        self.spawn(move || Update::Tracks(id, catalog::search(&q), play));
    }
    pub fn rebuild(&mut self) {
        let src = match self.page {
            0 => &self.trending,
            1 => &self.lib.songs,
            2 => &self.lib.likes,
            3 => &self.lib.recent,
            4 => &self.player.queue,
            _ => &self.online,
        };
        self.rows = src
            .iter()
            .filter(|t| t.matches(&self.filter))
            .cloned()
            .collect();
    }
    pub fn nav(&mut self, page: usize) {
        self.request += 1;
        self.page = page;
        self.scroll = 0;
        self.loading = false;
        self.error.clear();
        self.clear_search();
        if page == 0 && self.trending.is_empty() {
            self.fetch("", "", false)
        } else {
            self.rebuild()
        }
    }
    pub fn clear_search(&mut self) {
        self.query.clear();
        self.filter.clear();
        self.editing = false;
        unsafe {
            SetWindowTextW(self.edit, wide("").as_ptr());
            ShowWindow(self.edit, SW_HIDE);
            SetFocus(self.hwnd);
        }
    }
    pub fn search(&mut self) {
        let term = self.query.trim().to_string();
        if matches!(self.page, 0 | 5) {
            if term.eq_ignore_ascii_case("pspsps") {
                self.fetch("lofi jazz", "Midnight companion", false)
            } else if term.is_empty() {
                self.nav(0)
            } else {
                self.fetch(&term, &format!("“{term}”"), false)
            }
        } else {
            self.filter = term.to_lowercase();
            self.scroll = 0;
            self.rebuild();
            unsafe {
                SetFocus(self.hwnd);
            }
        }
    }
    pub fn liked(&self, t: &Song) -> bool {
        self.lib.likes.iter().any(|s| s.source == t.source)
    }
    pub fn failure(&mut self) {
        self.player.failed = true;
        self.player.playing = false;
        self.toast("Couldn’t play this track. Check the file, codec or internet connection.");
    }
    fn start(&mut self, i: usize) {
        if self.player.start(i).is_err() {
            self.failure()
        } else if let Some(t) = self.player.current() {
            self.lib.remember(t);
            if !self.player.shuffle
                && !self.player.repeat
                && let Some(next) = self.player.queue.get(i + 1)
            {
                crate::streams::prepare(next)
            }
        }
    }
    pub fn step(&mut self, back: bool, auto: bool) {
        if let Some(i) = self.player.next(back, auto) {
            self.start(i)
        } else if auto {
            self.player.playing = false;
            self.player.seek(0.)
        }
    }
    fn select(&mut self, i: usize) {
        if i >= self.rows.len() {
            return;
        }
        if self.page == 4 {
            if let Some(n) = self
                .player
                .queue
                .iter()
                .position(|t| t.source == self.rows[i].source)
            {
                self.start(n)
            }
        } else {
            self.player.queue = self.rows.clone();
            self.start(i)
        }
    }
    pub fn hit(&self, p: (i32, i32)) -> Action {
        self.hits
            .iter()
            .rev()
            .find(|(b, action)| {
                if matches!(
                    action,
                    Action::Row(_)
                        | Action::Like(_)
                        | Action::Mix(_)
                        | Action::Artist(_)
                        | Action::Refresh
                        | Action::Hero
                        | Action::PlayAll
                ) && !(HEAD..self.h - FOOT).contains(&p.1)
                {
                    return false;
                }
                inside(*b, p)
            })
            .map_or(Action::None, |e| e.1)
    }
    pub fn slide(&mut self, mouse: i32) {
        let b = if self.drag == Action::Volume {
            vol_box(self.w, self.h)
        } else {
            seek_box(self.w, self.h, self.dock)
        };
        let v = ((mouse - b[0]) as f64 / b[2] as f64).clamp(0., 1.);
        if self.drag == Action::Volume {
            self.player.volume(v)
        }
        if self.drag == Action::Seek {
            self.player.seek(v * self.player.timeline().1)
        }
    }
    pub fn act(&mut self, action: Action) {
        use Action::*;
        if action != Secret {
            self.clicks = 0
        }
        match action {
            Spotify => {
                if crate::spotify::open(&self.query) {
                    if self.player.playing {
                        let _ = self.player.toggle();
                    }
                } else {
                    self.toast("Unable to launch Spotify.")
                }
            }
            Remote(cmd) => {
                if cmd == crate::spotify::Command::Toggle && self.player.playing {
                    let _ = self.player.toggle();
                }
                self.spawn(move || Update::Spotify(crate::spotify::control(cmd)))
            }
            Nav(page) => self.nav(page),
            Refresh => {
                if self.page == 0 {
                    self.fetch("", "", false)
                } else {
                    self.fetch(&self.term.clone(), &self.title.clone(), false)
                }
            }
            Search => unsafe {
                self.editing = true;
                ShowWindow(self.edit, SW_SHOW);
                SetFocus(self.edit);
            },
            Clear => {
                self.clear_search();
                self.rebuild();
                self.scroll = 0
            }
            Folder => unsafe {
                PostMessageW(self.hwnd, PICK, 0, 0);
            },
            Hero => {
                if self.alternate {
                    self.fetch("cool jazz", "Blue Hour", true)
                } else {
                    self.fetch("synthwave", "Night Drive", true)
                }
            }
            Mix(i) => self.fetch(MIXES[i], MIXES[i], false),
            Artist(i) => self.fetch(ARTISTS[i], ARTISTS[i], false),
            PlayAll => self.select(0),
            Row(i) => {
                if self
                    .rows
                    .get(i)
                    .zip(self.player.current())
                    .is_some_and(|(s, t)| s.source == t.source)
                {
                    self.act(Toggle)
                } else {
                    self.select(i)
                }
            }
            Like(_) | Heart => {
                let song = if let Like(i) = action {
                    self.rows.get(i)
                } else {
                    self.player.current()
                };
                if let Some(t) = song {
                    self.lib.like(t);
                    if self.page == 2 {
                        self.rebuild();
                        self.scroll = self.scroll.min((self.max_scroll.get() - ROW).max(0))
                    }
                    self.save()
                }
            }
            Next => self.step(false, false),
            Prev => self.step(true, false),
            Toggle => {
                if self.player.current().is_none() {
                    if self.rows.is_empty() {
                        self.nav(0)
                    } else {
                        self.select(0)
                    }
                } else if self.player.toggle().is_err() {
                    self.failure()
                }
            }
            Shuffle => self.player.shuffle = !self.player.shuffle,
            Repeat => self.player.repeat = !self.player.repeat,
            Mute => self.player.mute(),
            Tray => self.hide(),
            Dock => self.switch_dock(),
            Secret => {
                self.clicks += 1;
                if self.clicks == 5 {
                    self.alternate = !self.alternate;
                    self.clicks = 0;
                    self.nav(0)
                }
            }
            _ => (),
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.brush);
        }
    }
}
