use crate::{
    draw::*,
    library::{self, Library, Song, Source},
    player::Player,
    ui::*,
    win::*,
    ytmusic,
};
use std::{
    cell::Cell,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub enum Update {
    Tracks(usize, Result<Vec<Song>, String>, bool),
    Resolved(usize, usize, Result<String, String>),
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
    featured: Vec<Song>,
    pub page: usize,
    pub title: String,
    pub filter: String,
    pub query: String,
    pub editing: bool,
    pub scroll: i32,
    pub max_scroll: Cell<i32>,
    pub hover: Action,
    pub mood: [f32; 6],
    pub animate_at: Instant,
    pub hits: Vec<(Box2, Action)>,
    pub drag: Action,
    pub dock: bool,
    pub old: RECT,
    pub loading: bool,
    pub resolving: bool,
    pub scanning: bool,
    pub error: String,
    pub notice: String,
    pub alternate: bool,
    clicks: u8,
    request: usize,
    play_req: usize,
    pub term: String,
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
            featured: vec![],
            page: 0,
            title: String::new(),
            filter: String::new(),
            query: String::new(),
            editing: false,
            scroll: 0,
            max_scroll: Cell::new(0),
            hover: Action::None,
            mood: [0.; 6],
            animate_at: Instant::now(),
            hits: vec![],
            drag: Action::None,
            dock: false,
            old: RECT::default(),
            loading: false,
            resolving: false,
            scanning: false,
            error: String::new(),
            notice: String::new(),
            alternate: false,
            clicks: 0,
            request: 0,
            play_req: 0,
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
            SetTimer(self.hwnd, 2, 4000, None);
        }
    }

    pub fn save(&mut self) {
        self.lib.volume = Some(self.player.volume);
        if self.lib.save().is_err() {
            self.toast("Could not save your library. Check the available disk space.")
        }
    }

    pub fn is_playing(&self) -> bool {
        self.player.playing
    }

    pub fn current_song(&self) -> Option<&Song> {
        self.player.current()
    }

    pub fn timeline(&self) -> (f64, f64) {
        self.player.timeline()
    }

    pub fn update(&mut self) {
        let need_bar = self.player.playing && !self.tray;
        unsafe {
            if need_bar != self.timer {
                if need_bar {
                    SetTimer(self.hwnd, 1, 500, None);
                } else {
                    KillTimer(self.hwnd, 1);
                }
                self.timer = need_bar;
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

    pub fn load_home(&mut self) {
        self.request += 1;
        let id = self.request;
        self.loading = true;
        self.error.clear();
        let query = if self.alternate {
            "best jazz classics"
        } else {
            "top hits 2026"
        };
        self.spawn(move || Update::Tracks(id, ytmusic::search(query), false));
    }

    fn prewarm_next(&self, current_idx: usize) {
        if self.player.shuffle || self.player.repeat {
            return;
        }
        if let Some(next) = self.player.queue.get(current_idx + 1)
            && let Some(id) = next.online_id().map(String::from)
        {
            std::thread::spawn(move || {
                let _ = ytmusic::resolve_stream(&id);
            });
        }
    }

    pub fn receive(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Update::Tracks(id, result, auto_play) if self.request == id => {
                    self.loading = false;
                    match result {
                        Ok(songs) => {
                            self.error.clear();
                            if self.page == 0 {
                                self.featured = songs;
                            } else {
                                self.online = songs;
                            }
                            self.rebuild();
                            if auto_play && !self.rows.is_empty() {
                                self.select(0);
                            }
                        }
                        Err(err) => {
                            self.error = err;
                            self.rebuild();
                        }
                    }
                }
                Update::Resolved(req_id, queue_idx, result) if self.play_req == req_id => {
                    self.resolving = false;
                    match result {
                        Ok(url) => {
                            if self.player.start_resolved(queue_idx, url).is_err() {
                                if let Some(id) = self
                                    .player
                                    .queue
                                    .get(queue_idx)
                                    .and_then(|t| t.online_id().map(String::from))
                                {
                                    ytmusic::invalidate_stream(&id);
                                }
                                self.failure();
                            } else {
                                if let Some(t) = self.player.current().cloned() {
                                    self.lib.remember(&t);
                                    self.save();
                                }
                                let _ = self.player.publish();
                                self.prewarm_next(queue_idx);
                            }
                        }
                        Err(err) => {
                            self.player.failed = true;
                            self.player.playing = false;
                            self.player.buffering = false;
                            self.toast(&err);
                        }
                    }
                }
                Update::Files(files) => {
                    self.scanning = false;
                    let count = files.len();
                    self.lib.merge(files);
                    self.nav(1);
                    self.toast(&format!("Found {count} tracks in this folder."));
                    self.save();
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

    pub fn fetch(&mut self, term: &str, title: &str, auto_play: bool) {
        self.clear_search();
        self.request += 1;
        let id = self.request;
        self.term = term.into();
        self.title = title.into();
        self.page = 5;
        self.loading = true;
        self.error.clear();
        self.rows.clear();
        self.scroll = 0;
        let q = self.term.clone();
        self.spawn(move || Update::Tracks(id, ytmusic::search(&q), auto_play));
    }

    pub fn rebuild(&mut self) {
        let src = match self.page {
            0 => &self.featured,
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
        if page == 0 && self.featured.is_empty() {
            self.load_home();
        } else {
            self.rebuild();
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
            if term.is_empty() {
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
        self.player.buffering = false;
        self.resolving = false;
        self.toast("Couldn’t play this track. Check your connection or try another song.");
    }

    fn start(&mut self, i: usize) {
        let Some(track) = self.player.queue.get(i).cloned() else {
            return;
        };
        match &track.source {
            Source::Local(_) => {
                self.play_req += 1;
                self.resolving = false;
                if self.player.start(i).is_err() {
                    self.failure();
                } else {
                    self.lib.remember(&track);
                    self.save();
                    let _ = self.player.publish();
                }
            }
            Source::Online(vid) => {
                self.player.index = i;
                self.player.failed = false;
                if let Some(cached) = ytmusic::cached_stream(vid) {
                    self.resolving = false;
                    if self.player.start_resolved(i, cached).is_err() {
                        ytmusic::invalidate_stream(vid);
                        self.failure();
                    } else {
                        self.lib.remember(&track);
                        self.save();
                        let _ = self.player.publish();
                        self.prewarm_next(i);
                    }
                    return;
                }
                self.play_req += 1;
                let req = self.play_req;
                self.player.pause_local();
                self.player.buffering = true;
                self.resolving = true;
                let id = vid.clone();
                self.spawn(move || Update::Resolved(req, i, ytmusic::resolve_stream(&id)));
            }
            Source::Unsupported => (),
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
            self.player.volume(v);
        }
        if self.drag == Action::Seek {
            self.player.seek(v * self.player.timeline().1);
        }
    }

    pub fn act(&mut self, action: Action) {
        use Action::*;
        if action != Secret {
            self.clicks = 0
        }
        match action {
            Nav(page) => self.nav(page),
            Refresh => {
                if self.page == 0 {
                    self.load_home();
                } else {
                    self.fetch(&self.term.clone(), &self.title.clone(), false);
                }
            }
            Search => unsafe {
                self.editing = true;
                let b = search_box(self.w);
                SetWindowPos(
                    self.edit,
                    std::ptr::null_mut(),
                    px(b[0] + 40, self.dpi),
                    px(b[1] + 8, self.dpi),
                    px(b[2] - 78, self.dpi),
                    px(22, self.dpi),
                    SWP_NOZORDER,
                );
                SetWindowTextW(self.edit, wide(&self.query).as_ptr());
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
                if !self.featured.is_empty() {
                    self.player.queue = self.featured.clone();
                    self.start(0);
                } else {
                    self.fetch(
                        if self.alternate {
                            "cool jazz classics"
                        } else {
                            "night drive synthwave"
                        },
                        if self.alternate {
                            "Blue Hour"
                        } else {
                            "Night Drive"
                        },
                        true,
                    );
                }
            }
            Mix(i) => self.fetch(&format!("{} music hits", MIXES[i]), MIXES[i], false),
            PlayAll => self.select(0),
            Row(i) => {
                if self
                    .rows
                    .get(i)
                    .zip(self.current_song())
                    .is_some_and(|(s, t)| s.source == t.source)
                {
                    self.act(Toggle)
                } else {
                    self.select(i)
                }
            }
            Like(_) | Heart => {
                let song = if let Like(i) = action {
                    self.rows.get(i).cloned()
                } else {
                    self.current_song().cloned()
                };
                if let Some(t) = song {
                    self.lib.like(&t);
                    if self.page == 2 {
                        self.rebuild();
                        self.scroll = self.scroll.min((self.max_scroll.get() - ROW).max(0));
                    }
                    self.save();
                }
            }
            Next => self.step(false, false),
            Prev => self.step(true, false),
            Toggle => {
                if self.resolving {
                    return;
                }
                if self.player.current().is_none() {
                    if !self.rows.is_empty() {
                        self.select(0)
                    } else {
                        self.act(Hero)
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
                    self.featured.clear();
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
