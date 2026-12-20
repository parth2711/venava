use crate::{
    draw::*,
    library::{self, Library, Song, Source},
    player::Player,
    spotify::{Auth, Client, PlaybackState, Playlist},
    ui::*,
    win::*,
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
    Auth(Result<Auth, String>),
    Playlists(Result<Vec<Playlist>, String>),
    SpotifyTracks(usize, Result<Vec<Song>, String>),
    SpotifyLikes(Result<Vec<Song>, String>),
    SpotifyRecent(Result<Vec<Song>, String>),
    PlayerState(Result<Option<PlaybackState>, String>),
    SpotifyAction(Result<(), String>),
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
    pub spotify: Client,
    pub playlists: Vec<Playlist>,
    pub sp_likes: Vec<Song>,
    pub sp_recent: Vec<Song>,
    pub sp_state: Option<PlaybackState>,
    pub sp_active: bool,
    pub sp_synced_at: Instant,
    pub sp_connecting: bool,
    pub client_id_input: String,
    pub editing_id: bool,
    pub rows: Vec<Song>,
    online: Vec<Song>,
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
    pub scanning: bool,
    pub error: String,
    pub notice: String,
    pub alternate: bool,
    clicks: u8,
    request: usize,
    pub term: String,
    rx: Receiver<Update>,
    tx: Sender<Update>,
    pub brush: HBRUSH,
    pub tray: bool,
    pub timer: bool,
    pub poll_timer: bool,
    pub maximized: bool,
    active_playlist_id: Option<String>,
}

impl App {
    pub fn new(hwnd: HWND, edit: HWND, lib: Library) -> windows::core::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let auth = Auth::load();
        let client_id_input = auth.client_id.clone();
        let spotify = Client::new(auth);
        let player = Player::new(hwnd as usize, lib.volume.unwrap_or(0.65).clamp(0., 1.))?;
        Ok(Self {
            hwnd,
            edit,
            lib,
            player,
            spotify,
            playlists: vec![],
            sp_likes: vec![],
            sp_recent: vec![],
            sp_state: None,
            sp_active: false,
            sp_synced_at: Instant::now(),
            sp_connecting: false,
            client_id_input,
            editing_id: false,
            res: Resources::default(),
            w: 0,
            h: 0,
            dpi: 96,
            rows: vec![],
            online: vec![],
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
            poll_timer: false,
            maximized: false,
            active_playlist_id: None,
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
        if self.sp_active {
            self.sp_state.as_ref().is_some_and(|s| s.playing)
        } else {
            self.player.playing
        }
    }

    pub fn current_song(&self) -> Option<&Song> {
        if self.sp_active {
            self.sp_state.as_ref().and_then(|s| s.track.as_ref())
        } else {
            self.player.current()
        }
    }

    pub fn timeline(&self) -> (f64, f64) {
        if self.sp_active {
            if let Some(s) = &self.sp_state {
                let extra = if s.playing {
                    self.sp_synced_at.elapsed().as_secs_f64()
                } else {
                    0.
                };
                let len = s.duration_secs.max(1.);
                ((s.progress_secs + extra).clamp(0., len), len)
            } else {
                (0., 1.)
            }
        } else {
            self.player.timeline()
        }
    }

    pub fn update(&mut self) {
        let need_bar = self.is_playing() && !self.tray;
        let need_poll = self.spotify.is_connected() && !self.tray;
        unsafe {
            if need_bar != self.timer {
                if need_bar {
                    SetTimer(self.hwnd, 1, 500, None);
                } else {
                    KillTimer(self.hwnd, 1);
                }
                self.timer = need_bar;
            }
            if need_poll != self.poll_timer {
                if need_poll {
                    SetTimer(self.hwnd, 5, 2500, None);
                } else {
                    KillTimer(self.hwnd, 5);
                }
                self.poll_timer = need_poll;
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

    pub fn sync_spotify(&self) {
        if !self.spotify.is_connected() {
            return;
        }
        let c1 = self.spotify.clone();
        self.spawn(move || Update::Playlists(c1.playlists()));
        let c2 = self.spotify.clone();
        self.spawn(move || Update::SpotifyLikes(c2.saved_tracks()));
        let c3 = self.spotify.clone();
        self.spawn(move || Update::SpotifyRecent(c3.recent_tracks()));
        let c4 = self.spotify.clone();
        self.spawn(move || Update::PlayerState(c4.player_state()));
    }

    pub fn poll_spotify(&self) {
        if !self.spotify.is_connected() {
            return;
        }
        let c = self.spotify.clone();
        self.spawn(move || Update::PlayerState(c.player_state()));
    }

    pub fn receive(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Update::Auth(Ok(auth)) => {
                    self.sp_connecting = false;
                    self.client_id_input = auth.client_id.clone();
                    let name = auth.user_name.clone();
                    self.spotify.set_auth(auth);
                    self.toast(&format!("Connected to Spotify as {name}."));
                    self.sync_spotify();
                    self.rebuild();
                }
                Update::Auth(Err(err)) => {
                    self.sp_connecting = false;
                    self.toast(&err);
                }
                Update::Playlists(Ok(lists)) => {
                    self.playlists = lists;
                }
                Update::Playlists(Err(err)) => {
                    self.error = err;
                }
                Update::SpotifyLikes(Ok(tracks)) => {
                    self.sp_likes = tracks;
                    if self.page == 2 {
                        self.rebuild();
                    }
                }
                Update::SpotifyRecent(Ok(tracks)) => {
                    self.sp_recent = tracks;
                    if matches!(self.page, 0 | 3) {
                        self.rebuild();
                    }
                }
                Update::SpotifyTracks(id, result) if self.request == id => {
                    self.loading = false;
                    match result {
                        Ok(songs) => {
                            self.error.clear();
                            self.online = songs;
                            self.rebuild();
                        }
                        Err(err) => {
                            self.error = err;
                            self.online.clear();
                            self.rebuild();
                        }
                    }
                }
                Update::PlayerState(Ok(state)) => {
                    let was_local = !self.sp_active && self.player.playing;
                    if let Some(st) = state {
                        if st.playing && was_local {
                            self.player.pause_local();
                        }
                        if st.playing || !self.player.playing {
                            self.sp_active = true;
                        }
                        self.player.volume = st.volume;
                        self.player.shuffle = st.shuffle;
                        self.player.repeat = st.repeat;
                        self.sp_state = Some(st);
                        self.sp_synced_at = Instant::now();
                    }
                }
                Update::SpotifyAction(Err(err)) => {
                    self.toast(&err);
                }
                Update::SpotifyAction(Ok(())) => {
                    self.poll_spotify();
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

    pub fn fetch(&mut self, term: &str, title: &str) {
        if !self.spotify.is_connected() {
            self.toast("Connect your Spotify Premium account to search songs.");
            self.nav(0);
            return;
        }
        self.clear_search();
        self.request += 1;
        let id = self.request;
        self.term = term.into();
        self.title = title.into();
        self.active_playlist_id = None;
        self.page = 5;
        self.loading = true;
        self.error.clear();
        self.rows.clear();
        self.scroll = 0;
        let q = self.term.clone();
        let c = self.spotify.clone();
        self.spawn(move || Update::SpotifyTracks(id, c.search(&q)));
    }

    pub fn open_playlist(&mut self, idx: usize) {
        let Some(pl) = self.playlists.get(idx).cloned() else {
            return;
        };
        self.clear_search();
        self.request += 1;
        let id = self.request;
        self.title = pl.name.clone();
        self.term.clear();
        self.active_playlist_id = Some(pl.id.clone());
        self.page = 5;
        self.loading = true;
        self.error.clear();
        self.rows.clear();
        self.scroll = 0;
        let c = self.spotify.clone();
        self.spawn(move || Update::SpotifyTracks(id, c.playlist_tracks(&pl.id)));
    }

    pub fn rebuild(&mut self) {
        let src: Vec<Song> = match self.page {
            0 => self.sp_recent.clone(),
            1 => self.lib.songs.clone(),
            2 => {
                let mut combined = self.sp_likes.clone();
                for s in &self.lib.likes {
                    if !combined.iter().any(|x| x.source == s.source) {
                        combined.push(s.clone());
                    }
                }
                combined
            }
            3 => {
                let mut combined = self.sp_recent.clone();
                for s in &self.lib.recent {
                    if !combined.iter().any(|x| x.source == s.source) {
                        combined.push(s.clone());
                    }
                }
                combined
            }
            4 => self.player.queue.clone(),
            _ => self.online.clone(),
        };
        self.rows = src
            .into_iter()
            .filter(|t| t.matches(&self.filter))
            .collect();
    }

    pub fn nav(&mut self, page: usize) {
        self.request += 1;
        self.page = page;
        self.scroll = 0;
        self.loading = false;
        self.error.clear();
        self.clear_search();
        if page == 2 && self.spotify.is_connected() && self.sp_likes.is_empty() {
            let c = self.spotify.clone();
            self.spawn(move || Update::SpotifyLikes(c.saved_tracks()));
        }
        if page == 3 && self.spotify.is_connected() && self.sp_recent.is_empty() {
            let c = self.spotify.clone();
            self.spawn(move || Update::SpotifyRecent(c.recent_tracks()));
        }
        self.rebuild();
    }

    pub fn clear_search(&mut self) {
        self.query.clear();
        self.filter.clear();
        self.editing = false;
        self.editing_id = false;
        unsafe {
            SetWindowTextW(self.edit, wide("").as_ptr());
            ShowWindow(self.edit, SW_HIDE);
            SetFocus(self.hwnd);
        }
    }

    pub fn search(&mut self) {
        if self.editing_id {
            self.connect_spotify();
            return;
        }
        let term = self.query.trim().to_string();
        if matches!(self.page, 0 | 5) {
            if term.is_empty() {
                self.nav(0)
            } else {
                self.fetch(&term, &format!("“{term}”"))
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

    pub fn connect_spotify(&mut self) {
        if self.sp_connecting {
            return;
        }
        let id = self.client_id_input.trim().to_string();
        if id.is_empty() {
            self.toast("Paste your Spotify Client ID first.");
            return;
        }
        self.sp_connecting = true;
        self.editing_id = false;
        unsafe {
            ShowWindow(self.edit, SW_HIDE);
            SetFocus(self.hwnd);
        }
        self.toast("Finish signing in inside your browser…");
        self.spawn(move || Update::Auth(Client::login_pkce(&id)));
    }

    pub fn liked(&self, t: &Song) -> bool {
        self.sp_likes.iter().any(|s| s.source == t.source)
            || self.lib.likes.iter().any(|s| s.source == t.source)
    }

    pub fn failure(&mut self) {
        self.player.failed = true;
        self.player.playing = false;
        self.toast("Couldn’t play this track. Check the file or codec.");
    }

    fn start(&mut self, i: usize) {
        let Some(track) = self.player.queue.get(i).cloned() else {
            return;
        };
        match &track.source {
            Source::Local(_) => {
                if self.sp_active {
                    let c = self.spotify.clone();
                    self.spawn(move || {
                        let _ = c.pause();
                        Update::SpotifyAction(Ok(()))
                    });
                }
                self.sp_active = false;
                if self.player.start(i).is_err() {
                    self.failure();
                } else {
                    self.lib.remember(&track);
                }
            }
            Source::Spotify(_) => {
                self.player.pause_local();
                self.sp_active = true;
                self.player.index = i;
                let uris: Vec<String> = self
                    .player
                    .queue
                    .iter()
                    .filter(|s| matches!(s.source, Source::Spotify(_)))
                    .map(|s| s.uri())
                    .collect();
                let offset = self
                    .player
                    .queue
                    .iter()
                    .take(i)
                    .filter(|s| matches!(s.source, Source::Spotify(_)))
                    .count();
                self.sp_state = Some(PlaybackState {
                    playing: true,
                    progress_secs: 0.,
                    duration_secs: track.secs as f64,
                    volume: self.player.volume,
                    shuffle: self.player.shuffle,
                    repeat: self.player.repeat,
                    device_name: self
                        .sp_state
                        .as_ref()
                        .map(|s| s.device_name.clone())
                        .unwrap_or_default(),
                    track: Some(track.clone()),
                });
                self.sp_synced_at = Instant::now();
                let c = self.spotify.clone();
                self.spawn(move || Update::SpotifyAction(c.play_uris(&uris, offset)));
            }
            Source::Unsupported => (),
        }
    }

    pub fn step(&mut self, back: bool, auto: bool) {
        if self.sp_active && !auto {
            let c = self.spotify.clone();
            self.spawn(move || {
                Update::SpotifyAction(if back { c.previous() } else { c.next() })
            });
            return;
        }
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
                        | Action::PlaylistCard(_)
                        | Action::Refresh
                        | Action::Hero
                        | Action::PlayAll
                        | Action::ClientIdBox
                        | Action::ConnectSpotify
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
            if self.sp_active {
                let c = self.spotify.clone();
                self.spawn(move || Update::SpotifyAction(c.set_volume(v)));
            }
        }
        if self.drag == Action::Seek {
            let secs = v * self.timeline().1;
            if self.sp_active {
                if let Some(s) = &mut self.sp_state {
                    s.progress_secs = secs;
                    self.sp_synced_at = Instant::now();
                }
                let c = self.spotify.clone();
                let ms = (secs * 1000.).max(0.) as u64;
                self.spawn(move || Update::SpotifyAction(c.seek(ms)));
            } else {
                self.player.seek(secs);
            }
        }
    }

    pub fn act(&mut self, action: Action) {
        use Action::*;
        if action != Secret {
            self.clicks = 0
        }
        match action {
            Nav(page) => self.nav(page),
            Playlist(i) | PlaylistCard(i) => self.open_playlist(i),
            ClientIdBox => unsafe {
                self.editing = false;
                self.editing_id = true;
                let r = client_id_box(self.w);
                SetWindowPos(
                    self.edit,
                    std::ptr::null_mut(),
                    px(r[0] + 14, self.dpi),
                    px(r[1] + 9, self.dpi),
                    px(r[2] - 28, self.dpi),
                    px(22, self.dpi),
                    SWP_NOZORDER,
                );
                SetWindowTextW(self.edit, wide(&self.client_id_input).as_ptr());
                ShowWindow(self.edit, SW_SHOW);
                SetFocus(self.edit);
                SendMessageW(self.edit, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
            },
            ConnectSpotify => {
                if self.spotify.is_connected() {
                    self.spotify.disconnect();
                    self.playlists.clear();
                    self.sp_likes.clear();
                    self.sp_recent.clear();
                    self.sp_state = Option::None;
                    self.sp_active = false;
                    self.nav(0);
                    self.toast("Disconnected from Spotify.");
                } else {
                    self.connect_spotify();
                }
            }
            Refresh => {
                if self.page == 0 {
                    self.sync_spotify();
                } else if let Some(pid) = self.active_playlist_id.clone() {
                    self.request += 1;
                    let id = self.request;
                    self.loading = true;
                    let c = self.spotify.clone();
                    self.spawn(move || Update::SpotifyTracks(id, c.playlist_tracks(&pid)));
                } else {
                    self.fetch(&self.term.clone(), &self.title.clone());
                }
            }
            Search => unsafe {
                self.editing_id = false;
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
                if self.spotify.is_connected() {
                    if !self.sp_recent.is_empty() {
                        self.player.queue = self.sp_recent.clone();
                        self.start(0);
                    } else if let Some(pl) = self.playlists.first() {
                        let idx = 0;
                        let _ = pl;
                        self.open_playlist(idx);
                    }
                } else {
                    self.act(ClientIdBox);
                }
            }
            Mix(i) => {
                if self.spotify.is_connected() {
                    self.fetch(MIXES[i], MIXES[i]);
                } else {
                    self.toast("Connect Spotify to browse mood searches.");
                }
            }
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
                    if let Some(id) = t.spotify_id().map(String::from) {
                        let was_liked = self.sp_likes.iter().any(|x| x.source == t.source);
                        if was_liked {
                            self.sp_likes.retain(|x| x.source != t.source);
                        } else {
                            self.sp_likes.insert(0, t.clone());
                        }
                        let c = self.spotify.clone();
                        self.spawn(move || Update::SpotifyAction(c.set_saved(&id, !was_liked)));
                    } else {
                        self.lib.like(&t);
                        self.save();
                    }
                    if self.page == 2 {
                        self.rebuild();
                        self.scroll = self.scroll.min((self.max_scroll.get() - ROW).max(0));
                    }
                }
            }
            Next => self.step(false, false),
            Prev => self.step(true, false),
            Toggle => {
                if self.sp_active {
                    let was_playing = self.sp_state.as_ref().is_some_and(|s| s.playing);
                    if let Some(s) = &mut self.sp_state {
                        s.playing = !was_playing;
                        self.sp_synced_at = Instant::now();
                    }
                    let c = self.spotify.clone();
                    self.spawn(move || {
                        Update::SpotifyAction(if was_playing { c.pause() } else { c.resume() })
                    });
                } else if self.player.current().is_none() {
                    if !self.rows.is_empty() {
                        self.select(0)
                    } else if self.spotify.is_connected() {
                        self.act(Hero)
                    } else {
                        self.nav(1)
                    }
                } else if self.player.toggle().is_err() {
                    self.failure()
                }
            }
            Shuffle => {
                self.player.shuffle = !self.player.shuffle;
                if self.sp_active {
                    let on = self.player.shuffle;
                    let c = self.spotify.clone();
                    self.spawn(move || Update::SpotifyAction(c.set_shuffle(on)));
                }
            }
            Repeat => {
                self.player.repeat = !self.player.repeat;
                if self.sp_active {
                    let on = self.player.repeat;
                    let c = self.spotify.clone();
                    self.spawn(move || Update::SpotifyAction(c.set_repeat(on)));
                }
            }
            Mute => {
                self.player.mute();
                if self.sp_active {
                    let vol = if self.player.muted {
                        0.
                    } else {
                        self.player.volume
                    };
                    let c = self.spotify.clone();
                    self.spawn(move || Update::SpotifyAction(c.set_volume(vol)));
                }
            }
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
