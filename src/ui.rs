use crate::{App, draw::*, library::Track};

pub const BG: u32 = 0x0d0d0d;
const RAIL: u32 = 0x141414;
const BAR: u32 = RAIL;
const BORDER: u32 = 0x222222;
pub const TEXT: u32 = 0xf5f5f5;
pub const DIM: u32 = 0x8a8a8a;
const MUTED: u32 = 0x5c5c5c;
pub const ACC: u32 = 0xf59b00;
const PRESSED: u32 = 0xe07b00;
const ACTIVE: u32 = 0x1f1f1f;
pub const FIELD: u32 = 0x1a1a1a;
pub const ROW: i32 = 68;
pub const FOOT: i32 = 96;
pub const HEAD: i32 = 78;
pub const MIXES: [&str; 6] = ["Ambient", "Hip-hop", "Lo-fi", "Dance", "Jazz", "Indie"];
pub const NAV: [&str; 6] = [
    "Home",
    "Local music",
    "Liked songs",
    "Recent",
    "Play queue",
    "Search",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Action {
    #[default]
    None,
    Nav(usize),
    Mix(usize),
    Hero,
    Search,
    Clear,
    Folder,
    Playlist(usize),
    PlaylistCard(usize),
    ClientIdBox,
    ConnectSpotify,
    Dock,
    Tray,
    Row(usize),
    Like(usize),
    Heart,
    Prev,
    Toggle,
    Next,
    Shuffle,
    Repeat,
    Mute,
    Volume,
    Seek,
    Secret,
    Refresh,
    PlayAll,
}
use Action::*;

pub fn art(t: &Track) -> usize {
    let s = format!("{} {} {}", t.artist, t.title, t.album).to_lowercase();
    let options: &[(&str, &[usize])] = &[
        ("star hunter|starlight|milky way", &[22]),
        ("neon|night drive|tokyo", &[23]),
        ("water|ocean|tide|sea breeze", &[15, 21]),
        (
            "synthwave|synth wave|retrowave|cyberpunk|synthpop",
            &[3, 4, 12, 13, 19, 22, 23, 24, 25, 27],
        ),
        (
            "ambient|meditat|sleep|chill|piano|focus",
            &[1, 14, 15, 20, 21, 22, 26, 27],
        ),
        ("hip-hop|hip hop|rap |trap", &[2, 3, 8, 9, 19, 24, 25]),
        ("lo-fi|lofi|lo fi", &[3, 10, 14, 19, 20, 23, 25, 26]),
        ("dubstep", &[13, 12, 23]),
        ("trance", &[22, 23, 4]),
        (
            "dance|edm|techno|rave|festival|house|electronic",
            &[4, 7, 8, 12, 13, 23],
        ),
        ("jazz|swing|blues|soul|r&b", &[5, 9, 10, 11]),
        (
            "indie|country|folk|acoustic|guitar",
            &[1, 6, 9, 10, 14, 21, 26],
        ),
        ("rock|metal|punk", &[2, 7, 8, 9, 10, 12, 13]),
    ];
    let pool = options
        .iter()
        .find(|(keys, _)| keys.split('|').any(|word| s.contains(word)))
        .map_or(
            &[
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 19, 20, 21, 22, 23, 24, 25, 26,
                27,
            ][..],
            |(_, ids)| *ids,
        );
    let hash = s
        .bytes()
        .fold(0usize, |h, v| h.wrapping_mul(31).wrapping_add(v as usize));
    pool[hash % pool.len()]
}

pub fn time(n: u64) -> String {
    format!("{}:{:02}", n / 60, n % 60)
}
pub fn rail(w: i32) -> i32 {
    if w < 980 { 190 } else { 216 }
}
pub fn search_box(w: i32) -> Box2 {
    let x = rail(w) + 32;
    [x, 21, (w - x - 210).min(484), 36]
}
pub fn client_id_box(w: i32) -> Box2 {
    let x = rail(w) + 60;
    let max_w = (w - x - 230).clamp(240, 440);
    [x, 244, max_w, 40]
}
pub fn seek_box(w: i32, h: i32, dock: bool) -> Box2 {
    if dock {
        [14, h - 14, w - 28, 14]
    } else {
        let len = (w * 37 / 100).min(540);
        [(w - len) / 2, h - 32, len, 20]
    }
}
pub fn vol_box(w: i32, h: i32) -> Box2 {
    [w - 137, h - 62, 104, 28]
}

struct View<'a, 'b> {
    app: &'a App,
    c: &'a Canvas<'b>,
    hits: Vec<(Box2, Action)>,
    accent: u32,
}

pub fn draw(app: &App, c: &Canvas, bar_only: bool) -> Vec<(Box2, Action)> {
    let mut v = View {
        app,
        c,
        hits: Vec::new(),
        accent: if app.alternate { 0xb7d8cc } else { ACC },
    };
    if !app.dock && !bar_only {
        v.page();
    }
    v.footer();
    v.hits
}

impl View<'_, '_> {
    fn hit(&mut self, b: Box2, a: Action) -> bool {
        self.hits.push((b, a));
        self.app.hover == a
    }
    fn button(&mut self, b: Box2, a: Action, code: u32, size: i32, active: bool) {
        let hot = self.hit(b, a);
        if hot {
            self.c.round(b, 8, ACTIVE)
        }
        self.c.icon(
            b,
            code,
            size,
            if active {
                self.accent
            } else if hot {
                TEXT
            } else {
                DIM
            },
        );
    }
    fn pill(&mut self, x: i32, y: i32, w: i32, a: Action, text: &str, icon: u32) {
        let hot = self.hit([x, y, w, 36], a);
        let top = y - i32::from(hot);
        self.c
            .round([x, top, w, 36], 18, if hot { PRESSED } else { self.accent });
        let left = x + (w - self.c.measure(text, 14, 500) - 22) / 2;
        self.c.icon([left, top, 16, 36], icon, 14, BG);
        self.c
            .label([left + 23, top, w - 30, 36], text, 14, 500, BG)
    }

    fn page(&mut self) {
        let (a, c) = (self.app, self.c);
        let (w, h) = (a.w, a.h);
        let side = rail(w);
        let hwnd = a.hwnd as usize;
        c.fill([0, 0, w, h], BG);
        c.fill([0, 0, side, h], RAIL);
        c.fill([side - 1, 0, 1, h], BORDER);

        // Brand
        self.hit([16, 12, side - 32, 48], Secret);
        c.icon([20, 15, 32, 44], 0xe8d6, 26, self.accent);
        c.label([58, 13, side - 65, 46], "venava", 29, 700, TEXT);

        // Main navigation
        for (i, code) in [0xe80f, 0xe8b7, 0xeb51, 0xe823, 0xea37].iter().enumerate() {
            let y = if i == 0 { 79 } else { 111 + 44 * i as i32 };
            let selected = i == a.page;
            let b = [12, y, side - 24, 39];
            let hot = self.hit(b, Nav(i));
            if hot || selected {
                c.round(b, 7, ACTIVE)
            }
            if selected {
                c.round([12, y + 9, 3, 21], 1, self.accent)
            }
            let col = if selected || hot { TEXT } else { DIM };
            c.icon(
                [22, y, 30, 39],
                *code,
                18,
                if selected { self.accent } else { col },
            );
            c.label([59, y, side - 72, 39], NAV[i], 14, 500, col);
            if i == 1 {
                let n = a.lib.songs.len();
                let label = if n >= 1000 {
                    format!("{}k", n / 1000)
                } else {
                    n.to_string()
                };
                let bw = (c.measure(&label, 11, 500) + 11).max(20);
                let bx = side - bw - 19;
                c.round([bx, y + 10, bw, 19], 6, 0x262626);
                c.label(
                    [bx + (bw - c.measure(&label, 11, 500)) / 2, y + 9, bw, 20],
                    &label,
                    11,
                    500,
                    DIM,
                )
            }
        }
        c.label([26, 124, side - 30, 24], "YOUR MUSIC", 11, 500, MUTED);
        c.fill([24, 345, side - 48, 1], BORDER);

        // Add local folder
        let hot = self.hit([13, 352, side - 26, 40], Folder);
        c.icon(
            [21, 352, 32, 40],
            0xe710,
            16,
            if hot { TEXT } else { self.accent },
        );
        c.label(
            [59, 352, side - 71, 40],
            if a.scanning {
                "Scanning…"
            } else {
                "Add folder"
            },
            14,
            500,
            if hot { TEXT } else { DIM },
        );

        // Sidebar Spotify playlists
        let base = h - FOOT - 64;
        if a.spotify.is_connected() && !a.playlists.is_empty() {
            c.fill([24, 402, side - 48, 1], BORDER);
            c.label([26, 412, side - 30, 20], "PLAYLISTS", 11, 500, MUTED);
            let max_items = ((base - 442) / 32).max(0) as usize;
            for (i, pl) in a.playlists.iter().take(max_items).enumerate() {
                let py = 438 + 32 * i as i32;
                let pb = [12, py, side - 24, 28];
                let phot = self.hit(pb, Playlist(i));
                if phot {
                    c.round(pb, 6, ACTIVE);
                }
                c.label(
                    [24, py, side - 42, 28],
                    &pl.name,
                    13,
                    400,
                    if phot { TEXT } else { DIM },
                );
            }
        }

        // Bottom account status chip (no external handoff button!)
        c.fill([23, base, side - 46, 1], BORDER);
        let auth = a.spotify.auth();
        let connected = auth.is_connected();
        let btn_b = [12, base + 10, side - 24, 42];
        let btn_hot = self.hit(btn_b, ConnectSpotify);
        if btn_hot {
            c.round(btn_b, 8, ACTIVE);
        }
        c.round(
            [24, base + 27, 8, 8],
            4,
            if connected { 0x22c55e } else { MUTED },
        );
        let account_title = if connected {
            if auth.user_name.is_empty() {
                "Spotify connected"
            } else {
                &auth.user_name
            }
        } else if a.sp_connecting {
            "Connecting…"
        } else {
            "Connect Spotify"
        };
        let account_sub = if connected {
            a.sp_state
                .as_ref()
                .map(|s| s.device_name.as_str())
                .filter(|d| !d.is_empty())
                .unwrap_or("Click to disconnect")
        } else {
            "Use Premium account"
        };
        c.label([40, base + 12, side - 58, 20], account_title, 13, 500, TEXT);
        c.label([40, base + 30, side - 58, 18], account_sub, 11, 400, DIM);

        // Main scrollable content area
        let x = side + 32;
        let width = w - x - 32;
        let mut y = HEAD - a.scroll;
        c.clip([side, HEAD, w - side, h - HEAD - FOOT]);

        if a.page == 0 {
            if !connected {
                // Sleek Spotify PKCE onboarding card
                let card_h = 264;
                let cb = [x, y, width, card_h];
                c.round(cb, 12, RAIL);
                c.stroke(cb, 12, 0xff2a2a2a, 1.);
                c.label(
                    [x + 28, y + 26, width - 56, 20],
                    "S P O T I F Y   P R E M I U M",
                    11,
                    700,
                    self.accent,
                );
                c.label(
                    [x + 28, y + 48, width - 56, 46],
                    "Every song, original artists, real art.",
                    32,
                    700,
                    TEXT,
                );
                c.label(
                    [x + 28, y + 96, width - 56, 22],
                    "Create a free app at developer.spotify.com with redirect URI:  http://127.0.0.1:8888/callback",
                    13,
                    400,
                    DIM,
                );
                c.label(
                    [x + 28, y + 119, width - 56, 20],
                    "Paste your Client ID below. No client secret is needed (OAuth PKCE). Keep Spotify Desktop open in the background for audio.",
                    13,
                    400,
                    MUTED,
                );

                // Client ID input box
                let id_b = client_id_box(w);
                let id_b = [id_b[0], y + 166, id_b[2], 40];
                let id_hot = self.hit(id_b, ClientIdBox);
                c.round(id_b, 8, FIELD);
                c.stroke(
                    id_b,
                    8,
                    0xff000000
                        | if a.editing_id {
                            self.accent
                        } else if id_hot {
                            MUTED
                        } else {
                            0x2a2a2a
                        },
                    1.,
                );
                if a.client_id_input.is_empty() && !a.editing_id {
                    c.label(
                        [id_b[0] + 14, id_b[1], id_b[2] - 28, 40],
                        "Paste Spotify Client ID",
                        13,
                        400,
                        DIM,
                    );
                } else if !a.editing_id {
                    c.label(
                        [id_b[0] + 14, id_b[1], id_b[2] - 28, 40],
                        &a.client_id_input,
                        13,
                        400,
                        TEXT,
                    );
                }

                // Connect button right beside it
                let cx = id_b[0] + id_b[2] + 14;
                self.pill(
                    cx,
                    y + 168,
                    156,
                    ConnectSpotify,
                    if a.sp_connecting {
                        "Waiting…"
                    } else {
                        "Connect Spotify"
                    },
                    0xe768,
                );
                y += card_h + 24;
            } else {
                // Connected hero banner
                let hero = (width * 22 / 100).clamp(168, 224);
                if y + hero >= HEAD {
                    c.banner([x, y, width, hero]);
                    let t = y + hero / 2 - 68;
                    c.label(
                        [x + 30, t, 360, 20],
                        "V E N A V A   ×   S P O T I F Y",
                        12,
                        700,
                        self.accent,
                    );
                    c.label(
                        [x + 28, t + 18, width - 56, 56],
                        if a.alternate {
                            "Blue Hour"
                        } else {
                            "Your Spotify Library"
                        },
                        40,
                        700,
                        TEXT,
                    );
                    let subtitle = if let Some(st) = &a.sp_state && !st.device_name.is_empty() {
                        format!("Playing via {}", st.device_name)
                    } else {
                        "Search any artist, play your playlists and liked songs.".into()
                    };
                    c.label([x + 31, t + 72, width - 60, 22], &subtitle, 14, 500, TEXT);
                    self.pill(x + 30, t + 104, 128, Hero, "Resume", 0xe768);
                }
                y += hero + 22;

                // Playlists card row if available
                if !a.playlists.is_empty() {
                    let count = a.playlists.len().min(6);
                    let size = (width - 5 * 14) / 6;
                    c.label([x, y, width - 42, 32], "Your playlists", 22, 700, TEXT);
                    self.button([x + width - 36, y, 36, 32], Refresh, 0xe72c, 16, false);
                    for (i, pl) in a.playlists.iter().take(count).enumerate() {
                        let left = x + (width + 14) * i as i32 / 6;
                        let b = [left, y + 44, size, size];
                        let hot = self.hit(b, PlaylistCard(i));
                        c.cover(b, 10, pl.art.as_deref(), art(&Track {
                            source: crate::library::Source::Unsupported,
                            title: pl.name.clone(),
                            artist: String::new(),
                            album: String::new(),
                            secs: 0,
                            art: Option::None,
                        }), hwnd);
                        if hot {
                            c.stroke(b, 10, 0xf0f59b00, 1.5);
                        } else {
                            c.stroke(b, 10, 0x14ffffff, 1.);
                        }
                        c.label(
                            [left + 2, y + size + 50, size - 4, 20],
                            &pl.name,
                            13,
                            600,
                            if hot { self.accent } else { TEXT },
                        );
                        c.label(
                            [left + 2, y + size + 69, size - 4, 16],
                            &format!("{} tracks", pl.count),
                            11,
                            400,
                            DIM,
                        );
                    }
                    y += size + 102;
                }
            }

            // Quick mood searches
            let size = (width - 5 * 14) / 6;
            if y + size + 60 >= HEAD {
                c.label([x, y, width, 33], "Find your mood", 22, 700, TEXT);
                for (i, name) in MIXES.iter().enumerate() {
                    let left = x + (width + 14) * i as i32 / 6;
                    let b = [left, y + 44, size, size];
                    self.hit(b, Mix(i));
                    let t = a.mood[i];
                    c.card(b, [20, 2, 3, 13, 5, 21][i], t * t * (3. - 2. * t));
                    c.label(
                        [left + 12, y + size + 10, size - 20, 28],
                        name,
                        if size < 100 { 13 } else { 15 },
                        700,
                        TEXT,
                    );
                }
            }
            y += size + 68;
            if connected && !a.rows.is_empty() {
                c.label([x, y, width - 42, 34], "Recently played", 22, 650, TEXT);
                self.button([x + width - 36, y, 36, 34], Refresh, 0xe72c, 16, false);
                y += 46;
            }
        } else {
            let title = if a.page == 5 {
                a.title.as_str()
            } else {
                NAV[a.page]
            };
            c.label([x, y, width - 144, 50], title, 32, 700, TEXT);
            if !a.rows.is_empty() {
                self.pill(x + width - 115, y + 7, 115, PlayAll, "Play all", 0xe768)
            }
            let source_label = if a.page == 1 {
                "Local"
            } else if a.spotify.is_connected() {
                "Spotify"
            } else {
                "Venava"
            };
            c.label(
                [x, y + 52, width, 24],
                &format!("{} tracks  ·  {source_label}", a.rows.len()),
                14,
                450,
                DIM,
            );
            y += 88;
        }

        if a.page != 0 || (connected && !a.rows.is_empty()) {
            if a.rows.is_empty() {
                let message = if a.loading {
                    "Loading from Spotify…"
                } else if !a.error.is_empty() {
                    &a.error
                } else {
                    match a.page {
                        1 if a.filter.is_empty() => "Add a music folder to start listening offline.",
                        2 => "Use the heart beside a song to save it here.",
                        3 => "Songs you play will appear here.",
                        4 => "Play a song to start your queue.",
                        5 => "No matching tracks found on Spotify.",
                        _ => "No tracks to show yet.",
                    }
                };
                c.label([x, y + 10, width, 34], message, 16, 450, DIM);
                if a.page == 1 {
                    self.pill(x, y + 60, 144, Folder, "Add folder", 0xe8b7)
                }
                if a.page == 5 && !a.loading {
                    self.pill(x, y + 60, 118, Refresh, "Retry", 0xe72c)
                }
                y += 120;
            }
            let first = ((HEAD - y) / ROW).max(0) as usize;
            for (i, t) in a.rows.iter().enumerate().skip(first) {
                let top = y + ROW * i as i32;
                if top >= h - FOOT {
                    break;
                }
                let current = a.current_song().is_some_and(|p| p.source == t.source);
                let hot = self.hit([x, top, width, 64], Row(i));
                if current || hot {
                    c.round([x, top, width, 64], 8, if hot { ACTIVE } else { FIELD })
                }
                if current {
                    c.round([x + 3, top + 22, 3, 20], 2, self.accent);
                }
                c.cover(
                    [x + 11, top + 10, 44, 44],
                    6,
                    t.art.as_deref(),
                    art(t),
                    hwnd,
                );
                let tw = (width * 55 / 100).min(width - 174);
                c.label(
                    [x + 68, top + 8, tw - 72, 24],
                    &t.title,
                    15,
                    500,
                    if current { self.accent } else { TEXT },
                );
                c.label([x + 68, top + 32, tw - 72, 21], &t.artist, 13, 400, DIM);
                if !t.album.is_empty() {
                    let left = x + tw + 15;
                    let max_bw = (width - tw - 141).max(0);
                    if max_bw > 44 {
                        let bw = (c.measure(&t.album, 12, 500) + 22).min(max_bw);
                        let badge = [left, top + 20, bw, 24];
                        c.round(badge, 12, FIELD);
                        c.stroke(badge, 12, 0xff2a2a2a, 1.);
                        c.label([left + 11, top + 19, bw - 18, 25], &t.album, 12, 500, DIM)
                    }
                }
                let liked = a.liked(t);
                self.button(
                    [x + width - 115, top + 14, 36, 36],
                    Like(i),
                    if liked { 0xeb52 } else { 0xeb51 },
                    16,
                    liked,
                );
                c.clock([x + width - 64, top, 62, 64], t.secs, 13, DIM);
            }
            y += ROW * a.rows.len() as i32;
        }

        c.unclip();
        let content = y + a.scroll + 25;
        let end = h - FOOT;
        a.max_scroll.set((content - end).max(0));
        if content > end {
            let track = end - HEAD;
            let thumb = (track * track / (content - HEAD)).max(26);
            c.round(
                [
                    w - 8,
                    HEAD + (track - thumb) * a.scroll / a.max_scroll.get(),
                    4,
                    thumb,
                ],
                2,
                MUTED,
            );
        }

        // Top bar
        c.fill([side, 0, w - side, HEAD], BG);
        let b = search_box(w);
        let hot = self.hit(b, Search);
        c.round(b, 18, FIELD);
        c.stroke(
            b,
            18,
            0xff000000
                | if a.editing {
                    self.accent
                } else if hot {
                    MUTED
                } else {
                    0x2a2a2a
                },
            1.,
        );
        c.icon([x + 8, 21, 33, 36], 0xe721, 16, DIM);
        if a.query.is_empty() && !a.editing {
            c.label(
                [x + 43, 20, b[2] - 64, 37],
                if matches!(a.page, 0 | 5) {
                    "Search songs, artists or albums"
                } else {
                    "Filter this list"
                },
                13,
                400,
                DIM,
            );
        } else {
            self.button([x + b[2] - 35, 24, 30, 30], Clear, 0xe711, 13, false)
        }
        for (action, code, label, left) in [
            (Tray, 0xe74b, "Tray", w - 196),
            (Dock, 0xe73f, "Dock", w - 110),
        ] {
            let b = [left, 21, 78, 36];
            let hot = self.hit(b, action);
            c.round(b, 10, if hot { ACTIVE } else { FIELD });
            c.stroke(b, 10, 0xff2a2a2a, 1.);
            c.icon(
                [left + 6, 21, 28, 36],
                code,
                16,
                if hot { self.accent } else { DIM },
            );
            c.label([left + 35, 20, 41, 37], label, 13, 500, TEXT)
        }

        // Toast notice
        if !a.notice.is_empty() {
            c.round([side + 20, end - 52, w - side - 40, 43], 10, ACTIVE);
            c.label(
                [side + 34, end - 52, w - side - 66, 43],
                &a.notice,
                14,
                500,
                TEXT,
            )
        }
    }

    fn slider(&mut self, b: Box2, value: f64, action: Action) {
        let [x, y, w, h] = b;
        let hot = self.hit(b, action) || self.app.drag == action;
        let n = (w as f64 * value.clamp(0., 1.)).round() as i32;
        let thickness = if hot { 5 } else { 3 };
        let mid = y + h / 2;
        self.c
            .round([x, mid - thickness / 2, w, thickness], 2, 0x2e2e2e);
        if n > 0 {
            self.c
                .round([x, mid - thickness / 2, n, thickness], 2, self.accent)
        }
        if hot {
            self.c.round([x + n - 5, mid - 5, 10, 10], 5, self.accent)
        }
    }

    fn footer(&mut self) {
        let (a, c) = (self.app, self.c);
        let (w, h) = (a.w, a.h);
        let p = &a.player;
        let dock = a.dock;
        let hwnd = a.hwnd as usize;
        let playing = a.is_playing();
        let y = if dock { 0 } else { h - FOOT };
        let cy = if dock { (h - 10) / 2 } else { y + 48 };
        c.fill([0, y, w, h - y], BAR);
        c.fill([0, y, w, 1], BORDER);
        let left = if dock { 12 } else { 24 };
        let sz = if dock { 48 } else { 56 };
        let title_end = if dock { w - 205 } else { w * 26 / 100 - 20 };
        let title_x = left + sz + 13;
        let mut title = "Ready to play";
        let mut artist = "Connect Spotify or open local music";
        if let Some(t) = a.current_song() {
            c.cover(
                [left, cy - sz / 2, sz, sz],
                9,
                t.art.as_deref(),
                art(t),
                hwnd,
            );
            title = &t.title;
            artist = if !a.sp_active && p.failed {
                "Playback unavailable"
            } else if !a.sp_active && p.buffering && p.playing {
                "Buffering…"
            } else {
                &t.artist
            };
            let liked = a.liked(t);
            self.button(
                [title_end, cy - 18, 36, 36],
                Heart,
                if liked { 0xeb52 } else { 0xeb51 },
                18,
                liked,
            );
        } else {
            c.photo([left, cy - sz / 2, sz, sz], 9, 0)
        }
        c.label(
            [title_x, cy - 24, title_end - title_x - 5, 25],
            title,
            16,
            700,
            TEXT,
        );
        c.label([title_x, cy, title_end - title_x, 22], artist, 13, 400, DIM);
        let mid = if dock { w - 100 } else { w / 2 };
        let py = if dock { cy } else { y + 32 };
        if !dock {
            self.button([mid - 114, py - 18, 36, 36], Shuffle, 0xe8b1, 18, p.shuffle);
            self.button([mid + 78, py - 18, 36, 36], Repeat, 0xe8ee, 18, p.repeat);
            self.button([w - 222, cy - 18, 36, 36], Nav(4), 0xea37, 18, a.page == 4);
            self.button(
                [w - 181, cy - 18, 36, 36],
                Mute,
                if p.muted || p.volume == 0. {
                    0xe74f
                } else {
                    0xe767
                },
                18,
                false,
            );
            self.slider(vol_box(w, h), if p.muted { 0. } else { p.volume }, Volume)
        } else {
            self.button([w - 39, py - 17, 32, 34], Dock, 0xe740, 16, false)
        }
        let gap = if dock { 41 } else { 48 };
        self.button([mid - gap - 17, py - 17, 34, 34], Prev, 0xe892, 18, false);
        self.button([mid + gap - 17, py - 17, 34, 34], Next, 0xe893, 18, false);
        let b = [mid - 18, py - 18, 36, 36];
        let hot = self.hit(b, Toggle);
        c.round(b, 18, if hot { PRESSED } else { self.accent });
        c.icon(b, if playing { 0xe769 } else { 0xe768 }, 18, BG);
        let (pos, len) = a.timeline();
        let b = seek_box(w, h, dock);
        self.slider(b, pos / len.max(1.), Seek);
        if !dock {
            c.clock([b[0] - 54, b[1] - 2, 52, 24], pos as u64, 12, DIM);
            c.clock([b[0] + b[2] + 12, b[1] - 2, 54, 24], len as u64, 12, DIM);
        }
    }
}
